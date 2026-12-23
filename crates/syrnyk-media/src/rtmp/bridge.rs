//! Hands a broadcast received over RTMP to the relay, so viewers get it as if OBS had sent it over
//! WHIP (ROADMAP «Прийом RTMP для старих налаштувань», зріз 2).
//!
//! The bridge is a WebRTC broadcaster of its own on this computer: it offers to publish, the
//! relay answers as it answers OBS, and the pictures go over loopback UDP. The relay needs no
//! second way in, and everything it does for a broadcast (quality layers, recording, clips,
//! restreams) works the same. H.264 arrives as FLV packs it and leaves as Annex B, with the
//! parameter sets before each keyframe.

use super::RtmpError;
use super::ingest::{Ingest, Media};
use crate::avc::{AvcConfig, VideoTag};
use crate::relay::{MediaRelay, RelayError};
use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError, TrySendError, sync_channel};
use std::time::{Duration, Instant};
use str0m::change::SdpAnswer;
use str0m::format::Codec;
use str0m::media::{Direction, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncWrite};

/// Pictures waiting for the sending thread; about four seconds at 60 frames a second.
const QUEUE: usize = 256;
/// How long the sending thread waits for a picture before it looks at the network again.
const POLL: Duration = Duration::from_millis(2);
/// How long the relay may take to accept the bridge.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Why a broadcast received over RTMP stopped reaching the relay.
#[derive(Debug, Error)]
pub enum BridgeError {
    /// The broadcaster's connection failed.
    #[error(transparent)]
    Rtmp(#[from] RtmpError),
    /// The relay did not accept the broadcast.
    #[error(transparent)]
    Relay(#[from] RelayError),
    /// The local WebRTC link could not start or broke.
    #[error("the link to the relay failed: {0}")]
    Link(String),
    /// The broadcaster sends video that is not H.264.
    #[error("the video is not H.264; choose x264 or a hardware H.264 encoder")]
    NotH264,
}

/// What came of a forwarded broadcast, for the logs and the studio.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Forwarded {
    /// Pictures handed to the relay.
    pub pictures: u64,
    /// Pictures dropped because the link fell behind or had not started yet.
    pub dropped: u64,
    /// The stream uses B-frames, which browsers play badly over WebRTC.
    pub b_frames: bool,
}

/// One picture for the sending thread.
struct Picture {
    time: u64,
    data: Vec<u8>,
}

/// Forwards the broadcast until the broadcaster stops; the relay then reports the end as it does
/// for OBS over WHIP.
///
/// # Errors
/// Fails when the relay refuses, the local link breaks or the broadcaster's connection fails.
pub async fn forward<S>(mut ingest: Ingest<S>, relay: &MediaRelay) -> Result<Forwarded, BridgeError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let target = relay.local_address();
    let bind: SocketAddr = if target.is_ipv4() {
        "127.0.0.1:0"
            .parse()
            .map_err(|_| BridgeError::Link("address".into()))?
    } else {
        "[::1]:0"
            .parse()
            .map_err(|_| BridgeError::Link("address".into()))?
    };
    let socket = UdpSocket::bind(bind).map_err(|error| BridgeError::Link(error.to_string()))?;
    socket
        .set_nonblocking(true)
        .map_err(|error| BridgeError::Link(error.to_string()))?;
    let local = socket
        .local_addr()
        .map_err(|error| BridgeError::Link(error.to_string()))?;
    let mut rtc = Rtc::builder()
        .clear_codecs()
        .enable_h264(true)
        .build(Instant::now());
    rtc.add_local_candidate(
        Candidate::host(local, "udp").map_err(|error| BridgeError::Link(error.to_string()))?,
    );
    let mut change = rtc.sdp_api();
    let video = change.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
    let (offer, pending) = change
        .apply()
        .ok_or_else(|| BridgeError::Link("no offer".into()))?;
    let session = relay.publish(offer.to_sdp_string()).await?;
    // The relay names the address viewers reach, often the router's; on this computer the bridge
    // talks to the port itself.
    let answer: String = session
        .answer
        .lines()
        .filter(|line| !line.starts_with("a=candidate"))
        .map(|line| format!("{line}\r\n"))
        .collect();
    let accepted = SdpAnswer::from_sdp_string(&answer)
        .map_err(|error| BridgeError::Link(error.to_string()))
        .and_then(|answer| {
            rtc.sdp_api()
                .accept_answer(pending, answer)
                .map_err(|error| BridgeError::Link(error.to_string()))
        });
    if let Err(error) = accepted {
        relay.close(session.id);
        return Err(error);
    }
    match Candidate::host(target, "udp") {
        Ok(candidate) => rtc.add_remote_candidate(candidate),
        Err(error) => {
            relay.close(session.id);
            return Err(BridgeError::Link(error.to_string()));
        }
    }

    let (pictures, queue) = sync_channel(QUEUE);
    let connected = Arc::new(AtomicBool::new(false));
    let link = Link {
        rtc,
        socket,
        local,
        video,
        queue,
        connected: Arc::clone(&connected),
    };
    if let Err(error) = std::thread::Builder::new()
        .name("rtmp-bridge".into())
        .spawn(move || link.run())
    {
        relay.close(session.id);
        return Err(BridgeError::Link(error.to_string()));
    }

    let started = Instant::now();
    let mut config: Option<AvcConfig> = None;
    let mut waiting_for_keyframe = true;
    let mut forwarded = Forwarded::default();
    let result = loop {
        let media = match ingest.next().await {
            Ok(Some(media)) => media,
            Ok(None) => break Ok(()),
            Err(error) => break Err(error.into()),
        };
        // The sound joins in the next slice; until then viewers get the picture alone.
        let Media::Video { timestamp, data } = media else {
            continue;
        };
        let Some(tag) = VideoTag::parse(&data) else {
            if data
                .first()
                .is_some_and(|first| first & 0x0f != crate::avc::FLV_H264)
            {
                break Err(BridgeError::NotH264);
            }
            continue;
        };
        if tag.config {
            config = AvcConfig::parse(tag.body);
            continue;
        }
        if tag.composition_ms != 0 {
            forwarded.b_frames = true;
        }
        if !connected.load(Ordering::Relaxed) {
            if started.elapsed() > CONNECT_TIMEOUT {
                break Err(BridgeError::Link("the relay did not connect".into()));
            }
            forwarded.dropped += 1;
            continue;
        }
        if waiting_for_keyframe && !tag.keyframe {
            forwarded.dropped += 1;
            continue;
        }
        let Some(data) = config
            .as_ref()
            .and_then(|config| config.to_annex_b(tag.body, tag.keyframe))
        else {
            forwarded.dropped += 1;
            continue;
        };
        // WebRTC carries the moment a picture is shown.
        let shown = i64::from(timestamp) + i64::from(tag.composition_ms);
        let time = u64::try_from(shown).unwrap_or_default() * 90;
        match pictures.try_send(Picture { time, data }) {
            Ok(()) => {
                waiting_for_keyframe = false;
                forwarded.pictures += 1;
            }
            // The link fell behind: drop pictures until the next keyframe, which decodes alone.
            Err(TrySendError::Full(_)) => {
                waiting_for_keyframe = true;
                forwarded.dropped += 1;
            }
            Err(TrySendError::Disconnected(_)) => {
                break Err(BridgeError::Link("the relay closed the link".into()));
            }
        }
    };
    drop(pictures);
    relay.close(session.id);
    result.map(|()| forwarded)
}

/// The sending side: a WebRTC broadcaster on loopback.
struct Link {
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    video: Mid,
    queue: Receiver<Picture>,
    connected: Arc<AtomicBool>,
}

impl Link {
    fn run(mut self) {
        let mut buffer = vec![0_u8; 2_000];
        loop {
            loop {
                match self.rtc.poll_output() {
                    Ok(Output::Timeout(_)) => break,
                    Ok(Output::Transmit(packet)) => {
                        let _ = self.socket.send_to(&packet.contents, packet.destination);
                    }
                    Ok(Output::Event(Event::Connected)) => {
                        self.connected.store(true, Ordering::Relaxed)
                    }
                    Ok(Output::Event(Event::IceConnectionStateChange(
                        IceConnectionState::Disconnected,
                    )))
                    | Err(_) => {
                        return;
                    }
                    Ok(Output::Event(_)) => {}
                }
            }
            while let Ok((length, source)) = self.socket.recv_from(&mut buffer) {
                let Ok(contents) = buffer[..length].try_into() else {
                    continue;
                };
                let receive = Receive {
                    proto: Protocol::Udp,
                    source,
                    destination: self.local,
                    contents,
                };
                if self
                    .rtc
                    .handle_input(Input::Receive(Instant::now(), receive))
                    .is_err()
                {
                    return;
                }
            }
            if self
                .rtc
                .handle_input(Input::Timeout(Instant::now()))
                .is_err()
                || !self.rtc.is_alive()
            {
                return;
            }
            // Waiting for the next picture is also the pause between looks at the network.
            let mut next = self.queue.recv_timeout(POLL).map_err(|error| match error {
                RecvTimeoutError::Timeout => TryRecvError::Empty,
                RecvTimeoutError::Disconnected => TryRecvError::Disconnected,
            });
            loop {
                match next {
                    Ok(picture) => {
                        if !self.send(picture) {
                            return;
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
                next = self.queue.try_recv();
            }
        }
    }

    /// Hands one picture to WebRTC; `false` when the link cannot send any more.
    fn send(&mut self, picture: Picture) -> bool {
        let Some(writer) = self.rtc.writer(self.video) else {
            return true;
        };
        let Some(pt) = writer
            .payload_params()
            .find(|params| params.spec().codec == Codec::H264)
            .map(|params| params.pt())
        else {
            return false;
        };
        writer
            .write(
                pt,
                Instant::now(),
                MediaTime::from_90khz(picture.time),
                picture.data,
            )
            .is_ok()
    }
}
