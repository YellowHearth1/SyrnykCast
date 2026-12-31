//! A viewer whose network loses packets hears every piece of sound (requirement В-22): the relay
//! starts to send each piece twice, the second time inside the next packet, and nobody else pays for it.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc};
use syrnyk_media::{MediaRelay, QualityChoice, RelayConfig};

/// The size of one piece of sound.
const PIECE: usize = 160;

struct Peer {
    rtc: Rtc,
    socket: UdpSocket,
    pending: Option<SdpPendingOffer>,
    mid: Mid,
    connected: bool,
    /// Every packet of sound with this number of others before it is lost on its way here.
    loses_every: Option<u32>,
    arrived: u32,
    /// Packets with one piece of sound and packets with two, counted before any is lost.
    single: u32,
    double: u32,
    /// Pieces heard, by their number.
    heard: Vec<u64>,
}

impl Peer {
    fn new(direction: Direction, twice: bool, loses_every: Option<u32>) -> (Self, String) {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let mut rtc = Rtc::builder()
            .clear_codecs()
            .enable_opus(true, twice)
            .build(Instant::now());
        rtc.add_local_candidate(Candidate::host(socket.local_addr().unwrap(), "udp").unwrap());
        let mut change = rtc.sdp_api();
        let mid = change.add_media(MediaKind::Audio, direction, None, None, None);
        let (offer, pending) = change.apply().unwrap();
        let peer = Self {
            rtc,
            socket,
            pending: Some(pending),
            mid,
            connected: false,
            loses_every,
            arrived: 0,
            single: 0,
            double: 0,
            heard: Vec::new(),
        };
        (peer, offer.to_sdp_string())
    }

    fn accept(&mut self, answer: &str) {
        let answer = SdpAnswer::from_sdp_string(answer).unwrap();
        let pending = self.pending.take().unwrap();
        self.rtc.sdp_api().accept_answer(pending, answer).unwrap();
    }

    /// Does everything the library asks for now.
    fn answer(&mut self) {
        loop {
            match self.rtc.poll_output().unwrap() {
                Output::Timeout(_) => break,
                Output::Transmit(packet) => {
                    self.socket
                        .send_to(&packet.contents, packet.destination)
                        .unwrap();
                }
                Output::Event(Event::Connected) => self.connected = true,
                Output::Event(Event::MediaData(data)) => {
                    let number: [u8; 8] = data.data[..8].try_into().unwrap();
                    self.heard.push(u64::from_be_bytes(number));
                }
                Output::Event(_) => {}
            }
        }
    }

    fn pump(&mut self) {
        self.answer();
        let mut buffer = [0_u8; 2_000];
        while let Ok((length, source)) = self.socket.recv_from(&mut buffer) {
            let packet = &buffer[..length];
            if self.is_lost(packet) {
                continue;
            }
            let receive = Receive {
                proto: Protocol::Udp,
                source,
                destination: self.socket.local_addr().unwrap(),
                contents: packet.try_into().unwrap(),
            };
            let input = Input::Receive(Instant::now(), receive);
            self.rtc.handle_input(input).unwrap();
            // The keys of the picture are there only once the library was asked after the handshake.
            self.answer();
        }
        self.rtc
            .handle_input(Input::Timeout(Instant::now()))
            .unwrap();
    }

    /// Counts the packets of sound by their size and picks the ones that do not get here.
    fn is_lost(&mut self, packet: &[u8]) -> bool {
        // RTP is 128…191 in the first byte, and what is not sound here is far smaller.
        if !(128..192).contains(&packet[0]) || packet.len() < PIECE {
            return false;
        }
        if packet.len() < 2 * PIECE {
            self.single += 1;
        } else {
            self.double += 1;
        }
        self.arrived += 1;
        self.loses_every
            .is_some_and(|every| self.arrived.is_multiple_of(every))
    }

    fn say(&mut self, number: u64) {
        let mut piece = number.to_be_bytes().to_vec();
        piece.resize(PIECE, 0x55);
        let writer = self.rtc.writer(self.mid).unwrap();
        let pt = writer.payload_params().next().unwrap().pt();
        let time = MediaTime::new(number * 960, Frequency::FORTY_EIGHT_KHZ);
        writer.write(pt, Instant::now(), time, piece).unwrap();
    }
}

fn free_address() -> SocketAddr {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket.local_addr().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_viewer_who_loses_sound_gets_it_twice_and_hears_all_of_it() {
    let address = free_address();
    let relay = MediaRelay::start(RelayConfig {
        bind: address,
        announce: address,
        announce_local: None,
        max_viewers: 3,
    })
    .unwrap();
    // The broadcaster's own way is left alone, whatever its program could take.
    let (mut publisher, offer) = Peer::new(Direction::SendOnly, true, None);
    let started = relay.publish(offer).await.unwrap();
    assert!(!started.answer.contains(" red/"), "{}", started.answer);
    publisher.accept(&started.answer);

    // One loses every tenth packet, another loses nothing, and the browser of the third cannot take
    // sound sent twice.
    let mut viewers = Vec::new();
    for (twice, loses_every) in [(true, Some(10)), (true, None), (false, Some(10))] {
        let (mut viewer, offer) = Peer::new(Direction::RecvOnly, twice, loses_every);
        let watching = relay.watch(offer, QualityChoice::High).await.unwrap();
        assert_eq!(watching.answer.contains(" red/"), twice);
        viewer.accept(&watching.answer);
        viewers.push(viewer);
    }

    let deadline = Instant::now() + Duration::from_secs(60);
    let mut said = 0;
    let mut next = Instant::now();
    // Two seconds of sound after the first packets that carry two pieces.
    while viewers[0].double < 100 {
        assert!(
            Instant::now() < deadline,
            "{} single and {} double packets",
            viewers[0].single,
            viewers[0].double
        );
        publisher.pump();
        viewers.iter_mut().for_each(Peer::pump);
        if publisher.connected && viewers.iter().all(|v| v.connected) && Instant::now() >= next {
            publisher.say(said);
            said += 1;
            next = Instant::now() + Duration::from_millis(20);
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    // Each lost packet's piece came inside the next one.
    let heard = &viewers[0].heard;
    let last = *heard.last().unwrap();
    let missing = (last - 60..last)
        .filter(|number| !heard.contains(number))
        .count();
    assert_eq!(missing, 0, "{:?}", &heard[heard.len() - 60..]);
    assert_eq!(viewers[1].double, 0);
    assert_eq!(viewers[2].double, 0);
}
