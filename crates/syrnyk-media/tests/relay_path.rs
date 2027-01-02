//! Real network path through the relay: a fake broadcaster publishes H.264 and a viewer receives
//! it, over UDP and, for networks that block UDP, over TCP.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::time::{Duration, Instant};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::format::Codec;
use str0m::media::{Direction, KeyframeRequestKind, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive, TcpType};
use str0m::{Candidate, Event, Input, Output, Rtc};
use syrnyk_media::{MediaRelay, QualityChoice, RelayConfig};

/// An SPS, PPS and IDR slice: the smallest thing the packetizer treats as a keyframe.
const KEYFRAME: &[u8] = &[
    0, 0, 0, 1, 0x67, 0x42, 0xC0, 0x1F, 0xDA, 1, 0x40, 0x16, 0xE8, 0, 0, 0, 1, 0x68, 0xCE, 0x3C,
    0x80, 0, 0, 0, 1, 0x65, 0x88, 0x84, 0x21, 0x43, 0x10,
];

/// A slice of a picture that is not a keyframe: it shows only after the keyframe before it.
const DELTA_FRAME: &[u8] = &[0, 0, 0, 1, 0x41, 0x9A, 0x02, 0x04, 0x21, 0x43, 0x10];

/// How a test peer reaches the relay.
enum Wire {
    Udp(UdpSocket),
    /// A TCP connection with what arrived but is not a whole packet yet (RFC 4571 framing).
    Tcp(TcpStream, Vec<u8>),
}

struct Peer {
    rtc: Rtc,
    wire: Wire,
    local: SocketAddr,
    pending: Option<SdpPendingOffer>,
    mid: Mid,
    connected: bool,
    received: usize,
    /// When the first keyframe arrived: from then on the viewer sees a picture.
    first_keyframe: Option<Instant>,
    /// Everything but the handshake is lost on the way here.
    deaf: bool,
}

impl Peer {
    fn new(direction: Direction) -> (Self, String) {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        // Never waits: a peer reads everything that has arrived and goes on, so many peers in one
        // loop keep up with the relay.
        socket.set_nonblocking(true).unwrap();
        let local = socket.local_addr().unwrap();
        let candidate = Candidate::host(local, "udp").unwrap();
        Self::with_wire(direction, Wire::Udp(socket), local, candidate)
    }

    /// A peer whose network lets only TCP out: it connects to the relay's media port over TCP.
    fn over_tcp(direction: Direction, relay: SocketAddr) -> (Self, String) {
        let stream = TcpStream::connect(relay).unwrap();
        stream.set_nonblocking(true).unwrap();
        let local = stream.local_addr().unwrap();
        let candidate = Candidate::builder()
            .tcp()
            .host(local)
            .tcptype(TcpType::Active)
            .build()
            .unwrap();
        Self::with_wire(direction, Wire::Tcp(stream, Vec::new()), local, candidate)
    }

    fn with_wire(
        direction: Direction,
        wire: Wire,
        local: SocketAddr,
        candidate: Candidate,
    ) -> (Self, String) {
        let mut rtc = Rtc::builder()
            .clear_codecs()
            .enable_h264(true)
            .build(Instant::now());
        rtc.add_local_candidate(candidate);
        let mut change = rtc.sdp_api();
        let mid = change.add_media(MediaKind::Video, direction, None, None, None);
        let (offer, pending) = change.apply().unwrap();
        let text = offer.to_sdp_string();
        (
            Self {
                rtc,
                wire,
                local,
                pending: Some(pending),
                mid,
                connected: false,
                received: 0,
                first_keyframe: None,
                deaf: false,
            },
            text,
        )
    }

    fn accept(&mut self, answer: &str) {
        let answer = SdpAnswer::from_sdp_string(answer).unwrap();
        self.rtc
            .sdp_api()
            .accept_answer(self.pending.take().unwrap(), answer)
            .unwrap();
    }

    /// Does everything the library asks for now.
    fn answer(&mut self) {
        loop {
            match self.rtc.poll_output().unwrap() {
                Output::Timeout(_) => break,
                Output::Transmit(packet) => match &mut self.wire {
                    Wire::Udp(socket) => {
                        socket
                            .send_to(&packet.contents, packet.destination)
                            .unwrap();
                    }
                    Wire::Tcp(stream, _) => {
                        let length = u16::try_from(packet.contents.len()).unwrap();
                        let mut framed = length.to_be_bytes().to_vec();
                        framed.extend_from_slice(&packet.contents);
                        stream.write_all(&framed).unwrap();
                    }
                },
                Output::Event(Event::Connected) => self.connected = true,
                Output::Event(Event::MediaData(data)) => {
                    self.received += 1;
                    if data.is_keyframe() && self.first_keyframe.is_none() {
                        self.first_keyframe = Some(Instant::now());
                    }
                }
                Output::Event(_) => {}
            }
        }
    }

    fn pump(&mut self) {
        self.answer();
        for (proto, source, packet) in self.read() {
            // The first byte tells video and sound from the handshake (RFC 7983).
            if self.deaf && (128..192).contains(&packet[0]) {
                continue;
            }
            let Ok(contents) = packet.as_slice().try_into() else {
                continue;
            };
            let receive = Receive {
                proto,
                source,
                destination: self.local,
                contents,
            };
            self.rtc
                .handle_input(Input::Receive(Instant::now(), receive))
                .unwrap();
            // After every packet: the end of the handshake and the first picture may come together,
            // and without this the library had no keys for the picture yet and dropped it.
            self.answer();
        }
        self.rtc
            .handle_input(Input::Timeout(Instant::now()))
            .unwrap();
    }

    /// Whole packets that arrived, with where they came from.
    fn read(&mut self) -> Vec<(Protocol, SocketAddr, Vec<u8>)> {
        let mut buffer = [0_u8; 2_000];
        match &mut self.wire {
            Wire::Udp(socket) => {
                let mut packets = Vec::new();
                while let Ok((length, source)) = socket.recv_from(&mut buffer) {
                    packets.push((Protocol::Udp, source, buffer[..length].to_vec()));
                }
                packets
            }
            Wire::Tcp(stream, pending) => {
                let source = stream.peer_addr().unwrap();
                loop {
                    match stream.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(length) => pending.extend_from_slice(&buffer[..length]),
                        Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                        Err(error) => panic!("{error}"),
                    }
                }
                let mut packets = Vec::new();
                while pending.len() >= 2 {
                    let length = usize::from(u16::from_be_bytes([pending[0], pending[1]]));
                    if pending.len() < 2 + length {
                        break;
                    }
                    packets.push((Protocol::Tcp, source, pending[2..2 + length].to_vec()));
                    pending.drain(..2 + length);
                }
                if packets.is_empty() {
                    std::thread::sleep(Duration::from_millis(1));
                }
                packets
            }
        }
    }

    /// What a browser says over and over while it has nothing to show.
    fn ask_for_a_keyframe(&mut self) {
        let mut writer = self.rtc.writer(self.mid).unwrap();
        writer
            .request_keyframe(None, KeyframeRequestKind::Pli)
            .unwrap();
    }

    fn send_keyframe(&mut self, frame: u32) {
        self.send_frame(frame, KEYFRAME.to_vec());
    }

    fn send_frame(&mut self, frame: u32, data: Vec<u8>) {
        let writer = self.rtc.writer(self.mid).unwrap();
        let pt = writer
            .payload_params()
            .find(|p| p.spec().codec == Codec::H264)
            .unwrap()
            .pt();
        let time = MediaTime::from_90khz(u64::from(frame) * 3_000);
        writer.write(pt, Instant::now(), time, data).unwrap();
    }
}

/// An address whose port is free for both UDP and TCP: the relay listens on both. A port free for
/// UDP alone may hold another test's TCP connection, and then the relay goes without TCP.
fn free_media_address() -> SocketAddr {
    (0..100)
        .find_map(|_| {
            let tcp = std::net::TcpListener::bind("127.0.0.1:0").ok()?;
            let address = tcp.local_addr().ok()?;
            UdpSocket::bind(address).ok().map(|_| address)
        })
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn viewer_receives_what_the_broadcaster_sends() {
    let address = free_media_address();
    let relay = MediaRelay::start(RelayConfig {
        bind: address,
        announce: address,
        announce_local: None,
        max_viewers: 1,
    })
    .unwrap();

    let (mut publisher, offer) = Peer::new(Direction::SendOnly);
    let started = relay.publish(offer).await.unwrap();
    publisher.accept(&started.answer);

    let (mut viewer, offer) = Peer::new(Direction::RecvOnly);
    let watching = relay.watch(offer, QualityChoice::High).await.unwrap();
    viewer.accept(&watching.answer);

    let (_, second_offer) = Peer::new(Direction::RecvOnly);
    assert!(matches!(
        relay.watch(second_offer, QualityChoice::High).await,
        Err(syrnyk_media::RelayError::Full)
    ));

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut frame = 0;
    while viewer.received < 3 {
        assert!(
            Instant::now() < deadline,
            "publisher connected: {}, viewer connected: {}, frames: {}",
            publisher.connected,
            viewer.connected,
            viewer.received
        );
        publisher.pump();
        viewer.pump();
        if publisher.connected && viewer.connected {
            frame += 1;
            publisher.send_keyframe(frame);
        }
        tokio::task::yield_now().await;
    }

    let status = relay.status();
    let deadline = Instant::now() + Duration::from_secs(3);
    while !(status.borrow().live && status.borrow().viewers == 1) {
        assert!(Instant::now() < deadline, "{:?}", *status.borrow());
        publisher.pump();
        viewer.pump();
    }
    relay.close(started.id);
    let deadline = Instant::now() + Duration::from_secs(3);
    while status.borrow().live {
        assert!(
            Instant::now() < deadline,
            "the relay still reports a live stream"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// A browser that missed the beginning asks for a keyframe. OBS leaves that unanswered and sends its
/// next keyframe seconds later, so the relay gives the pictures it keeps once more.
#[tokio::test(flavor = "multi_thread")]
async fn a_viewer_who_missed_the_beginning_gets_it_again() {
    let address = free_media_address();
    let relay = MediaRelay::start(RelayConfig {
        bind: address,
        announce: address,
        announce_local: None,
        max_viewers: 1,
    })
    .unwrap();
    let (mut publisher, offer) = Peer::new(Direction::SendOnly);
    publisher.accept(&relay.publish(offer).await.unwrap().answer);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !publisher.connected {
        assert!(Instant::now() < deadline, "the broadcaster never connected");
        publisher.pump();
        tokio::task::yield_now().await;
    }
    // The only keyframe of the whole broadcast.
    publisher.send_keyframe(1);

    let (mut viewer, offer) = Peer::new(Direction::RecvOnly);
    viewer.deaf = true;
    viewer.accept(
        &relay
            .watch(offer, QualityChoice::High)
            .await
            .unwrap()
            .answer,
    );
    let (mut frame, mut next, mut ask) = (1, Instant::now(), Instant::now());
    let mut hears_from = None;
    while viewer.first_keyframe.is_none() {
        let now = Instant::now();
        assert!(now < deadline, "the viewer never got a picture");
        publisher.pump();
        viewer.pump();
        if now >= next {
            frame += 1;
            publisher.send_frame(frame, DELTA_FRAME.to_vec());
            next = now + Duration::from_millis(33);
        }
        if viewer.connected {
            viewer.deaf = now < *hears_from.get_or_insert(now + Duration::from_millis(100));
            if now >= ask {
                viewer.ask_for_a_keyframe();
                ask = now + Duration::from_millis(200);
            }
        }
        tokio::task::yield_now().await;
    }
}

/// A viewer whose network blocks UDP gets the broadcast over TCP on the same media port.
#[tokio::test(flavor = "multi_thread")]
async fn a_viewer_without_udp_receives_over_tcp() {
    let address = free_media_address();
    let relay = MediaRelay::start(RelayConfig {
        bind: address,
        announce: address,
        announce_local: None,
        max_viewers: 1,
    })
    .unwrap();

    let (mut publisher, offer) = Peer::new(Direction::SendOnly);
    let started = relay.publish(offer).await.unwrap();
    publisher.accept(&started.answer);
    let (mut viewer, offer) = Peer::over_tcp(Direction::RecvOnly, address);
    let watching = relay.watch(offer, QualityChoice::High).await.unwrap();
    assert!(
        watching.answer.contains("tcptype passive"),
        "{}",
        watching.answer
    );
    viewer.accept(&watching.answer);

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut frame = 0;
    while viewer.received < 3 {
        assert!(
            Instant::now() < deadline,
            "publisher connected: {}, viewer connected: {}, frames: {}",
            publisher.connected,
            viewer.connected,
            viewer.received
        );
        publisher.pump();
        viewer.pump();
        if publisher.connected && viewer.connected {
            frame += 1;
            publisher.send_keyframe(frame);
        }
        tokio::task::yield_now().await;
    }
    relay.close(watching.id);
    relay.close(started.id);
}

/// A home router may forget a viewer's place and give the next packets another port; the viewer's
/// browser knows nothing of it. The picture goes on to the new address, without a new connection.
#[tokio::test(flavor = "multi_thread")]
async fn a_viewer_whose_router_changes_the_port_goes_on_watching() {
    let address = free_media_address();
    let relay = MediaRelay::start(RelayConfig {
        bind: address,
        announce: address,
        announce_local: None,
        max_viewers: 1,
    })
    .unwrap();
    let (mut publisher, offer) = Peer::new(Direction::SendOnly);
    let started = relay.publish(offer).await.unwrap();
    publisher.accept(&started.answer);
    let (mut viewer, offer) = Peer::new(Direction::RecvOnly);
    let watching = relay.watch(offer, QualityChoice::High).await.unwrap();
    viewer.accept(&watching.answer);

    let mut frame = 0;
    let mut next = Instant::now();
    let mut watch = async |publisher: &mut Peer, viewer: &mut Peer, frames: usize| {
        viewer.received = 0;
        let asked = Instant::now();
        while viewer.received < frames {
            assert!(
                asked.elapsed() < Duration::from_secs(15),
                "publisher connected: {}, viewer connected: {}, frames: {}",
                publisher.connected,
                viewer.connected,
                viewer.received
            );
            publisher.pump();
            viewer.pump();
            if publisher.connected && viewer.connected && Instant::now() >= next {
                next = Instant::now() + Duration::from_millis(33);
                frame += 1;
                publisher.send_keyframe(frame);
            }
            tokio::task::yield_now().await;
        }
    };
    watch(&mut publisher, &mut viewer, 30).await;
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket.set_nonblocking(true).unwrap();
    viewer.wire = Wire::Udp(socket);
    watch(&mut publisher, &mut viewer, 30).await;
    relay.close(watching.id);
    relay.close(started.id);
}

/// Processor seconds used so far by the relay's own thread («media-relay»), from `/proc`; the
/// test peers run on other threads, so this is the relay's share alone.
fn relay_cpu_seconds() -> f64 {
    let mut total = 0.0;
    for task in std::fs::read_dir("/proc/self/task")
        .into_iter()
        .flatten()
        .flatten()
    {
        let stat = std::fs::read_to_string(task.path().join("stat")).unwrap_or_default();
        let Some((name, rest)) = stat
            .split_once(" (")
            .and_then(|(_, rest)| rest.rsplit_once(')'))
            .map(|(name, rest)| (name.to_owned(), rest.to_owned()))
        else {
            continue;
        };
        if name != "media-relay" {
            continue;
        }
        let fields: Vec<&str> = rest.split_whitespace().collect();
        // utime and stime are fields 14 and 15; after the name they are the 12th and 13th.
        total += [11, 12]
            .iter()
            .filter_map(|index| fields.get(*index)?.parse::<f64>().ok())
            .sum::<f64>()
            / 100.0;
    }
    total
}

/// Measurement, not a check: one broadcaster at about 30 frames a second and many viewers on one
/// relay. Prints how many frames each viewer got and the relay thread's processor time. Run with
/// `cargo test -p syrnyk-media --release --test relay_path -- --ignored --nocapture many_viewers`;
/// `SYRNYK_LOAD_VIEWERS` sets the number of viewers (50 by default) and `SYRNYK_LOAD_FRAME_BYTES`
/// the size of each frame (10 000 by default: about 2.4 Mbit/s at 30 frames a second, as a 720p
/// stream; the relay forwards the bytes without reading the picture).
///
/// The broadcaster sends a keyframe every second, as the OBS guide sets it, and other pictures in
/// between. While it runs, `SYRNYK_LOAD_LATE` more viewers (10 by default) come one by one, as
/// people open the page during a stream; the test prints how long each waited from asking the
/// relay to watch until the first keyframe, the moment the player can show a picture. It counts
/// the connection (ICE and DTLS) and the relay's start from its kept pictures, not the page's
/// loading or the player's own buffer.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measurement that takes a while; run by hand"]
async fn video_reaches_many_viewers() {
    let viewers: usize = std::env::var("SYRNYK_LOAD_VIEWERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(50);
    let frame_bytes: usize = std::env::var("SYRNYK_LOAD_FRAME_BYTES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(10_000);
    let late_viewers: usize = std::env::var("SYRNYK_LOAD_LATE")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(10);
    // The slices made as long as wanted: the relay splits them into packets as a camera's.
    let mut keyframe = KEYFRAME.to_vec();
    keyframe.resize(frame_bytes.max(KEYFRAME.len()), 0x5A);
    let mut delta = DELTA_FRAME.to_vec();
    delta.resize(frame_bytes.max(DELTA_FRAME.len()), 0x5A);
    let address = free_media_address();
    let relay = MediaRelay::start(RelayConfig {
        bind: address,
        announce: address,
        announce_local: None,
        max_viewers: viewers + late_viewers,
    })
    .unwrap();
    let (mut publisher, offer) = Peer::new(Direction::SendOnly);
    let started = relay.publish(offer).await.unwrap();
    publisher.accept(&started.answer);
    let mut watching = Vec::new();
    for _ in 0..viewers {
        let (mut viewer, offer) = Peer::new(Direction::RecvOnly);
        let answer = relay.watch(offer, QualityChoice::High).await.unwrap();
        viewer.accept(&answer.answer);
        watching.push(viewer);
    }
    // Everyone connects first.
    let deadline = Instant::now() + Duration::from_secs(30);
    while !(publisher.connected && watching.iter().all(|viewer| viewer.connected)) {
        assert!(Instant::now() < deadline, "not every viewer connected");
        publisher.pump();
        for viewer in &mut watching {
            viewer.pump();
        }
        tokio::task::yield_now().await;
    }
    for viewer in &mut watching {
        viewer.received = 0;
    }
    let before = relay_cpu_seconds();
    let started_at = Instant::now();
    let length = Duration::from_secs(10);
    // The late viewers come between the first second and a second before the end, so that each
    // has time to see a picture.
    let late_gap = Duration::from_secs(8) / u32::try_from(late_viewers.max(1)).unwrap();
    let mut late: Vec<(Instant, Peer)> = Vec::new();
    let mut frame = 0;
    let mut next = Instant::now();
    while started_at.elapsed() < length {
        if Instant::now() >= next {
            next += Duration::from_millis(33);
            frame += 1;
            let picture = if frame % 30 == 1 { &keyframe } else { &delta };
            publisher.send_frame(frame, picture.clone());
        }
        if late.len() < late_viewers
            && started_at.elapsed()
                >= Duration::from_secs(1) + late_gap * u32::try_from(late.len()).unwrap()
        {
            let asked = Instant::now();
            let (mut viewer, offer) = Peer::new(Direction::RecvOnly);
            let answer = relay.watch(offer, QualityChoice::High).await.unwrap();
            viewer.accept(&answer.answer);
            late.push((asked, viewer));
        }
        publisher.pump();
        for viewer in &mut watching {
            viewer.pump();
        }
        for (_, viewer) in &mut late {
            viewer.pump();
        }
        tokio::task::yield_now().await;
    }
    // Late packets still arrive for a moment.
    let settle = Instant::now();
    while settle.elapsed() < Duration::from_millis(500) {
        publisher.pump();
        for viewer in &mut watching {
            viewer.pump();
        }
        for (_, viewer) in &mut late {
            viewer.pump();
        }
    }
    let used = relay_cpu_seconds() - before;
    let mut got: Vec<usize> = watching.iter().map(|viewer| viewer.received).collect();
    got.sort_unstable();
    println!(
        "{viewers} viewers, {frame} frames of {frame_bytes} bytes sent in {:.1} s: frames received — least {}, median {}, most {}; relay thread {:.2} s of processor ({:.1} % of one core)",
        started_at.elapsed().as_secs_f64(),
        got[0],
        got[got.len() / 2],
        got[got.len() - 1],
        used,
        used / started_at.elapsed().as_secs_f64() * 100.0
    );
    let mut waits: Vec<u128> = late
        .iter()
        .filter_map(|(asked, viewer)| Some((viewer.first_keyframe? - *asked).as_millis()))
        .collect();
    waits.sort_unstable();
    if waits.is_empty() {
        println!("{} late viewers: none saw a picture", late.len());
    } else {
        println!(
            "{} late viewers: first picture after — fastest {} ms, median {} ms, slowest {} ms; {} saw none",
            late.len(),
            waits[0],
            waits[waits.len() / 2],
            waits[waits.len() - 1],
            late.len() - waits.len()
        );
    }
    relay.close(started.id);
}
