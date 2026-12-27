//! The RTMP publisher against real FFmpeg acting as the platform (plain and behind TLS), and
//! against small servers that refuse the stream key the ways platforms do. Nothing leaves this
//! computer: every server listens on 127.0.0.1.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use syrnyk_media::amf0::{self, Value};
use syrnyk_media::flv;
use syrnyk_media::rtmp::{Endpoint, Publisher, RtmpError, Stage, system_tls};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio_rustls::rustls::{self, ClientConfig, RootCertStore, ServerConfig};

fn has_ffmpeg() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("syrnyk-rtmp-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// Two seconds of test picture and tone as FLV tags, the way the forwarder's FFmpeg writes them.
fn sample_tags() -> Vec<flv::Tag> {
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi"])
        .args([
            "-i",
            "testsrc2=size=320x240:rate=30:duration=2",
            "-f",
            "lavfi",
        ])
        .args(["-i", "sine=frequency=440:duration=2"])
        .args([
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-g",
            "30",
            "-bf",
            "0",
        ])
        .args(["-c:a", "aac", "-b:a", "96k"])
        .args(["-f", "flv", "-flvflags", "no_duration_filesize", "pipe:1"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let mut reader = flv::Reader::default();
    let tags = reader.push(&output.stdout).unwrap();
    assert!(tags.len() > 100, "{} tags", tags.len());
    tags
}

/// FFmpeg as the platform: it takes one publisher of this key and keeps what it receives.
fn ffmpeg_server(port: u16, key: &str, dir: &Path) -> Child {
    let log = std::fs::File::create(dir.join("server.log")).unwrap();
    Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "warning",
            "-listen",
            "1",
            "-timeout",
            "20",
        ])
        .arg("-i")
        .arg(format!("rtmp://127.0.0.1:{port}/live/{key}"))
        .args(["-c", "copy", "-f", "flv", "-y"])
        .arg(dir.join("received.flv"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(log))
        .spawn()
        .unwrap()
}

/// Waits until something listens on the port, without connecting: FFmpeg takes only one client.
async fn wait_listening(port: u16) {
    let wanted = format!(":{port:04X} ");
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(10) {
        let table = std::fs::read_to_string("/proc/net/tcp").unwrap_or_default();
        // State 0A is LISTEN.
        if table
            .lines()
            .any(|line| line.contains(&wanted) && line.split_whitespace().nth(3) == Some("0A"))
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("nothing listens on {port}");
}

async fn wait_exit(mut child: Child) {
    let started = Instant::now();
    while child.try_wait().unwrap().is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "FFmpeg did not finish"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// What FFmpeg received: codecs and picture count, and whether it complained about the key.
fn check_received(dir: &Path) {
    let probe = Command::new("ffprobe")
        .args(["-v", "error", "-count_frames", "-show_entries"])
        .args([
            "stream=codec_name,nb_read_frames:format=duration",
            "-of",
            "json",
        ])
        .arg(dir.join("received.flv"))
        .output()
        .unwrap();
    assert!(
        probe.status.success(),
        "{}",
        String::from_utf8_lossy(&probe.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
    let streams = report["streams"].as_array().unwrap();
    let video = streams.iter().find(|s| s["codec_name"] == "h264").unwrap();
    assert_eq!(video["nb_read_frames"], "60");
    assert!(streams.iter().any(|s| s["codec_name"] == "aac"));
    let log = std::fs::read_to_string(dir.join("server.log")).unwrap();
    assert!(
        !log.contains("Unexpected stream"),
        "the key arrived wrong: {log}"
    );
}

async fn publish_all(endpoint: &Endpoint, key: &str, tls: Arc<ClientConfig>) {
    let tags = sample_tags();
    let mut publisher = Publisher::connect(endpoint, key, tls, |_| true)
        .await
        .unwrap();
    for tag in &tags {
        publisher.send(tag).await.unwrap();
    }
    publisher.finish().await;
}

#[tokio::test]
async fn real_ffmpeg_receives_the_whole_broadcast_under_the_key() {
    if !has_ffmpeg() {
        return;
    }
    let dir = scratch("plain");
    let port = free_port();
    let server = ffmpeg_server(port, "live_42_secret", &dir);
    wait_listening(port).await;
    let endpoint = Endpoint::parse(&format!("rtmp://127.0.0.1:{port}/live")).unwrap();
    publish_all(&endpoint, "live_42_secret", system_tls().unwrap()).await;
    wait_exit(server).await;
    check_received(&dir);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A TLS front for a plain server, with a certificate of its own for `localhost`.
async fn tls_front(target: u16) -> (u16, CertificateDer<'static>) {
    let made = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
    let certificate = made.cert.der().clone();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(made.signing_key.serialize_der()));
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate.clone()], key)
        .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                // The plain server is reached only after a TLS handshake that succeeded.
                if let Ok(mut secure) = acceptor.accept(tcp).await
                    && let Ok(mut plain) = TcpStream::connect(("127.0.0.1", target)).await
                {
                    let _ = tokio::io::copy_bidirectional(&mut secure, &mut plain).await;
                }
            });
        }
    });
    (port, certificate)
}

#[tokio::test]
async fn rtmps_checks_the_certificate_and_then_carries_the_broadcast() {
    if !has_ffmpeg() {
        return;
    }
    let dir = scratch("tls");
    let port = free_port();
    let server = ffmpeg_server(port, "key_over_tls", &dir);
    wait_listening(port).await;
    let (front, certificate) = tls_front(port).await;
    let endpoint = Endpoint::parse(&format!("rtmps://localhost:{front}/live")).unwrap();
    // The system does not trust this certificate, so the connection must not go ahead.
    let refused =
        Publisher::connect(&endpoint, "key_over_tls", system_tls().unwrap(), |_| true).await;
    assert!(
        matches!(refused, Err(RtmpError::Tls(_))),
        "{:?}",
        refused.err()
    );
    let mut roots = RootCertStore::empty();
    roots.add(certificate).unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let trusting = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    publish_all(&endpoint, "key_over_tls", Arc::new(trusting)).await;
    wait_exit(server).await;
    check_received(&dir);
    let _ = std::fs::remove_dir_all(&dir);
}

/// How the fake platform treats `publish`.
#[derive(Clone, Copy)]
enum OnPublish {
    /// Answers with an error status, as servers do for an unknown key.
    Refuse,
    /// Closes the connection without a word.
    Drop,
}

/// One whole message in a full header, cut into chunks of 128 bytes.
fn server_message(out: &mut Vec<u8>, kind: u8, stream: u32, payload: &[u8]) {
    out.push(3);
    out.extend_from_slice(&[0, 0, 0]);
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes()[1..]);
    out.push(kind);
    out.extend_from_slice(&stream.to_le_bytes());
    for (index, piece) in payload.chunks(128).enumerate() {
        if index > 0 {
            out.push(0xc3);
        }
        out.extend_from_slice(piece);
    }
}

fn command(values: &[Value]) -> Vec<u8> {
    let mut body = Vec::new();
    for value in values {
        amf0::write(&mut body, value);
    }
    body
}

/// Reads the client's commands: it always sends full headers and, after its first message, a
/// chunk size of 4096, larger than any command.
async fn next_command(socket: &mut TcpStream, chunk: &mut usize) -> Option<Vec<Value>> {
    loop {
        let mut basic = [0u8; 1];
        socket.read_exact(&mut basic).await.ok()?;
        let mut header = [0u8; 11];
        socket.read_exact(&mut header).await.ok()?;
        let length =
            usize::from(header[3]) << 16 | usize::from(header[4]) << 8 | usize::from(header[5]);
        let kind = header[6];
        let mut payload = Vec::with_capacity(length);
        while payload.len() < length {
            if !payload.is_empty() {
                socket.read_exact(&mut basic).await.ok()?;
            }
            let take = (length - payload.len()).min(*chunk);
            let mut piece = vec![0u8; take];
            socket.read_exact(&mut piece).await.ok()?;
            payload.extend_from_slice(&piece);
        }
        match kind {
            1 => *chunk = u32::from_be_bytes(payload[..4].try_into().ok()?) as usize,
            20 => return Some(amf0::read_all(&payload)),
            _ => {}
        }
    }
}

async fn fake_platform(on_publish: OnPublish) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let Ok((mut socket, _)) = listener.accept().await else {
            return;
        };
        let mut hello = vec![0u8; 1 + 1536];
        socket.read_exact(&mut hello).await.unwrap();
        let mut answer = vec![3u8];
        answer.extend(std::iter::repeat_n(7u8, 1536));
        answer.extend_from_slice(&hello[1..]);
        socket.write_all(&answer).await.unwrap();
        let mut echo = vec![0u8; 1536];
        socket.read_exact(&mut echo).await.unwrap();
        let mut chunk = 128;
        while let Some(values) = next_command(&mut socket, &mut chunk).await {
            let name = values[0].as_str().unwrap_or_default().to_owned();
            let transaction = values[1].clone();
            let mut out = Vec::new();
            match name.as_str() {
                "connect" => {
                    let info = Value::Object(vec![
                        ("level".into(), Value::text("status")),
                        ("code".into(), Value::text("NetConnection.Connect.Success")),
                    ]);
                    let body = command(&[Value::text("_result"), transaction, Value::Null, info]);
                    server_message(&mut out, 20, 0, &body);
                }
                // Real servers often refuse this one; that must not stop the client.
                "releaseStream" => {
                    let body = command(&[Value::text("_error"), transaction, Value::Null]);
                    server_message(&mut out, 20, 0, &body);
                }
                "createStream" => {
                    let body = command(&[
                        Value::text("_result"),
                        transaction,
                        Value::Null,
                        Value::Number(1.0),
                    ]);
                    server_message(&mut out, 20, 0, &body);
                }
                "publish" => match on_publish {
                    OnPublish::Drop => return,
                    OnPublish::Refuse => {
                        let info = Value::Object(vec![
                            ("level".into(), Value::text("error")),
                            ("code".into(), Value::text("NetStream.Publish.BadName")),
                            ("description".into(), Value::text("invalid stream key")),
                        ]);
                        let body = command(&[
                            Value::text("onStatus"),
                            Value::Number(0.0),
                            Value::Null,
                            info,
                        ]);
                        server_message(&mut out, 20, 1, &body);
                    }
                },
                _ => {}
            }
            if !out.is_empty() {
                socket.write_all(&out).await.unwrap();
            }
        }
    });
    port
}

#[tokio::test]
async fn a_refused_key_comes_back_with_the_servers_words() {
    let port = fake_platform(OnPublish::Refuse).await;
    let endpoint = Endpoint::parse(&format!("rtmp://127.0.0.1:{port}/app")).unwrap();
    let result = Publisher::connect(&endpoint, "wrong", system_tls().unwrap(), |_| true).await;
    match result {
        Err(RtmpError::Refused {
            stage,
            code,
            description,
        }) => {
            assert_eq!(stage, Stage::Publish);
            assert_eq!(code, "NetStream.Publish.BadName");
            assert_eq!(description, "invalid stream key");
        }
        other => panic!("{:?}", other.err()),
    }
}

#[tokio::test]
async fn a_connection_closed_at_the_key_is_told_apart() {
    let port = fake_platform(OnPublish::Drop).await;
    let endpoint = Endpoint::parse(&format!("rtmp://127.0.0.1:{port}/app")).unwrap();
    let result = Publisher::connect(&endpoint, "wrong", system_tls().unwrap(), |_| true).await;
    assert_eq!(result.err(), Some(RtmpError::Closed(Stage::Publish)));
}

#[tokio::test]
async fn no_server_and_no_address_are_told_apart() {
    let port = free_port();
    let endpoint = Endpoint::parse(&format!("rtmp://127.0.0.1:{port}/app")).unwrap();
    let result = Publisher::connect(&endpoint, "key", system_tls().unwrap(), |_| true).await;
    assert!(
        matches!(result, Err(RtmpError::Connect(_))),
        "{:?}",
        result.err()
    );
    // A plain TCP server that does not speak RTMP.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        if let Ok((mut socket, _)) = listener.accept().await {
            let _ = socket.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
        }
    });
    let endpoint = Endpoint::parse(&format!("rtmp://127.0.0.1:{port}/app")).unwrap();
    let result = Publisher::connect(&endpoint, "key", system_tls().unwrap(), |_| true).await;
    assert_eq!(result.err(), Some(RtmpError::Handshake));
}

#[tokio::test]
async fn an_address_the_rule_refuses_is_never_connected_to() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let endpoint = Endpoint::parse(&format!("rtmp://localhost:{port}/live")).unwrap();
    let public_only = |ip: std::net::IpAddr| !ip.is_loopback();
    let result = Publisher::connect(&endpoint, "key", system_tls().unwrap(), public_only).await;
    assert!(matches!(result, Err(RtmpError::Forbidden)));
    let nobody = tokio::time::timeout(std::time::Duration::from_millis(200), listener.accept());
    assert!(nobody.await.is_err(), "no connection was made");
}
