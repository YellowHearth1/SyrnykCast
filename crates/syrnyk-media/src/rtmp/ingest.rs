//! Receiving a broadcast over RTMP, for OBS set up the old way and other programs that cannot
//! send WHIP (ROADMAP «Прийом RTMP для старих налаштувань»).
//!
//! The broadcaster connects, sends `connect`, `releaseStream`, `FCPublish`, `createStream` and
//! `publish` with the stream key as the stream's name, then FLV tags as audio and video messages.
//! The key is checked before any media is accepted; a wrong key gets `NetStream.Publish.BadName`
//! and the connection ends. Everything that arrives is untrusted: messages have a size limit,
//! each step a time limit, and AMF nesting a depth limit (`amf0`).

use super::chunk::{ChunkReader, Message, write_message};
use super::{
    CSID_COMMAND, CSID_CONTROL, HANDSHAKE, MSG_ACK, MSG_COMMAND_AMF0, MSG_DATA_AMF0,
    MSG_PEER_BANDWIDTH, MSG_SET_CHUNK_SIZE, MSG_USER_CONTROL, MSG_WINDOW_ACK, OUT_CHUNK, RtmpError,
    STEP_TIMEOUT, Stage, WINDOW, command, noise,
};
use crate::amf0::{self, Value};
use crate::flv::{TAG_AUDIO, TAG_VIDEO};
use std::collections::VecDeque;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// AMF 3 command, which some programs send: one zero byte, then AMF 0.
const MSG_COMMAND_AMF3: u8 = 17;
/// A keyframe of 8K at 100 Mbit/s stays below this.
const MAX_MESSAGE: usize = 12 * 1024 * 1024;
/// Until the key is accepted only commands come, and they are small: someone without the key can
/// make the server hold little.
const MAX_COMMAND: usize = 64 * 1024;
/// How long the broadcaster may stay silent once streaming before the connection counts as lost.
const SILENCE: std::time::Duration = std::time::Duration::from_secs(20);
/// User control event: the stream begins.
const STREAM_BEGIN: u16 = 0;
/// The stream id this side gives in `createStream`.
const STREAM_ID: u32 = 1;

/// One piece of media from the broadcaster, as an FLV tag body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Media {
    /// An audio tag: one byte of sound format, then (for AAC) the packet type and data.
    Audio {
        /// Milliseconds since the start.
        timestamp: u32,
        /// The tag body.
        data: Vec<u8>,
    },
    /// A video tag: frame type and codec, then (for H.264) the packet type, offset and data.
    Video {
        /// Milliseconds since the start.
        timestamp: u32,
        /// The tag body.
        data: Vec<u8>,
    },
}

/// A broadcaster whose key was accepted.
pub struct Ingest<S> {
    io: S,
    reader: ChunkReader,
    pending: VecDeque<Message>,
    received: u64,
    acknowledged: u64,
    finished: bool,
    /// The stream's name without the key, for the logs: the part after the key's `?`, if any.
    pub app: String,
}

/// Answers the handshake and the commands, and checks the stream key with `accepts`.
///
/// # Errors
/// Fails when the other side does not speak RTMP, stops answering, or sends a wrong key; for a
/// wrong key the broadcaster has already been told `NetStream.Publish.BadName`.
pub async fn accept<S, F>(mut io: S, accepts: F) -> Result<Ingest<S>, RtmpError>
where
    S: AsyncRead + AsyncWrite + Unpin,
    F: Fn(&str) -> bool,
{
    step(handshake(&mut io), Stage::Connect).await??;
    let mut session = Ingest {
        io,
        reader: ChunkReader::with_limit(MAX_COMMAND),
        pending: VecDeque::new(),
        received: 0,
        acknowledged: 0,
        finished: false,
        app: String::new(),
    };
    loop {
        let values = step(session.next_command(), Stage::Connect).await??;
        let name = values
            .first()
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let transaction = values.get(1).and_then(Value::as_number).unwrap_or(0.0);
        match name.as_str() {
            "connect" => {
                session.app = values
                    .get(2)
                    .and_then(|object| object.get("app"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .chars()
                    .take(64)
                    .collect();
                let mut out = Vec::new();
                write_message(
                    &mut out,
                    CSID_CONTROL,
                    MSG_WINDOW_ACK,
                    0,
                    0,
                    &WINDOW.to_be_bytes(),
                    OUT_CHUNK,
                );
                let mut bandwidth = WINDOW.to_be_bytes().to_vec();
                bandwidth.push(2);
                write_message(
                    &mut out,
                    CSID_CONTROL,
                    MSG_PEER_BANDWIDTH,
                    0,
                    0,
                    &bandwidth,
                    128,
                );
                write_message(
                    &mut out,
                    CSID_CONTROL,
                    MSG_SET_CHUNK_SIZE,
                    0,
                    0,
                    &u32::try_from(OUT_CHUNK).unwrap_or(4096).to_be_bytes(),
                    128,
                );
                let answer = command(
                    "_result",
                    transaction,
                    &[
                        Value::Object(vec![
                            ("fmsVer".into(), Value::text("FMS/3,5,7,7009")),
                            ("capabilities".into(), Value::Number(31.0)),
                        ]),
                        status("status", "NetConnection.Connect.Success", "Connected."),
                    ],
                );
                write_message(
                    &mut out,
                    CSID_COMMAND,
                    MSG_COMMAND_AMF0,
                    0,
                    0,
                    &answer,
                    OUT_CHUNK,
                );
                session.send(&out).await?;
            }
            "createStream" => {
                let answer = command(
                    "_result",
                    transaction,
                    &[Value::Null, Value::Number(f64::from(STREAM_ID))],
                );
                let mut out = Vec::new();
                write_message(
                    &mut out,
                    CSID_COMMAND,
                    MSG_COMMAND_AMF0,
                    0,
                    0,
                    &answer,
                    OUT_CHUNK,
                );
                session.send(&out).await?;
            }
            "publish" => {
                let named = values.get(3).and_then(Value::as_str).unwrap_or_default();
                // OBS and FFmpeg may add «?…» after the key; the key is what comes before.
                let key = named.split('?').next().unwrap_or_default();
                let mut out = Vec::new();
                if key.is_empty() || !accepts(key) {
                    let refusal = command(
                        "onStatus",
                        0.0,
                        &[
                            Value::Null,
                            status("error", "NetStream.Publish.BadName", "Wrong stream key."),
                        ],
                    );
                    write_message(
                        &mut out,
                        CSID_COMMAND,
                        MSG_COMMAND_AMF0,
                        STREAM_ID,
                        0,
                        &refusal,
                        OUT_CHUNK,
                    );
                    let _ = session.send(&out).await;
                    return Err(RtmpError::Refused {
                        stage: Stage::Publish,
                        code: "NetStream.Publish.BadName".into(),
                        description: "wrong stream key".into(),
                    });
                }
                let mut begin = STREAM_BEGIN.to_be_bytes().to_vec();
                begin.extend_from_slice(&STREAM_ID.to_be_bytes());
                write_message(
                    &mut out,
                    CSID_CONTROL,
                    MSG_USER_CONTROL,
                    0,
                    0,
                    &begin,
                    OUT_CHUNK,
                );
                let started = command(
                    "onStatus",
                    0.0,
                    &[
                        Value::Null,
                        status("status", "NetStream.Publish.Start", "Publishing."),
                    ],
                );
                write_message(
                    &mut out,
                    CSID_COMMAND,
                    MSG_COMMAND_AMF0,
                    STREAM_ID,
                    0,
                    &started,
                    OUT_CHUNK,
                );
                session.send(&out).await?;
                session.reader.set_limit(MAX_MESSAGE);
                return Ok(session);
            }
            // `releaseStream`, `FCPublish` and the like need no answer to go on; one keeps
            // programs that wait for it happy.
            _ if transaction > 0.0 => {
                let answer = command("_result", transaction, &[Value::Null, Value::Undefined]);
                let mut out = Vec::new();
                write_message(
                    &mut out,
                    CSID_COMMAND,
                    MSG_COMMAND_AMF0,
                    0,
                    0,
                    &answer,
                    OUT_CHUNK,
                );
                session.send(&out).await?;
            }
            _ => {}
        }
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> Ingest<S> {
    /// The next audio or video tag; `None` once the broadcaster ends the stream or closes.
    ///
    /// # Errors
    /// Fails when the connection breaks, stays silent too long or sends a broken message.
    pub async fn next(&mut self) -> Result<Option<Media>, RtmpError> {
        loop {
            while let Some(message) = self.pending.pop_front() {
                match message.kind {
                    TAG_AUDIO => {
                        return Ok(Some(Media::Audio {
                            timestamp: message.timestamp,
                            data: message.payload,
                        }));
                    }
                    TAG_VIDEO => {
                        return Ok(Some(Media::Video {
                            timestamp: message.timestamp,
                            data: message.payload,
                        }));
                    }
                    MSG_COMMAND_AMF0 | MSG_COMMAND_AMF3 => {
                        let values = command_values(&message);
                        let name = values.first().and_then(Value::as_str).unwrap_or_default();
                        if matches!(name, "deleteStream" | "FCUnpublish" | "closeStream") {
                            self.finished = true;
                            return Ok(None);
                        }
                    }
                    // `@setDataFrame` with the stream's description: nothing here needs it.
                    MSG_DATA_AMF0 => {}
                    _ => {}
                }
            }
            match tokio::time::timeout(SILENCE, self.read_more()).await {
                Ok(Ok(true)) => {}
                Ok(Ok(false)) => return Ok(None),
                Ok(Err(error)) => return Err(error),
                Err(_) => return Err(RtmpError::Timeout(Stage::Streaming)),
            }
        }
    }

    /// The streamer pressed «Stop»: the program said the broadcast is over. A connection that
    /// only broke says nothing.
    pub const fn finished(&self) -> bool {
        self.finished
    }

    /// Reads from the network into `pending`; `false` once the other side closed.
    async fn read_more(&mut self) -> Result<bool, RtmpError> {
        let mut buffer = vec![0_u8; 64 * 1024];
        let count = self
            .io
            .read(&mut buffer)
            .await
            .map_err(|error| RtmpError::Io(error.kind().to_string()))?;
        if count == 0 {
            return Ok(false);
        }
        self.received += count as u64;
        // The acknowledgement this side owes for the window it announced.
        if self.received - self.acknowledged >= u64::from(WINDOW) {
            self.acknowledged = self.received;
            let mut out = Vec::new();
            write_message(
                &mut out,
                CSID_CONTROL,
                MSG_ACK,
                0,
                0,
                &(self.received as u32).to_be_bytes(),
                OUT_CHUNK,
            );
            self.send(&out).await?;
        }
        self.pending.extend(self.reader.push(&buffer[..count])?);
        Ok(true)
    }

    async fn next_command(&mut self) -> Result<Vec<Value>, RtmpError> {
        loop {
            while let Some(message) = self.pending.pop_front() {
                if matches!(message.kind, MSG_COMMAND_AMF0 | MSG_COMMAND_AMF3) {
                    return Ok(command_values(&message));
                }
            }
            if !self.read_more().await? {
                return Err(RtmpError::Closed(Stage::Connect));
            }
        }
    }

    async fn send(&mut self, bytes: &[u8]) -> Result<(), RtmpError> {
        step(self.io.write_all(bytes), Stage::Connect)
            .await?
            .map_err(|error| RtmpError::Io(error.kind().to_string()))
    }
}

/// The values of a command message, AMF 0 or AMF 3 with its leading zero.
fn command_values(message: &Message) -> Vec<Value> {
    let body = if message.kind == MSG_COMMAND_AMF3 {
        message.payload.get(1..).unwrap_or_default()
    } else {
        &message.payload
    };
    amf0::read_all(body)
}

/// A status object of `onStatus` and `_result`.
fn status(level: &str, code: &str, description: &str) -> Value {
    Value::Object(vec![
        ("level".into(), Value::text(level)),
        ("code".into(), Value::text(code)),
        ("description".into(), Value::text(description)),
    ])
}

/// The server's half of the plain handshake: S0 and S1 after C0, S2 echoing C1, then C2.
async fn handshake<S: AsyncRead + AsyncWrite + Unpin>(io: &mut S) -> Result<(), RtmpError> {
    let mut version = [0_u8; 1];
    io.read_exact(&mut version)
        .await
        .map_err(|_| RtmpError::Handshake)?;
    if version[0] != 3 {
        return Err(RtmpError::Handshake);
    }
    let mut hello = vec![0_u8; HANDSHAKE];
    io.read_exact(&mut hello)
        .await
        .map_err(|_| RtmpError::Handshake)?;
    let mut answer = vec![3_u8];
    answer.extend_from_slice(&[0; 8]);
    answer.extend(noise(HANDSHAKE - 8));
    answer.extend_from_slice(&hello);
    io.write_all(&answer)
        .await
        .map_err(|error| RtmpError::Io(error.kind().to_string()))?;
    let mut echo = vec![0_u8; HANDSHAKE];
    io.read_exact(&mut echo)
        .await
        .map_err(|_| RtmpError::Handshake)?;
    Ok(())
}

/// One step within the time limit.
async fn step<T, E>(
    future: impl std::future::Future<Output = Result<T, E>>,
    stage: Stage,
) -> Result<Result<T, E>, RtmpError> {
    tokio::time::timeout(STEP_TIMEOUT, future)
        .await
        .map_err(|_| RtmpError::Timeout(stage))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncWriteExt, duplex};

    /// A small, repeatable source of noise.
    struct Noise(u64);

    impl Noise {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn bytes(&mut self, most: usize) -> Vec<u8> {
            let count = usize::try_from(self.next() % (most as u64 + 1)).unwrap_or(0);
            (0..count).map(|_| self.next().to_le_bytes()[0]).collect()
        }
    }

    fn handshake_bytes() -> Vec<u8> {
        let mut bytes = vec![3_u8];
        bytes.extend(vec![0_u8; HANDSHAKE * 2]);
        bytes
    }

    fn commands_up_to_publish(key: &str) -> Vec<u8> {
        let mut out = Vec::new();
        let connect = command(
            "connect",
            1.0,
            &[Value::Object(vec![("app".into(), Value::text("live"))])],
        );
        write_message(
            &mut out,
            CSID_COMMAND,
            MSG_COMMAND_AMF0,
            0,
            0,
            &connect,
            128,
        );
        let create = command("createStream", 2.0, &[Value::Null]);
        write_message(&mut out, CSID_COMMAND, MSG_COMMAND_AMF0, 0, 0, &create, 128);
        let publish = command(
            "publish",
            3.0,
            &[Value::Null, Value::text(key), Value::text("live")],
        );
        write_message(
            &mut out,
            CSID_COMMAND,
            MSG_COMMAND_AMF0,
            1,
            0,
            &publish,
            128,
        );
        out
    }

    /// Whatever a stranger sends, before the key or after it, the server ends the connection
    /// cleanly: no panic, no endless wait, no memory past the message limit.
    #[tokio::test]
    async fn strangers_bytes_never_break_the_server() {
        for seed in 1..=200_u64 {
            let mut noise = Noise(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let after_key = seed.is_multiple_of(2);
            let (server, mut client) = duplex(1 << 20);
            let mut first = handshake_bytes();
            if after_key {
                first.extend(commands_up_to_publish("sekret"));
            }
            let noisy: Vec<u8> = (0..8).flat_map(|_| noise.bytes(3_000)).collect();
            tokio::spawn(async move {
                client.write_all(&first).await.unwrap();
                // The valid part arrives first, as from a real broadcaster that then goes wrong.
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                let _ = client.write_all(&noisy).await;
            });
            let run = async {
                match accept(server, |key| key == "sekret").await {
                    Ok(mut session) => {
                        while let Ok(Some(_)) = session.next().await {}
                        true
                    }
                    Err(_) => false,
                }
            };
            let accepted = tokio::time::timeout(std::time::Duration::from_secs(5), run)
                .await
                .unwrap_or_else(|_| panic!("seed {seed}: the server kept waiting"));
            if after_key {
                assert!(accepted, "seed {seed}: the right key was refused");
            }
        }
    }

    #[tokio::test]
    async fn before_the_key_a_large_message_is_refused_at_once() {
        let (server, mut client) = duplex(1 << 20);
        let mut first = handshake_bytes();
        // A message header that announces 1 MiB on the command stream.
        let mut big = Vec::new();
        super::write_message(
            &mut big,
            3,
            MSG_COMMAND_AMF0,
            0,
            0,
            &vec![0; 1024 * 1024],
            128,
        );
        first.extend_from_slice(&big[..12 + 128]);
        tokio::spawn(async move {
            let _ = client.write_all(&first).await;
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        });
        let refused =
            tokio::time::timeout(std::time::Duration::from_secs(2), accept(server, |_| true))
                .await
                .expect("the server waited for the rest of the message");
        let Err(error) = refused else {
            panic!("a stranger's large message got through");
        };
        assert!(error.to_string().contains("oversized"), "{error}");
    }
}
