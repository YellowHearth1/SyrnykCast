//! A small RTMP publisher for forwarding the broadcast to Twitch and YouTube
//! (requirement В-483).
//!
//! FFmpeg could connect by itself, but then the stream key would stand in its command line, which
//! every program on the computer can read, and in its error messages. Here the key stays inside
//! this process, and the server learns exactly how a platform answered: a refused key, a closed
//! connection or no network at all, which the panel explains in plain words.
//!
//! The order of messages follows Adobe's «RTMP Specification 1.0» (2012) and what OBS and FFmpeg
//! send: handshake, `connect`, `releaseStream`, `FCPublish`, `createStream`, `publish`, then the
//! FLV tags as audio, video and data messages, and `FCUnpublish` and `deleteStream` at the end,
//! which makes the platform end the broadcast at once.

pub mod bridge;
mod chunk;
pub mod ingest;
pub mod sound;

use crate::amf0::{self, Value};
use crate::flv::{TAG_SCRIPT, Tag};
use chunk::{ChunkReader, DEFAULT_CHUNK, Window, write_message};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
/// TLS settings of a connection, from the TLS library this crate uses.
pub use tokio_rustls::rustls::ClientConfig;
use tokio_rustls::rustls::pki_types::ServerName;

/// Port of plain RTMP.
pub const RTMP_PORT: u16 = 1935;
/// Port of RTMP over TLS.
pub const RTMPS_PORT: u16 = 443;
/// Size of the handshake's second and third parts.
const HANDSHAKE: usize = 1536;
/// Chunk size this side uses: OBS's choice, which keeps the header overhead below 0.3 %.
const OUT_CHUNK: usize = 4096;
/// How long one step of setting up the connection may take.
const STEP_TIMEOUT: Duration = Duration::from_secs(10);
/// How long one write may wait for the network before the connection counts as stuck.
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
const CSID_CONTROL: u32 = 2;
const CSID_COMMAND: u32 = 3;
const CSID_AUDIO: u32 = 4;
const CSID_DATA: u32 = 5;
const CSID_VIDEO: u32 = 6;
const MSG_SET_CHUNK_SIZE: u8 = 1;
const MSG_ABORT: u8 = 2;
const MSG_ACK: u8 = 3;
const MSG_USER_CONTROL: u8 = 4;
const MSG_WINDOW_ACK: u8 = 5;
const MSG_PEER_BANDWIDTH: u8 = 6;
const MSG_COMMAND_AMF0: u8 = 20;
const MSG_DATA_AMF0: u8 = 18;
const USER_PING_REQUEST: u16 = 6;
const USER_PING_RESPONSE: u16 = 7;
/// The window of unacknowledged bytes this side announces; the platforms send little.
const WINDOW: u32 = 2_500_000;

/// Decides whether the server may connect to an address a host name led to.
pub type AddressRule = fn(std::net::IpAddr) -> bool;

/// Where to publish: the address part of an RTMP link, without the stream key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// Host name or IPv4 address.
    pub host: String,
    /// TCP port.
    pub port: u16,
    /// RTMP over TLS.
    pub tls: bool,
    /// Application name, such as `app` on Twitch or `live2` on YouTube.
    pub app: String,
}

impl Endpoint {
    /// Reads `rtmp://host[:port]/app` or `rtmps://…`. Only plain host names, addresses and
    /// application names are taken, so nothing unexpected reaches the network.
    ///
    /// # Errors
    /// Fails for any other form.
    pub fn parse(url: &str) -> Result<Self, RtmpError> {
        let (tls, rest) = if let Some(rest) = url.strip_prefix("rtmps://") {
            (true, rest)
        } else if let Some(rest) = url.strip_prefix("rtmp://") {
            (false, rest)
        } else {
            return Err(RtmpError::BadUrl);
        };
        let (authority, app) = rest.split_once('/').ok_or(RtmpError::BadUrl)?;
        let app = app.trim_end_matches('/');
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) => (host, port.parse().map_err(|_| RtmpError::BadUrl)?),
            None => (authority, if tls { RTMPS_PORT } else { RTMP_PORT }),
        };
        let host_ok = !host.is_empty()
            && host.len() <= 253
            && host
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-');
        let app_ok = !app.is_empty()
            && app.len() <= 128
            && app
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._-/".contains(&byte));
        if !host_ok || !app_ok || port == 0 {
            return Err(RtmpError::BadUrl);
        }
        Ok(Self {
            host: host.to_ascii_lowercase(),
            port,
            tls,
            app: app.to_owned(),
        })
    }

    /// The link the server is told in `connect`.
    #[must_use]
    pub fn tc_url(&self) -> String {
        let scheme = if self.tls { "rtmps" } else { "rtmp" };
        let default = if self.tls { RTMPS_PORT } else { RTMP_PORT };
        if self.port == default {
            format!("{scheme}://{}/{}", self.host, self.app)
        } else {
            format!("{scheme}://{}:{}/{}", self.host, self.port, self.app)
        }
    }
}

/// The part of the connection where something went wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Opening the connection and `connect`.
    Connect,
    /// Sending the stream key with `publish`.
    Publish,
    /// Sending the broadcast.
    Streaming,
}

/// Why publishing failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RtmpError {
    /// The link is not a plain RTMP link.
    #[error("not an RTMP link")]
    BadUrl,
    /// The host name was not found.
    #[error("the address {0} was not found")]
    Resolve(String),
    /// The name leads only to addresses the streamer did not allow, such as a private network.
    #[error("the address is not on the public internet")]
    Forbidden,
    /// No TCP connection: refused, unreachable or no answer.
    #[error("no connection: {0}")]
    Connect(String),
    /// The server's certificate was not accepted, or TLS failed.
    #[error("secure connection failed: {0}")]
    Tls(String),
    /// The other side does not speak RTMP.
    #[error("the server does not answer as an RTMP server")]
    Handshake,
    /// The server refused a command with these words.
    #[error("refused while {stage:?}: {code} {description}")]
    Refused {
        /// Where it happened.
        stage: Stage,
        /// RTMP status code, such as `NetStream.Publish.BadName`.
        code: String,
        /// The server's explanation.
        description: String,
    },
    /// The server closed the connection.
    #[error("the server closed the connection while {0:?}")]
    Closed(Stage),
    /// The server did not answer in time.
    #[error("no answer in time while {0:?}")]
    Timeout(Stage),
    /// The network failed while sending.
    #[error("network error: {0}")]
    Io(String),
}

/// TLS settings that trust the system's certificate authorities, like the rest of the server.
///
/// # Errors
/// Fails when the system's certificates cannot be loaded.
pub fn system_tls() -> Result<Arc<ClientConfig>, RtmpError> {
    use rustls_platform_verifier::BuilderVerifierExt;
    let provider = Arc::new(tokio_rustls::rustls::crypto::aws_lc_rs::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| RtmpError::Tls(error.to_string()))?
        .with_platform_verifier()
        .map_err(|error| RtmpError::Tls(error.to_string()))?
        .with_no_client_auth();
    Ok(Arc::new(config))
}

/// Accepts TLS connections for the RTMPS door, with the site's own certificate.
pub use tokio_rustls::TlsAcceptor;

/// A TLS acceptor from a certificate chain and its private key, both PEM text, as Let's Encrypt
/// and Caddy write them.
///
/// # Errors
/// Fails when the files hold no certificate or no key, or the key does not fit the certificate.
pub fn tls_acceptor(certificates: &[u8], key: &[u8]) -> Result<TlsAcceptor, RtmpError> {
    use tokio_rustls::rustls::pki_types::pem::PemObject;
    use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer};
    let chain: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(certificates)
        .collect::<Result<_, _>>()
        .map_err(|error| RtmpError::Tls(format!("certificate: {error}")))?;
    if chain.is_empty() {
        return Err(RtmpError::Tls("no certificate in the file".into()));
    }
    let key = PrivateKeyDer::from_pem_slice(key)
        .map_err(|error| RtmpError::Tls(format!("private key: {error}")))?;
    let provider = Arc::new(tokio_rustls::rustls::crypto::aws_lc_rs::default_provider());
    let config = tokio_rustls::rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| RtmpError::Tls(error.to_string()))?
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .map_err(|error| RtmpError::Tls(error.to_string()))?;
    Ok(TlsAcceptor::from(Arc::new(config)))
}

/// Anything the connection can run over: plain TCP or TLS.
trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

/// What the server-reading task reports.
enum Incoming {
    Ping(u32),
    Ack(u32),
    Failed(RtmpError),
}

/// A connection that publishes one broadcast.
pub struct Publisher {
    writer: WriteHalf<Box<dyn Io>>,
    incoming: mpsc::UnboundedReceiver<Incoming>,
    reader_task: tokio::task::JoinHandle<()>,
    stream_id: u32,
    key: String,
    transaction: f64,
    sent: u64,
    meter: (Instant, u64),
    kbps: u32,
}

impl Publisher {
    /// Connects and starts publishing under this stream key. `tls` checks the certificate of
    /// `rtmps` servers.
    ///
    /// # Errors
    /// Says at which step and how the server or the network refused.
    pub async fn connect(
        endpoint: &Endpoint,
        key: &str,
        tls: Arc<ClientConfig>,
        allowed: AddressRule,
    ) -> Result<Self, RtmpError> {
        let io = open(endpoint, tls, allowed).await?;
        let mut session = Session {
            io,
            reader: ChunkReader::default(),
            received: 0,
            window: None,
            acknowledged: 0,
            commands: VecDeque::new(),
        };
        handshake(&mut session.io).await?;
        let mut setup = Vec::new();
        write_message(
            &mut setup,
            CSID_CONTROL,
            MSG_SET_CHUNK_SIZE,
            0,
            0,
            &(OUT_CHUNK as u32).to_be_bytes(),
            DEFAULT_CHUNK,
        );
        let tc_url = endpoint.tc_url();
        let connect = command(
            "connect",
            1.0,
            &[Value::Object(vec![
                ("app".into(), Value::text(&endpoint.app)),
                ("type".into(), Value::text("nonprivate")),
                (
                    "flashVer".into(),
                    Value::text("FMLE/3.0 (compatible; FMSc/1.0)"),
                ),
                ("swfUrl".into(), Value::text(&tc_url)),
                ("tcUrl".into(), Value::text(&tc_url)),
            ])],
        );
        write_message(
            &mut setup,
            CSID_COMMAND,
            MSG_COMMAND_AMF0,
            0,
            0,
            &connect,
            OUT_CHUNK,
        );
        session.send(&setup, Stage::Connect).await?;
        session.answer(1.0, Stage::Connect).await?;

        let mut requests = Vec::new();
        for (name, transaction, args) in [
            ("releaseStream", 2.0, vec![Value::Null, Value::text(key)]),
            ("FCPublish", 3.0, vec![Value::Null, Value::text(key)]),
            ("createStream", 4.0, vec![Value::Null]),
        ] {
            let body = command(name, transaction, &args);
            write_message(
                &mut requests,
                CSID_COMMAND,
                MSG_COMMAND_AMF0,
                0,
                0,
                &body,
                OUT_CHUNK,
            );
        }
        session.send(&requests, Stage::Publish).await?;
        let created = session.answer(4.0, Stage::Publish).await?;
        // The answer holds the new stream's number after the transaction and a null.
        let stream_id = created
            .get(3)
            .and_then(Value::as_number)
            .filter(|id| (1.0..=f64::from(u16::MAX)).contains(id))
            .map_or(1, |id| id as u32);
        let publish = command(
            "publish",
            5.0,
            &[Value::Null, Value::text(key), Value::text("live")],
        );
        let mut message = Vec::new();
        write_message(
            &mut message,
            CSID_COMMAND,
            MSG_COMMAND_AMF0,
            stream_id,
            0,
            &publish,
            OUT_CHUNK,
        );
        session.send(&message, Stage::Publish).await?;
        session.publish_started().await?;

        let Session {
            io,
            reader,
            received,
            window,
            acknowledged,
            ..
        } = session;
        let (read_half, writer) = tokio::io::split(io);
        let (report, incoming) = mpsc::unbounded_channel();
        let reader_task = tokio::spawn(read_server(
            read_half,
            reader,
            Window {
                received,
                size: window,
                acknowledged,
            },
            report,
        ));
        Ok(Self {
            writer,
            incoming,
            reader_task,
            stream_id,
            key: key.to_owned(),
            transaction: 6.0,
            sent: 0,
            meter: (Instant::now(), 0),
            kbps: 0,
        })
    }

    /// Sends one FLV tag as an RTMP message, after answering what the server asked meanwhile.
    ///
    /// # Errors
    /// Fails when the server refused or closed the connection, or the network is stuck.
    pub async fn send(&mut self, tag: &Tag) -> Result<(), RtmpError> {
        let mut out = Vec::with_capacity(tag.data.len() + 64);
        while let Ok(incoming) = self.incoming.try_recv() {
            match incoming {
                Incoming::Ping(time) => {
                    let mut body = USER_PING_RESPONSE.to_be_bytes().to_vec();
                    body.extend_from_slice(&time.to_be_bytes());
                    write_message(
                        &mut out,
                        CSID_CONTROL,
                        MSG_USER_CONTROL,
                        0,
                        0,
                        &body,
                        OUT_CHUNK,
                    );
                }
                Incoming::Ack(bytes) => {
                    write_message(
                        &mut out,
                        CSID_CONTROL,
                        MSG_ACK,
                        0,
                        0,
                        &bytes.to_be_bytes(),
                        OUT_CHUNK,
                    );
                }
                Incoming::Failed(error) => return Err(error),
            }
        }
        let (csid, body) = match tag.kind {
            TAG_SCRIPT => {
                // A data message about the stream goes through `@setDataFrame`, as OBS sends it.
                let mut body = Vec::with_capacity(tag.data.len() + 16);
                amf0::write(&mut body, &Value::text("@setDataFrame"));
                body.extend_from_slice(&tag.data);
                (CSID_DATA, body)
            }
            crate::flv::TAG_AUDIO => (CSID_AUDIO, tag.data.clone()),
            _ => (CSID_VIDEO, tag.data.clone()),
        };
        write_message(
            &mut out,
            csid,
            tag.kind,
            self.stream_id,
            tag.timestamp,
            &body,
            OUT_CHUNK,
        );
        self.write(&out).await
    }

    async fn write(&mut self, bytes: &[u8]) -> Result<(), RtmpError> {
        match tokio::time::timeout(WRITE_TIMEOUT, self.writer.write_all(bytes)).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => return Err(io_error(&error, Stage::Streaming)),
            Err(_) => return Err(RtmpError::Timeout(Stage::Streaming)),
        }
        self.sent += bytes.len() as u64;
        let elapsed = self.meter.0.elapsed();
        if elapsed >= Duration::from_secs(1) {
            let bits = (self.sent - self.meter.1) * 8;
            self.kbps = u32::try_from(bits / elapsed.as_millis().max(1) as u64).unwrap_or(u32::MAX);
            self.meter = (Instant::now(), self.sent);
        }
        Ok(())
    }

    /// Bitrate sent over the last second or so, in kbit/s.
    #[must_use]
    pub fn kbps(&self) -> u32 {
        self.kbps
    }

    /// Ends the broadcast on the platform and closes the connection.
    pub async fn finish(mut self) {
        let mut out = Vec::new();
        let unpublish = command(
            "FCUnpublish",
            self.transaction,
            &[Value::Null, Value::text(&self.key)],
        );
        write_message(
            &mut out,
            CSID_COMMAND,
            MSG_COMMAND_AMF0,
            0,
            0,
            &unpublish,
            OUT_CHUNK,
        );
        let delete = command(
            "deleteStream",
            self.transaction + 1.0,
            &[Value::Null, Value::Number(f64::from(self.stream_id))],
        );
        write_message(
            &mut out,
            CSID_COMMAND,
            MSG_COMMAND_AMF0,
            0,
            0,
            &delete,
            OUT_CHUNK,
        );
        // The platform ends the broadcast when the connection closes in any case.
        let _ = self.write(&out).await;
        let _ = tokio::time::timeout(STEP_TIMEOUT, self.writer.shutdown()).await;
        self.reader_task.abort();
    }
}

impl Drop for Publisher {
    fn drop(&mut self) {
        self.reader_task.abort();
    }
}

async fn open(
    endpoint: &Endpoint,
    tls: Arc<ClientConfig>,
    allowed: AddressRule,
) -> Result<Box<dyn Io>, RtmpError> {
    let address = (endpoint.host.as_str(), endpoint.port);
    let addresses: Vec<_> =
        match tokio::time::timeout(STEP_TIMEOUT, tokio::net::lookup_host(address)).await {
            Ok(Ok(found)) => found.collect(),
            Ok(Err(_)) | Err(_) => return Err(RtmpError::Resolve(endpoint.host.clone())),
        };
    if addresses.is_empty() {
        return Err(RtmpError::Resolve(endpoint.host.clone()));
    }
    let found: Vec<_> = addresses
        .into_iter()
        .filter(|address| allowed(address.ip()))
        .collect();
    if found.is_empty() {
        return Err(RtmpError::Forbidden);
    }
    let mut last = RtmpError::Connect("no address".into());
    let mut tcp = None;
    for address in found {
        match tokio::time::timeout(STEP_TIMEOUT, TcpStream::connect(address)).await {
            Ok(Ok(stream)) => {
                tcp = Some(stream);
                break;
            }
            Ok(Err(error)) => last = RtmpError::Connect(error.kind().to_string()),
            Err(_) => last = RtmpError::Timeout(Stage::Connect),
        }
    }
    let tcp = tcp.ok_or(last)?;
    // Small messages such as answers to pings must not wait for more data.
    let _ = tcp.set_nodelay(true);
    // What the other side has not confirmed for this long means that the connection died without a
    // word. The system by itself goes on trying for a quarter of an hour.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let _ = rustix::net::sockopt::set_tcp_user_timeout(
        &tcp,
        u32::try_from(WRITE_TIMEOUT.as_millis()).unwrap_or(u32::MAX),
    );
    if !endpoint.tls {
        return Ok(Box::new(tcp));
    }
    let name = ServerName::try_from(endpoint.host.clone()).map_err(|_| RtmpError::BadUrl)?;
    let connector = tokio_rustls::TlsConnector::from(tls);
    match tokio::time::timeout(STEP_TIMEOUT, connector.connect(name, tcp)).await {
        Ok(Ok(stream)) => Ok(Box::new(stream)),
        Ok(Err(error)) => Err(RtmpError::Tls(error.to_string())),
        Err(_) => Err(RtmpError::Timeout(Stage::Connect)),
    }
}

/// The simple handshake: version 3, then each side echoes the other's random block.
async fn handshake(io: &mut Box<dyn Io>) -> Result<(), RtmpError> {
    let run = async {
        let mut hello = vec![3u8];
        hello.extend_from_slice(&[0; 8]);
        hello.extend(noise(HANDSHAKE - 8));
        io.write_all(&hello).await?;
        // The version byte alone first: a server of another protocol answers something else
        // and may close at once.
        let mut version = [0u8; 1];
        io.read_exact(&mut version).await?;
        if version[0] != 3 {
            return Ok(false);
        }
        let mut answer = vec![0u8; HANDSHAKE];
        io.read_exact(&mut answer).await?;
        io.write_all(&answer).await?;
        let mut echo = vec![0u8; HANDSHAKE];
        io.read_exact(&mut echo).await?;
        Ok::<bool, std::io::Error>(true)
    };
    match tokio::time::timeout(STEP_TIMEOUT, run).await {
        Ok(Ok(true)) => Ok(()),
        Ok(Ok(false)) => Err(RtmpError::Handshake),
        Ok(Err(error)) => Err(io_error(&error, Stage::Connect)),
        Err(_) => Err(RtmpError::Timeout(Stage::Connect)),
    }
}

/// Bytes for the handshake's random block. Nothing secret depends on them.
fn noise(count: usize) -> Vec<u8> {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x9e37_79b9, |since| since.as_nanos() as u64);
    let mut state = seed | 1;
    (0..count)
        .map(|_| {
            // xorshift64
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 32) as u8
        })
        .collect()
}

fn io_error(error: &std::io::Error, stage: Stage) -> RtmpError {
    match error.kind() {
        std::io::ErrorKind::UnexpectedEof
        | std::io::ErrorKind::ConnectionReset
        | std::io::ErrorKind::BrokenPipe
        | std::io::ErrorKind::ConnectionAborted => RtmpError::Closed(stage),
        _ => RtmpError::Io(error.kind().to_string()),
    }
}

/// An AMF 0 command: its name, transaction number and arguments.
fn command(name: &str, transaction: f64, args: &[Value]) -> Vec<u8> {
    let mut body = Vec::new();
    amf0::write(&mut body, &Value::text(name));
    amf0::write(&mut body, &Value::Number(transaction));
    for arg in args {
        amf0::write(&mut body, arg);
    }
    body
}

/// The connection while it is being set up, before reading moves to its own task.
struct Session {
    io: Box<dyn Io>,
    reader: ChunkReader,
    received: u64,
    window: Option<u32>,
    acknowledged: u64,
    /// Commands read but not looked at yet: one read often brings several answers.
    commands: VecDeque<Vec<Value>>,
}

impl Session {
    async fn send(&mut self, bytes: &[u8], stage: Stage) -> Result<(), RtmpError> {
        match tokio::time::timeout(STEP_TIMEOUT, self.io.write_all(bytes)).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => Err(io_error(&error, stage)),
            Err(_) => Err(RtmpError::Timeout(stage)),
        }
    }

    /// Reads messages until a command arrives, answering pings and window requests on the way.
    async fn next_command(&mut self, stage: Stage) -> Result<Vec<Value>, RtmpError> {
        let deadline = tokio::time::Instant::now() + STEP_TIMEOUT;
        let mut buffer = vec![0u8; 16 * 1024];
        loop {
            if let Some(values) = self.commands.pop_front() {
                return Ok(values);
            }
            let read = tokio::time::timeout_at(deadline, self.io.read(&mut buffer)).await;
            let count = match read {
                Ok(Ok(0)) => return Err(RtmpError::Closed(stage)),
                Ok(Ok(count)) => count,
                Ok(Err(error)) => return Err(io_error(&error, stage)),
                Err(_) => return Err(RtmpError::Timeout(stage)),
            };
            self.received += count as u64;
            let mut replies = Vec::new();
            for message in self.reader.push(&buffer[..count])? {
                match message.kind {
                    MSG_WINDOW_ACK if message.payload.len() >= 4 => {
                        self.window = Some(u32::from_be_bytes([
                            message.payload[0],
                            message.payload[1],
                            message.payload[2],
                            message.payload[3],
                        ]));
                    }
                    MSG_PEER_BANDWIDTH => write_message(
                        &mut replies,
                        CSID_CONTROL,
                        MSG_WINDOW_ACK,
                        0,
                        0,
                        &WINDOW.to_be_bytes(),
                        OUT_CHUNK,
                    ),
                    MSG_USER_CONTROL => {
                        if let Some(time) = ping_time(&message.payload) {
                            let mut body = USER_PING_RESPONSE.to_be_bytes().to_vec();
                            body.extend_from_slice(&time.to_be_bytes());
                            write_message(
                                &mut replies,
                                CSID_CONTROL,
                                MSG_USER_CONTROL,
                                0,
                                0,
                                &body,
                                OUT_CHUNK,
                            );
                        }
                    }
                    MSG_COMMAND_AMF0 => {
                        self.commands.push_back(amf0::read_all(&message.payload));
                    }
                    _ => {}
                }
            }
            if let Some(size) = self.window
                && self.received - self.acknowledged >= u64::from(size)
            {
                self.acknowledged = self.received;
                write_message(
                    &mut replies,
                    CSID_CONTROL,
                    MSG_ACK,
                    0,
                    0,
                    &(self.received as u32).to_be_bytes(),
                    OUT_CHUNK,
                );
            }
            if !replies.is_empty() {
                self.send(&replies, stage).await?;
            }
        }
    }

    /// Waits for the `_result` of a transaction; `_error` is a refusal.
    async fn answer(&mut self, transaction: f64, stage: Stage) -> Result<Vec<Value>, RtmpError> {
        loop {
            let values = self.next_command(stage).await?;
            let name = values.first().and_then(Value::as_str).unwrap_or_default();
            let id = values.get(1).and_then(Value::as_number);
            match name {
                "_result" if id == Some(transaction) => return Ok(values),
                "_error" if id == Some(transaction) => return Err(refusal(&values, stage)),
                "onStatus" if is_error_status(&values) => return Err(refusal(&values, stage)),
                _ => {}
            }
        }
    }

    /// Waits for `NetStream.Publish.Start`.
    async fn publish_started(&mut self) -> Result<(), RtmpError> {
        loop {
            let values = self.next_command(Stage::Publish).await?;
            let name = values.first().and_then(Value::as_str).unwrap_or_default();
            if name == "_error" || (name == "onStatus" && is_error_status(&values)) {
                return Err(refusal(&values, Stage::Publish));
            }
            if name == "onStatus" && status_code(&values) == Some("NetStream.Publish.Start") {
                return Ok(());
            }
        }
    }
}

/// The status object of a command: the first object after the transaction.
fn status_info(values: &[Value]) -> Option<&Value> {
    values
        .iter()
        .skip(2)
        .find(|value| matches!(value, Value::Object(_)))
}

fn status_code(values: &[Value]) -> Option<&str> {
    status_info(values)?.get("code")?.as_str()
}

fn is_error_status(values: &[Value]) -> bool {
    status_info(values)
        .and_then(|info| info.get("level"))
        .and_then(Value::as_str)
        == Some("error")
}

fn refusal(values: &[Value], stage: Stage) -> RtmpError {
    let info = status_info(values);
    let text = |name: &str| {
        info.and_then(|info| info.get(name))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .chars()
            .take(200)
            .collect::<String>()
    };
    RtmpError::Refused {
        stage,
        code: text("code"),
        description: text("description"),
    }
}

fn ping_time(payload: &[u8]) -> Option<u32> {
    let event = u16::from_be_bytes([*payload.first()?, *payload.get(1)?]);
    if event != USER_PING_REQUEST {
        return None;
    }
    Some(u32::from_be_bytes(payload.get(2..6)?.try_into().ok()?))
}

/// Reads the server's messages while the broadcast is sent, and reports what needs an answer
/// or ends the broadcast.
async fn read_server(
    mut read_half: ReadHalf<Box<dyn Io>>,
    mut reader: ChunkReader,
    mut window: Window,
    report: mpsc::UnboundedSender<Incoming>,
) {
    let mut buffer = vec![0u8; 16 * 1024];
    loop {
        let count = match read_half.read(&mut buffer).await {
            Ok(0) => {
                let _ = report.send(Incoming::Failed(RtmpError::Closed(Stage::Streaming)));
                return;
            }
            Ok(count) => count,
            Err(error) => {
                let _ = report.send(Incoming::Failed(io_error(&error, Stage::Streaming)));
                return;
            }
        };
        if let Some(bytes) = window.count(count) {
            let _ = report.send(Incoming::Ack(bytes));
        }
        let messages = match reader.push(&buffer[..count]) {
            Ok(messages) => messages,
            Err(error) => {
                let _ = report.send(Incoming::Failed(error));
                return;
            }
        };
        for message in messages {
            match message.kind {
                MSG_WINDOW_ACK if message.payload.len() >= 4 => {
                    window.size = Some(u32::from_be_bytes([
                        message.payload[0],
                        message.payload[1],
                        message.payload[2],
                        message.payload[3],
                    ]));
                }
                MSG_USER_CONTROL => {
                    if let Some(time) = ping_time(&message.payload) {
                        let _ = report.send(Incoming::Ping(time));
                    }
                }
                MSG_COMMAND_AMF0 | MSG_DATA_AMF0 => {
                    let values = amf0::read_all(&message.payload);
                    let name = values.first().and_then(Value::as_str).unwrap_or_default();
                    if (name == "onStatus" && is_error_status(&values)) || name == "close" {
                        let _ = report.send(Incoming::Failed(refusal(&values, Stage::Streaming)));
                        return;
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_of_twitch_and_youtube_are_read_and_others_refused() {
        let twitch = Endpoint::parse("rtmps://euc10.contribute.live-video.net/app").unwrap();
        assert_eq!(twitch.port, 443);
        assert!(twitch.tls);
        assert_eq!(twitch.app, "app");
        assert_eq!(
            twitch.tc_url(),
            "rtmps://euc10.contribute.live-video.net/app"
        );
        let youtube = Endpoint::parse("rtmps://a.rtmps.youtube.com:443/live2/").unwrap();
        assert_eq!(youtube.app, "live2");
        assert_eq!(youtube.tc_url(), "rtmps://a.rtmps.youtube.com/live2");
        let local = Endpoint::parse("rtmp://127.0.0.1:19350/live").unwrap();
        assert_eq!((local.port, local.tls), (19350, false));
        assert_eq!(local.tc_url(), "rtmp://127.0.0.1:19350/live");
        for bad in [
            "https://example.com/app",
            "rtmp://example.com",
            "rtmp://exa mple.com/app",
            "rtmp://user@example.com/app",
            "rtmp://example.com:0/app",
            "rtmp://example.com/app?x=1",
            "rtmp:///app",
        ] {
            assert_eq!(Endpoint::parse(bad), Err(RtmpError::BadUrl), "{bad}");
        }
    }

    #[test]
    fn refusals_carry_the_servers_words() {
        let values = vec![
            Value::text("onStatus"),
            Value::Number(0.0),
            Value::Null,
            Value::Object(vec![
                ("level".into(), Value::text("error")),
                ("code".into(), Value::text("NetStream.Publish.BadName")),
                ("description".into(), Value::text("Stream key is invalid")),
            ]),
        ];
        assert!(is_error_status(&values));
        assert_eq!(
            refusal(&values, Stage::Publish),
            RtmpError::Refused {
                stage: Stage::Publish,
                code: "NetStream.Publish.BadName".into(),
                description: "Stream key is invalid".into(),
            }
        );
    }

    #[test]
    fn pings_are_recognised() {
        assert_eq!(ping_time(&[0, 6, 0, 0, 1, 2]), Some(258));
        assert_eq!(ping_time(&[0, 0, 0, 0, 0, 1]), None);
        assert_eq!(ping_time(&[0, 6, 0]), None);
    }
}
