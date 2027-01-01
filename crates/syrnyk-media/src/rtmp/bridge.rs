//! Hands a broadcast received over RTMP to the relay, so viewers get it as if OBS had sent it over
//! WHIP (ROADMAP «Прийом RTMP для старих налаштувань», зріз 2).
//!
//! The bridge is a WebRTC broadcaster of its own on this computer: it offers to publish, the
//! relay answers as it answers OBS, and the pictures go over loopback UDP. The relay needs no
//! second way in, and everything it does for a broadcast (quality layers, recording, clips,
//! restreams) works the same. H.264 arrives as FLV packs it and leaves as Annex B, with the
//! parameter sets before each keyframe; AAC becomes Opus through FFmpeg (`sound`).

use super::RtmpError;
use super::ingest::{Ingest, Media};
use super::sound::{self, AacConfig, OPUS_RATE};
use crate::avc::{AvcConfig, VideoTag};
use crate::relay::{MediaRelay, RelayError};
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{
    Receiver, RecvTimeoutError, SyncSender, TryRecvError, TrySendError, sync_channel,
};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use str0m::change::SdpAnswer;
use str0m::format::Codec;
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncWrite};

/// Pictures waiting for the sending thread; about four seconds at 60 frames a second.
const QUEUE: usize = 256;
/// Pictures kept while the relay accepts the link, which takes a fraction of a second.
const EARLY: usize = QUEUE / 2;
/// The longest the sending thread sleeps when WebRTC asks for nothing sooner, so it notices that
/// the broadcast ended.
const LONGEST_WAIT: Duration = Duration::from_millis(250);
/// How often the thread reading the relay's packets looks whether the link is still there.
const READ_TIMEOUT: Duration = Duration::from_secs(1);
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
    /// Pictures dropped because the link fell behind or was slow to start.
    pub dropped: u64,
    /// Sound frames dropped because FFmpeg fell behind.
    pub dropped_sound: u64,
    /// The stream uses B-frames, which browsers play badly over WebRTC.
    pub b_frames: bool,
    /// The streamer ended the broadcast, instead of the connection breaking.
    pub finished: bool,
}

/// How the sound is turned into Opus.
#[derive(Debug, Clone)]
pub struct Sound {
    /// The FFmpeg program.
    pub ffmpeg: String,
    /// Opus bitrate.
    pub kbps: u32,
}

/// What wakes the sending thread: something to send, or a packet the relay sent back (its
/// replies, receiver reports, requests for a keyframe). One queue for both lets the thread sleep
/// until either comes, instead of looking at the socket every few milliseconds.
enum Item {
    Send(Sample),
    Arrived(Vec<u8>, SocketAddr),
}

/// Set when either end of the link stops: the broadcast ended or the link broke.
#[derive(Clone, Default)]
struct Stop(Arc<AtomicBool>);

impl Stop {
    fn stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Raises [`Stop`] when dropped, however the side holding it ends.
struct StopOnDrop(Stop);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.0.store(true, Ordering::Relaxed);
    }
}

/// One picture or sound packet for the sending thread.
struct Sample {
    video: bool,
    /// RTP time: 90 kHz for video, 48 kHz for sound.
    time: u64,
    /// When it was captured, as this computer counts, so both tracks report the same moments.
    captured: Instant,
    data: Vec<u8>,
}

/// The broadcaster's clock against this computer's: the first media's time and when it came.
#[derive(Clone, Default)]
struct Clock(Arc<OnceLock<(Instant, u32)>>);

impl Clock {
    fn at(&self, ms: u32) -> Instant {
        let (start, first) = *self.0.get_or_init(|| (Instant::now(), ms));
        let offset = i64::from(ms) - i64::from(first);
        let shift = Duration::from_millis(offset.unsigned_abs());
        if offset >= 0 {
            start + shift
        } else {
            start.checked_sub(shift).unwrap_or(start)
        }
    }
}

/// Forwards the broadcast until the broadcaster stops; the relay then reports the end as it does
/// for OBS over WHIP. Without `sound` viewers get the picture alone. `b_frames_seen` is set as
/// soon as the stream shows B-frames, so the streamer can be told during the broadcast.
///
/// # Errors
/// Fails when the relay refuses, the local link breaks or the broadcaster's connection fails.
pub async fn forward<S>(
    mut ingest: Ingest<S>,
    relay: &MediaRelay,
    sound: Option<&Sound>,
    b_frames_seen: Option<&AtomicBool>,
) -> Result<Forwarded, BridgeError>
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
    let socket = UdpSocket::bind(bind).map_err(link_error)?;
    // The sending thread only sends; a thread of its own sleeps in `recv_from` for the replies.
    socket
        .set_read_timeout(Some(READ_TIMEOUT))
        .map_err(link_error)?;
    let local = socket.local_addr().map_err(link_error)?;
    let mut rtc = Rtc::builder()
        .clear_codecs()
        .enable_h264(true)
        .enable_opus(true, false)
        .build(Instant::now());
    rtc.add_local_candidate(Candidate::host(local, "udp").map_err(link_error)?);
    let mut change = rtc.sdp_api();
    let video = change.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
    let audio =
        sound.map(|_| change.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None));
    let (offer, pending) = change
        .apply()
        .ok_or_else(|| BridgeError::Link("no offer".into()))?;
    let session = relay.publish(offer.to_sdp_string()).await?;
    // Ends the broadcast in the relay however this function ends, also when the task running it
    // is stopped because the streamer closed the RTMP door.
    let _ending = Ending {
        relay,
        id: session.id,
    };
    // The relay names the address viewers reach, often the router's; on this computer the bridge
    // talks to the port itself.
    let answer: String = session
        .answer
        .lines()
        .filter(|line| !line.starts_with("a=candidate"))
        .map(|line| format!("{line}\r\n"))
        .collect();
    let answer = SdpAnswer::from_sdp_string(&answer).map_err(link_error)?;
    rtc.sdp_api()
        .accept_answer(pending, answer)
        .map_err(link_error)?;
    rtc.add_remote_candidate(Candidate::host(target, "udp").map_err(link_error)?);

    let (samples, queue) = sync_channel(QUEUE);
    let connected = Arc::new(AtomicBool::new(false));
    let stop = Stop::default();
    // Stops both threads of the link when this function ends.
    let _stop = StopOnDrop(stop.clone());
    let reader = socket.try_clone().map_err(link_error)?;
    let link = Link {
        rtc,
        socket,
        local,
        video,
        audio,
        queue,
        connected: Arc::clone(&connected),
        stop: stop.clone(),
    };
    std::thread::Builder::new()
        .name("rtmp-bridge".into())
        .spawn(move || link.run())
        .map_err(link_error)?;
    let arrived = samples.clone();
    std::thread::Builder::new()
        .name("rtmp-bridge-in".into())
        .spawn(move || read_replies(&reader, &arrived, &stop))
        .map_err(link_error)?;

    let started = Instant::now();
    let clock = Clock::default();
    let mut avc: Option<AvcConfig> = None;
    let mut aac: Option<AacConfig> = None;
    let mut to_ffmpeg: Option<tokio::sync::mpsc::Sender<Vec<u8>>> = None;
    let mut waiting_for_keyframe = true;
    // The broadcast begins with a keyframe, and the next one may be eight seconds away: the pictures that
    // come before the link is there wait for it.
    let mut early: Vec<Sample> = Vec::new();
    let mut forwarded = Forwarded::default();
    let result = loop {
        let media = match ingest.next().await {
            Ok(Some(media)) => media,
            Ok(None) => {
                forwarded.finished = ingest.finished();
                break Ok(());
            }
            Err(error) => break Err(error.into()),
        };
        if !connected.load(Ordering::Relaxed) && started.elapsed() > CONNECT_TIMEOUT {
            break Err(BridgeError::Link("the relay did not connect".into()));
        }
        let (timestamp, data) = match media {
            Media::Video { timestamp, data } => (timestamp, data),
            Media::Audio { timestamp, data } => {
                let Some(sound) = sound else { continue };
                // AAC is sound format 10; packet type 0 is its set-up, 1 a frame.
                if data.first().map(|first| first >> 4) != Some(10) || data.len() < 3 {
                    continue;
                }
                if data[1] == 0 {
                    aac = AacConfig::parse(&data[2..]);
                    continue;
                }
                let Some(config) = aac else { continue };
                if to_ffmpeg.is_none() {
                    let timing = (timestamp, clock.clone());
                    match start_sound(
                        sound,
                        config,
                        timing,
                        samples.clone(),
                        Arc::clone(&connected),
                    ) {
                        Ok(sender) => to_ffmpeg = Some(sender),
                        Err(error) => {
                            tracing::warn!(%error, "FFmpeg did not start; the broadcast goes on without sound");
                            aac = None;
                            continue;
                        }
                    }
                }
                if let Some(sender) = &to_ffmpeg
                    && sender.try_send(data[2..].to_vec()).is_err()
                {
                    forwarded.dropped_sound += 1;
                }
                continue;
            }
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
            avc = AvcConfig::parse(tag.body);
            continue;
        }
        if tag.composition_ms != 0 {
            if !forwarded.b_frames
                && let Some(seen) = b_frames_seen
            {
                seen.store(true, Ordering::Relaxed);
            }
            forwarded.b_frames = true;
        }
        if waiting_for_keyframe && !tag.keyframe {
            forwarded.dropped += 1;
            continue;
        }
        let Some(data) = avc
            .as_ref()
            .and_then(|avc| avc.to_annex_b(tag.body, tag.keyframe))
        else {
            forwarded.dropped += 1;
            continue;
        };
        // WebRTC carries the moment a picture is shown.
        let shown = u32::try_from(i64::from(timestamp) + i64::from(tag.composition_ms))
            .unwrap_or(timestamp);
        let sample = Sample {
            video: true,
            time: u64::from(shown) * 90,
            captured: clock.at(shown),
            data,
        };
        if !connected.load(Ordering::Relaxed) {
            if tag.keyframe || early.len() == EARLY {
                forwarded.dropped += early.len() as u64;
                early.clear();
            }
            waiting_for_keyframe = early.is_empty() && !tag.keyframe;
            if waiting_for_keyframe {
                forwarded.dropped += 1;
            } else {
                early.push(sample);
            }
            continue;
        }
        // What starts here decodes: a keyframe, or what follows one.
        waiting_for_keyframe = false;
        let mut closed = false;
        for sample in early.drain(..).chain([sample]) {
            if waiting_for_keyframe {
                forwarded.dropped += 1;
                continue;
            }
            match samples.try_send(Item::Send(sample)) {
                Ok(()) => forwarded.pictures += 1,
                // The link fell behind: drop pictures until the next keyframe, which decodes alone.
                Err(TrySendError::Full(_)) => {
                    waiting_for_keyframe = true;
                    forwarded.dropped += 1;
                }
                Err(TrySendError::Disconnected(_)) => closed = true,
            }
        }
        if closed {
            break Err(BridgeError::Link("the relay closed the link".into()));
        }
    };
    drop(samples);
    drop(to_ffmpeg);
    result.map(|()| forwarded)
}

/// Starts FFmpeg for the sound: AAC frames go in through the returned queue, Opus packets come
/// out into the sending thread's queue, timed from the first frame's moment.
fn start_sound(
    sound: &Sound,
    config: AacConfig,
    (first_ms, clock): (u32, Clock),
    samples: SyncSender<Item>,
    connected: Arc<AtomicBool>,
) -> std::io::Result<tokio::sync::mpsc::Sender<Vec<u8>>> {
    let sound::Transcoder {
        child,
        mut input,
        output,
    } = sound::Transcoder::start(&sound.ffmpeg, sound.kbps)?;
    let (frames, mut queue) = tokio::sync::mpsc::channel::<Vec<u8>>(64);
    tokio::spawn(async move {
        // Kept here so FFmpeg stops when the frames stop.
        let _child = child;
        while let Some(frame) = queue.recv().await {
            if !sound::write_aac(&mut input, config, &frame).await {
                break;
            }
        }
    });
    let per_ms = u64::from(OPUS_RATE / 1_000);
    tokio::spawn(async move {
        let mut time = u64::from(first_ms) * per_ms;
        sound::read_opus(output, |packet, length| {
            let ms = u32::try_from(time / per_ms).unwrap_or(u32::MAX);
            let sample = Sample {
                video: false,
                time,
                captured: clock.at(ms),
                data: packet,
            };
            time += u64::from(length);
            !connected.load(Ordering::Relaxed)
                || !matches!(
                    samples.try_send(Item::Send(sample)),
                    Err(TrySendError::Disconnected(_))
                )
        })
        .await;
    });
    Ok(frames)
}

fn link_error(error: impl std::fmt::Display) -> BridgeError {
    BridgeError::Link(error.to_string())
}

/// Closes the bridge's session in the relay when dropped.
struct Ending<'a> {
    relay: &'a MediaRelay,
    id: u64,
}

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        self.relay.close(self.id);
    }
}

/// Hands the relay's packets to the sending thread until the link stops. A full queue drops a
/// packet, as the network would; WebRTC asks again.
fn read_replies(socket: &UdpSocket, link: &SyncSender<Item>, stop: &Stop) {
    let mut buffer = vec![0_u8; 2_000];
    while !stop.stopped() {
        match socket.recv_from(&mut buffer) {
            Ok((length, source)) => {
                let packet = Item::Arrived(buffer[..length].to_vec(), source);
                if let Err(TrySendError::Disconnected(_)) = link.try_send(packet) {
                    return;
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return,
        }
    }
}

/// The sending side: a WebRTC broadcaster on loopback.
struct Link {
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    video: Mid,
    audio: Option<Mid>,
    queue: Receiver<Item>,
    connected: Arc<AtomicBool>,
    stop: Stop,
}

impl Link {
    fn run(mut self) {
        let _stop = StopOnDrop(self.stop.clone());
        loop {
            let wake = loop {
                match self.rtc.poll_output() {
                    Ok(Output::Timeout(at)) => break at,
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
            };
            if self.stop.stopped() {
                return;
            }
            // Sleeps until something comes or WebRTC has work of its own (a retransmission, a
            // report, the connection check).
            let wait = wake
                .saturating_duration_since(Instant::now())
                .min(LONGEST_WAIT);
            let mut next = self.queue.recv_timeout(wait).map_err(|error| match error {
                RecvTimeoutError::Timeout => TryRecvError::Empty,
                RecvTimeoutError::Disconnected => TryRecvError::Disconnected,
            });
            loop {
                let handled = match next {
                    Ok(Item::Send(sample)) => self.send(sample),
                    Ok(Item::Arrived(packet, source)) => self.arrived(&packet, source),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                };
                if !handled {
                    return;
                }
                next = self.queue.try_recv();
            }
            if self
                .rtc
                .handle_input(Input::Timeout(Instant::now()))
                .is_err()
                || !self.rtc.is_alive()
            {
                return;
            }
        }
    }

    /// Gives WebRTC a packet from the relay; `false` when the link broke.
    fn arrived(&mut self, packet: &[u8], source: SocketAddr) -> bool {
        let Ok(contents) = packet.try_into() else {
            return true;
        };
        let receive = Receive {
            proto: Protocol::Udp,
            source,
            destination: self.local,
            contents,
        };
        self.rtc
            .handle_input(Input::Receive(Instant::now(), receive))
            .is_ok()
    }

    /// Hands one picture or sound packet to WebRTC; `false` when the link cannot send any more.
    fn send(&mut self, sample: Sample) -> bool {
        let (mid, codec, time) = if sample.video {
            (
                Some(self.video),
                Codec::H264,
                MediaTime::from_90khz(sample.time),
            )
        } else {
            (
                self.audio,
                Codec::Opus,
                MediaTime::new(sample.time, Frequency::FORTY_EIGHT_KHZ),
            )
        };
        let Some(writer) = mid.and_then(|mid| self.rtc.writer(mid)) else {
            return true;
        };
        let Some(pt) = writer
            .payload_params()
            .find(|params| params.spec().codec == codec)
            .map(|params| params.pt())
        else {
            return false;
        };
        writer.write(pt, sample.captured, time, sample.data).is_ok()
    }
}
