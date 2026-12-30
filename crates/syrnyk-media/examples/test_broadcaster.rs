//! A tiny broadcaster for tests: publishes to a SyrnykCast site over WHIP and keeps sending the
//! smallest H.264 keyframe, so the site reports a live stream. It needs no camera, no OBS and no
//! FFmpeg build with WHIP, and it talks only to the address it is given (normally 127.0.0.1).
//!
//! `cargo run -p syrnyk-media --example test_broadcaster -- http://127.0.0.1:18680 <stream key>`
//!
//! With `--picture` it sends what a viewer can see and hear: any FFmpeg with libx264 and libopus
//! draws a moving 1280×720 picture with a clock and a square that turns white at every fourth second,
//! and a quiet tone. FFmpeg from version 8 can do the same by itself (`-f whip`); older ones cannot.
//!
//! With `--like-obs` after it, lost packets are sent again the way OBS does it: the offer has no RTX, and
//! the same packet goes out once more when the site asks for it.
//!
//! It prints `connected` once the site accepts the media and runs until it is stopped.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::print_stderr
)]

#[path = "../tests/like_obs/mod.rs"]
mod like_obs;

use like_obs::{Sent, without_second_streams};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use str0m::change::SdpAnswer;
use str0m::format::Codec;
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::rtp::RawPacket;
use str0m::rtp::rtcp::Rtcp;
use str0m::{Candidate, Event, Input, Output, Rtc};
use syrnyk_media::h264::AccessUnits;
use syrnyk_media::rtmp::sound::{OggPackets, opus_samples};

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

/// The square that measures the delay: white in the first half of every four seconds of the clock.
const MARKER: &str = "drawbox=x=0:y=0:w=120:h=120:color=black:t=fill,\
    drawbox=x=0:y=0:w=120:h=120:color=white:t=fill:enable='lt(mod(time(0)\\,4)\\,2)'";

/// Runs FFmpeg and passes on what `split` finds in its output, until this program ends.
fn from_ffmpeg(
    args: &[&str],
    mut split: impl FnMut(&[u8]) -> Vec<Vec<u8>> + Send + 'static,
) -> Receiver<Vec<u8>> {
    let mut child = Command::new(std::env::var("FFMPEG").unwrap_or_else(|_| "ffmpeg".into()))
        .args(["-nostdin", "-hide_banner", "-loglevel", "warning"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .expect("FFmpeg does not start");
    let mut output = child.stdout.take().unwrap();
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        let mut buffer = vec![0_u8; 64 * 1024];
        while let Ok(length) = output.read(&mut buffer) {
            if length == 0
                || split(&buffer[..length])
                    .into_iter()
                    .any(|part| sender.send(part).is_err())
            {
                break;
            }
        }
        // FFmpeg ends by itself once nobody reads its output.
        drop(output);
        let _ = child.wait();
    });
    receiver
}

/// Whole H.264 frames of a moving picture, as they are drawn.
fn picture() -> Receiver<Vec<u8>> {
    let mut units = AccessUnits::default();
    from_ffmpeg(
        &[
            "-re",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1280x720:r=30",
            "-vf",
            MARKER,
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-tune",
            "zerolatency",
            "-profile:v",
            "baseline",
            "-b:v",
            "2500k",
            "-bf",
            "0",
            "-g",
            "30",
            "-pix_fmt",
            "yuv420p",
            "-x264-params",
            "aud=1",
            "-flush_packets",
            "1",
            "-f",
            "h264",
            "pipe:1",
        ],
        move |bytes| units.push(bytes),
    )
}

/// Opus packets of a quiet tone.
fn tone() -> Receiver<Vec<u8>> {
    let mut packets = OggPackets::default();
    from_ffmpeg(
        &[
            "-re",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=330:sample_rate=48000",
            "-c:a",
            "libopus",
            "-b:a",
            "96k",
            "-ac",
            "2",
            "-page_duration",
            "20000",
            "-flush_packets",
            "1",
            "-f",
            "ogg",
            "pipe:1",
        ],
        move |bytes| packets.push(bytes),
    )
}

/// Hands one frame or packet to the connection.
fn write(rtc: &mut Rtc, mid: Mid, codec: Codec, time: MediaTime, data: Vec<u8>) {
    let writer = rtc.writer(mid).unwrap();
    let pt = writer
        .payload_params()
        .find(|params| params.spec().codec == codec)
        .unwrap()
        .pt();
    writer.write(pt, Instant::now(), time, data).unwrap();
}

fn main() {
    let mut args = std::env::args().skip(1);
    let base = args.next().expect("the site's address");
    let key = args.next().expect("the stream key");
    let drawn = args.next().as_deref() == Some("--picture");
    let like_obs = args.next().as_deref() == Some("--like-obs");
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket
        .set_read_timeout(Some(Duration::from_millis(2)))
        .unwrap();
    let local: SocketAddr = socket.local_addr().unwrap();
    let mut setup = Rtc::builder()
        .clear_codecs()
        .enable_h264(!like_obs)
        .enable_opus(drawn, false)
        .enable_raw_packets(like_obs);
    if like_obs {
        // Constrained Baseline without the second payload type that resent packets would have.
        setup
            .codec_config()
            .add_h264(96.into(), None, true, 0x42_e0_1f);
    }
    let mut rtc = setup.build(Instant::now());
    let mut sent = Sent::default();
    rtc.add_local_candidate(Candidate::host(local, "udp").unwrap());
    let mut change = rtc.sdp_api();
    let mid = change.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
    let sound_mid =
        drawn.then(|| change.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None));
    let (offer, pending) = change.apply().unwrap();
    let mut offer = offer.to_sdp_string();
    if like_obs {
        offer = without_second_streams(&offer);
    }
    let answer = whip(&base, &key, &offer);
    rtc.sdp_api()
        .accept_answer(pending, SdpAnswer::from_sdp_string(&answer).unwrap())
        .unwrap();

    let mut connected = false;
    let started = Instant::now();
    let mut sources = None;
    let mut frame: u64 = 0;
    let mut played: u64 = 0;
    let mut next = Instant::now();
    let mut buffer = [0_u8; 2_000];
    let mut site = local;
    loop {
        loop {
            match rtc.poll_output().unwrap() {
                Output::Timeout(_) => break,
                Output::Transmit(packet) => {
                    if like_obs {
                        sent.keep(&packet.contents);
                    }
                    let _ = socket.send_to(&packet.contents, packet.destination);
                    site = packet.destination;
                }
                Output::Event(Event::RawPacket(raw)) => {
                    if let RawPacket::RtcpRx(Rtcp::Nack(nack)) = raw.as_ref() {
                        for packet in sent.again(nack) {
                            let _ = socket.send_to(&packet, site);
                        }
                    }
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
        if !connected {
            continue;
        }
        // One frame or packet a turn: what it became is sent at the start of the next one.
        if drawn {
            let (frames, sounds) = sources.get_or_insert_with(|| (picture(), tone()));
            if let Ok(access_unit) = frames.try_recv() {
                let time = u64::try_from(started.elapsed().as_micros()).unwrap() * 9 / 100;
                write(
                    &mut rtc,
                    mid,
                    Codec::H264,
                    MediaTime::from_90khz(time),
                    access_unit,
                );
            } else if let Ok(packet) = sounds.try_recv() {
                let time = MediaTime::new(played, Frequency::FORTY_EIGHT_KHZ);
                played += u64::from(opus_samples(&packet).unwrap_or(960));
                write(&mut rtc, sound_mid.unwrap(), Codec::Opus, time, packet);
            }
        } else if Instant::now() >= next {
            next += FRAME;
            frame += 1;
            let time = MediaTime::from_90khz(frame * 3_000);
            write(&mut rtc, mid, Codec::H264, time, KEYFRAME.to_vec());
        }
    }
}
