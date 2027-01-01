//! Receiving a broadcast over RTMP from real FFmpeg acting as OBS: the right key gets the video
//! and the sound, a wrong key is refused before any media. Everything listens on 127.0.0.1.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::process::{Command, Stdio};
use std::time::Duration;
use syrnyk_media::rtmp::RtmpError;
use syrnyk_media::rtmp::ingest::{self, Media};
use tokio::net::TcpListener;

fn has_ffmpeg() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// FFmpeg sending a few seconds of test picture and sound, as OBS would.
fn broadcaster(port: u16, key: &str) -> std::process::Child {
    broadcaster_with(port, key, "30")
}

/// The same with a keyframe every so many frames.
fn broadcaster_with(port: u16, key: &str, keyframes: &str) -> std::process::Child {
    Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-re",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=640x360:r=30:d=3",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:d=3",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-tune",
            "zerolatency",
            "-g",
            keyframes,
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "128k",
            "-f",
            "flv",
        ])
        .arg(format!("rtmp://127.0.0.1:{port}/live/{key}"))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_right_key_brings_video_and_sound() {
    if !has_ffmpeg() {
        eprintln!("no FFmpeg here; skipped");
        return;
    }
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut ffmpeg = broadcaster(port, "sekret-123");
    let (socket, _) = tokio::time::timeout(Duration::from_secs(10), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let mut ingest = ingest::accept(socket, |key| key == "sekret-123")
        .await
        .unwrap();
    assert_eq!(ingest.app, "live");
    let (mut video, mut keyframes, mut sequence, mut audio, mut last_video) = (0, 0, 0, 0, 0);
    while let Some(media) = tokio::time::timeout(Duration::from_secs(15), ingest.next())
        .await
        .unwrap()
        .unwrap()
    {
        match media {
            Media::Video { timestamp, data } => {
                // H.264 (codec 7); packet type 0 is the decoder's set-up, 1 a picture.
                assert_eq!(data[0] & 0x0f, 7, "not H.264");
                if data[1] == 0 {
                    sequence += 1;
                } else {
                    video += 1;
                    assert!(timestamp >= last_video, "time went back");
                    last_video = timestamp;
                }
                if data[0] >> 4 == 1 && data[1] == 1 {
                    keyframes += 1;
                }
            }
            Media::Audio { data, .. } => {
                // AAC is sound format 10.
                assert_eq!(data[0] >> 4, 10, "not AAC");
                audio += 1;
            }
        }
    }
    let _ = ffmpeg.wait();
    assert_eq!(sequence, 1, "one H.264 set-up");
    assert!(video >= 80, "pictures: {video}");
    assert!(keyframes >= 3, "keyframes: {keyframes}");
    assert!(audio >= 100, "sound packets: {audio}");
    assert!(last_video >= 2_500, "the stream's time: {last_video} ms");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_key_is_refused_before_any_media() {
    if !has_ffmpeg() {
        eprintln!("no FFmpeg here; skipped");
        return;
    }
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut ffmpeg = broadcaster(port, "guess");
    let (socket, _) = tokio::time::timeout(Duration::from_secs(10), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let refused = ingest::accept(socket, |key| key == "sekret-123").await;
    assert!(
        matches!(refused, Err(RtmpError::Refused { ref code, .. }) if code == "NetStream.Publish.BadName"),
        "{:?}",
        refused.err()
    );
    let status = tokio::task::spawn_blocking(move || ffmpeg.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(!status.success(), "FFmpeg thinks it is streaming");
}

#[tokio::test(flavor = "multi_thread")]
async fn something_that_is_not_rtmp_is_refused() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let client = tokio::spawn(async move {
        use tokio::io::AsyncWriteExt;
        let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
        stream.write_all(b"GET / HTTP/1.1\r\n\r\n").await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
    });
    let (socket, _) = listener.accept().await.unwrap();
    assert!(matches!(
        ingest::accept(socket, |_| true).await,
        Err(RtmpError::Handshake)
    ));
    client.await.unwrap();
}

/// A viewer on this computer, as a browser would watch over WHEP.
struct Viewer {
    rtc: str0m::Rtc,
    socket: std::net::UdpSocket,
    local: std::net::SocketAddr,
    pictures: Vec<Vec<u8>>,
    audio: Option<str0m::media::Mid>,
    sound_packets: usize,
}

impl Viewer {
    async fn watch(relay: &syrnyk_media::MediaRelay) -> Self {
        use str0m::change::SdpAnswer;
        use str0m::media::{Direction, MediaKind};
        let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let local = socket.local_addr().unwrap();
        let mut rtc = str0m::Rtc::builder()
            .clear_codecs()
            .enable_h264(true)
            .enable_opus(true, false)
            .build(std::time::Instant::now());
        rtc.add_local_candidate(str0m::Candidate::host(local, "udp").unwrap());
        let mut change = rtc.sdp_api();
        change.add_media(MediaKind::Video, Direction::RecvOnly, None, None, None);
        let audio = change.add_media(MediaKind::Audio, Direction::RecvOnly, None, None, None);
        let (offer, pending) = change.apply().unwrap();
        let started = relay
            .watch(offer.to_sdp_string(), syrnyk_media::QualityChoice::High)
            .await
            .unwrap();
        rtc.sdp_api()
            .accept_answer(
                pending,
                SdpAnswer::from_sdp_string(&started.answer).unwrap(),
            )
            .unwrap();
        Self {
            rtc,
            socket,
            local,
            pictures: Vec::new(),
            audio: Some(audio),
            sound_packets: 0,
        }
    }

    /// Does everything the library asks for now.
    fn answer(&mut self) {
        use str0m::{Event, Output};
        loop {
            match self.rtc.poll_output().unwrap() {
                Output::Timeout(_) => break,
                Output::Transmit(packet) => {
                    let _ = self.socket.send_to(&packet.contents, packet.destination);
                }
                Output::Event(Event::MediaData(data)) if Some(data.mid) == self.audio => {
                    self.sound_packets += 1;
                }
                Output::Event(Event::MediaData(data)) => self.pictures.push(data.data.to_vec()),
                Output::Event(_) => {}
            }
        }
    }

    fn pump(&mut self) {
        use str0m::Input;
        use str0m::net::{Protocol, Receive};
        self.answer();
        let mut buffer = [0_u8; 2_000];
        while let Ok((length, source)) = self.socket.recv_from(&mut buffer) {
            let receive = Receive {
                proto: Protocol::Udp,
                source,
                destination: self.local,
                contents: buffer[..length].try_into().unwrap(),
            };
            self.rtc
                .handle_input(Input::Receive(std::time::Instant::now(), receive))
                .unwrap();
            // The keys of the picture are there only once the library was asked after the handshake.
            self.answer();
        }
        self.rtc
            .handle_input(Input::Timeout(std::time::Instant::now()))
            .unwrap();
    }
}

/// OBS left to itself makes a keyframe in 250 frames, so the first one must not be lost while the bridge
/// still connects: viewers would wait eight seconds for the next. Here there is no next one at all.
#[tokio::test(flavor = "multi_thread")]
async fn a_broadcast_begins_with_its_first_keyframe() {
    if !has_ffmpeg() {
        eprintln!("no FFmpeg here; skipped");
        return;
    }
    let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let address = probe.local_addr().unwrap();
    drop(probe);
    let relay = syrnyk_media::MediaRelay::start(syrnyk_media::RelayConfig {
        bind: address,
        announce: address,
        announce_local: None,
        max_viewers: 4,
    })
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rtmp_port = listener.local_addr().unwrap().port();
    let mut ffmpeg = broadcaster_with(rtmp_port, "sekret-123", "3000");
    let (socket, _) = tokio::time::timeout(Duration::from_secs(10), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let ingest = ingest::accept(socket, |key| key == "sekret-123")
        .await
        .unwrap();
    let mut status = relay.status();
    let picture =
        status.wait_for(|status| status.layers.first().is_some_and(|one| one.height == 360));
    let (forwarded, picture) = tokio::join!(
        syrnyk_media::rtmp::bridge::forward(ingest, &relay, None, None),
        tokio::time::timeout(Duration::from_secs(10), picture)
    );
    assert!(picture.is_ok(), "the first keyframe was lost");
    let forwarded = forwarded.unwrap();
    assert_eq!(forwarded.dropped, 0, "{forwarded:?}");
    assert!(forwarded.pictures >= 85, "{forwarded:?}");
    let _ = ffmpeg.wait();
}

/// The relay announces an address viewers outside reach (here one that leads nowhere) and the
/// address in the local network; the bridge reaches the port on this computer either way.
#[tokio::test(flavor = "multi_thread")]
async fn a_broadcast_over_rtmp_reaches_viewers() {
    if !has_ffmpeg() {
        eprintln!("no FFmpeg here; skipped");
        return;
    }
    let probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    let relay = std::sync::Arc::new(
        syrnyk_media::MediaRelay::start(syrnyk_media::RelayConfig {
            bind: format!("0.0.0.0:{port}").parse().unwrap(),
            announce: format!("192.0.2.10:{port}").parse().unwrap(),
            announce_local: Some(format!("127.0.0.1:{port}").parse().unwrap()),
            max_viewers: 4,
        })
        .unwrap(),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rtmp_port = listener.local_addr().unwrap().port();
    let mut ffmpeg = broadcaster(rtmp_port, "sekret-123");
    let (socket, _) = tokio::time::timeout(Duration::from_secs(10), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let ingest = ingest::accept(socket, |key| key == "sekret-123")
        .await
        .unwrap();
    let forwarding = tokio::spawn({
        let relay = std::sync::Arc::clone(&relay);
        async move {
            let sound = syrnyk_media::rtmp::bridge::Sound {
                ffmpeg: "ffmpeg".into(),
                kbps: 96,
            };
            syrnyk_media::rtmp::bridge::forward(ingest, &relay, Some(&sound), None).await
        }
    });
    let status = relay.status();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !status.borrow().live {
        assert!(
            std::time::Instant::now() < deadline,
            "the relay never went live"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let mut viewer = Viewer::watch(&relay).await;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    // One keyframe a second (`-g 30`), so a viewer that missed the first gets the next.
    let has_keyframe = |pictures: &[Vec<u8>]| {
        pictures
            .iter()
            .any(|picture| syrnyk_media::h264::nal_units(picture).any(|nal| nal[0] & 0x1f == 5))
    };
    while viewer.pictures.len() < 20 || !has_keyframe(&viewer.pictures) {
        assert!(
            std::time::Instant::now() < deadline,
            "pictures: {}",
            viewer.pictures.len()
        );
        viewer.pump();
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    // The first keyframe a viewer gets decodes alone: the parameter sets, then the IDR slice.
    // The relay starts every viewer at a keyframe, but on a busy computer this test's viewer can
    // still be finishing its encryption handshake when those first packets arrive and drop them,
    // as a browser would before asking for the next keyframe (seen on 25 and 27 December 2026:
    // the first picture it decoded was a plain one, with nothing missing before it).
    let units = |picture: &Vec<u8>| -> Vec<u8> {
        syrnyk_media::h264::nal_units(picture)
            .map(|nal| nal[0] & 0x1f)
            .collect()
    };
    let first = viewer
        .pictures
        .iter()
        .map(units)
        .find(|types| types.contains(&5))
        .expect("a keyframe among the first pictures");
    assert!(first.starts_with(&[7, 8]), "units: {first:?}");
    // The rate is measured over the last second or so, which right after the start still holds
    // the wait for the first keyframe.
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        viewer.pump();
        let shown = status.borrow().clone();
        let layer = &shown.layers[0];
        assert_eq!((layer.width, layer.height), (640, 360), "{shown:?}");
        // Opus comes through FFmpeg at about 96 kbit/s.
        if (25..=35).contains(&layer.fps) && shown.audio_kbps >= 40 && viewer.sound_packets >= 25 {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{shown:?}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let forwarded = tokio::time::timeout(Duration::from_secs(15), forwarding)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let _ = ffmpeg.wait();
    assert!(forwarded.pictures >= 60, "{forwarded:?}");
    assert!(!forwarded.b_frames, "{forwarded:?}");
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while status.borrow().live {
        assert!(
            std::time::Instant::now() < deadline,
            "still live after the end"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
