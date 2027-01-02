//! WebRTC relay: OBS publishes once over WHIP and every viewer receives the same packets over
//! WHEP. Nothing is decoded or re-encoded, which keeps latency and server load minimal and makes
//! the server independent of GPU drivers.
//!
//! The session handling follows the single-socket design of str0m's `chat` example
//! (<https://github.com/algesten/str0m>, MIT).

use crate::first_path::FirstPath;
use crate::one_session::alone;
use crate::repeat_sound::{LOOK_EVERY, RepeatedSound};
use crate::restream::{RestreamFrame, RestreamLink, SourceFrame};
use crate::tcp::TcpDoor;
use crate::transcode::{SERVER_RIDS, TapFrame, TranscodeLink};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use str0m::change::SdpOffer;
use str0m::format::Codec;
use str0m::format::{CodecSpec, PayloadParams};
use str0m::ice::StunMessage;
use str0m::media::{Direction, KeyframeRequestKind, MediaKind, MediaTime, Mid, Rid};
use str0m::net::{Protocol, Receive, TcpType};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use thiserror::Error;
use tokio::sync::{oneshot, watch};

/// A connection that has not finished its handshake by now is abandoned.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// Players open at once from one address outside home networks. A household, a café or a mobile
/// network that puts many phones behind one address stays below this; one stranger with a real
/// WebRTC stack cannot take all the viewer places of a small server.
pub const VIEWERS_PER_ADDRESS: usize = 32;
/// Upper bound for how long the loop sleeps without looking at commands.
const MAX_IDLE: Duration = Duration::from_millis(50);
/// The same with no session at all. Every command rings the bell (a datagram to the relay's own
/// port), so a new broadcaster or viewer is answered at once; between broadcasts the relay thread
/// wakes once a second instead of twenty times (В-689).
const MAX_IDLE_EMPTY: Duration = Duration::from_secs(1);
/// How often the relay looks at its TCP connections while a viewer uses one, and never more often.
/// Looking asks every connection, and thousands of packets a second arrive over UDP during a
/// broadcast: after each of them, a few hundred silent connections cost more than the video.
const TCP_POLL: Duration = Duration::from_millis(2);
/// Addresses one connection may come from in its lifetime. A browser checks a path from each of its
/// networks, and a phone on the move changes them; more than this is nobody's browser.
const MOST_ADDRESSES: usize = 64;
/// Tracks one offer may have. A page asks for the picture and the sound, and OBS sends the same two;
/// the library goes through every track at each step of the connection.
const MOST_TRACKS: usize = 8;
/// How often finished sessions are cleared away and the state is told, whatever the number of
/// packets: both look at every session.
const TIDY_EVERY: Duration = Duration::from_millis(20);
/// The longest a session goes without a look at its clock, should it ask for none.
const LONGEST_REST: Duration = Duration::from_secs(1);
/// How long nothing comes from a connected OBS before viewers are told why the picture stands. The
/// connection itself counts as lost only after some 14 seconds, for it may still come back.
pub const SILENT_AFTER: Duration = Duration::from_secs(3);
/// A broadcaster let in this long ago whose connection is still not there does not come through; an
/// ordinary one takes a fraction of a second.
const NO_WAY_AFTER: Duration = Duration::from_secs(5);
/// How long the streamer is told of it: later it is about another evening.
const NO_WAY_TOLD: Duration = Duration::from_secs(10 * 60);
/// A forwarder's layer silent this long, while others come, counts as gone.
const LAYER_GONE: Duration = Duration::from_secs(3);
/// Keyframes this far apart make themselves felt: after a loss the picture stands until the next one,
/// and OBS does not make one when asked. Left to itself it makes one in 250 frames.
const RARE_KEYFRAMES: Duration = Duration::from_secs(3);
/// How long the streamer is still told of rare keyframes after the last long pause between them.
const RARE_TOLD: Duration = Duration::from_secs(60);
/// A picture is shown before one sent earlier this many times: the layer has B-frames.
const TURNS_TO_TELL: u8 = 3;
/// A time further back than this is a new beginning and not a B-frame.
pub(crate) const LONGEST_TURN: u64 = 90_000;
/// Keyframe requests sent to OBS at most this often per layer.
const KEYFRAME_REQUEST_GAP: Duration = Duration::from_secs(1);
/// Memory limit for frames kept so new viewers start instantly. A longer stretch since the last
/// keyframe (4K and 8K at tens of Mbit/s) is not kept: a new viewer gets a fresh keyframe instead.
const MAX_CACHED_BYTES: usize = 8 * 1024 * 1024;
/// A new viewer receives the kept frames this many times faster than the broadcast plays, so the
/// picture catches up within a second without one burst the network would drop (owner message
/// 116); and never slower than [`MIN_REPLAY_BYTES_PER_SECOND`].
const REPLAY_SPEED: f64 = 2.0;
/// 16 Mbit/s: the pace of a replay of a light layer.
const MIN_REPLAY_BYTES_PER_SECOND: f64 = 2_000_000.0;
/// The most a replay sends at once after a pause, in seconds of its pace.
const MAX_REPLAY_BURST_SECONDS: f64 = 0.05;
/// How often a replay in progress gets its next share.
const REPLAY_STEP: Duration = Duration::from_millis(5);
/// A browser that asks for a keyframe this long after the kept pictures began to go out gets them from
/// the beginning again; an earlier question was sent before they arrived. Every time doubles the wait, up
/// to [`LONGEST_REPLAY_PAUSE`].
const REPLAY_PAUSE: Duration = Duration::from_millis(500);
const LONGEST_REPLAY_PAUSE: Duration = Duration::from_secs(30);
/// Pace of a replay that mends a picture, in the layer's own rate: enough to catch up within a second
/// or so, and not so much that a light layer drowns on a narrow connection.
const REPAIR_SPEED: f64 = 5.0;
/// Repairs at once: this many, and one more for every so many viewers. When the streamer's own
/// connection is full, everybody asks together, and answering them all would fill it further.
const REPAIRS: usize = 2;
const VIEWERS_TO_A_REPAIR: usize = 16;
/// Largest UDP datagram read.
const MAX_DATAGRAM: usize = 2_000;
/// Video packets str0m keeps for resending to one viewer: about a second of the strongest layer,
/// within these bounds (two seconds at 6 Mbit/s; a second at about 180 Mbit/s).
const MIN_SEND_BUFFER_PACKETS: usize = 2_000;
const MAX_SEND_BUFFER_PACKETS: usize = 20_000;
/// Typical size of one RTP video packet, for sizing buffers.
const PACKET_BYTES: usize = 1_150;
/// What the relay asks the system for each way of its UDP socket: two thirds of a second at
/// 200 Mbit/s, room for the keyframes of 8K (В-493, В-494). The system grants at most
/// `net.core.rmem_max` and `net.core.wmem_max`.
pub const WANTED_SOCKET_BUFFER: usize = 16 * 1024 * 1024;
/// Frame rates people know: a measured 59 or 143 is shown as 60 or 144.
const COMMON_FPS: [u32; 15] = [
    24, 25, 30, 48, 50, 60, 72, 90, 100, 120, 144, 165, 180, 200, 240,
];

/// Network settings of the relay.
#[derive(Debug, Clone)]
pub struct RelayConfig {
    /// Local UDP address to bind.
    pub bind: SocketAddr,
    /// Address that viewers and OBS can reach.
    pub announce: SocketAddr,
    /// Address for devices in the local network, which often cannot reach the public one.
    pub announce_local: Option<SocketAddr>,
    /// New viewers are refused above this number.
    pub max_viewers: usize,
}

/// Why a session could not start.
#[derive(Debug, Error)]
pub enum RelayError {
    /// The SDP text is invalid.
    #[error("invalid SDP offer")]
    BadOffer,
    /// The negotiation failed.
    #[error("the offer could not be accepted")]
    Negotiation,
    /// The relay reached its viewer limit.
    #[error("the viewer limit has been reached")]
    Full,
    /// One address already watches [`VIEWERS_PER_ADDRESS`] times.
    #[error("too many players from one address")]
    TooManyFromOneAddress,
    /// The relay thread is gone.
    #[error("the media relay is not running")]
    Stopped,
    /// The UDP socket could not be opened.
    #[error("could not open the media port: {0}")]
    Socket(#[from] std::io::Error),
}

/// Which simulcast layer a viewer wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QualityChoice {
    /// The strongest layer.
    High,
    /// The middle layer.
    Medium,
    /// The lightest layer.
    Low,
    /// Sound only: no video is sent, which saves almost all of the traffic (requirement В-349).
    Audio,
    /// The layer of this picture height, or the strongest one below it (one of
    /// 1080p, 720p, 480p, 360p, 144p, each on its own).
    Height(u32),
}

/// One quality layer currently received from OBS or made by the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerStatus {
    /// RTP stream id, empty without simulcast.
    pub rid: String,
    /// Measured bitrate.
    pub kbps: u32,
    /// Picture width, 0 while unknown (only H.264 tells it).
    #[serde(default)]
    pub width: u32,
    /// Picture height, 0 while unknown.
    #[serde(default)]
    pub height: u32,
    /// Measured frames per second, 0 while unknown (В-493, В-494).
    #[serde(default)]
    pub fps: u32,
    /// Codec as browsers name it after `video/`: `h264`, `h265`, `vp8`, `vp9`, `av1`; empty
    /// while unknown (В-498…В-500).
    #[serde(default)]
    pub codec: String,
    /// The H.264 profile (`baseline`, `main`, `high`), which not every browser plays; empty for
    /// other codecs.
    #[serde(default)]
    pub profile: String,
    /// Whole seconds between keyframes when they are rare ([`RARE_KEYFRAMES`] or more apart), else 0.
    #[serde(default)]
    pub keyframe_s: u32,
    /// Pictures come in another order than they are shown (B-frames). Browsers show about one picture a
    /// second of that over WebRTC, so a viewer gets another quality or the backup way.
    #[serde(default)]
    pub b_frames: bool,
}

/// A codec's name as browsers write it after `video/`.
fn codec_name(codec: Codec) -> &'static str {
    match codec {
        Codec::H264 => "h264",
        Codec::H265 => "h265",
        Codec::H266 => "h266",
        Codec::Vp8 => "vp8",
        Codec::Vp9 => "vp9",
        Codec::Av1 => "av1",
        _ => "",
    }
}

/// The H.264 profile named by `profile-level-id` (RFC 6184): its first byte is the profile.
fn h264_profile(params: &PayloadParams) -> &'static str {
    match params
        .spec()
        .format
        .profile_level_id
        .map(|id| (id >> 16) & 0xff)
    {
        Some(0x42) => "baseline",
        Some(0x4d) => "main",
        Some(0x58) => "extended",
        Some(0x64) => "high",
        _ => "",
    }
}

/// Usable sizes of the media socket's buffers the system granted, in bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocketBuffers {
    /// Room for packets arriving from OBS and viewers.
    pub receive: usize,
    /// Room for packets on their way to viewers.
    pub send: usize,
}

impl SocketBuffers {
    /// Asks the system for [`WANTED_SOCKET_BUFFER`] each way and reads back what it granted.
    fn apply(socket: &UdpSocket) -> Self {
        use rustix::net::sockopt;
        // The system silently caps the request at its limit; Linux reports twice the granted
        // size, the second half being its own bookkeeping.
        let _ = sockopt::set_socket_recv_buffer_size(socket, WANTED_SOCKET_BUFFER);
        let _ = sockopt::set_socket_send_buffer_size(socket, WANTED_SOCKET_BUFFER);
        Self {
            receive: sockopt::socket_recv_buffer_size(socket).unwrap_or(0) / 2,
            send: sockopt::socket_send_buffer_size(socket).unwrap_or(0) / 2,
        }
    }

    /// Whether a broadcast at this bitrate fits: the receive buffer holds a quarter of a second
    /// of it, about one large keyframe arriving at once.
    #[must_use]
    pub fn fit(&self, kbps: u32) -> bool {
        self.receive >= needed_buffer(kbps)
    }
}

/// Receive buffer a broadcast at this bitrate needs, in bytes.
#[must_use]
pub fn needed_buffer(kbps: u32) -> usize {
    kbps as usize * 1000 / 8 / 4
}

/// A measured frame rate, shown as the familiar one when it is within 4 % of it.
fn familiar_fps(measured: u32) -> u32 {
    COMMON_FPS
        .iter()
        .copied()
        .find(|common| measured.abs_diff(*common) * 25 <= *common)
        .unwrap_or(measured)
}

/// Video packets to keep for resending to a viewer of a broadcast whose strongest layer has
/// this bitrate.
fn send_buffer_packets(strongest_kbps: u32) -> usize {
    (strongest_kbps as usize * 1000 / 8 / PACKET_BYTES)
        .clamp(MIN_SEND_BUFFER_PACKETS, MAX_SEND_BUFFER_PACKETS)
}

/// A broadcaster that was let in and never connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoWay {
    /// When it asked, Unix milliseconds.
    pub at_ms: u64,
    /// Packets did come from it, but no encrypted connection followed; `false` when nothing came at all,
    /// as through a closed port.
    pub heard: bool,
}

/// Public state of the relay.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayStatus {
    /// OBS is connected.
    pub live: bool,
    /// OBS is connected, but nothing has come from it for [`SILENT_AFTER`]: its network or computer
    /// went away without a word, and the picture stands still.
    #[serde(default)]
    pub silent: bool,
    /// The last broadcaster that did not come through; `None` once one did, or after a while.
    #[serde(default)]
    pub no_way: Option<NoWay>,
    /// When the current broadcast started, Unix milliseconds.
    pub live_since_ms: Option<u64>,
    /// Connected viewers.
    pub viewers: usize,
    /// Quality layers, strongest first.
    pub layers: Vec<LayerStatus>,
    /// Measured bitrate of the sound, the same for every quality.
    #[serde(default)]
    pub audio_kbps: u32,
}

/// A started WebRTC session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartedSession {
    /// Identifier used to end the session.
    pub id: u64,
    /// SDP answer for the client.
    pub answer: String,
}

enum Command {
    Start {
        role: Role,
        offer: String,
        /// Where a viewer's request came from, for [`VIEWERS_PER_ADDRESS`].
        from: Option<IpAddr>,
        /// The layer a viewer starts with, so the first pictures are already the right size.
        quality: QualityChoice,
        reply: oneshot::Sender<Result<StartedSession, RelayError>>,
    },
    Close {
        id: u64,
    },
    /// Ends every viewer's session; the broadcaster's stays.
    CloseViewers,
    /// Ends the broadcaster's session; the viewers stay and wait for the next broadcast.
    CloseBroadcaster,
    SetQuality {
        id: u64,
        quality: QualityChoice,
    },
    /// Asks which sessions still run.
    Sessions(oneshot::Sender<Vec<u64>>),
    /// Starts or stops feeding the server's transcoder (requirement В-482).
    Transcode(Option<TranscodeLink>),
    /// Replaces the forwarders to Twitch and YouTube (requirement В-483).
    Restream(Vec<RestreamLink>),
    /// Connects or disconnects the recorder (requirement В-708).
    Record(Option<RestreamLink>),
    /// Connects or disconnects the clip buffer (requirements В-119, В-122).
    Buffer(Option<RestreamLink>),
    /// Announces another IP address, on the same port, to new sessions (requirement В-738).
    Announce(IpAddr),
}

/// Handle to the relay thread.
#[derive(Clone)]
pub struct MediaRelay {
    commands: Sender<Command>,
    status: watch::Receiver<RelayStatus>,
    buffers: SocketBuffers,
    local: SocketAddr,
    /// Wakes the relay thread after a command; without it commands still arrive, a second late.
    bell: Option<Arc<UdpSocket>>,
}

impl MediaRelay {
    /// Binds the UDP port and starts the relay thread.
    ///
    /// # Errors
    /// Returns [`RelayError::Socket`] when the port cannot be opened.
    pub fn start(config: RelayConfig) -> Result<Self, RelayError> {
        crate::dtls::install();
        let socket = UdpSocket::bind(config.bind)?;
        let buffers = SocketBuffers::apply(&socket);
        if buffers.receive < WANTED_SOCKET_BUFFER {
            tracing::info!(
                granted = buffers.receive,
                wanted = WANTED_SOCKET_BUFFER,
                "the system limits the media socket buffer (net.core.rmem_max); broadcasts above \
                 about {} Mbit/s may lose packets",
                buffers.receive * 8 * 4 / 1_000_000
            );
        }
        // The same port over TCP, for viewers whose network blocks UDP. Without it the site still
        // works for everyone else, so a refusal is only reported.
        let udp_address = socket.local_addr()?;
        let tcp = match TcpDoor::bind(udp_address) {
            Ok(door) => Some(door),
            Err(error) => {
                tracing::warn!(%error, port = udp_address.port(), "the media port cannot be opened over TCP; viewers whose network blocks UDP will not get the video");
                None
            }
        };
        let local = Self::reachable(udp_address);
        let bell = UdpSocket::bind(SocketAddr::new(
            if local.is_ipv4() {
                IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)
            } else {
                IpAddr::V6(std::net::Ipv6Addr::LOCALHOST)
            },
            0,
        ))
        .and_then(|bell| bell.connect(local).map(|()| Arc::new(bell)))
        .ok();
        let bell_address = bell.as_ref().and_then(|bell| bell.local_addr().ok());
        let (commands, inbox) = mpsc::channel();
        let (status_tx, status) = watch::channel(RelayStatus::default());
        thread::Builder::new()
            .name("media-relay".into())
            .spawn(move || {
                let mut relay = Relay::new(socket, config, inbox, status_tx);
                relay.tcp = tcp;
                relay.bell = bell_address;
                relay.run();
            })?;
        Ok(Self {
            commands,
            status,
            buffers,
            local,
            bell,
        })
    }

    /// Sends a command and wakes the relay thread for it.
    fn order(&self, command: Command) -> Result<(), RelayError> {
        self.commands
            .send(command)
            .map_err(|_| RelayError::Stopped)?;
        if let Some(bell) = &self.bell {
            let _ = bell.send(&[0]);
        }
        Ok(())
    }

    /// Where a sender on this computer reaches the media port: the bound address, or loopback
    /// when the relay listens on every address.
    #[must_use]
    pub fn local_address(&self) -> SocketAddr {
        self.local
    }

    fn reachable(bound: SocketAddr) -> SocketAddr {
        match bound.ip() {
            IpAddr::V4(ip) if ip.is_unspecified() => {
                SocketAddr::new(IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), bound.port())
            }
            IpAddr::V6(ip) if ip.is_unspecified() => {
                SocketAddr::new(IpAddr::V6(std::net::Ipv6Addr::LOCALHOST), bound.port())
            }
            _ => bound,
        }
    }

    /// The media socket's buffer sizes the system granted.
    #[must_use]
    pub fn socket_buffers(&self) -> SocketBuffers {
        self.buffers
    }

    async fn start_session(
        &self,
        role: Role,
        offer: String,
        quality: QualityChoice,
        from: Option<IpAddr>,
    ) -> Result<StartedSession, RelayError> {
        let (reply, answer) = oneshot::channel();
        self.order(Command::Start {
            role,
            offer,
            from,
            quality,
            reply,
        })?;
        answer.await.map_err(|_| RelayError::Stopped)?
    }

    /// Accepts the broadcaster's WHIP offer, replacing any previous broadcaster.
    ///
    /// # Errors
    /// Returns [`RelayError`] when the offer is unusable.
    pub async fn publish(&self, offer: String) -> Result<StartedSession, RelayError> {
        self.start_session(Role::Publisher, offer, QualityChoice::High, None)
            .await
    }

    /// Accepts a viewer's WHEP offer; the viewer starts with `quality`, so a small screen never
    /// receives the strongest layer first (В-490…В-492).
    ///
    /// # Errors
    /// Returns [`RelayError`] when the offer is unusable or the relay is full.
    pub async fn watch(
        &self,
        offer: String,
        quality: QualityChoice,
    ) -> Result<StartedSession, RelayError> {
        self.start_session(Role::Viewer, offer, quality, None).await
    }

    /// Like [`Self::watch`] for a request from `from`: one address outside home networks gets at
    /// most [`VIEWERS_PER_ADDRESS`] players at once.
    ///
    /// # Errors
    /// Returns [`RelayError`] when the offer is unusable, the relay is full or that address
    /// already watches as many times as it may.
    pub async fn watch_from(
        &self,
        offer: String,
        quality: QualityChoice,
        from: IpAddr,
    ) -> Result<StartedSession, RelayError> {
        self.start_session(Role::Viewer, offer, quality, Some(from))
            .await
    }

    /// Ends a session.
    pub fn close(&self, id: u64) {
        // A stopped relay has no sessions left to close.
        let _ = self.order(Command::Close { id });
    }

    /// Ends the sessions of all viewers, also of those who wait for a broadcast to begin.
    pub fn close_viewers(&self) {
        // A stopped relay has nobody left to close.
        let _ = self.order(Command::CloseViewers);
    }

    /// Ends the broadcast that is on, whoever sends it: after the stream key was changed.
    pub fn close_broadcaster(&self) {
        // A stopped relay has no broadcast left to end.
        let _ = self.order(Command::CloseBroadcaster);
    }

    /// The numbers of the sessions that still run; `None` when the relay has stopped.
    pub async fn sessions(&self) -> Option<Vec<u64>> {
        let (reply, answer) = oneshot::channel();
        self.order(Command::Sessions(reply)).ok()?;
        answer.await.ok()
    }

    /// Changes the layer a viewer receives.
    pub fn set_quality(&self, id: u64, quality: QualityChoice) {
        // A stopped relay has no viewers left to update.
        let _ = self.order(Command::SetQuality { id, quality });
    }

    /// Connects the server's transcoder, which makes lighter layers from the broadcast, or
    /// disconnects it with `None`.
    pub fn set_transcoder(&self, link: Option<TranscodeLink>) {
        // A stopped relay has nothing to feed.
        let _ = self.order(Command::Transcode(link));
    }

    /// Connects the forwarders to other platforms; an empty list stops forwarding. Dropping the
    /// old links lets their forwarders end the platforms' broadcasts.
    pub fn set_restreams(&self, links: Vec<RestreamLink>) {
        // A stopped relay has nothing to forward.
        let _ = self.order(Command::Restream(links));
    }

    /// Connects the recorder, which has a slot of its own so changing the forwarders never stops
    /// a recording; `None` disconnects it and ends the recording.
    pub fn set_recorder(&self, link: Option<RestreamLink>) {
        // A stopped relay has nothing to record.
        let _ = self.order(Command::Record(link));
    }

    /// Connects the clip buffer, in a slot of its own like the recorder's; `None` disconnects it.
    pub fn set_clip_buffer(&self, link: Option<RestreamLink>) {
        let _ = self.order(Command::Buffer(link));
    }

    /// Announces `ip`, on the same port, to viewers and OBS that connect from now on, such as after
    /// the internet provider changed the home address (requirement В-738); no restart is needed.
    /// Sessions already running keep the address they were given.
    pub fn set_announce_ip(&self, ip: IpAddr) {
        let _ = self.order(Command::Announce(ip));
    }

    /// Subscribes to status changes.
    #[must_use]
    pub fn status(&self) -> watch::Receiver<RelayStatus> {
        self.status.clone()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Publisher,
    Viewer,
}

/// A media frame on its way from the publisher to viewers.
#[derive(Clone)]
struct Frame {
    kind: MediaKind,
    rid: Option<Rid>,
    params: PayloadParams,
    time: MediaTime,
    network_time: Instant,
    data: Arc<[u8]>,
    keyframe: bool,
    /// OBS's last sender report for this stream: wall clock and RTP time of that moment.
    sender: Option<(SystemTime, MediaTime)>,
}

enum Action {
    Frame(Frame),
    NeedKeyframe(Option<Rid>),
    /// This viewer's browser cannot show what comes to it.
    NoPicture(u64),
    /// Pictures of a layer were lost on the way from the broadcaster.
    PicturesLost(Option<Rid>),
    ViewerConnected(u64),
}

struct Session {
    id: u64,
    role: Role,
    rtc: Rtc,
    /// A step of this session failed in the program: nothing more is asked of it, it only goes.
    broken: bool,
    #[cfg(test)]
    trap: bool,
    /// The address this session was given; packets for it keep arriving there after the relay
    /// announces another one to new sessions.
    announce: SocketAddr,
    created: Instant,
    /// When this session's clock wants to be looked at; `None` once something was done in it since,
    /// so that what came of it goes out.
    due: Option<Instant>,
    connected: bool,
    /// Where this connection's packets have come from, [`MOST_ADDRESSES`] at most.
    addresses: Vec<SocketAddr>,
    /// Lets the handshake be answered before the browser has picked a path.
    first_path: FirstPath,
    /// Where a viewer's request came from, when the server told the relay.
    from: Option<IpAddr>,
    video_mid: Option<Mid>,
    audio_mid: Option<Mid>,
    quality: QualityChoice,
    /// Layer the viewer currently decodes; outer `None` means nothing was sent yet.
    current_layer: Option<Option<Rid>>,
    /// Frames waiting after a replay, oldest first, each with the layer the viewer wanted for
    /// it: the replay is paced, so a large cache never leaves in one burst (В-493, В-494).
    backlog: VecDeque<(Frame, Option<Rid>)>,
    /// Bytes the backlog may send now; negative after a large frame.
    budget: f64,
    /// Pace of the backlog in bytes per second.
    pace: f64,
    /// When the backlog last got its share.
    paced_at: Instant,
    /// When the kept pictures last began to go out, and how long after that they may again.
    replayed: Option<Instant>,
    replay_pause: Duration,
    /// The browser said that it has no picture, and the kept ones have not gone out yet.
    asked: bool,
    /// What this viewer's browser agreed to play: each layer's codec (and server-made or not)
    /// with the answer, so nobody gets a layer that stays black (В-500).
    playable: Vec<(CodecSpec, bool, bool)>,
    /// When the picture and the sound last sent came from the broadcaster (`in_order`).
    sent_until: [Option<Instant>; 2],
    /// Whether this viewer loses sound and so gets every piece of it twice.
    repeated_sound: RepeatedSound,
}

impl Session {
    fn new(id: u64, role: Role, rtc: Rtc, announce: SocketAddr) -> Self {
        Self {
            id,
            role,
            rtc,
            broken: false,
            #[cfg(test)]
            trap: false,
            announce,
            created: Instant::now(),
            due: None,
            connected: false,
            addresses: Vec::new(),
            first_path: FirstPath::default(),
            from: None,
            video_mid: None,
            audio_mid: None,
            quality: QualityChoice::High,
            current_layer: None,
            backlog: VecDeque::new(),
            budget: 0.0,
            pace: MIN_REPLAY_BYTES_PER_SECOND,
            paced_at: Instant::now(),
            replayed: None,
            replay_pause: REPLAY_PAUSE,
            asked: false,
            playable: Vec::new(),
            sent_until: [None; 2],
            repeated_sound: RepeatedSound::default(),
        }
    }

    /// Whether this viewer's browser plays pictures of a layer with these parameters. Before the
    /// video is negotiated nothing is ruled out.
    fn plays(&mut self, params: PayloadParams, server_layer: bool) -> bool {
        let spec = params.spec();
        if let Some(&(_, _, known)) = self
            .playable
            .iter()
            .find(|(known, server, _)| *known == spec && *server == server_layer)
        {
            return known;
        }
        let Some(mid) = self.video_mid else {
            return true;
        };
        let Some(writer) = self.rtc.writer(mid) else {
            return true;
        };
        // A server-made layer is plain Baseline H.264, sent with the viewer's own Baseline type.
        let plays = if server_layer {
            baseline_pt(writer.payload_params()).is_some()
        } else {
            negotiated_pt(writer.payload_params(), params).is_some()
        };
        self.playable.push((spec, server_layer, plays));
        plays
    }

    /// The layers this viewer can play, strongest first.
    fn playable_layers(
        &mut self,
        ranked: &[(Option<Rid>, u32)],
        params: &[(Option<Rid>, PayloadParams)],
    ) -> Vec<(Option<Rid>, u32)> {
        ranked
            .iter()
            .filter(|(rid, _)| {
                params
                    .iter()
                    .find(|(layer, _)| layer == rid)
                    .is_none_or(|(layer, params)| self.plays(*params, is_server_layer(*layer)))
            })
            .copied()
            .collect()
    }

    /// Queues the kept frames of a layer for a viewer, to be sent at `pace` bytes per second. They hold
    /// every picture of a replay still in progress, so only the sound of that one stays.
    fn start_replay(&mut self, cache: &[Frame], layer: Option<Rid>, pace: f64) {
        let sound = std::mem::take(&mut self.backlog)
            .into_iter()
            .filter(|(frame, _)| frame.kind == MediaKind::Audio);
        self.backlog = cache
            .iter()
            .map(|frame| (frame.clone(), layer))
            .chain(sound)
            .collect();
        if let Some((first, _)) = self.backlog.front_mut()
            && first.params.spec().codec == Codec::H264
            && let Some(data) = crate::h264::with_spare_parameter_sets(&first.data)
        {
            first.data = data.into();
        }
        self.replayed = Some(Instant::now());
        self.asked = false;
        self.pace = pace;
        self.paced_at = Instant::now();
        self.budget = pace * MAX_REPLAY_BURST_SECONDS;
    }

    /// Sends the backlog's share for the time passed. Returns whether something was sent and
    /// whether frames are still waiting.
    fn drain(&mut self, now: Instant) -> (bool, bool) {
        if self.backlog.is_empty() {
            return (false, false);
        }
        let elapsed = now.saturating_duration_since(self.paced_at).as_secs_f64();
        self.paced_at = now;
        self.budget = (self.budget + elapsed * self.pace).min(self.pace * MAX_REPLAY_BURST_SECONDS);
        let mut sent = false;
        while self.budget > 0.0 {
            let Some((frame, layer)) = self.backlog.pop_front() else {
                break;
            };
            #[expect(clippy::cast_precision_loss, reason = "frame sizes are far below 2^52")]
            let size = frame.data.len() as f64;
            self.budget -= size;
            self.send(&frame, layer);
            sent = true;
        }
        (sent, !self.backlog.is_empty())
    }

    /// Runs one step of this session. When the program fails in it, only this session ends.
    fn step<T>(&mut self, work: impl FnOnce(&mut Self) -> T) -> Option<T> {
        if self.broken {
            return None;
        }
        self.due = None;
        let done = alone(|| {
            #[cfg(test)]
            assert!(!self.trap, "a mistake made for the test");
            work(self)
        });
        self.broken = done.is_none();
        done
    }

    /// Whether a packet from this address is taken. The library remembers every address a connection
    /// was checked from and goes through them all at each check, on the thread that sends the video to
    /// everybody: thousands of them, sent by one viewer, would hold the picture up for the rest.
    fn may_come_from(&mut self, source: SocketAddr) -> bool {
        if self.addresses.contains(&source) {
            return true;
        }
        if self.addresses.len() == MOST_ADDRESSES {
            return false;
        }
        self.addresses.push(source);
        true
    }

    /// The check that picks the path this packet came by, when the handshake begins before the
    /// browser has picked one (`FirstPath`).
    fn first_choice(&mut self, datagram: &[u8], input: &Input<'_>) -> Option<Vec<u8>> {
        let Input::Receive(_, way) = input else {
            return None;
        };
        let rtc = &mut self.rtc;
        self.first_path.pick(datagram, way.source, way.proto, || {
            rtc.direct_api().local_ice_credentials().pass
        })
    }

    fn is_alive(&self) -> bool {
        !self.broken && self.rtc.is_alive()
    }

    fn on_event(&mut self, event: Event, actions: &mut VecDeque<Action>) {
        match event {
            Event::Connected => {
                self.connected = true;
                if self.role == Role::Viewer {
                    actions.push_back(Action::ViewerConnected(self.id));
                }
            }
            Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                self.rtc.disconnect()
            }
            Event::MediaAdded(added) => self.on_media_added(added.mid, added.kind, added.direction),
            Event::MediaData(data) if self.role == Role::Publisher => {
                let kind = if Some(data.mid) == self.video_mid {
                    MediaKind::Video
                } else {
                    MediaKind::Audio
                };
                // Each quality of the broadcaster's own is a stream that may first appear here.
                self.ask_for_lost_packets(data.mid, data.rid);
                if !data.contiguous && kind == MediaKind::Video {
                    actions.push_back(Action::NeedKeyframe(data.rid));
                    actions.push_back(Action::PicturesLost(data.rid));
                }
                actions.push_back(Action::Frame(Frame {
                    kind,
                    rid: data.rid,
                    params: data.params,
                    time: data.time,
                    network_time: data.network_time,
                    keyframe: data.is_keyframe(),
                    data: data.data,
                    sender: data
                        .last_sender_info
                        .map(|info| (info.ntp_time, info.rtp_time)),
                }));
            }
            Event::KeyframeRequest(_) if self.role == Role::Viewer => {
                actions.push_back(Action::NeedKeyframe(self.current_layer.flatten()));
                actions.push_back(Action::NoPicture(self.id));
            }
            Event::MediaEgressStats(stats) if Some(stats.mid) == self.audio_mid => {
                if let Some(twice) = self.repeated_sound.look(stats.loss) {
                    self.rtc.direct_api().set_red_send(stats.mid, twice);
                }
            }
            _ => {}
        }
    }

    /// Lets the library ask the broadcaster for lost packets of this stream. By itself it keeps silent
    /// when the offer has no RTX, a second stream for packets sent again, and OBS has none: OBS sends the
    /// very same packet once more. Without this, one lost packet spoilt the picture for every viewer
    /// until the next keyframe. A broadcaster that cannot send again leaves the question unanswered.
    fn ask_for_lost_packets(&mut self, mid: Mid, rid: Option<Rid>) {
        if let Some(stream) = self.rtc.direct_api().stream_rx_by_mid(mid, rid) {
            stream.suppress_nack(false);
        }
    }

    fn on_media_added(&mut self, mid: Mid, kind: MediaKind, direction: Direction) {
        let usable = match self.role {
            Role::Publisher => direction.is_receiving(),
            Role::Viewer => direction.is_sending(),
        };
        if usable {
            if self.role == Role::Publisher {
                self.ask_for_lost_packets(mid, None);
            }
            match kind {
                MediaKind::Video => self.video_mid = Some(mid),
                MediaKind::Audio => {
                    self.audio_mid = Some(mid);
                    // The library would send every piece twice from the start.
                    self.rtc.direct_api().set_red_send(mid, false);
                }
            }
        }
    }

    /// The library sends what it is handed by the time in it, not in the order it came. A picture
    /// whose packets were lost and sent again arrived later than the one after it, and would leave
    /// after it: then the browser shows a broken picture. So the time never goes back.
    fn in_order(&mut self, frame: &Frame) -> Instant {
        let until = &mut self.sent_until[usize::from(frame.kind == MediaKind::Audio)];
        let time = until.map_or(frame.network_time, |last| last.max(frame.network_time));
        *until = Some(time);
        time
    }

    fn write(&mut self, mid: Mid, frame: &Frame) {
        let time = self.in_order(frame);
        let Some(writer) = self.rtc.writer(mid) else {
            return;
        };
        // The server's layers are plain Baseline H.264, which every viewer with H.264 can play,
        // also one whose browser cannot take the original's profile (Firefox takes Baseline only).
        let pt = if is_server_layer(frame.rid) {
            baseline_pt(writer.payload_params())
        } else {
            negotiated_pt(writer.payload_params(), frame.params)
        };
        let Some(pt) = pt else {
            return;
        };
        if writer
            .write(pt, time, frame.time, Arc::clone(&frame.data))
            .is_err()
        {
            self.rtc.disconnect();
        }
    }

    /// Sends a live frame, or queues it behind a replay still in progress to keep the order. Sound
    /// that already plays goes on: a replay that mends the picture must not stop it.
    fn forward(&mut self, frame: &Frame, wanted_layer: Option<Rid>) {
        if !self.connected {
            return;
        }
        let plays = frame.kind == MediaKind::Audio && self.sent_until[1].is_some();
        if !self.backlog.is_empty() && !plays {
            self.backlog.push_back((frame.clone(), wanted_layer));
            return;
        }
        self.send(frame, wanted_layer);
    }

    fn send(&mut self, frame: &Frame, wanted_layer: Option<Rid>) {
        match frame.kind {
            MediaKind::Audio => {
                if let Some(mid) = self.audio_mid {
                    self.write(mid, frame);
                }
            }
            MediaKind::Video => {
                let Some(mid) = self.video_mid else { return };
                // Layers can only be switched on a keyframe, or the picture breaks.
                if frame.rid == wanted_layer && frame.keyframe {
                    if self.current_layer != Some(frame.rid) {
                        self.repeated_sound.unsettle();
                    }
                    self.current_layer = Some(frame.rid);
                    self.asked = false;
                }
                if self.current_layer == Some(frame.rid) {
                    self.write(mid, frame);
                }
            }
        }
    }
}

/// Largest datagram the system takes in one call, all segments together.
const MAX_BATCH_BYTES: usize = 65_000;

/// Packets in a row to one viewer, sent with one call where the system can split them itself
/// (UDP GSO through `quinn-udp`, owner's decision of 25 December 2026): measured on 27 December
/// 2026, sending costs about 40 % less and the relay with 200 viewers about 8 %. All segments have the size of
/// the first; only the last may be shorter.
struct Batch {
    /// What the system can do; `None` where it cannot split at all.
    state: Option<quinn_udp::UdpSocketState>,
    buffer: Vec<u8>,
    destination: Option<SocketAddr>,
    segment: usize,
    count: usize,
    /// The last segment was shorter, so nothing more can follow it.
    closed: bool,
}

impl Batch {
    /// Learns what the system can do from a socket of its own: `quinn-udp` would switch the
    /// media socket to receiving in batches too, which the relay does not read.
    fn new(socket: &UdpSocket) -> Self {
        // A way back to one call per packet, should a network card misbehave, and for measuring.
        let off = std::env::var_os("SYRNYK_MEDIA_NO_GSO").is_some();
        let any = match socket.local_addr() {
            Ok(SocketAddr::V6(_)) => SocketAddr::from((std::net::Ipv6Addr::UNSPECIFIED, 0)),
            _ => SocketAddr::from((std::net::Ipv4Addr::UNSPECIFIED, 0)),
        };
        let state = UdpSocket::bind(any)
            .and_then(|probe| quinn_udp::UdpSocketState::new((&probe).into()))
            .ok()
            .filter(|state| !off && state.max_gso_segments() > 1);
        Self {
            state,
            buffer: Vec::with_capacity(MAX_BATCH_BYTES),
            destination: None,
            segment: 0,
            count: 0,
            closed: false,
        }
    }

    fn push(&mut self, socket: &UdpSocket, destination: SocketAddr, contents: &[u8]) {
        let Some(state) = &self.state else {
            // Loss is normal on both ways; WebRTC recovers from it.
            let _ = socket.send_to(contents, destination);
            return;
        };
        let limit = state.max_gso_segments();
        if self.count > 0
            && (self.destination != Some(destination)
                || self.closed
                || contents.len() > self.segment
                || self.count >= limit
                || self.buffer.len() + contents.len() > MAX_BATCH_BYTES)
        {
            self.flush(socket);
        }
        if self.count == 0 {
            self.destination = Some(destination);
            self.segment = contents.len();
        }
        self.buffer.extend_from_slice(contents);
        self.count += 1;
        self.closed = contents.len() < self.segment;
    }

    fn flush(&mut self, socket: &UdpSocket) {
        let (Some(destination), Some(state)) = (self.destination, &self.state) else {
            return;
        };
        if self.count == 1 {
            let _ = socket.send_to(&self.buffer, destination);
        } else {
            let transmit = quinn_udp::Transmit {
                destination,
                ecn: None,
                contents: &self.buffer,
                segment_size: Some(self.segment),
                src_ip: None,
            };
            if let Err(error) = state.try_send(socket.into(), &transmit)
                && error.kind() != ErrorKind::WouldBlock
            {
                // A network card that cannot split: one by one, as before.
                for packet in self.buffer.chunks(self.segment) {
                    let _ = socket.send_to(packet, destination);
                }
            }
        }
        self.buffer.clear();
        self.destination = None;
        self.count = 0;
        self.closed = false;
    }
}

fn drive(
    session: &mut Session,
    socket: &UdpSocket,
    batch: &mut Batch,
    mut tcp: Option<&mut TcpDoor>,
    actions: &mut VecDeque<Action>,
) -> Instant {
    loop {
        if !session.rtc.is_alive() {
            batch.flush(socket);
            return Instant::now();
        }
        match session.rtc.poll_output() {
            Ok(Output::Timeout(at)) => {
                batch.flush(socket);
                return at;
            }
            Ok(Output::Transmit(packet)) => {
                // Loss is normal on both ways; WebRTC recovers from it.
                if packet.proto == Protocol::Tcp {
                    batch.flush(socket);
                    if let Some(door) = tcp.as_deref_mut() {
                        door.send(packet.destination, &packet.contents);
                    }
                } else {
                    batch.push(socket, packet.destination, &packet.contents);
                }
            }
            Ok(Output::Event(event)) => {
                batch.flush(socket);
                session.on_event(event, actions);
            }
            Err(error) => {
                batch.flush(socket);
                tracing::debug!(%error, session = session.id, "ending WebRTC session");
                session.rtc.disconnect();
            }
        }
    }
}

/// How far apart the keyframes of a layer come.
#[derive(Default)]
struct KeyframeGaps {
    last: Option<Instant>,
    /// The pause before the last one.
    before: Duration,
    /// The usual pause in whole seconds, when it is long, and when that was last seen.
    rare: Option<(u64, Instant)>,
}

impl KeyframeGaps {
    fn came(&mut self, now: Instant) {
        let gap = self
            .last
            .replace(now)
            .map_or(Duration::ZERO, |at| now.saturating_duration_since(at));
        // One long pause may be a break on the way; two in a row are how OBS is set up.
        let usual = gap.min(std::mem::replace(&mut self.before, gap));
        if usual >= RARE_KEYFRAMES {
            let seconds = (usual + Duration::from_millis(500)).as_secs();
            self.rare = Some((seconds, now));
        }
    }

    fn rare_seconds(&self, now: Instant) -> u32 {
        self.rare
            .filter(|(_, at)| now.saturating_duration_since(*at) < RARE_TOLD)
            .map_or(0, |(seconds, _)| u32::try_from(seconds).unwrap_or(u32::MAX))
    }
}

/// Frames since the last keyframe of one layer, for instant start.
#[derive(Default)]
struct LayerState {
    cache: Vec<Frame>,
    cached_bytes: usize,
    window_bytes: usize,
    kbps: u32,
    /// Frames in the current second, and the measured rate (В-493, В-494).
    window_frames: u32,
    fps: u32,
    last_keyframe_request: Option<Instant>,
    /// Picture size from the last H.264 keyframe's parameter set.
    size: Option<(u32, u32)>,
    /// The layer's codec as negotiated with OBS; the original's for server-made layers.
    params: Option<PayloadParams>,
    /// The last sender report of this layer, for the forwarders' clocks.
    sender: Option<(SystemTime, MediaTime)>,
    /// When the layer's last picture came.
    last_frame: Option<Instant>,
    keyframes: KeyframeGaps,
    /// Pictures were lost on their way here since the last keyframe: what is kept would not show right.
    cut: bool,
    /// The latest time of a picture so far (90 kHz), and how many pictures came after one that is shown
    /// later than they are.
    newest: u64,
    turns: u8,
}

impl LayerState {
    fn has_b_frames(&self) -> bool {
        self.turns >= TURNS_TO_TELL
    }

    /// The layer's own rate in bytes a second.
    fn realtime(&self) -> f64 {
        f64::from(self.kbps.max(1)) * 1000.0 / 8.0
    }

    /// Bytes a second for the kept pictures on their way to a new viewer.
    fn replay_pace(&self) -> f64 {
        (self.realtime() * REPLAY_SPEED).max(MIN_REPLAY_BYTES_PER_SECOND)
    }

    /// The same for a viewer who lost the picture.
    fn repair_pace(&self) -> f64 {
        (self.realtime() * REPAIR_SPEED).min(self.replay_pace())
    }

    /// Whether the kept pictures bring a lost picture back: they are whole, and catch up with the
    /// broadcast before the next keyframe comes.
    fn can_repair(&self, now: Instant) -> bool {
        let Some(at) = self.keyframes.last else {
            return false;
        };
        if self.cut || self.cache.is_empty() {
            return false;
        }
        // The broadcast goes on meanwhile, so only what is above its own rate shortens the way.
        let age = now.saturating_duration_since(at);
        let catches_up = age.div_f64(self.repair_pace() / self.realtime() - 1.0);
        self.keyframes.before.is_zero() || at + self.keyframes.before > now + catches_up
    }

    fn remember(&mut self, frame: &Frame) {
        self.last_frame = Some(frame.network_time);
        if frame.sender.is_some() {
            self.sender = frame.sender;
        }
        self.window_bytes += frame.data.len();
        self.window_frames += 1;
        self.params = Some(frame.params);
        let time = frame.time.numer();
        if time < self.newest && self.newest - time < LONGEST_TURN {
            self.turns = self.turns.saturating_add(1);
        } else {
            self.newest = time;
        }
        if frame.keyframe {
            self.keyframes.came(frame.network_time);
            self.cut = false;
            self.cache.clear();
            self.cached_bytes = 0;
            if frame.params.spec().codec == Codec::H264
                && let Some(size) = crate::h264::picture_size(&frame.data)
            {
                self.size = Some(size);
            }
        }
        if !frame.keyframe && self.cache.is_empty() {
            return;
        }
        if self.cached_bytes + frame.data.len() <= MAX_CACHED_BYTES {
            self.cached_bytes += frame.data.len();
            self.cache.push(frame.clone());
        } else {
            // A cut stretch would break the picture; a new viewer asks for a keyframe instead.
            self.cache.clear();
            self.cached_bytes = 0;
        }
    }
}

struct Relay {
    socket: UdpSocket,
    /// Packets waiting to go to one viewer in one call.
    batch: Batch,
    /// Where the bell rings from; its datagrams only wake the loop.
    bell: Option<SocketAddr>,
    /// The media port over TCP (ICE-TCP), when it could be opened.
    tcp: Option<TcpDoor>,
    config: RelayConfig,
    inbox: Receiver<Command>,
    status: watch::Sender<RelayStatus>,
    sessions: Vec<Session>,
    routes: HashMap<SocketAddr, u64>,
    /// The session of each name a stranger's first packet calls (the server's part of the ICE user
    /// name in the answer).
    names: HashMap<String, u64>,
    layers: HashMap<Option<Rid>, LayerState>,
    actions: VecDeque<Action>,
    next_id: u64,
    live_since_ms: Option<u64>,
    /// When the last picture or sound came from OBS, or OBS connected.
    last_heard: Instant,
    /// The session of the last broadcaster that did not come through ([`NoWay`]), and when it asked.
    no_way: Option<(u64, Instant, NoWay)>,
    last_stats: Instant,
    next_deadline: Instant,
    /// When the TCP connections are looked at next; see [`TCP_POLL`].
    next_tcp: Instant,
    /// When [`Relay::housekeeping`] is due; see [`TIDY_EVERY`].
    next_tidy: Instant,
    /// Whether a new viewer is still getting the kept pictures.
    replaying: bool,
    /// The server's transcoder, when it makes the lighter layers.
    transcode: Option<TranscodeLink>,
    /// Counts the original's pictures offered to the transcoder, so it notices skipped ones.
    tap_seq: u64,
    /// The transcoder gets nothing until a keyframe, because pictures before it were lost.
    tap_waits: bool,
    /// Payload of the original video, which the made layers reuse: viewers agreed on it.
    original_params: Option<PayloadParams>,
    /// Sound bytes since the last bitrate measurement, and the last measurement.
    audio_window_bytes: usize,
    audio_kbps: u32,
    /// Forwarders to other platforms (requirement В-483).
    restreams: Vec<RestreamLink>,
    /// The recorder's link, fed like a forwarder of the strongest layer.
    recorder: Option<RestreamLink>,
    /// The clip buffer's link, fed the same way.
    buffer: Option<RestreamLink>,
    /// Something was forwarded in the current broadcast, so its end must be told.
    restreaming: bool,
}

/// The viewer's own payload type for pictures with these parameters, among the types its browser
/// agreed to. str0m's `match_params` also looks at types the browser never offered: Firefox then
/// got High-profile H.264 it cannot decode and stayed black (found 21.11.2026). For H.264 the
/// profile and packetization mode must be the same; other codecs match by name and clock.
fn negotiated_pt<'a>(
    negotiated: impl Iterator<Item = &'a PayloadParams>,
    wanted: PayloadParams,
) -> Option<str0m::media::Pt> {
    let want = wanted.spec();
    let profile = |spec: &CodecSpec| spec.format.profile_level_id.map(|id| (id >> 16) & 0xff);
    negotiated
        .filter(|params| {
            let spec = params.spec();
            spec.codec == want.codec
                && spec.clock_rate == want.clock_rate
                && (want.codec != Codec::H264
                    || (profile(&spec) == profile(&want)
                        && spec.format.packetization_mode.unwrap_or(0)
                            == want.format.packetization_mode.unwrap_or(0)))
        })
        .map(PayloadParams::pt)
        .next()
}

/// The viewer's H.264 payload for whole pictures (packetization mode 1), Baseline preferred.
fn baseline_pt<'a>(params: impl Iterator<Item = &'a PayloadParams>) -> Option<str0m::media::Pt> {
    let h264: Vec<&PayloadParams> = params
        .filter(|params| {
            let spec = params.spec();
            spec.codec == Codec::H264 && spec.format.packetization_mode == Some(1)
        })
        .collect();
    let baseline = |params: &PayloadParams| {
        params
            .spec()
            .format
            .profile_level_id
            .is_some_and(|id| (id >> 16) & 0xff == 0x42)
    };
    h264.iter()
        .copied()
        .find(|params| baseline(params))
        .or_else(|| h264.first().copied())
        .map(PayloadParams::pt)
}

/// The session's name in the first packet of a connection: a request of the ICE check, which carries
/// «the server's name:the browser's name». Every other packet has another first byte (RFC 7983).
fn called_name(datagram: &[u8]) -> Option<String> {
    if *datagram.first()? > 3 {
        return None;
    }
    let message = StunMessage::parse(datagram).ok()?;
    if !message.is_binding_request() {
        return None;
    }
    Some(message.split_username()?.0.to_owned())
}

/// Whether an offer has more tracks than anything that plays or broadcasts asks for.
fn too_many_tracks(offer: &str) -> bool {
    offer.lines().filter(|line| line.starts_with("m=")).count() > MOST_TRACKS
}

/// Another packet by the way this one came.
fn same_way<'a>(input: &Input<'_>, packet: &'a [u8]) -> Option<Input<'a>> {
    let Input::Receive(now, way) = input else {
        return None;
    };
    Some(Input::Receive(
        *now,
        Receive {
            proto: way.proto,
            source: way.source,
            destination: way.destination,
            contents: packet.try_into().ok()?,
        },
    ))
}

/// True for a layer the server made rather than OBS.
fn is_server_layer(rid: Option<Rid>) -> bool {
    rid.is_some_and(|rid| SERVER_RIDS.iter().any(|server| Rid::from(*server) == rid))
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

impl Relay {
    fn new(
        socket: UdpSocket,
        config: RelayConfig,
        inbox: Receiver<Command>,
        status: watch::Sender<RelayStatus>,
    ) -> Self {
        Self {
            batch: Batch::new(&socket),
            socket,
            bell: None,
            tcp: None,
            config,
            inbox,
            status,
            sessions: Vec::new(),
            routes: HashMap::new(),
            names: HashMap::new(),
            layers: HashMap::new(),
            actions: VecDeque::new(),
            next_id: 1,
            live_since_ms: None,
            last_heard: Instant::now(),
            no_way: None,
            last_stats: Instant::now(),
            next_deadline: Instant::now(),
            next_tcp: Instant::now(),
            next_tidy: Instant::now(),
            replaying: false,
            transcode: None,
            tap_seq: 0,
            tap_waits: false,
            original_params: None,
            audio_window_bytes: 0,
            audio_kbps: 0,
            restreams: Vec::new(),
            recorder: None,
            buffer: None,
            restreaming: false,
        }
    }

    fn run(mut self) {
        let mut buffer = vec![0_u8; MAX_DATAGRAM];
        loop {
            if !self.handle_commands() {
                return;
            }
            let now = Instant::now();
            if now >= self.next_deadline {
                self.tick(now);
            }
            self.collect_made();
            self.flush_actions();
            if self.replaying {
                self.pace_replays();
            }
            if now >= self.next_tidy {
                self.next_tidy = now + TIDY_EVERY;
                self.housekeeping();
            }
            let longest = if self.tcp.as_ref().is_some_and(TcpDoor::busy) {
                TCP_POLL
            } else if self.sessions.is_empty() {
                MAX_IDLE_EMPTY
            } else {
                MAX_IDLE
            };
            let wait = self
                .next_deadline
                .saturating_duration_since(Instant::now())
                .clamp(Duration::from_millis(1), longest);
            if self.socket.set_read_timeout(Some(wait)).is_err() {
                return;
            }
            match self.socket.recv_from(&mut buffer) {
                Ok((_, source)) if Some(source) == self.bell => {}
                Ok((length, source)) => self.on_packet(&buffer[..length], source, Protocol::Udp),
                Err(error)
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(error) => tracing::warn!(%error, "media socket read failed"),
            }
            let now = Instant::now();
            if now >= self.next_tcp {
                self.next_tcp = now + TCP_POLL;
                self.poll_tcp();
            }
        }
    }

    fn handle_commands(&mut self) -> bool {
        loop {
            match self.inbox.try_recv() {
                Ok(Command::Start {
                    role,
                    offer,
                    from,
                    quality,
                    reply,
                }) => {
                    // The caller may have gone away; the session then times out by itself.
                    let _ = reply.send(self.start_session(role, &offer, quality, from));
                }
                Ok(Command::Close { id }) => {
                    if let Some(session) = self.sessions.iter_mut().find(|s| s.id == id) {
                        session.step(|session| session.rtc.disconnect());
                    }
                }
                Ok(Command::CloseViewers) => {
                    for viewer in self.sessions.iter_mut().filter(|s| s.role == Role::Viewer) {
                        viewer.rtc.disconnect();
                    }
                }
                Ok(Command::CloseBroadcaster) => {
                    for sender in self
                        .sessions
                        .iter_mut()
                        .filter(|s| s.role == Role::Publisher)
                    {
                        sender.rtc.disconnect();
                    }
                }
                Ok(Command::SetQuality { id, quality }) => {
                    if let Some(session) = self.sessions.iter_mut().find(|s| s.id == id) {
                        session.quality = quality;
                    }
                }
                Ok(Command::Sessions(reply)) => {
                    // The caller may have gone away.
                    let _ = reply.send(self.sessions.iter().map(|s| s.id).collect());
                }
                Ok(Command::Transcode(link)) => {
                    self.transcode = link;
                    self.layers.retain(|rid, _| !is_server_layer(*rid));
                }
                Ok(Command::Restream(links)) => self.restreams = links,
                Ok(Command::Record(link)) => self.recorder = link,
                Ok(Command::Buffer(link)) => self.buffer = link,
                Ok(Command::Announce(ip)) => {
                    let address = SocketAddr::new(ip, self.config.announce.port());
                    if address != self.config.announce {
                        tracing::info!(%address, "new sessions get another media address");
                        self.config.announce = address;
                    }
                }
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => return false,
            }
        }
    }

    fn start_session(
        &mut self,
        role: Role,
        offer: &str,
        quality: QualityChoice,
        from: Option<IpAddr>,
    ) -> Result<StartedSession, RelayError> {
        let from = from.map(address_group);
        if role == Role::Viewer {
            let viewers = self
                .sessions
                .iter()
                .filter(|s| s.role == Role::Viewer && s.is_alive())
                .count();
            if viewers >= self.config.max_viewers {
                return Err(RelayError::Full);
            }
            if let Some(from) = from.filter(|from| !home_network(*from)) {
                let same = self
                    .sessions
                    .iter()
                    .filter(|s| s.role == Role::Viewer && s.from == Some(from) && s.is_alive())
                    .count();
                if same >= VIEWERS_PER_ADDRESS {
                    return Err(RelayError::TooManyFromOneAddress);
                }
            }
        }
        let strongest_kbps = self
            .layers
            .values()
            .map(|state| state.kbps)
            .max()
            .unwrap_or(0);
        // The offer is a stranger's text, read before anything is known about them.
        let (mut rtc, answer) = alone(|| self.answer(role, offer, strongest_kbps))
            .unwrap_or(Err(RelayError::Negotiation))?;
        if role == Role::Publisher {
            for session in self
                .sessions
                .iter_mut()
                .filter(|s| s.role == Role::Publisher)
            {
                session.step(|session| session.rtc.disconnect());
            }
            self.layers.clear();
            // A new broadcaster starts clocks of its own: the forwarders begin anew.
            self.end_restreams();
        }
        let id = self.next_id;
        self.next_id += 1;
        let name = rtc.direct_api().local_ice_credentials().ufrag;
        self.names.insert(name, id);
        let mut session = Session::new(id, role, rtc, self.config.announce);
        session.quality = quality;
        session.from = from;
        self.sessions.push(session);
        self.next_deadline = Instant::now();
        Ok(StartedSession { id, answer })
    }

    /// Reads an offer and makes the connection that answers it.
    fn answer(
        &self,
        role: Role,
        offer: &str,
        strongest_kbps: u32,
    ) -> Result<(Rtc, String), RelayError> {
        if too_many_tracks(offer) {
            return Err(RelayError::BadOffer);
        }
        let offer = SdpOffer::from_sdp_string(offer).map_err(|_| RelayError::BadOffer)?;
        let mut rtc = Rtc::builder()
            .set_ice_lite(true)
            .clear_codecs()
            .enable_h264(true)
            .enable_h265(true)
            .enable_vp9(true)
            .enable_vp8(true)
            .enable_av1(true)
            // Sound sent twice is only agreed on here; who gets it says `RepeatedSound`.
            .enable_opus(true, role == Role::Viewer)
            .set_stats_interval((role == Role::Viewer).then_some(LOOK_EVERY))
            .set_send_buffer_video(send_buffer_packets(strongest_kbps))
            .build(Instant::now());
        let candidate =
            Candidate::host(self.config.announce, "udp").map_err(|_| RelayError::Negotiation)?;
        rtc.add_local_candidate(candidate);
        if let Some(local) = self.config.announce_local {
            let candidate = Candidate::host(local, "udp").map_err(|_| RelayError::Negotiation)?;
            rtc.add_local_candidate(candidate);
        }
        // The same addresses over TCP, which browsers try only when UDP gets nowhere.
        if self.tcp.is_some() {
            for address in std::iter::once(self.config.announce).chain(self.config.announce_local) {
                let candidate = Candidate::builder()
                    .tcp()
                    .host(address)
                    .tcptype(TcpType::Passive)
                    .build()
                    .map_err(|_| RelayError::Negotiation)?;
                rtc.add_local_candidate(candidate);
            }
        }
        let answer = rtc
            .sdp_api()
            .accept_offer(offer)
            .map_err(|_| RelayError::Negotiation)?;
        Ok((rtc, answer.to_sdp_string()))
    }

    /// Packets that arrived over TCP, handled like datagrams.
    fn poll_tcp(&mut self) {
        let Some(mut door) = self.tcp.take() else {
            return;
        };
        let mut packets = Vec::new();
        door.poll(|packet, source| packets.push((packet.to_vec(), source)));
        self.tcp = Some(door);
        for (packet, source) in packets {
            self.on_packet(&packet, source, Protocol::Tcp);
        }
    }

    fn on_packet(&mut self, datagram: &[u8], source: SocketAddr, proto: Protocol) {
        let now = Instant::now();
        // Anybody can send anything to the media port. Which session a packet is for is found out
        // before it is anybody's, so a mistake there is nobody's end: the packet is only lost.
        let Some(Some((index, input))) = alone(|| self.recipient(datagram, source, proto, now))
        else {
            return;
        };
        let session = &mut self.sessions[index];
        if self.routes.get(&source) != Some(&session.id) {
            if !session.may_come_from(source) {
                return;
            }
            self.routes.insert(source, session.id);
        }
        let (socket, batch, mut tcp) = (&self.socket, &mut self.batch, self.tcp.as_mut());
        let actions = &mut self.actions;
        let deadline = session.step(|session| {
            if let Some(choice) = session.first_choice(datagram, &input) {
                if let Some(input) = same_way(&input, &choice)
                    && session.rtc.handle_input(input).is_err()
                {
                    session.rtc.disconnect();
                }
                drive(session, socket, batch, tcp.as_deref_mut(), actions);
            }
            if session.rtc.handle_input(input).is_err() {
                session.rtc.disconnect();
            }
            drive(session, socket, batch, tcp, actions)
        });
        self.rest(index, deadline, now);
    }

    /// Lets a session rest until its clock asks for it; one that ended is cleared away at once.
    fn rest(&mut self, index: usize, deadline: Option<Instant>, now: Instant) {
        let session = &mut self.sessions[index];
        if session.is_alive() {
            let due = deadline.map_or(now, |at| at.min(now + LONGEST_REST));
            session.due = Some(due);
            self.next_deadline = self.next_deadline.min(due);
        } else {
            self.next_tidy = now;
        }
    }

    /// Where a session is in the list, which is in the order they started.
    fn place(&self, id: u64) -> Option<usize> {
        self.sessions.binary_search_by_key(&id, |s| s.id).ok()
    }

    /// The session a packet is for, and the packet as that session takes it. A connection begins
    /// with a packet that calls the session by its name, and from then on its address is known, so
    /// what strangers send is dropped without asking every session.
    fn recipient<'a>(
        &self,
        datagram: &'a [u8],
        source: SocketAddr,
        proto: Protocol,
        now: Instant,
    ) -> Option<(usize, Input<'a>)> {
        let called = called_name(datagram).and_then(|name| self.names.get(&name));
        let id = called.or_else(|| self.routes.get(&source))?;
        let index = self.place(*id)?;
        let session = &self.sessions[index];
        // A session keeps the address it was given when the relay announces a new one.
        let destination =
            local_destination(self.config.announce_local, source).unwrap_or(session.announce);
        let input = Input::Receive(
            now,
            Receive {
                proto,
                source,
                destination,
                contents: datagram.try_into().ok()?,
            },
        );
        (!session.broken && session.rtc.accepts(&input)).then_some((index, input))
    }

    /// Looks at the clock of every session that asked for it by now or in which something was done.
    fn tick(&mut self, now: Instant) {
        self.next_deadline = now
            + if self.sessions.is_empty() {
                MAX_IDLE_EMPTY
            } else {
                MAX_IDLE
            };
        for index in 0..self.sessions.len() {
            let session = &mut self.sessions[index];
            if let Some(due) = session.due.filter(|due| *due > now) {
                self.next_deadline = self.next_deadline.min(due);
                continue;
            }
            let (socket, batch, tcp) = (&self.socket, &mut self.batch, self.tcp.as_mut());
            let actions = &mut self.actions;
            let deadline = session.step(|session| {
                if session.rtc.is_alive() && session.rtc.handle_input(Input::Timeout(now)).is_err()
                {
                    session.rtc.disconnect();
                }
                drive(session, socket, batch, tcp, actions)
            });
            self.rest(index, deadline, now);
        }
    }

    /// Each layer's codec parameters, as far as known.
    /// Of these layers the ones viewers get: those without B-frames, when there are any.
    fn for_viewers(&self, ranked: Vec<(Option<Rid>, u32)>) -> Vec<(Option<Rid>, u32)> {
        let smooth = |(rid, _): &(Option<Rid>, u32)| {
            self.layers
                .get(rid)
                .is_some_and(|state| !state.has_b_frames())
        };
        if ranked.iter().any(smooth) && !ranked.iter().all(smooth) {
            ranked.into_iter().filter(smooth).collect()
        } else {
            ranked
        }
    }

    fn layer_params(&self) -> Vec<(Option<Rid>, PayloadParams)> {
        self.layers
            .iter()
            .filter_map(|(rid, state)| state.params.map(|params| (*rid, params)))
            .collect()
    }

    /// Layers ordered from strongest to weakest: by picture height when every layer tells it,
    /// otherwise by measured bitrate. Each comes with its height, 0 while unknown.
    fn ranked_layers(&self) -> Vec<(Option<Rid>, u32)> {
        let all_sized = self.layers.values().all(|state| state.size.is_some());
        let mut ranked: Vec<(Option<Rid>, u32, usize)> = self
            .layers
            .iter()
            .map(|(rid, state)| {
                let height = state.size.map_or(0, |(_, height)| height);
                (*rid, height, state.kbps as usize + state.window_bytes)
            })
            .collect();
        if all_sized {
            ranked.sort_by_key(|(_, height, weight)| std::cmp::Reverse((*height, *weight)));
        } else {
            ranked.sort_by_key(|(_, _, weight)| std::cmp::Reverse(*weight));
        }
        ranked
            .into_iter()
            .map(|(rid, height, _)| (rid, height))
            .collect()
    }

    fn flush_actions(&mut self) {
        let mut wrote = false;
        while let Some(action) = self.actions.pop_front() {
            match action {
                Action::Frame(frame) => {
                    self.last_heard = Instant::now();
                    self.deliver(&frame);
                    wrote = true;
                }
                Action::NeedKeyframe(rid) => self.request_keyframe(rid),
                Action::NoPicture(id) => self.picture_lost(id),
                Action::PicturesLost(rid) => {
                    self.tap_waits = true;
                    self.layers.entry(rid).or_default().cut = true;
                }
                Action::ViewerConnected(id) => {
                    self.replay_cache(id);
                    wrote = true;
                }
            }
        }
        if wrote {
            self.next_deadline = Instant::now();
        }
    }

    /// Offers a picture of the original to the transcoder. Only a broadcast of one H.264 layer is
    /// transcoded: OBS that already sends several qualities needs no help.
    fn tap(&mut self, frame: &Frame) {
        let Some(link) = &self.transcode else { return };
        if frame.kind != MediaKind::Video
            || is_server_layer(frame.rid)
            || frame.params.spec().codec != Codec::H264
        {
            return;
        }
        let single = self
            .layers
            .keys()
            .filter(|rid| !is_server_layer(**rid))
            .all(|rid| *rid == frame.rid);
        if !single {
            return;
        }
        self.original_params = Some(frame.params);
        // After some losses FFmpeg makes no picture until the next keyframe: three pictures lost
        // where their counter starts again cost twelve more (measured 30.12.2026). The made pictures
        // get the times of the original ones in turn, so from then on the lighter layers would run
        // ahead of the sound for good. With a keyframe right after the hole each picture is made.
        if self.tap_waits && !frame.keyframe {
            return;
        }
        self.tap_waits = false;
        self.tap_seq += 1;
        // A full queue means FFmpeg is behind; the skipped number tells it to start afresh.
        let _ = link.tap.try_send(TapFrame {
            seq: self.tap_seq,
            data: Arc::clone(&frame.data),
            time: frame.time,
            network_time: frame.network_time,
            keyframe: frame.keyframe,
        });
    }

    /// Tells the forwarders that the broadcast is over, once per broadcast.
    fn end_restreams(&mut self) {
        if !self.restreaming {
            return;
        }
        self.restreaming = false;
        for link in self
            .restreams
            .iter_mut()
            .chain(&mut self.recorder)
            .chain(&mut self.buffer)
        {
            link.locked = None;
            let _ = link.frames.try_send(RestreamFrame::End);
        }
    }

    /// Offers a frame to the forwarders: the sound, and the pictures of each forwarder's quality.
    /// A forwarder stays on the layer it started with until the broadcast ends.
    fn restream(&mut self, frame: &Frame, ranked: &[(Option<Rid>, u32)]) {
        if self.restreams.is_empty() && self.recorder.is_none() && self.buffer.is_none() {
            return;
        }
        let spec = frame.params.spec();
        for link in self
            .restreams
            .iter_mut()
            .chain(&mut self.recorder)
            .chain(&mut self.buffer)
        {
            if frame.kind == MediaKind::Video {
                match link.locked {
                    Some(rid) if rid != frame.rid => continue,
                    Some(_) => {}
                    None => {
                        // Before the start the forwarder sees the layer it would choose, which
                        // ties its clocks; the first keyframe fixes the layer.
                        if layer_for(link.quality, ranked) != Some(frame.rid) {
                            continue;
                        }
                        if frame.keyframe {
                            link.locked = Some(frame.rid);
                        }
                    }
                }
            }
            link.seq += 1;
            let source = SourceFrame {
                seq: link.seq,
                data: Arc::clone(&frame.data),
                time: frame.time,
                network_time: frame.network_time,
                keyframe: frame.keyframe,
                sender: frame.sender,
                codec: codec_name(spec.codec),
                channels: spec.channels.unwrap_or(2),
            };
            let message = if frame.kind == MediaKind::Video {
                RestreamFrame::Video(source)
            } else {
                RestreamFrame::Audio(source)
            };
            // A full queue means the upload is behind; the skipped number tells the forwarder.
            let _ = link.frames.try_send(message);
        }
        self.restreaming = true;
    }

    /// Hands the transcoder's pictures to viewers as layers of their own.
    fn collect_made(&mut self) {
        let Some(link) = &self.transcode else { return };
        let Some(params) = self.original_params else {
            // Nothing was transcoded yet; old pictures from an earlier broadcast are dropped.
            while link.made.try_recv().is_ok() {}
            return;
        };
        while let Ok(made) = link.made.try_recv() {
            let Some(rid) = SERVER_RIDS.get(made.layer) else {
                continue;
            };
            self.actions.push_back(Action::Frame(Frame {
                kind: MediaKind::Video,
                rid: Some(Rid::from(*rid)),
                params,
                time: made.time,
                network_time: made.network_time,
                data: made.data,
                keyframe: made.keyframe,
                // Made pictures keep the original's timestamps, which its reports describe.
                sender: self
                    .layers
                    .iter()
                    .find(|(rid, _)| !is_server_layer(**rid))
                    .and_then(|(_, state)| state.sender),
            }));
        }
    }

    fn deliver(&mut self, frame: &Frame) {
        if frame.kind == MediaKind::Video {
            self.layers.entry(frame.rid).or_default().remember(frame);
        } else {
            self.audio_window_bytes += frame.data.len();
        }
        self.tap(frame);
        let ranked = self.ranked_layers();
        self.restream(frame, &ranked);
        let ranked = self.for_viewers(ranked);
        let params = self.layer_params();
        for viewer in self.sessions.iter_mut().filter(|s| s.role == Role::Viewer) {
            if frame.kind == MediaKind::Audio {
                viewer.step(|viewer| viewer.forward(frame, frame.rid));
                continue;
            }
            // A listener gets the sound alone.
            if viewer.quality == QualityChoice::Audio {
                continue;
            }
            viewer.step(|viewer| {
                let mine = viewer.playable_layers(&ranked, &params);
                // Nothing this browser plays: it gets the sound, and the page explains why.
                if let Some(wanted) = layer_for(viewer.quality, &mine) {
                    viewer.forward(frame, wanted);
                }
            });
        }
    }

    fn replay_cache(&mut self, id: u64) {
        let ranked = self.for_viewers(self.ranked_layers());
        let params = self.layer_params();
        let Some(viewer) = self.place(id).map(|index| &mut self.sessions[index]) else {
            return;
        };
        if viewer.quality == QualityChoice::Audio {
            return;
        }
        let mine = viewer
            .step(|viewer| viewer.playable_layers(&ranked, &params))
            .unwrap_or_default();
        let Some(layer) = layer_for(viewer.quality, &mine) else {
            return;
        };
        let Some(state) = self.layers.get(&layer) else {
            return;
        };
        if state.cache.is_empty() {
            // Nothing kept (a 4K or 8K stretch too long to keep): the next keyframe starts it.
            self.request_keyframe(layer);
            return;
        }
        let pace = if viewer.replayed.is_some() {
            state.repair_pace()
        } else {
            state.replay_pace()
        };
        viewer.start_replay(&state.cache, layer, pace);
        self.replaying = true;
        self.next_deadline = Instant::now();
    }

    /// A viewer's browser asks for a keyframe: it has nothing to show. A browser drops what comes before
    /// its own half of the handshake is done, never asks for a packet lost before the first it got, and
    /// gives up on a long gap. OBS leaves the question for a keyframe unanswered, so without the kept
    /// pictures this viewer's would stand still until the next one, for seconds.
    fn picture_lost(&mut self, id: u64) {
        let Some(viewer) = self.place(id).map(|index| &mut self.sessions[index]) else {
            return;
        };
        let since = viewer.replayed.map_or(Duration::MAX, |at| at.elapsed());
        if viewer.connected && since >= viewer.replay_pause {
            viewer.asked = true;
            self.repair_pictures();
        }
    }

    /// Gives the kept pictures once more to viewers who wait for them, a few at a time.
    fn repair_pictures(&mut self) {
        let now = Instant::now();
        let viewers = self.sessions.iter().filter(|s| s.connected).count();
        let busy = self
            .sessions
            .iter()
            .filter(|s| !s.backlog.is_empty())
            .count();
        let free = (REPAIRS + viewers / VIEWERS_TO_A_REPAIR).saturating_sub(busy);
        let waiting: Vec<u64> = self
            .sessions
            .iter()
            .filter(|s| s.asked)
            .filter(|s| {
                s.current_layer
                    .and_then(|layer| self.layers.get(&layer))
                    .is_some_and(|layer| layer.can_repair(now))
            })
            .map(|s| s.id)
            .take(free)
            .collect();
        for id in waiting {
            if let Some(viewer) = self.place(id).map(|index| &mut self.sessions[index]) {
                viewer.asked = false;
                let soon = viewer
                    .replayed
                    .is_some_and(|at| at.elapsed() < LONGEST_REPLAY_PAUSE);
                viewer.replay_pause = if soon {
                    (viewer.replay_pause * 2).min(LONGEST_REPLAY_PAUSE)
                } else {
                    REPLAY_PAUSE
                };
            }
            self.replay_cache(id);
        }
    }

    /// Gives every replay in progress its share and keeps the loop awake while one lasts.
    fn pace_replays(&mut self) {
        let now = Instant::now();
        let mut waiting = false;
        let mut sent = false;
        for session in self.sessions.iter_mut().filter(|s| !s.backlog.is_empty()) {
            let (did_send, still) = session
                .step(|session| session.drain(now))
                .unwrap_or_default();
            sent |= did_send;
            waiting |= still;
        }
        self.replaying = waiting;
        if self.sessions.iter().any(|s| s.asked) {
            self.repair_pictures();
        }
        if sent {
            self.next_deadline = now;
        } else if waiting {
            self.next_deadline = self.next_deadline.min(now + REPLAY_STEP);
        }
    }

    fn request_keyframe(&mut self, rid: Option<Rid>) {
        // The server's layers get a keyframe every second anyway; OBS does not know them.
        if is_server_layer(rid) {
            return;
        }
        let state = self.layers.entry(rid).or_default();
        let now = Instant::now();
        if state
            .last_keyframe_request
            .is_some_and(|at| now - at < KEYFRAME_REQUEST_GAP)
        {
            return;
        }
        state.last_keyframe_request = Some(now);
        let Some(publisher) = self
            .sessions
            .iter_mut()
            .find(|s| s.role == Role::Publisher && s.is_alive())
        else {
            return;
        };
        let Some(mid) = publisher.video_mid else {
            return;
        };
        publisher.step(|publisher| {
            if let Some(mut writer) = publisher.rtc.writer(mid) {
                // OBS may ignore the request; the short keyframe interval covers that case.
                let _ = writer.request_keyframe(rid, KeyframeRequestKind::Pli);
            }
        });
    }

    /// Remembers a broadcaster that was let in and does not come through. OBS itself says little more
    /// than that it is not connected.
    fn notice_no_way(&mut self, now: Instant) {
        let newest = self
            .sessions
            .iter()
            .rev()
            .find(|s| s.role == Role::Publisher);
        if let Some(session) = newest.filter(|s| !s.connected && now - s.created >= NO_WAY_AFTER) {
            let heard = !session.addresses.is_empty();
            match &mut self.no_way {
                Some((id, _, told)) if *id == session.id => told.heard = heard,
                other => {
                    let ago = u64::try_from((now - session.created).as_millis()).unwrap_or(0);
                    let at_ms = unix_ms().saturating_sub(ago);
                    *other = Some((session.id, session.created, NoWay { at_ms, heard }));
                }
            }
        }
        let came = newest.is_some_and(|s| s.connected);
        self.no_way = self
            .no_way
            .filter(|(_, asked, _)| !came && now - *asked < NO_WAY_TOLD);
    }

    fn housekeeping(&mut self) {
        let now = Instant::now();
        for session in &mut self.sessions {
            if !session.connected && now - session.created > CONNECT_TIMEOUT {
                session.step(|session| session.rtc.disconnect());
            }
        }
        self.notice_no_way(now);
        if self.sessions.iter().any(|session| !session.is_alive()) {
            for session in self.sessions.extract_if(.., |session| !session.is_alive()) {
                if session.broken {
                    tracing::warn!(session = session.id, role = ?session.role, "one connection ended by a mistake of the program");
                }
                // What a failed step left half done may fail once more on its way out.
                let _ = alone(|| drop(session));
            }
            let alive: Vec<u64> = self.sessions.iter().map(|s| s.id).collect();
            self.routes.retain(|_, id| alive.contains(id));
            self.names.retain(|_, id| alive.contains(id));
        }
        let live = self
            .sessions
            .iter()
            .any(|s| s.role == Role::Publisher && s.connected);
        if !live {
            self.layers.clear();
            self.original_params = None;
            self.audio_kbps = 0;
            // OBS stopped: the platforms' broadcasts end now, not after a timeout.
            self.end_restreams();
        }
        match (live, self.live_since_ms) {
            (true, None) => {
                self.live_since_ms = Some(unix_ms());
                self.last_heard = now;
            }
            (false, Some(_)) => self.live_since_ms = None,
            _ => {}
        }
        let elapsed = now - self.last_stats;
        if elapsed >= Duration::from_secs(1) {
            let millis = u64::try_from(elapsed.as_millis())
                .unwrap_or(u64::MAX)
                .max(1);
            for state in self.layers.values_mut() {
                let bits = state.window_bytes as u64 * 8;
                state.kbps = u32::try_from(bits / millis).unwrap_or(u32::MAX);
                state.window_bytes = 0;
                let frames = (u64::from(state.window_frames) * 1000 + millis / 2) / millis;
                state.fps = familiar_fps(u32::try_from(frames).unwrap_or(u32::MAX));
                state.window_frames = 0;
            }
            let audio_bits = self.audio_window_bytes as u64 * 8;
            self.audio_kbps = u32::try_from(audio_bits / millis).unwrap_or(u32::MAX);
            self.audio_window_bytes = 0;
            self.last_stats = now;
        }
        if live {
            self.release_vanished_layers(now);
        }
        self.publish_status(live);
    }

    /// A forwarder whose layer went silent while other layers still come starts anew on a layer
    /// that is there (the server's encoder failed, say), instead of leaving a frozen picture on
    /// the platform until the layer returns.
    fn release_vanished_layers(&mut self, now: Instant) {
        let fresh = |state: &LayerState| {
            state
                .last_frame
                .is_some_and(|at| now.saturating_duration_since(at) < LAYER_GONE)
        };
        if !self.layers.values().any(fresh) {
            return;
        }
        for link in self
            .restreams
            .iter_mut()
            .chain(&mut self.recorder)
            .chain(&mut self.buffer)
        {
            let Some(rid) = link.locked else { continue };
            if self.layers.get(&rid).is_some_and(fresh) {
                continue;
            }
            link.locked = None;
            let _ = link.frames.try_send(RestreamFrame::End);
        }
    }

    fn publish_status(&self, live: bool) {
        let now = Instant::now();
        let layers = self
            .ranked_layers()
            .into_iter()
            .map(|(rid, _)| {
                let state = self.layers.get(&rid);
                let (width, height) = state.and_then(|state| state.size).unwrap_or((0, 0));
                LayerStatus {
                    rid: rid.map(|rid| rid.to_string()).unwrap_or_default(),
                    kbps: state.map_or(0, |state| state.kbps),
                    width,
                    height,
                    fps: state.map_or(0, |state| state.fps),
                    // Server-made layers are always Baseline H.264 (`write`).
                    codec: if is_server_layer(rid) {
                        "h264".to_owned()
                    } else {
                        state
                            .and_then(|state| state.params)
                            .map(|params| codec_name(params.spec().codec).to_owned())
                            .unwrap_or_default()
                    },
                    profile: if is_server_layer(rid) {
                        "baseline".to_owned()
                    } else {
                        state
                            .and_then(|state| state.params)
                            .filter(|params| params.spec().codec == Codec::H264)
                            .map(|params| h264_profile(&params).to_owned())
                            .unwrap_or_default()
                    },
                    keyframe_s: state.map_or(0, |state| state.keyframes.rare_seconds(now)),
                    b_frames: state.is_some_and(LayerState::has_b_frames),
                }
            })
            .collect();
        let status = RelayStatus {
            live,
            silent: live && self.last_heard.elapsed() >= SILENT_AFTER,
            no_way: self.no_way.map(|(_, _, told)| told),
            live_since_ms: self.live_since_ms,
            viewers: self
                .sessions
                .iter()
                .filter(|s| s.role == Role::Viewer && s.connected)
                .count(),
            layers,
            audio_kbps: if live { self.audio_kbps } else { 0 },
        };
        self.status.send_if_modified(|current| {
            let changed = *current != status;
            if changed {
                *current = status;
            }
            changed
        });
    }
}

/// Whether an address belongs to this computer or to a home or office network. Such addresses
/// get no per-address limits: many viewers can arrive through one local reverse proxy that the
/// configuration does not name, and a home network is the streamer's own.
#[must_use]
pub fn home_network(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(mapped) => home_network(IpAddr::V4(mapped)),
            None => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
        },
    }
}

/// The group an address counts in for per-address limits: an IPv4 address itself, and for IPv6
/// its /64 network, because one home or one rented server gets a whole /64 and can take a new
/// address from it for every request. Home-network addresses stay as they are, so that
/// [`home_network`] still knows them (`::1` would otherwise become `::`).
#[must_use]
pub fn address_group(ip: IpAddr) -> IpAddr {
    if home_network(ip) {
        return ip.to_canonical();
    }
    match ip.to_canonical() {
        IpAddr::V4(ip) => IpAddr::V4(ip),
        IpAddr::V6(ip) => IpAddr::V6(std::net::Ipv6Addr::from(
            u128::from(ip) & !u128::from(u64::MAX),
        )),
    }
}

/// A datagram from a private network was addressed to the local candidate.
fn local_destination(local: Option<SocketAddr>, source: SocketAddr) -> Option<SocketAddr> {
    local.filter(|_| home_network(source.ip()))
}

fn layer_for(quality: QualityChoice, ranked: &[(Option<Rid>, u32)]) -> Option<Option<Rid>> {
    let last = ranked.len().checked_sub(1)?;
    let index = match quality {
        QualityChoice::High => 0,
        QualityChoice::Medium => last.div_ceil(2),
        // Sound only takes no video; when the viewer turns video back on, the lightest layer
        // starts fastest.
        QualityChoice::Low | QualityChoice::Audio => last,
        QualityChoice::Height(wanted) => {
            if ranked.iter().all(|(_, height)| *height == 0) {
                // Sizes are unknown (not H.264): the strongest layer, as for «high».
                0
            } else {
                ranked
                    .iter()
                    .position(|(_, height)| *height == wanted)
                    .or_else(|| {
                        ranked
                            .iter()
                            .position(|(_, height)| *height > 0 && *height <= wanted)
                    })
                    .unwrap_or(last)
            }
        }
    };
    ranked.get(index).map(|(rid, _)| *rid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use str0m::ice::TransId;

    /// Packets sent in batches arrive as the same datagrams, in order, whether or not this
    /// system can split them; a shorter one closes a batch and another viewer starts a new one.
    #[test]
    fn batched_packets_arrive_as_they_were_sent() {
        let receive = |socket: &UdpSocket, count: usize| {
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut buffer = vec![0_u8; 65_536];
            (0..count)
                .map(|_| {
                    let (length, _) = socket.recv_from(&mut buffer).unwrap();
                    buffer[..length].to_vec()
                })
                .collect::<Vec<_>>()
        };
        let first = UdpSocket::bind("127.0.0.1:0").unwrap();
        let second = UdpSocket::bind("127.0.0.1:0").unwrap();
        let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut batch = Batch::new(&sender);
        let packet = |size: usize, mark: u8| vec![mark; size];
        let to_first = [
            packet(1200, 1),
            packet(1200, 2),
            packet(700, 3),
            packet(1200, 4),
        ];
        for contents in &to_first {
            batch.push(&sender, first.local_addr().unwrap(), contents);
        }
        let to_second = [packet(300, 5), packet(300, 6)];
        for contents in &to_second {
            batch.push(&sender, second.local_addr().unwrap(), contents);
        }
        batch.flush(&sender);
        assert_eq!(receive(&first, to_first.len()), to_first);
        assert_eq!(receive(&second, to_second.len()), to_second);
    }

    /// An offer of a viewer's browser that receives video.
    fn viewer_offer() -> String {
        let mut client = Rtc::builder()
            .clear_codecs()
            .enable_h264(true)
            .build(Instant::now());
        let candidate = Candidate::host(SocketAddr::from(([192, 0, 2, 1], 5000)), "udp").unwrap();
        client.add_local_candidate(candidate);
        let mut change = client.sdp_api();
        change.add_media(MediaKind::Video, Direction::RecvOnly, None, None, None);
        change.apply().unwrap().0.to_sdp_string()
    }

    /// An offer of a broadcaster that sends video and sound.
    fn broadcaster_offer() -> String {
        let mut client = Rtc::builder()
            .clear_codecs()
            .enable_h264(true)
            .enable_opus(true, false)
            .build(Instant::now());
        let candidate = Candidate::host(SocketAddr::from(([192, 0, 2, 1], 5000)), "udp").unwrap();
        client.add_local_candidate(candidate);
        let mut change = client.sdp_api();
        change.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
        change.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
        change.apply().unwrap().0.to_sdp_string()
    }

    /// The relay is one thread for everybody, so a mistake of the program in one connection must end
    /// that connection and nothing else.
    #[test]
    fn a_mistake_in_one_connection_ends_only_that_one() {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let (_commands, inbox) = mpsc::channel();
        let (status, _status) = watch::channel(RelayStatus::default());
        let config = RelayConfig {
            bind: socket.local_addr().unwrap(),
            announce: SocketAddr::from(([198, 51, 100, 7], 3478)),
            announce_local: None,
            max_viewers: 10,
        };
        let mut relay = Relay::new(socket, config, inbox, status);
        let ids: Vec<u64> = (0..3)
            .map(|_| {
                relay
                    .start_session(Role::Viewer, &viewer_offer(), QualityChoice::High, None)
                    .unwrap()
                    .id
            })
            .collect();
        let left = |relay: &Relay| relay.sessions.iter().map(|s| s.id).collect::<Vec<_>>();
        relay.tick(Instant::now());
        relay.housekeeping();
        assert_eq!(left(&relay), ids, "a healthy connection stays");

        relay.sessions[1].trap = true;
        relay.sessions[1].due = None;
        relay.tick(Instant::now());
        assert!(relay.sessions[1].broken && !relay.sessions[2].broken);
        relay.housekeeping();
        assert_eq!(left(&relay), [ids[0], ids[2]]);

        // The same in every other step: a picture on its way, a quality, a goodbye.
        relay.sessions[0].trap = true;
        relay.sessions[0].step(|session| session.rtc.disconnect());
        relay.housekeeping();
        assert_eq!(left(&relay), [ids[2]]);
        relay
            .start_session(Role::Viewer, &viewer_offer(), QualityChoice::High, None)
            .expect("the place of a broken connection is free again");
    }

    /// Whose packet it is must be told without asking every session: strangers can send thousands of
    /// packets a second, and each viewer sends some as well.
    #[test]
    fn a_connection_is_known_by_its_name_and_then_by_its_address() {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let (_commands, inbox) = mpsc::channel();
        let (status, _status) = watch::channel(RelayStatus::default());
        let config = RelayConfig {
            bind: socket.local_addr().unwrap(),
            announce: SocketAddr::from(([198, 51, 100, 7], 3478)),
            announce_local: None,
            max_viewers: 10,
        };
        let mut relay = Relay::new(socket, config, inbox, status);
        // Two browsers one after another behind the same address, as after a page was opened again.
        let address = SocketAddr::from(([192, 0, 2, 1], 5000));
        let mut greeting = || {
            let mut client = Rtc::builder()
                .clear_codecs()
                .enable_h264(true)
                .build(Instant::now());
            client.add_local_candidate(Candidate::host(address, "udp").unwrap());
            let mut change = client.sdp_api();
            change.add_media(MediaKind::Video, Direction::RecvOnly, None, None, None);
            let (offer, pending) = change.apply().unwrap();
            let started = relay
                .start_session(
                    Role::Viewer,
                    &offer.to_sdp_string(),
                    QualityChoice::High,
                    None,
                )
                .unwrap();
            let answer = str0m::change::SdpAnswer::from_sdp_string(&started.answer).unwrap();
            client.sdp_api().accept_answer(pending, answer).unwrap();
            loop {
                match client.poll_output().unwrap() {
                    Output::Transmit(packet) => return packet.contents.to_vec(),
                    Output::Timeout(at) => client.handle_input(Input::Timeout(at)).unwrap(),
                    Output::Event(_) => {}
                }
            }
        };
        let (first, second) = (greeting(), greeting());
        let whose = |relay: &Relay, packet: &[u8]| {
            relay
                .recipient(packet, address, Protocol::Udp, Instant::now())
                .map(|(index, _)| index)
        };
        let media = [&[0x80, 0x60][..], &[1; 60]].concat();
        assert_eq!(
            whose(&relay, &media),
            None,
            "a stranger's packet is nobody's"
        );
        assert_eq!(whose(&relay, &first), Some(0));
        relay.on_packet(&first, address, Protocol::Udp);
        assert_eq!(whose(&relay, &media), Some(0), "the address is known now");
        assert_eq!(
            whose(&relay, &second),
            Some(1),
            "a name says more than an address"
        );
        relay.on_packet(&second, address, Protocol::Udp);
        assert_eq!(whose(&relay, &media), Some(1));

        relay.sessions[1].step(|session| session.rtc.disconnect());
        relay.housekeeping();
        assert_eq!((relay.names.len(), relay.routes.len()), (1, 0));
        assert_eq!(whose(&relay, &second), None);
    }

    /// An offer is a stranger's text of up to 64 KiB, which is room for hundreds of short tracks.
    #[test]
    fn an_offer_of_many_tracks_is_refused() {
        let offer = viewer_offer();
        assert!(!too_many_tracks(&offer));
        let (_, tracks) = offer.split_once("m=").unwrap();
        let more = format!("{offer}{}", format!("m={tracks}").repeat(MOST_TRACKS));
        assert!(too_many_tracks(&more));

        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let (_commands, inbox) = mpsc::channel();
        let (status, _status) = watch::channel(RelayStatus::default());
        let config = RelayConfig {
            bind: socket.local_addr().unwrap(),
            announce: SocketAddr::from(([198, 51, 100, 7], 3478)),
            announce_local: None,
            max_viewers: 10,
        };
        let mut relay = Relay::new(socket, config, inbox, status);
        let mut answer = |offer: &str| {
            relay
                .start_session(Role::Viewer, offer, QualityChoice::High, None)
                .map(|started| started.id)
        };
        assert!(matches!(answer(&more), Err(RelayError::BadOffer)));
        assert!(answer(&offer).is_ok());
    }

    /// A picture that stands still because OBS went away without a word is told from a broadcast that
    /// goes on, long before the connection itself counts as lost.
    #[test]
    fn a_silent_broadcaster_is_noticed_before_its_connection_ends() {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let (_commands, inbox) = mpsc::channel();
        let (status, told) = watch::channel(RelayStatus::default());
        let config = RelayConfig {
            bind: socket.local_addr().unwrap(),
            announce: SocketAddr::from(([198, 51, 100, 7], 3478)),
            announce_local: None,
            max_viewers: 10,
        };
        let mut relay = Relay::new(socket, config, inbox, status);
        relay.last_heard = Instant::now() - SILENT_AFTER;
        relay.housekeeping();
        assert!(!told.borrow().silent, "nobody broadcasts");
        relay
            .start_session(
                Role::Publisher,
                &broadcaster_offer(),
                QualityChoice::High,
                None,
            )
            .unwrap();
        relay.sessions[0].connected = true;
        relay.housekeeping();
        let state = told.borrow().clone();
        assert!(state.live && !state.silent, "it has just connected");
        relay.last_heard = Instant::now() - SILENT_AFTER;
        relay.housekeeping();
        let state = told.borrow().clone();
        assert!(state.live && state.silent);
    }

    /// Anybody may open the player, and whoever has a connection can check its path from any number
    /// of addresses. The library keeps every one of them and goes through them all at each check.
    #[test]
    fn one_connection_comes_from_few_addresses() {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let (_commands, inbox) = mpsc::channel();
        let (status, _status) = watch::channel(RelayStatus::default());
        let config = RelayConfig {
            bind: socket.local_addr().unwrap(),
            announce: SocketAddr::from(([198, 51, 100, 7], 3478)),
            announce_local: None,
            max_viewers: 10,
        };
        let mut relay = Relay::new(socket, config, inbox, status);
        let offer = viewer_offer();
        relay
            .start_session(Role::Viewer, &offer, QualityChoice::High, None)
            .unwrap();
        let theirs = offer
            .lines()
            .find_map(|line| line.strip_prefix("a=ice-ufrag:"))
            .unwrap()
            .trim();
        let ours = relay.sessions[0].rtc.direct_api().local_ice_credentials();
        let hmac = str0m::crypto::from_feature_flags().sha1_hmac_provider;
        let check = || {
            let name = format!("{}:{theirs}", ours.ufrag);
            let mut packet = vec![0; 300];
            let length = StunMessage::binding_request(&name, TransId::new(), true, 7, 100, false)
                .to_bytes(Some(ours.pass.as_bytes()), &mut packet, |key, parts| {
                    hmac.sha1_hmac(key, parts)
                })
                .unwrap();
            packet.truncate(length);
            packet
        };
        let from = |port: u16| SocketAddr::from(([192, 0, 2, 1], port));
        for port in 1000..21_000 {
            relay.on_packet(&check(), from(port), Protocol::Udp);
        }
        assert_eq!(relay.routes.len(), MOST_ADDRESSES);
        assert_eq!(relay.sessions[0].addresses.len(), MOST_ADDRESSES);
        // Another connection took the first address for a while; this one comes back to it all the same.
        relay.routes.insert(from(1000), 99);
        relay.on_packet(&check(), from(1000), Protocol::Udp);
        assert_eq!(relay.routes[&from(1000)], relay.sessions[0].id);
    }

    /// On a long way Chromium names the path it picked a second after it began the handshake. The
    /// answer must not wait for that: here the browser never names a path at all.
    #[test]
    fn the_handshake_is_answered_before_the_browser_picks_a_path() {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let relay_address = socket.local_addr().unwrap();
        let (_commands, inbox) = mpsc::channel();
        let (status, _status) = watch::channel(RelayStatus::default());
        let config = RelayConfig {
            bind: relay_address,
            announce: relay_address,
            announce_local: None,
            max_viewers: 10,
        };
        let mut relay = Relay::new(socket, config, inbox, status);
        let browser = UdpSocket::bind("127.0.0.1:0").unwrap();
        browser
            .set_read_timeout(Some(Duration::from_millis(5)))
            .unwrap();
        let address = browser.local_addr().unwrap();
        let mut client = Rtc::builder()
            .clear_codecs()
            .enable_h264(true)
            .build(Instant::now());
        client.add_local_candidate(Candidate::host(address, "udp").unwrap());
        let mut change = client.sdp_api();
        change.add_media(MediaKind::Video, Direction::RecvOnly, None, None, None);
        let (offer, pending) = change.apply().unwrap();
        let started = relay
            .start_session(
                Role::Viewer,
                &offer.to_sdp_string(),
                QualityChoice::High,
                None,
            )
            .unwrap();
        let answer = str0m::change::SdpAnswer::from_sdp_string(&started.answer).unwrap();
        client.sdp_api().accept_answer(pending, answer).unwrap();

        let (mut connected, mut withheld) = (false, 0);
        let end = Instant::now() + Duration::from_secs(5);
        while !connected && Instant::now() < end {
            loop {
                match client.poll_output().unwrap() {
                    Output::Transmit(packet) => {
                        let picks = StunMessage::parse(&packet.contents)
                            .is_ok_and(|message| message.use_candidate());
                        if picks {
                            withheld += 1;
                        } else {
                            relay.on_packet(&packet.contents, address, Protocol::Udp);
                        }
                    }
                    Output::Event(event) => connected |= matches!(event, Event::Connected),
                    Output::Timeout(_) => break,
                }
            }
            let mut packet = [0; 2000];
            let now = Instant::now();
            match browser.recv_from(&mut packet) {
                Ok((length, source)) => {
                    let contents = packet[..length].try_into().unwrap();
                    client
                        .handle_input(Input::Receive(
                            now,
                            Receive {
                                proto: Protocol::Udp,
                                source,
                                destination: address,
                                contents,
                            },
                        ))
                        .unwrap();
                }
                Err(_) => client.handle_input(Input::Timeout(Instant::now())).unwrap(),
            }
            relay.tick(Instant::now());
        }
        assert!(connected, "the handshake waited for the browser's choice");
        assert!(withheld > 0, "the browser did pick a path, unheard");
        assert!(relay.sessions[0].connected);
    }

    /// A real offer damaged at random: lines dropped, doubled or swapped, numbers made huge,
    /// bytes changed, the end cut off.
    fn damaged_offer(offer: &str, seed: u64) -> String {
        const NUMBERS: [&str; 6] = ["0", "-1", "4294967296", "99999999999999999999", "65535", ""];
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut lines: Vec<String> = offer.lines().map(str::to_owned).collect();
        for _ in 0..(1 + next() % 6) {
            let at = usize::try_from(next() % lines.len().max(1) as u64).unwrap();
            match next() % 6 {
                0 if !lines.is_empty() => {
                    lines.remove(at);
                }
                1 if !lines.is_empty() => lines.insert(at, lines[at].clone()),
                2 if lines.len() > 1 => {
                    let other = usize::try_from(next() % lines.len() as u64).unwrap();
                    lines.swap(at, other);
                }
                3 if !lines.is_empty() => {
                    let number = NUMBERS[usize::try_from(next() % 6).unwrap()];
                    let line: String = lines[at]
                        .split(' ')
                        .map(|word| {
                            if word.bytes().all(|b| b.is_ascii_digit()) && !word.is_empty() {
                                number
                            } else {
                                word
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" ");
                    lines[at] = line;
                }
                4 if !lines.is_empty() => {
                    let mut bytes = lines[at].clone().into_bytes();
                    if !bytes.is_empty() {
                        let byte = usize::try_from(next() % bytes.len() as u64).unwrap();
                        bytes[byte] = b"=: /;,0a\x00\xff"[usize::try_from(next() % 10).unwrap()];
                    }
                    lines[at] = String::from_utf8_lossy(&bytes).into_owned();
                }
                _ => lines.truncate(at),
            }
        }
        lines.join("\r\n") + "\r\n"
    }

    #[test]
    fn damaged_offers_never_break_the_relay() {
        // Offers come from anyone who opens the player, and the relay runs every session on one
        // thread: a panic there would stop the video for everybody.
        let offers = [viewer_offer(), broadcaster_offer()];
        let mut accepted = 0;
        for round in 0..5_u64 {
            let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
            let (_commands, inbox) = mpsc::channel();
            let (status, _status) = watch::channel(RelayStatus::default());
            let config = RelayConfig {
                bind: socket.local_addr().unwrap(),
                announce: SocketAddr::from(([198, 51, 100, 7], 3478)),
                announce_local: None,
                max_viewers: 100_000,
            };
            let mut relay = Relay::new(socket, config, inbox, status);
            for case in 0..200_u64 {
                let seed = round * 1_000 + case + 1;
                let offer = damaged_offer(&offers[usize::try_from(seed % 2).unwrap()], seed);
                let role = if seed % 3 == 0 {
                    Role::Publisher
                } else {
                    Role::Viewer
                };
                // Asked directly first: the relay itself survives a mistake here and would hide it.
                let _ = relay.answer(role, &offer, 0);
                accepted += usize::from(
                    relay
                        .start_session(role, &offer, QualityChoice::High, None)
                        .is_ok(),
                );
            }
        }
        // Some damage leaves an offer usable, so the negotiation after the parser is reached too.
        assert!(accepted > 50, "only {accepted} offers got past the parser");
    }

    #[test]
    fn one_address_outside_home_networks_gets_a_limited_number_of_players() {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let (_commands, inbox) = mpsc::channel();
        let (status, _status) = watch::channel(RelayStatus::default());
        let config = RelayConfig {
            bind: socket.local_addr().unwrap(),
            announce: SocketAddr::from(([198, 51, 100, 7], 3478)),
            announce_local: None,
            max_viewers: 500,
        };
        let mut relay = Relay::new(socket, config, inbox, status);
        let stranger = IpAddr::from([203, 0, 113, 5]);
        let start = |relay: &mut Relay, from| {
            relay.start_session(
                Role::Viewer,
                &viewer_offer(),
                QualityChoice::High,
                Some(from),
            )
        };
        for _ in 0..VIEWERS_PER_ADDRESS {
            start(&mut relay, stranger).unwrap();
        }
        assert!(matches!(
            start(&mut relay, stranger),
            Err(RelayError::TooManyFromOneAddress)
        ));
        // Another address and a home network are not affected.
        start(&mut relay, IpAddr::from([203, 0, 113, 6])).unwrap();
        for _ in 0..VIEWERS_PER_ADDRESS + 2 {
            start(&mut relay, IpAddr::from([127, 0, 0, 1])).unwrap();
            start(&mut relay, IpAddr::from([192, 168, 1, 10])).unwrap();
        }
        // A closed player frees a place.
        let first = relay
            .sessions
            .iter()
            .position(|s| s.from == Some(stranger))
            .unwrap();
        relay.sessions.remove(first);
        start(&mut relay, stranger).unwrap();
        // A whole IPv6 /64 counts as one address.
        let network = |last: u16| IpAddr::from([0x2001, 0xdb8, 1, 2, 0, 0, 0, last]);
        for last in 0..u16::try_from(VIEWERS_PER_ADDRESS).unwrap() {
            start(&mut relay, network(last)).unwrap();
        }
        assert!(matches!(
            start(&mut relay, network(999)),
            Err(RelayError::TooManyFromOneAddress)
        ));
        start(&mut relay, IpAddr::from([0x2001, 0xdb8, 1, 3, 0, 0, 0, 1])).unwrap();
        assert!(home_network("::ffff:10.0.0.1".parse().unwrap()));
        assert!(home_network(address_group("::1".parse().unwrap())));
        assert!(home_network(address_group("fd00::5".parse().unwrap())));
        assert_eq!(
            address_group("2001:db8:1:2:3:4:5:6".parse().unwrap()),
            "2001:db8:1:2::".parse::<IpAddr>().unwrap()
        );
        assert!(!home_network("2001:db8::1".parse().unwrap()));
    }

    #[test]
    fn rare_keyframes_are_noticed_and_a_break_on_the_way_is_not() {
        let start = Instant::now();
        let after = |times: &[f64]| {
            let mut gaps = KeyframeGaps::default();
            let mut now = start;
            for time in times {
                now = start + Duration::from_secs_f64(*time);
                gaps.came(now);
            }
            (gaps.rare_seconds(now), gaps.rare_seconds(now + RARE_TOLD))
        };
        assert_eq!(after(&[0.0, 8.33, 16.67]), (8, 0), "OBS left to itself");
        assert_eq!(after(&[0.0, 8.33]), (0, 0), "one pause says little");
        assert_eq!(
            after(&[0.0, 1.0, 2.0, 12.0, 13.0]),
            (0, 0),
            "the network was away"
        );
        assert_eq!(after(&[0.0, 2.0, 4.0, 6.0]), (0, 0), "as Twitch asks for");
        // A cut in the picture makes one more keyframe in between; the advice does not blink.
        assert_eq!(after(&[0.0, 8.33, 16.67, 18.0, 26.33]), (8, 0));
    }

    #[test]
    fn a_broadcaster_that_does_not_come_through_is_told_of() {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let bind = socket.local_addr().unwrap();
        let (_commands, inbox) = mpsc::channel();
        let (status, told) = watch::channel(RelayStatus::default());
        let config = RelayConfig {
            bind,
            announce: bind,
            announce_local: None,
            max_viewers: 4,
        };
        let mut relay = Relay::new(socket, config, inbox, status);
        let offer = viewer_offer().replace("a=recvonly", "a=sendonly");
        let ask = |relay: &mut Relay, role| {
            relay
                .start_session(role, &offer, QualityChoice::High, None)
                .unwrap()
                .id
        };
        ask(&mut relay, Role::Publisher);
        relay.housekeeping();
        assert_eq!(told.borrow().no_way, None, "it has just asked");
        relay.sessions[0].created -= NO_WAY_AFTER;
        relay.housekeeping();
        let first = told.borrow().no_way.unwrap();
        assert!(!first.heard && unix_ms() - first.at_ms >= 5_000);
        // It is still remembered when OBS gave up, and as the same one.
        relay.sessions[0].addresses.push(bind);
        relay.housekeeping();
        relay.sessions[0].rtc.disconnect();
        relay.housekeeping();
        assert!(relay.sessions.is_empty());
        let heard = NoWay {
            heard: true,
            ..first
        };
        assert_eq!(told.borrow().no_way, Some(heard));
        // The next one came through.
        ask(&mut relay, Role::Publisher);
        relay.housekeeping();
        assert_eq!(told.borrow().no_way, Some(heard), "not known yet");
        relay.sessions[0].connected = true;
        relay.housekeeping();
        assert_eq!(told.borrow().no_way, None);
        // A viewer who does not come through is not the streamer's trouble.
        relay.sessions.clear();
        ask(&mut relay, Role::Viewer);
        relay.sessions[0].created -= NO_WAY_AFTER;
        relay.housekeeping();
        assert_eq!(told.borrow().no_way, None);
    }

    #[test]
    fn new_sessions_get_the_address_announced_now_and_running_ones_keep_theirs() {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let bind = socket.local_addr().unwrap();
        let before = SocketAddr::from(([198, 51, 100, 7], 3478));
        let after = SocketAddr::from(([203, 0, 113, 9], 3478));
        let (commands, inbox) = mpsc::channel();
        let (status, _status) = watch::channel(RelayStatus::default());
        let config = RelayConfig {
            bind,
            announce: before,
            announce_local: None,
            max_viewers: 4,
        };
        let mut relay = Relay::new(socket, config, inbox, status);
        let first = relay
            .start_session(Role::Viewer, &viewer_offer(), QualityChoice::High, None)
            .unwrap();
        assert!(
            first.answer.contains("198.51.100.7 3478"),
            "{}",
            first.answer
        );
        commands.send(Command::Announce(after.ip())).unwrap();
        assert!(relay.handle_commands());
        let second = relay
            .start_session(Role::Viewer, &viewer_offer(), QualityChoice::High, None)
            .unwrap();
        assert!(
            second.answer.contains("203.0.113.9 3478") && !second.answer.contains("198.51.100.7"),
            "{}",
            second.answer
        );
        let given: Vec<SocketAddr> = relay.sessions.iter().map(|s| s.announce).collect();
        assert_eq!(given, vec![before, after]);
        // A closed session leaves the list of the running ones.
        let mut running = || {
            let (reply, mut answer) = oneshot::channel();
            commands.send(Command::Sessions(reply)).unwrap();
            assert!(relay.handle_commands());
            relay.housekeeping();
            answer.try_recv().unwrap()
        };
        assert_eq!(running(), [first.id, second.id]);
        commands.send(Command::Close { id: first.id }).unwrap();
        running();
        assert_eq!(running(), [second.id]);
        // A new stream key ends the broadcast and leaves the viewers waiting for the next one.
        let (reply, mut sender) = oneshot::channel();
        commands
            .send(Command::Start {
                role: Role::Publisher,
                offer: broadcaster_offer(),
                from: None,
                quality: QualityChoice::High,
                reply,
            })
            .unwrap();
        let both = running();
        let sender = sender.try_recv().unwrap().unwrap();
        assert_eq!(both, [second.id, sender.id]);
        commands.send(Command::CloseBroadcaster).unwrap();
        running();
        assert_eq!(running(), [second.id]);
        // All viewers are sent away at once, when a rehearsal begins.
        commands.send(Command::CloseViewers).unwrap();
        running();
        assert!(running().is_empty());
    }

    #[test]
    fn private_senders_use_the_local_address() {
        let local = SocketAddr::from(([192, 168, 88, 250], 8189));
        assert_eq!(
            local_destination(Some(local), SocketAddr::from(([192, 168, 88, 20], 5000))),
            Some(local)
        );
        assert_eq!(
            local_destination(Some(local), SocketAddr::from(([176, 118, 48, 75], 5000))),
            None
        );
        assert_eq!(
            local_destination(None, SocketAddr::from(([10, 0, 0, 1], 5000))),
            None
        );
    }

    #[test]
    fn quality_maps_to_layers_for_any_layer_count() {
        let a = Some(Rid::from("a"));
        let b = Some(Rid::from("b"));
        let c = Some(Rid::from("c"));
        let no_sizes = [(a, 0), (b, 0), (c, 0)];
        assert_eq!(layer_for(QualityChoice::Medium, &no_sizes), Some(b));
        assert_eq!(layer_for(QualityChoice::Low, &no_sizes), Some(c));
        assert_eq!(layer_for(QualityChoice::High, &no_sizes), Some(a));
        assert_eq!(layer_for(QualityChoice::Low, &[(None, 0)]), Some(None));
        assert_eq!(layer_for(QualityChoice::High, &[]), None);
        // A height without known sizes means the strongest, as «high».
        assert_eq!(layer_for(QualityChoice::Height(480), &no_sizes), Some(a));
    }

    #[test]
    fn a_height_picks_that_layer_or_the_strongest_below_it() {
        // The owner's set: 1080p from OBS, the rest made by the server (В-490…В-492).
        let original = None;
        let made = |rid: &str| Some(Rid::from(rid));
        let ranked = [
            (original, 1080),
            (made("srv1"), 720),
            (made("srv2"), 480),
            (made("srv3"), 360),
            (made("srv4"), 144),
        ];
        let pick = |height| layer_for(QualityChoice::Height(height), &ranked);
        assert_eq!(pick(1080), Some(original));
        assert_eq!(pick(480), Some(made("srv2")));
        assert_eq!(pick(144), Some(made("srv4")));
        // A height that is not there: the strongest one below it, or the lightest of all.
        assert_eq!(pick(540), Some(made("srv2")));
        assert_eq!(pick(100), Some(made("srv4")));
        assert_eq!(
            serde_json::from_str::<QualityChoice>(r#"{"height":360}"#).ok(),
            Some(QualityChoice::Height(360))
        );
    }

    #[test]
    fn only_types_the_browser_agreed_to_are_used() {
        use str0m::format::{Codec, CodecSpec, FormatParams};
        use str0m::media::{Frequency, Pt};
        let h264 = |pt: u8, profile_level_id: u32| {
            PayloadParams::new(
                Pt::from(pt),
                None,
                CodecSpec {
                    codec: Codec::H264,
                    clock_rate: Frequency::NINETY_KHZ,
                    channels: None,
                    format: FormatParams {
                        packetization_mode: Some(1),
                        profile_level_id: Some(profile_level_id),
                        ..FormatParams::default()
                    },
                },
            )
        };
        let vp9 = PayloadParams::new(
            Pt::from(98),
            None,
            CodecSpec {
                codec: Codec::Vp9,
                clock_rate: Frequency::NINETY_KHZ,
                channels: None,
                format: FormatParams::default(),
            },
        );
        // Firefox: Constrained Baseline only, and VP9.
        let firefox = [h264(126, 0x42_e0_1f), vp9];
        assert_eq!(
            negotiated_pt(firefox.iter(), h264(102, 0x42_e0_2a)),
            Some(Pt::from(126)),
            "the browser's own type for the same profile, any level"
        );
        assert_eq!(
            negotiated_pt(firefox.iter(), h264(108, 0x64_00_33)),
            None,
            "High profile is not offered"
        );
        assert_eq!(negotiated_pt(firefox.iter(), vp9), Some(Pt::from(98)));
        assert_eq!(baseline_pt(firefox.iter()), Some(Pt::from(126)));
    }

    #[test]
    fn measured_frame_rates_read_as_familiar_ones() {
        assert_eq!(familiar_fps(59), 60);
        assert_eq!(familiar_fps(143), 144);
        assert_eq!(familiar_fps(30), 30);
        assert_eq!(familiar_fps(119), 120);
        // Far from any familiar rate, the number stays as measured.
        assert_eq!(familiar_fps(37), 37);
        assert_eq!(familiar_fps(0), 0);
    }

    #[test]
    fn buffers_grow_with_the_bitrate_within_bounds() {
        assert_eq!(send_buffer_packets(0), MIN_SEND_BUFFER_PACKETS);
        assert_eq!(send_buffer_packets(6_000), MIN_SEND_BUFFER_PACKETS);
        // 4K at 50 Mbit/s keeps about a second of packets.
        assert_eq!(
            send_buffer_packets(50_000),
            50_000 * 1000 / 8 / PACKET_BYTES
        );
        assert_eq!(send_buffer_packets(1_000_000), MAX_SEND_BUFFER_PACKETS);
        // The system's usual 208 KB fits 6 Mbit/s but not 4K at 50 Mbit/s.
        let usual = SocketBuffers {
            receive: 212_992,
            send: 212_992,
        };
        assert!(usual.fit(6_000));
        assert!(!usual.fit(50_000));
        let raised = SocketBuffers {
            receive: WANTED_SOCKET_BUFFER,
            send: WANTED_SOCKET_BUFFER,
        };
        assert!(raised.fit(200_000));
    }

    /// Three pictures lost on the way: the transcoder is not given those that refer to them, and
    /// sees neither the hole nor a skipped number, which would mean that FFmpeg is slow.
    #[test]
    fn the_transcoder_waits_for_a_keyframe_after_a_loss() {
        use str0m::format::{CodecSpec, FormatParams};
        use str0m::media::{Frequency, Pt};
        let params = PayloadParams::new(
            Pt::from(102),
            None,
            CodecSpec {
                codec: Codec::H264,
                clock_rate: Frequency::NINETY_KHZ,
                channels: None,
                format: FormatParams::default(),
            },
        );
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let address = socket.local_addr().unwrap();
        let (_commands, inbox) = mpsc::channel();
        let (status, _status) = watch::channel(RelayStatus::default());
        let config = RelayConfig {
            bind: address,
            announce: address,
            announce_local: None,
            max_viewers: 1,
        };
        let mut relay = Relay::new(socket, config, inbox, status);
        let (tap, tapped) = mpsc::sync_channel(100);
        let (_made, made) = mpsc::channel();
        relay.transcode = Some(TranscodeLink { tap, made });
        for number in 0..12_u64 {
            if (3..6).contains(&number) {
                continue;
            }
            if number == 6 {
                relay.actions.push_back(Action::PicturesLost(None));
            }
            relay.actions.push_back(Action::Frame(Frame {
                kind: MediaKind::Video,
                rid: None,
                params,
                time: MediaTime::from_90khz(number),
                network_time: Instant::now(),
                data: Arc::from(vec![1u8; 10]),
                keyframe: number % 9 == 0,
                sender: None,
            }));
        }
        relay.flush_actions();
        let given: Vec<(u64, u64)> = tapped
            .try_iter()
            .map(|frame| (frame.seq, frame.time.numer()))
            .collect();
        assert_eq!(given, [(1, 0), (2, 1), (3, 2), (4, 9), (5, 10), (6, 11)]);
    }

    /// x264 makes B-frames unless told otherwise, and browsers show about one picture a second of them.
    #[test]
    fn viewers_get_a_quality_without_b_frames_when_there_is_one() {
        use str0m::format::{CodecSpec, FormatParams};
        use str0m::media::{Frequency, Pt};
        let params = PayloadParams::new(
            Pt::from(102),
            None,
            CodecSpec {
                codec: Codec::H264,
                clock_rate: Frequency::NINETY_KHZ,
                channels: None,
                format: FormatParams::default(),
            },
        );
        let picture = |rid, time: u64, keyframe| Frame {
            kind: MediaKind::Video,
            rid,
            params,
            time: MediaTime::from_90khz(time * 3_000),
            network_time: Instant::now(),
            data: Arc::from(vec![1_u8; 10]),
            keyframe,
            sender: None,
        };
        let layer = |rid, times: &[u64]| {
            let mut layer = LayerState::default();
            for (index, time) in times.iter().enumerate() {
                layer.remember(&picture(rid, *time, index == 0));
            }
            layer
        };
        // A new broadcast begins its time anew: that alone is no B-frame.
        assert!(!layer(None, &[900, 901, 902, 0, 1, 2, 3]).has_b_frames());
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let address = socket.local_addr().unwrap();
        let (_commands, inbox) = mpsc::channel();
        let (status, told) = watch::channel(RelayStatus::default());
        let config = RelayConfig {
            bind: address,
            announce: address,
            announce_local: None,
            max_viewers: 1,
        };
        let mut relay = Relay::new(socket, config, inbox, status);
        let original = layer(None, &[0, 3, 1, 2, 6, 4, 5]);
        assert!(original.has_b_frames());
        relay.layers.insert(None, original);
        let offered = |relay: &Relay| relay.for_viewers(relay.ranked_layers());
        assert_eq!(offered(&relay), [(None, 0)], "better than nothing");
        let made = Some(Rid::from(SERVER_RIDS[0]));
        relay
            .layers
            .insert(made, layer(made, &[0, 1, 2, 3, 4, 5, 6]));
        assert_eq!(offered(&relay), [(made, 0)]);
        assert_eq!(
            relay.ranked_layers().len(),
            2,
            "recordings keep the original"
        );
        relay.publish_status(true);
        let told: Vec<bool> = told.borrow().layers.iter().map(|l| l.b_frames).collect();
        assert!(told.contains(&true) && told.contains(&false));
    }

    /// Everybody asks together when the streamer's own connection is full, and then only a few viewers
    /// at a time get the kept pictures again, and only pictures that help.
    #[test]
    fn lost_pictures_come_back_a_few_viewers_at_a_time() {
        use str0m::format::{CodecSpec, FormatParams};
        use str0m::media::{Frequency, Pt};
        let params = PayloadParams::new(
            Pt::from(102),
            None,
            CodecSpec {
                codec: Codec::H264,
                clock_rate: Frequency::NINETY_KHZ,
                channels: None,
                format: FormatParams {
                    packetization_mode: Some(1),
                    profile_level_id: Some(0x42_e0_1f),
                    ..FormatParams::default()
                },
            },
        );
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let address = socket.local_addr().unwrap();
        let (_commands, inbox) = mpsc::channel();
        let (status, _status) = watch::channel(RelayStatus::default());
        let config = RelayConfig {
            bind: address,
            announce: address,
            announce_local: None,
            max_viewers: 10,
        };
        let mut relay = Relay::new(socket, config, inbox, status);
        let begun = Instant::now().checked_sub(Duration::from_secs(20)).unwrap();
        // A second of the broadcast: a keyframe and the pictures after it.
        let second = |relay: &mut Relay, at: u64| {
            for index in 0..30 {
                let time = MediaTime::from_90khz(at * 90_000 + index * 3_000);
                relay.actions.push_back(Action::Frame(Frame {
                    kind: MediaKind::Video,
                    rid: None,
                    params,
                    time,
                    network_time: begun + Duration::from_millis(at * 1000 + index * 33),
                    data: Arc::from(vec![0_u8; 20_000]),
                    keyframe: index == 0,
                    sender: None,
                }));
            }
            relay.flush_actions();
        };
        let ids: Vec<u64> = (0..5)
            .map(|_| {
                let offer = viewer_offer();
                let id = relay
                    .start_session(Role::Viewer, &offer, QualityChoice::High, None)
                    .unwrap()
                    .id;
                let viewer = relay.sessions.last_mut().unwrap();
                (viewer.connected, viewer.current_layer) = (true, Some(None));
                id
            })
            .collect();
        let everybody_asks = |relay: &mut Relay| {
            for id in &ids {
                relay.actions.push_back(Action::NoPicture(*id));
            }
            relay.flush_actions();
            let helped = |s: &&Session| !s.backlog.is_empty();
            relay.sessions.iter().filter(helped).count()
        };
        // The keyframes come 8 s apart, and the last one is a second old.
        for at in [3, 11, 19] {
            second(&mut relay, at);
        }
        assert_eq!(everybody_asks(&mut relay), REPAIRS);
        assert_eq!(
            everybody_asks(&mut relay),
            REPAIRS,
            "asking again is no help"
        );
        for session in &mut relay.sessions {
            session.backlog.clear();
        }
        // The next ones come as soon as the first have theirs; nobody has to ask again.
        relay.pace_replays();
        assert_eq!(relay.sessions.iter().filter(|s| s.asked).count(), 1);
        for session in &mut relay.sessions {
            session.backlog.clear();
            session.replay_pause = Duration::ZERO;
        }
        // Pictures lost between OBS and the server are missing here too.
        relay.actions.push_back(Action::PicturesLost(None));
        assert_eq!(everybody_asks(&mut relay), 0);
        // A keyframe a second makes waiting the shorter way.
        for at in [20, 21] {
            second(&mut relay, at);
        }
        relay.layers.get_mut(&None).unwrap().keyframes.last =
            Instant::now().checked_sub(Duration::from_millis(900));
        assert_eq!(everybody_asks(&mut relay), 0);
    }

    #[test]
    fn sound_only_is_a_choice_of_its_own() {
        let a = Some(Rid::from("a"));
        let c = Some(Rid::from("c"));
        // Turning video back on starts from the lightest layer.
        assert_eq!(layer_for(QualityChoice::Audio, &[(a, 0), (c, 0)]), Some(c));
        assert_eq!(
            serde_json::from_str::<QualityChoice>("\"audio\"").ok(),
            Some(QualityChoice::Audio)
        );
    }
    #[test]
    fn forwarders_get_the_sound_and_one_fixed_layer_and_hear_the_end() {
        use str0m::format::{CodecSpec, FormatParams};
        use str0m::media::{Frequency, Pt};
        let video = PayloadParams::new(
            Pt::from(102),
            None,
            CodecSpec {
                codec: Codec::H264,
                clock_rate: Frequency::NINETY_KHZ,
                channels: None,
                format: FormatParams {
                    packetization_mode: Some(1),
                    profile_level_id: Some(0x42_e0_1f),
                    ..FormatParams::default()
                },
            },
        );
        let sound = PayloadParams::new(
            Pt::from(111),
            None,
            CodecSpec {
                codec: Codec::Opus,
                clock_rate: Frequency::FORTY_EIGHT_KHZ,
                channels: Some(2),
                format: FormatParams::default(),
            },
        );
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let address = socket.local_addr().unwrap();
        let (_commands, inbox) = mpsc::channel();
        let (status, _status) = watch::channel(RelayStatus::default());
        let config = RelayConfig {
            bind: address,
            announce: address,
            announce_local: None,
            max_viewers: 1,
        };
        let mut relay = Relay::new(socket, config, inbox, status);
        let (frames, received) = mpsc::sync_channel(100);
        relay.restreams.push(RestreamLink {
            frames,
            quality: QualityChoice::High,
            locked: None,
            seq: 0,
        });
        let frame = |kind, rid: &str, size: usize, keyframe| Frame {
            kind,
            rid: (kind == MediaKind::Video).then(|| Rid::from(rid)),
            params: if kind == MediaKind::Video {
                video
            } else {
                sound
            },
            time: MediaTime::from_90khz(0),
            network_time: Instant::now(),
            data: Arc::from(vec![1u8; size]),
            keyframe,
            sender: None,
        };
        let mut log = Vec::new();
        let look = |log: &mut Vec<String>| {
            while let Ok(message) = received.try_recv() {
                log.push(match message {
                    RestreamFrame::Video(frame) => {
                        format!("video {} {}", frame.data.len(), frame.keyframe)
                    }
                    RestreamFrame::Audio(frame) => format!("audio {}", frame.channels),
                    RestreamFrame::End => "end".to_owned(),
                });
            }
        };
        relay.deliver(&frame(MediaKind::Audio, "", 3, false));
        // Before the start the forwarder sees only the layer it would choose: the strongest.
        relay.deliver(&frame(MediaKind::Video, "h", 1_000, false));
        relay.deliver(&frame(MediaKind::Video, "l", 100, false));
        relay.deliver(&frame(MediaKind::Video, "h", 1_000, true));
        // Now the other layer becomes the strongest, but the forwarder stays where it began.
        relay.deliver(&frame(MediaKind::Video, "l", 50_000, true));
        relay.deliver(&frame(MediaKind::Video, "h", 1_000, false));
        look(&mut log);
        assert_eq!(
            log,
            [
                "audio 2",
                "video 1000 false",
                "video 1000 true",
                "video 1000 false"
            ]
        );
        // No broadcaster is connected, so the next round of housekeeping ends the broadcast.
        relay.housekeeping();
        look(&mut log);
        assert_eq!(log.last().map(String::as_str), Some("end"));
        assert_eq!(relay.restreams[0].locked, None);
        relay.housekeeping();
        look(&mut log);
        assert_eq!(
            log.iter().filter(|line| *line == "end").count(),
            1,
            "told once"
        );

        // A layer that goes silent while another still comes lets the forwarder start anew.
        let later = Instant::now() + Duration::from_secs(4);
        let late = |rid: &str| {
            let mut late = frame(MediaKind::Video, rid, 1_000, true);
            late.network_time = later;
            late
        };
        relay.deliver(&frame(MediaKind::Video, "h", 1_000, true));
        look(&mut log);
        assert_eq!(relay.restreams[0].locked, Some(Some(Rid::from("h"))));
        relay.deliver(&late("l"));
        relay.release_vanished_layers(later);
        look(&mut log);
        assert_eq!(relay.restreams[0].locked, None);
        assert_eq!(log.last().map(String::as_str), Some("end"));
        // While the locked layer still comes, nothing changes.
        relay.deliver(&late("h"));
        let ends = log.len();
        relay.release_vanished_layers(later);
        look(&mut log);
        assert_eq!(log.len(), ends + 1, "only the new picture, no end: {log:?}");
    }
}
