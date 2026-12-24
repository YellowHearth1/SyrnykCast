//! RTMP chunks: how messages are cut into pieces on the wire and put together again (Adobe
//! «RTMP Specification 1.0», section 5.3). The server may use any of the four header forms, change
//! its chunk size and abort a message; this side always writes full headers.

use super::{MSG_ABORT, MSG_SET_CHUNK_SIZE, RtmpError};
use std::collections::HashMap;

/// Messages from the server larger than this are refused.
const MAX_INCOMING: usize = 256 * 1024;
/// Chunk size the server uses until it says otherwise.
pub(super) const DEFAULT_CHUNK: usize = 128;

/// Appends one message cut into chunks: a full header first, then continuation headers. Chunk
/// stream ids here are below 64, so the basic header is one byte.
pub(super) fn write_message(
    out: &mut Vec<u8>,
    csid: u32,
    kind: u8,
    stream: u32,
    timestamp: u32,
    payload: &[u8],
    chunk: usize,
) {
    let csid = (csid & 0x3f) as u8;
    let extended = timestamp >= 0x00ff_ffff;
    out.push(csid);
    let short = if extended { 0x00ff_ffff } else { timestamp };
    out.extend_from_slice(&short.to_be_bytes()[1..]);
    let length = u32::try_from(payload.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&length.to_be_bytes()[1..]);
    out.push(kind);
    out.extend_from_slice(&stream.to_le_bytes());
    if extended {
        out.extend_from_slice(&timestamp.to_be_bytes());
    }
    let mut pieces = payload.chunks(chunk.max(1));
    if let Some(first) = pieces.next() {
        out.extend_from_slice(first);
    }
    for piece in pieces {
        out.push(0xc0 | csid);
        if extended {
            out.extend_from_slice(&timestamp.to_be_bytes());
        }
        out.extend_from_slice(piece);
    }
}

/// One whole message from the other side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Message {
    pub(super) kind: u8,
    pub(super) payload: Vec<u8>,
    /// Milliseconds, as the sender counts them.
    pub(super) timestamp: u32,
}

/// What a chunk stream remembers for headers that leave fields out.
#[derive(Default, Clone)]
struct ChunkStream {
    timestamp: u32,
    delta: u32,
    length: usize,
    kind: u8,
    extended: bool,
    partial: Vec<u8>,
}

/// Reassembles the other side's messages from chunks of any of the four header forms.
///
/// Work stays in proportion to the bytes received, whatever the chunk size: each chunk is added to
/// its message where it lies, and the bytes read are dropped once per push. Before this, every
/// chunk copied its whole unfinished message, so one 12 MiB message in 128-byte chunks cost
/// minutes of processor time from anyone who could reach the port.
pub(super) struct ChunkReader {
    buffer: Vec<u8>,
    /// Where the unread bytes of `buffer` start.
    start: usize,
    chunk: usize,
    streams: HashMap<u32, ChunkStream>,
    /// The largest message accepted.
    limit: usize,
    /// Bytes held in unfinished messages of all chunk streams together.
    held: usize,
}

/// Most chunk streams one connection may use; OBS and FFmpeg use a handful.
const MAX_STREAMS: usize = 64;

impl Default for ChunkReader {
    fn default() -> Self {
        Self::with_limit(MAX_INCOMING)
    }
}

impl ChunkReader {
    /// A reader that accepts messages up to `limit` bytes: a broadcaster's keyframes are larger
    /// than anything a platform answers. Unfinished messages together may hold twice that.
    pub(super) fn with_limit(limit: usize) -> Self {
        Self {
            buffer: Vec::new(),
            start: 0,
            chunk: DEFAULT_CHUNK,
            streams: HashMap::new(),
            limit,
            held: 0,
        }
    }

    /// Changes the largest message accepted from now on, as when a broadcaster's key was accepted.
    pub(super) fn set_limit(&mut self, limit: usize) {
        self.limit = limit;
    }

    /// Adds bytes and returns the messages completed by them.
    pub(super) fn push(&mut self, bytes: &[u8]) -> Result<Vec<Message>, RtmpError> {
        self.buffer.extend_from_slice(bytes);
        let mut messages = Vec::new();
        let result = loop {
            match self.next_chunk() {
                Ok(Some(Some(message))) => {
                    if message.kind == MSG_SET_CHUNK_SIZE && message.payload.len() >= 4 {
                        let size = u32::from_be_bytes([
                            message.payload[0] & 0x7f,
                            message.payload[1],
                            message.payload[2],
                            message.payload[3],
                        ]);
                        self.chunk = (size as usize).clamp(1, self.limit);
                    } else if message.kind == MSG_ABORT && message.payload.len() >= 4 {
                        let csid = u32::from_be_bytes([
                            message.payload[0],
                            message.payload[1],
                            message.payload[2],
                            message.payload[3],
                        ]);
                        if let Some(stream) = self.streams.get_mut(&csid) {
                            self.held -= stream.partial.len();
                            stream.partial = Vec::new();
                        }
                    }
                    messages.push(message);
                }
                Ok(Some(None)) => {}
                Ok(None) => break Ok(messages),
                Err(error) => break Err(error),
            }
        };
        self.buffer.drain(..self.start);
        self.start = 0;
        result
    }

    /// Reads one chunk: `None` when more bytes are needed, `Some(None)` for a chunk that did not
    /// finish a message. Nothing changes until the whole chunk is there.
    fn next_chunk(&mut self) -> Result<Option<Option<Message>>, RtmpError> {
        let data = &self.buffer[self.start..];
        let Some(&first) = data.first() else {
            return Ok(None);
        };
        let format = first >> 6;
        let (csid, mut at) = match first & 0x3f {
            0 => match data.get(1) {
                Some(&byte) => (64 + u32::from(byte), 2),
                None => return Ok(None),
            },
            1 => match (data.get(1), data.get(2)) {
                (Some(&low), Some(&high)) => (64 + u32::from(low) + 256 * u32::from(high), 3),
                _ => return Ok(None),
            },
            id => (u32::from(id), 1),
        };
        let header = [11, 7, 3, 0][usize::from(format)];
        if data.len() < at + header {
            return Ok(None);
        }
        let known = self.streams.get(&csid);
        if known.is_none() && self.streams.len() >= MAX_STREAMS {
            return Err(RtmpError::Io("too many RTMP chunk streams".into()));
        }
        let field = |offset: usize| {
            u32::from(data[at + offset]) << 16
                | u32::from(data[at + offset + 1]) << 8
                | u32::from(data[at + offset + 2])
        };
        let time_field = (format <= 2).then(|| field(0));
        let (length, kind) = if format <= 1 {
            (field(3) as usize, data[at + 6])
        } else {
            known.map_or((0, 0), |stream| (stream.length, stream.kind))
        };
        if length > self.limit {
            return Err(RtmpError::Io("oversized RTMP message".into()));
        }
        at += header;
        // Forms 0 to 2 always begin a new message; a broken earlier one is dropped.
        let have = if format <= 2 {
            0
        } else {
            known.map_or(0, |stream| stream.partial.len())
        };
        let extended = match time_field {
            Some(value) => value == 0x00ff_ffff,
            None => known.is_some_and(|stream| stream.extended),
        };
        let mut time = time_field.unwrap_or_else(|| known.map_or(0, |stream| stream.delta));
        if extended {
            if data.len() < at + 4 {
                return Ok(None);
            }
            time = u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
            at += 4;
        }
        let take = length.saturating_sub(have).min(self.chunk);
        if data.len() < at + take {
            return Ok(None);
        }
        let dropped = known.map_or(0, |stream| stream.partial.len()) - have;
        if self.held - dropped + take > self.limit.saturating_mul(2) {
            return Err(RtmpError::Io("too much unfinished RTMP data".into()));
        }

        // The whole chunk is here: now the stream changes.
        let body = at..at + take;
        let stream = self.streams.entry(csid).or_default();
        stream.length = length;
        stream.kind = kind;
        if format <= 2 {
            stream.partial.clear();
        }
        if stream.partial.is_empty() {
            match format {
                0 => {
                    stream.timestamp = time;
                    stream.delta = 0;
                }
                1 | 2 => {
                    stream.delta = time;
                    stream.timestamp = stream.timestamp.wrapping_add(time);
                }
                _ => stream.timestamp = stream.timestamp.wrapping_add(stream.delta),
            }
        }
        stream.extended = extended;
        stream
            .partial
            .extend_from_slice(&self.buffer[self.start + body.start..self.start + body.end]);
        self.held = self.held - dropped + take;
        self.start += body.end;
        if stream.partial.len() < stream.length {
            return Ok(Some(None));
        }
        self.held -= stream.partial.len();
        Ok(Some(Some(Message {
            kind: stream.kind,
            payload: std::mem::take(&mut stream.partial),
            timestamp: stream.timestamp,
        })))
    }
}

/// Bytes received and the acknowledgement window the server asked for.
pub(super) struct Window {
    pub(super) received: u64,
    pub(super) size: Option<u32>,
    pub(super) acknowledged: u64,
}

impl Window {
    /// Counts received bytes; returns the count to acknowledge when a window is full.
    pub(super) fn count(&mut self, bytes: usize) -> Option<u32> {
        self.received += bytes as u64;
        let size = u64::from(self.size?);
        (self.received - self.acknowledged >= size).then(|| {
            self.acknowledged = self.received;
            // The sequence number wraps at 32 bits.
            self.received as u32
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rtmp::{CSID_COMMAND, CSID_CONTROL, CSID_VIDEO, MSG_COMMAND_AMF0};

    #[test]
    fn messages_written_in_chunks_are_read_back_whole() {
        for (timestamp, size, chunk) in [
            (0, 10, 128),
            (1_000, 128, 128),
            (2_000, 129, 128),
            (0x00ff_fffe, 5_000, 128),
            // Past four hours and a half the timestamp needs four more bytes, also in every
            // continuation chunk.
            (0x0100_0000, 5_000, 128),
            (0x00ff_ffff, 300, 64),
        ] {
            let payload: Vec<u8> = (0..size).map(|value| value as u8).collect();
            let mut out = Vec::new();
            write_message(&mut out, CSID_VIDEO, 9, 1, timestamp, &payload, chunk);
            let mut reader = ChunkReader {
                chunk,
                ..ChunkReader::default()
            };
            let mut messages = Vec::new();
            for byte in &out {
                messages.extend(reader.push(std::slice::from_ref(byte)).unwrap());
            }
            assert_eq!(messages.len(), 1, "{timestamp} {size}");
            assert_eq!(messages[0].kind, 9);
            assert_eq!(messages[0].payload, payload);
            assert_eq!(reader.streams[&CSID_VIDEO].timestamp, timestamp);
            assert!(reader.buffer.is_empty());
        }
    }

    #[test]
    fn short_headers_reuse_what_the_stream_said_before() {
        // A full header, then a type 1 header (new length, delta 10), a type 2 (delta 5) and a
        // type 3 (the same delta again), as servers compress their messages.
        let mut data = vec![0x03, 0, 0, 100, 0, 0, 2, 20, 1, 0, 0, 0, b'a', b'b'];
        data.extend_from_slice(&[0x43, 0, 0, 10, 0, 0, 1, 20, b'c']);
        data.extend_from_slice(&[0x83, 0, 0, 5, b'd']);
        data.extend_from_slice(&[0xc3, b'e']);
        let mut reader = ChunkReader::default();
        let messages = reader.push(&data).unwrap();
        let payloads: Vec<&[u8]> = messages.iter().map(|m| m.payload.as_slice()).collect();
        assert_eq!(payloads, [b"ab".as_slice(), b"c", b"d", b"e"]);
        assert_eq!(reader.streams[&3].timestamp, 120);
    }

    #[test]
    fn the_server_may_change_its_chunk_size_and_use_long_stream_ids() {
        let mut data = Vec::new();
        write_message(
            &mut data,
            CSID_CONTROL,
            MSG_SET_CHUNK_SIZE,
            0,
            0,
            &4096u32.to_be_bytes(),
            128,
        );
        let big: Vec<u8> = vec![7; 3_000];
        write_message(&mut data, CSID_COMMAND, MSG_COMMAND_AMF0, 0, 0, &big, 4096);
        // Chunk stream 70 in the two-byte form.
        data.extend_from_slice(&[0x00, 6, 0, 0, 0, 0, 0, 1, 20, 0, 0, 0, 0, b'z']);
        let mut reader = ChunkReader::default();
        let messages = reader.push(&data).unwrap();
        assert_eq!(messages.len(), 3);
        assert_eq!(messages[1].payload, big);
        assert_eq!(messages[2].payload, b"z");
        assert!(reader.streams.contains_key(&70));
    }

    #[test]
    fn oversized_messages_from_the_server_are_refused() {
        let data = [0x03, 0, 0, 0, 0x7f, 0xff, 0xff, 20, 0, 0, 0, 0];
        assert!(ChunkReader::default().push(&data).is_err());
    }

    #[test]
    fn acknowledgements_come_once_per_window() {
        let mut window = Window {
            received: 0,
            size: Some(1_000),
            acknowledged: 0,
        };
        assert_eq!(window.count(600), None);
        assert_eq!(window.count(600), Some(1_200));
        assert_eq!(window.count(900), None);
        assert_eq!(window.count(100), Some(2_200));
    }

    #[test]
    fn a_large_message_in_small_chunks_costs_little() {
        // Before, each 128-byte chunk copied the whole unfinished message: 2 MiB took about two
        // seconds of a fast processor and 12 MiB more than a minute.
        let payload: Vec<u8> = (0..2 * 1024 * 1024_u32).map(|i| i as u8).collect();
        let mut wire = Vec::new();
        write_message(&mut wire, 6, 9, 1, 0, &payload, DEFAULT_CHUNK);
        let mut reader = ChunkReader::with_limit(12 * 1024 * 1024);
        let started = std::time::Instant::now();
        let mut messages = Vec::new();
        for piece in wire.chunks(64 * 1024) {
            messages.extend(reader.push(piece).unwrap());
        }
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].payload, payload);
        assert_eq!(reader.held, 0);
        assert!(reader.buffer.is_empty());
    }

    /// The first chunk of a message of `length` bytes on chunk stream `csid` (64 to 319).
    fn first_chunk(csid: u32, length: u32, body: usize) -> Vec<u8> {
        let mut chunk = vec![0, u8::try_from(csid - 64).unwrap(), 0, 0, 0];
        chunk.extend_from_slice(&length.to_be_bytes()[1..]);
        chunk.push(9);
        chunk.extend_from_slice(&1_u32.to_le_bytes());
        chunk.extend(std::iter::repeat_n(0, body));
        chunk
    }

    #[test]
    fn unfinished_messages_and_chunk_streams_are_limited() {
        // Many chunk streams, each with the start of a message that never ends.
        let mut reader = ChunkReader::with_limit(1024 * 1024);
        let wire: Vec<u8> = (64..64 + u32::try_from(MAX_STREAMS).unwrap() + 1)
            .flat_map(|csid| first_chunk(csid, 1000, DEFAULT_CHUNK))
            .collect();
        let error = reader.push(&wire).unwrap_err();
        assert!(error.to_string().contains("chunk streams"), "{error}");

        // Unfinished messages together may hold twice the largest message.
        let mut reader = ChunkReader::with_limit(1024);
        reader.chunk = 600;
        let wire: Vec<u8> = (64..70)
            .flat_map(|csid| first_chunk(csid, 1000, 600))
            .collect();
        let error = reader.push(&wire).unwrap_err();
        assert!(error.to_string().contains("unfinished"), "{error}");
    }
}
