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
            "30",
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
