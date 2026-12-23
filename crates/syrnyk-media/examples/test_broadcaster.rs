//! A tiny broadcaster for tests: publishes to a SyrnykCast site over WHIP and keeps sending the
//! smallest H.264 keyframe, so the site reports a live stream. It needs no camera, no OBS and no
//! FFmpeg build with WHIP, and it talks only to the address it is given (normally 127.0.0.1).
//!
//! `cargo run -p syrnyk-media --example test_broadcaster -- http://127.0.0.1:18680 <stream key>`
//!
//! It prints `connected` once the site accepts the media and runs until it is stopped.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::print_stderr
)]

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::time::{Duration, Instant};
use str0m::change::SdpAnswer;
use str0m::format::Codec;
use str0m::media::{Direction, MediaKind, MediaTime};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc};

/// An SPS, PPS and IDR slice: the smallest thing the relay treats as a keyframe.
const KEYFRAME: &[u8] = &[
    0, 0, 0, 1, 0x67, 0x42, 0xC0, 0x1F, 0xDA, 1, 0x40, 0x16, 0xE8, 0, 0, 0, 1, 0x68, 0xCE, 0x3C,
    0x80, 0, 0, 0, 1, 0x65, 0x88, 0x84, 0x21, 0x43, 0x10,
];
/// One frame every 33 ms, about 30 a second.
const FRAME: Duration = Duration::from_millis(33);

/// Posts the offer to `/whip` over plain HTTP and returns the answer.
fn whip(base: &str, key: &str, offer: &str) -> String {
    let host = base
        .strip_prefix("http://")
        .expect("only a plain http:// address on this computer")
        .trim_end_matches('/');
    let mut stream = TcpStream::connect(host).expect("the site is not listening");
    let request = format!(
        "POST /whip HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {key}\r\nContent-Type: application/sdp\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{offer}",
        offer.len()
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").expect("no HTTP answer");
    let status = head.lines().next().unwrap_or_default();
    assert!(
        status.contains(" 201") || status.contains(" 200"),
        "the site refused: {status}"
    );
    body.to_owned()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let base = args.next().expect("the site's address");
    let key = args.next().expect("the stream key");
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket
        .set_read_timeout(Some(Duration::from_millis(2)))
        .unwrap();
    let local: SocketAddr = socket.local_addr().unwrap();
    let mut rtc = Rtc::builder()
        .clear_codecs()
        .enable_h264(true)
        .build(Instant::now());
    rtc.add_local_candidate(Candidate::host(local, "udp").unwrap());
    let mut change = rtc.sdp_api();
    let mid = change.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
    let (offer, pending) = change.apply().unwrap();
    let answer = whip(&base, &key, &offer.to_sdp_string());
    rtc.sdp_api()
        .accept_answer(pending, SdpAnswer::from_sdp_string(&answer).unwrap())
        .unwrap();

    let mut connected = false;
    let mut frame: u64 = 0;
    let mut next = Instant::now();
    let mut buffer = [0_u8; 2_000];
    loop {
        loop {
            match rtc.poll_output().unwrap() {
                Output::Timeout(_) => break,
                Output::Transmit(packet) => {
                    let _ = socket.send_to(&packet.contents, packet.destination);
                }
                Output::Event(Event::Connected) => {
                    connected = true;
                    println!("connected");
                }
                Output::Event(_) => {}
            }
        }
        if let Ok((length, source)) = socket.recv_from(&mut buffer)
            && let Ok(contents) = buffer[..length].try_into()
        {
            let receive = Receive {
                proto: Protocol::Udp,
                source,
                destination: local,
                contents,
            };
            rtc.handle_input(Input::Receive(Instant::now(), receive))
                .unwrap();
        }
        rtc.handle_input(Input::Timeout(Instant::now())).unwrap();
        if connected && Instant::now() >= next {
            next += FRAME;
            frame += 1;
            let writer = rtc.writer(mid).unwrap();
            let pt = writer
                .payload_params()
                .find(|params| params.spec().codec == Codec::H264)
                .unwrap()
                .pt();
            writer
                .write(
                    pt,
                    Instant::now(),
                    MediaTime::from_90khz(frame * 3_000),
                    KEYFRAME.to_vec(),
                )
                .unwrap();
        }
    }
}
