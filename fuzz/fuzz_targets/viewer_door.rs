//! The door to the video over WebRTC, which anybody who opens the page may knock on: the offer of a
//! browser (SDP) and the packets that follow it. Both are read by the str0m library inside the relay's
//! one thread, so a panic there is worth finding first, though `syrnyk_media::one_session` keeps it to
//! one connection. The first byte chooses: the rest is an offer, or a list of damages to the packets
//! that a real client and the server exchange while they connect.
#![no_main]

use libfuzzer_sys::fuzz_target;
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::time::{Duration, Instant};
use str0m::change::{SdpAnswer, SdpOffer};
use str0m::media::{Direction, MediaKind};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Input, Output, Rtc};

const SERVER: ([u8; 4], u16) = ([198, 51, 100, 7], 3478);
const CLIENT: ([u8; 4], u16) = ([192, 0, 2, 1], 5000);
/// Damaged packets are looked for among this many: ICE, DTLS and the first reports.
const ROUNDS: usize = 60;

/// The connection as the relay builds it (`Relay::answer`).
fn server(now: Instant) -> Rtc {
    let mut rtc = Rtc::builder()
        .set_ice_lite(true)
        .clear_codecs()
        .enable_h264(true)
        .enable_h265(true)
        .enable_vp9(true)
        .enable_vp8(true)
        .enable_av1(true)
        .enable_opus(true, false)
        .build(now);
    rtc.add_local_candidate(Candidate::host(SocketAddr::from(SERVER), "udp").unwrap());
    rtc
}

/// Everything the connection has to say now, packets in order.
fn pump(rtc: &mut Rtc, out: &mut VecDeque<Vec<u8>>) {
    // A failed connection says no more; a healthy one ends with a timeout.
    while rtc.is_alive() {
        match rtc.poll_output() {
            Ok(Output::Timeout(_)) => return,
            Ok(Output::Transmit(packet)) => out.push_back(packet.contents.to_vec()),
            Ok(Output::Event(_)) => {}
            Err(_) => rtc.disconnect(),
        }
    }
}

fn hand(rtc: &mut Rtc, now: Instant, packet: &[u8], source: SocketAddr, destination: SocketAddr) {
    let Ok(contents) = packet.try_into() else {
        return;
    };
    let input = Input::Receive(
        now,
        Receive {
            proto: Protocol::Udp,
            source,
            destination,
            contents,
        },
    );
    if rtc.is_alive() && rtc.accepts(&input) && rtc.handle_input(input).is_err() {
        rtc.disconnect();
    }
}

fn offer(text: &str) {
    let Ok(offer) = SdpOffer::from_sdp_string(text) else {
        return;
    };
    let now = Instant::now();
    let mut rtc = server(now);
    let Ok(answer) = rtc.sdp_api().accept_offer(offer) else {
        return;
    };
    let _ = answer.to_sdp_string();
    pump(&mut rtc, &mut VecDeque::new());
    let _ = rtc.handle_input(Input::Timeout(now + Duration::from_secs(1)));
    pump(&mut rtc, &mut VecDeque::new());
}

/// Four bytes a damage: which packet of the client, where in it, what kind, with what.
fn packets(damages: &[u8]) {
    let mut now = Instant::now();
    let mut client = Rtc::builder()
        .clear_codecs()
        .enable_h264(true)
        .build(now);
    client.add_local_candidate(Candidate::host(SocketAddr::from(CLIENT), "udp").unwrap());
    let mut change = client.sdp_api();
    change.add_media(MediaKind::Video, Direction::RecvOnly, None, None, None);
    let (offer, pending) = change.apply().unwrap();
    let mut server = server(now);
    let answer = server.sdp_api().accept_offer(offer).unwrap();
    let answer = SdpAnswer::from_sdp_string(&answer.to_sdp_string()).unwrap();
    client.sdp_api().accept_answer(pending, answer).unwrap();

    let (mut up, mut down) = (VecDeque::new(), VecDeque::new());
    let mut sent = 0_u8;
    for _ in 0..ROUNDS {
        for rtc in [&mut client, &mut server] {
            if rtc.is_alive() {
                let _ = rtc.handle_input(Input::Timeout(now));
            }
        }
        pump(&mut client, &mut up);
        while let Some(mut packet) = up.pop_front() {
            let mut twice = false;
            for damage in damages.chunks_exact(4).filter(|damage| damage[0] == sent) {
                let at = usize::from(damage[1]) * packet.len().max(1) / 256;
                match damage[2] % 5 {
                    0 => {
                        if let Some(byte) = packet.get_mut(at) {
                            *byte ^= damage[3];
                        }
                    }
                    1 => packet.truncate(at),
                    2 => packet.insert(at.min(packet.len()), damage[3]),
                    3 => {
                        // A length field made huge or zero is what readers trust too much.
                        for byte in packet.iter_mut().skip(at).take(2) {
                            *byte = damage[3];
                        }
                    }
                    _ => twice = true,
                }
            }
            sent = sent.saturating_add(1);
            for _ in 0..=usize::from(twice) {
                hand(&mut server, now, &packet, CLIENT.into(), SERVER.into());
                pump(&mut server, &mut down);
            }
        }
        pump(&mut server, &mut down);
        while let Some(packet) = down.pop_front() {
            hand(&mut client, now, &packet, SERVER.into(), CLIENT.into());
            pump(&mut client, &mut up);
        }
        now += Duration::from_millis(50);
    }
}

fuzz_target!(|data: &[u8]| {
    let Some((&first, rest)) = data.split_first() else {
        return;
    };
    if first & 1 == 1 {
        packets(rest);
    } else {
        offer(&String::from_utf8_lossy(rest));
    }
});
