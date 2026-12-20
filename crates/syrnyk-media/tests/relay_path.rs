//! Real network path through the relay: a fake broadcaster publishes H.264 and a viewer receives
//! it, over UDP and, for networks that block UDP, over TCP.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::time::{Duration, Instant};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::format::Codec;
use str0m::media::{Direction, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive, TcpType};
use str0m::{Candidate, Event, Input, Output, Rtc};
use syrnyk_media::{MediaRelay, QualityChoice, RelayConfig};

/// An SPS, PPS and IDR slice: the smallest thing the packetizer treats as a keyframe.
const KEYFRAME: &[u8] = &[
    0, 0, 0, 1, 0x67, 0x42, 0xC0, 0x1F, 0xDA, 1, 0x40, 0x16, 0xE8, 0, 0, 0, 1, 0x68, 0xCE, 0x3C,
    0x80, 0, 0, 0, 1, 0x65, 0x88, 0x84, 0x21, 0x43, 0x10,
];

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
}

impl Peer {
    fn new(direction: Direction) -> (Self, String) {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket
            .set_read_timeout(Some(Duration::from_millis(2)))
            .unwrap();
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

    fn pump(&mut self) {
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
                Output::Event(Event::MediaData(_)) => self.received += 1,
                Output::Event(_) => {}
            }
        }
        for (proto, source, packet) in self.read() {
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
        }
        self.rtc
            .handle_input(Input::Timeout(Instant::now()))
            .unwrap();
    }

    /// Whole packets that arrived, with where they came from.
    fn read(&mut self) -> Vec<(Protocol, SocketAddr, Vec<u8>)> {
        let mut buffer = [0_u8; 2_000];
        match &mut self.wire {
            Wire::Udp(socket) => match socket.recv_from(&mut buffer) {
                Ok((length, source)) => vec![(Protocol::Udp, source, buffer[..length].to_vec())],
                Err(_) => Vec::new(),
            },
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

    fn send_keyframe(&mut self, frame: u32) {
        let writer = self.rtc.writer(self.mid).unwrap();
        let pt = writer
            .payload_params()
            .find(|p| p.spec().codec == Codec::H264)
            .unwrap()
            .pt();
        let time = MediaTime::from_90khz(u64::from(frame) * 3_000);
        writer
            .write(pt, Instant::now(), time, KEYFRAME.to_vec())
            .unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn viewer_receives_what_the_broadcaster_sends() {
    let port_probe = UdpSocket::bind("127.0.0.1:0").unwrap();
    let address = port_probe.local_addr().unwrap();
    drop(port_probe);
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

/// A viewer whose network blocks UDP gets the broadcast over TCP on the same media port.
#[tokio::test(flavor = "multi_thread")]
async fn a_viewer_without_udp_receives_over_tcp() {
    let port_probe = UdpSocket::bind("127.0.0.1:0").unwrap();
    let address = port_probe.local_addr().unwrap();
    drop(port_probe);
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
