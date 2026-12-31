//! A broadcaster whose network loses packets: the relay asks for them again, though OBS offers no RTX,
//! and viewers get every picture and every piece of sound (requirement В-22). Unasked, each loss spoilt the picture for everybody
//! until the next keyframe.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod like_obs;

use like_obs::{Sent, is_rtp, without_second_streams};
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::format::Codec;
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::rtp::RawPacket;
use str0m::rtp::rtcp::Rtcp;
use str0m::{Candidate, Event, Input, Output, Rtc};
use syrnyk_media::{MediaRelay, QualityChoice, RelayConfig};

/// An SPS, PPS and the start of an IDR slice.
const KEYFRAME: &[u8] = &[
    0, 0, 0, 1, 0x67, 0x42, 0xC0, 0x1F, 0xDA, 1, 0x40, 0x16, 0xE8, 0, 0, 0, 1, 0x68, 0xCE, 0x3C,
    0x80, 0, 0, 0, 1, 0x65, 0x88, 0x84,
];
/// The start of a slice of a picture that shows only after the ones before it.
const DELTA: &[u8] = &[0, 0, 0, 1, 0x41, 0x9A, 0x02];
/// A picture takes three packets or one, a piece of sound always one.
const PICTURE_BYTES: [usize; 3] = [3_000, 600, 700];
const PIECE_BYTES: usize = 160;
const PICTURES: u32 = 300;

struct Peer {
    rtc: Rtc,
    socket: UdpSocket,
    pending: Option<SdpPendingOffer>,
    mid: Mid,
    sound_mid: Mid,
    site: SocketAddr,
    connected: bool,
    /// Every packet with this number of others before it is lost on its way out, resent ones too.
    loses_every: Option<u32>,
    went: u32,
    sent: Sent,
    /// Numbers of the pictures and of the pieces of sound that came.
    came: Vec<u32>,
    heard: Vec<u32>,
}

impl Peer {
    fn new(direction: Direction, site: SocketAddr, loses_every: Option<u32>) -> (Self, String) {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let mut setup = Rtc::builder()
            .clear_codecs()
            .enable_opus(true, false)
            .enable_raw_packets(true);
        // As in OBS: no second payload type for packets sent again.
        setup
            .codec_config()
            .add_h264(96.into(), None, true, 0x42_e0_1f);
        let mut rtc = setup.build(Instant::now());
        rtc.add_local_candidate(Candidate::host(socket.local_addr().unwrap(), "udp").unwrap());
        let mut change = rtc.sdp_api();
        let mid = change.add_media(MediaKind::Video, direction, None, None, None);
        let sound_mid = change.add_media(MediaKind::Audio, direction, None, None, None);
        let (offer, pending) = change.apply().unwrap();
        let offer = without_second_streams(&offer.to_sdp_string());
        assert!(
            offer.contains(" nack") && !offer.contains("rtx/") && !offer.contains("FID"),
            "{offer}"
        );
        let peer = Self {
            rtc,
            socket,
            pending: Some(pending),
            mid,
            sound_mid,
            site,
            connected: false,
            loses_every,
            went: 0,
            sent: Sent::default(),
            came: Vec::new(),
            heard: Vec::new(),
        };
        (peer, offer)
    }

    fn accept(&mut self, answer: &str) {
        let answer = SdpAnswer::from_sdp_string(answer).unwrap();
        let pending = self.pending.take().unwrap();
        self.rtc.sdp_api().accept_answer(pending, answer).unwrap();
    }

    fn send(&mut self, packet: &[u8]) {
        // The connection itself is made without losses.
        if is_rtp(packet) {
            self.went += 1;
            if self
                .loses_every
                .is_some_and(|every| self.went.is_multiple_of(every))
            {
                return;
            }
        }
        self.socket.send_to(packet, self.site).unwrap();
    }

    /// Does everything the library asks for now.
    fn answer(&mut self) {
        loop {
            match self.rtc.poll_output().unwrap() {
                Output::Timeout(_) => break,
                Output::Transmit(packet) => {
                    self.sent.keep(&packet.contents);
                    self.send(&packet.contents);
                }
                Output::Event(Event::Connected) => self.connected = true,
                Output::Event(Event::RawPacket(raw)) => {
                    if let RawPacket::RtcpRx(Rtcp::Nack(nack)) = raw.as_ref() {
                        for packet in self.sent.again(nack) {
                            self.send(&packet);
                        }
                    }
                }
                Output::Event(Event::MediaData(data)) => {
                    let digits = std::str::from_utf8(&data.data[data.data.len() - 6..]).unwrap();
                    let list = if data.mid == self.mid {
                        &mut self.came
                    } else {
                        &mut self.heard
                    };
                    list.push(digits.parse().unwrap());
                }
                Output::Event(_) => {}
            }
        }
    }

    fn pump(&mut self) {
        self.answer();
        let mut buffer = [0_u8; 2_000];
        while let Ok((length, source)) = self.socket.recv_from(&mut buffer) {
            let receive = Receive {
                proto: Protocol::Udp,
                source,
                destination: self.socket.local_addr().unwrap(),
                contents: buffer[..length].try_into().unwrap(),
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

    /// Sends a picture and a piece of sound with this number at the end of each.
    fn play(&mut self, number: u32) {
        let digits = format!("{number:06}");
        let mut picture = if number == 0 { KEYFRAME } else { DELTA }.to_vec();
        let size = PICTURE_BYTES[usize::try_from(number % 3).unwrap()];
        picture.resize(size - digits.len(), 0x55);
        picture.extend_from_slice(digits.as_bytes());
        let time = MediaTime::from_90khz(u64::from(number) * 3_000);
        self.write(self.mid, Codec::H264, time, picture);
        let mut piece = vec![0x55; PIECE_BYTES - digits.len()];
        piece.extend_from_slice(digits.as_bytes());
        let time = MediaTime::new(u64::from(number) * 960, Frequency::FORTY_EIGHT_KHZ);
        self.write(self.sound_mid, Codec::Opus, time, piece);
    }

    fn write(&mut self, mid: Mid, codec: Codec, time: MediaTime, data: Vec<u8>) {
        let writer = self.rtc.writer(mid).unwrap();
        let pt = writer
            .payload_params()
            .find(|params| params.spec().codec == codec)
            .unwrap()
            .pt();
        writer.write(pt, Instant::now(), time, data).unwrap();
        // Written one by one: the library takes the next when this one has left.
        self.pump();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn viewers_see_and_hear_everything_though_the_broadcasters_network_loses_packets() {
    let address = UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let relay = MediaRelay::start(RelayConfig {
        bind: address,
        announce: address,
        announce_local: None,
        max_viewers: 1,
    })
    .unwrap();
    let (mut publisher, offer) = Peer::new(Direction::SendOnly, address, Some(10));
    let started = relay.publish(offer).await.unwrap();
    publisher.accept(&started.answer);
    let (mut viewer, offer) = Peer::new(Direction::RecvOnly, address, None);
    let watching = relay.watch(offer, QualityChoice::High).await.unwrap();
    viewer.accept(&watching.answer);

    let deadline = Instant::now() + Duration::from_secs(30);
    let mut played = 0;
    let mut next = Instant::now();
    while [&viewer.came, &viewer.heard]
        .iter()
        .any(|list| list.last().is_none_or(|last| *last < PICTURES))
    {
        assert!(
            Instant::now() < deadline,
            "of {played} came {} pictures and {} pieces of sound",
            viewer.came.len(),
            viewer.heard.len()
        );
        publisher.pump();
        viewer.pump();
        // A few more follow the last one that counts, for nobody notices a lost packet with none after it.
        let ready = publisher.connected && viewer.connected && played < PICTURES + 30;
        if ready && Instant::now() >= next {
            publisher.play(played);
            played += 1;
            next = Instant::now() + Duration::from_millis(20);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    for (what, list) in [("pictures", &viewer.came), ("pieces", &viewer.heard)] {
        let missing: Vec<u32> = (0..PICTURES).filter(|n| !list.contains(n)).collect();
        assert!(missing.is_empty(), "{what} that never came: {missing:?}");
        let late: Vec<&[u32]> = list.windows(2).filter(|two| two[0] > two[1]).collect();
        assert!(late.is_empty(), "{what} that came late: {late:?}");
    }
}
