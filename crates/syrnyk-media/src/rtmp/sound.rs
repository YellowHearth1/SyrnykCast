//! The sound of a broadcast received over RTMP: OBS sends AAC, browsers over WebRTC play Opus.
//! FFmpeg turns one into the other; this file speaks its two plain formats, ADTS going in and
//! Ogg coming out (RFC 3533, RFC 7845), and reads how long each Opus packet lasts (RFC 6716).

use std::process::Stdio;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// Opus counts time in 48 kHz samples whatever the sound's own rate.
pub const OPUS_RATE: u32 = 48_000;
/// The longest AAC frame ADTS can describe, header included.
const MAX_ADTS: usize = 8_191;
/// An Ogg page header without its segment table.
const PAGE_HEADER: usize = 27;

/// What an `AudioSpecificConfig` says, as much as ADTS needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AacConfig {
    /// Object type for ADTS: 1 Main, 2 LC, 3 SSR, 4 LTP.
    pub profile: u8,
    /// Index of the sample rate in the standard table.
    pub rate_index: u8,
    /// Channel configuration, 1 to 7.
    pub channels: u8,
}

impl AacConfig {
    /// Reads the first two bytes of an `AudioSpecificConfig` (ISO/IEC 14496-3, 1.6.2.1).
    #[must_use]
    pub fn parse(config: &[u8]) -> Option<Self> {
        let first = *config.first()?;
        let second = *config.get(1)?;
        let object = first >> 3;
        let rate_index = ((first & 0x07) << 1) | (second >> 7);
        let channels = (second >> 3) & 0x0f;
        // HE-AAC (5) and HE-AAC v2 (29) carry their extension inside an LC stream, which a
        // decoder finds by itself; types above 4 are otherwise not in ADTS.
        let profile = match object {
            1..=4 => object,
            5 | 29 => 2,
            _ => return None,
        };
        (rate_index < 13 && (1..=7).contains(&channels)).then_some(Self {
            profile,
            rate_index,
            channels,
        })
    }

    /// The seven-byte ADTS header (no checksum) for a raw frame of `frame` bytes.
    #[must_use]
    pub fn adts_header(self, frame: usize) -> Option<[u8; 7]> {
        let length = frame.checked_add(7).filter(|length| *length <= MAX_ADTS)?;
        let length = u16::try_from(length).ok()?;
        Some([
            0xFF,
            0xF1,
            ((self.profile - 1) << 6) | (self.rate_index << 2) | (self.channels >> 2),
            ((self.channels & 0x03) << 6) | u8::try_from(length >> 11).ok()?,
            u8::try_from((length >> 3) & 0xFF).ok()?,
            (u8::try_from(length & 0x07).ok()? << 5) | 0x1F,
            0xFC,
        ])
    }
}

/// How many 48 kHz samples an Opus packet holds, from its first byte (RFC 6716, 3.1).
#[must_use]
pub fn opus_samples(packet: &[u8]) -> Option<u32> {
    let toc = *packet.first()?;
    let config = toc >> 3;
    // Frame length in units of 2.5 ms (120 samples).
    let quarter_units = match config {
        0..=11 => [4, 8, 16, 24][usize::from(config % 4)],
        12..=15 => [4, 8][usize::from(config % 2)],
        _ => [1, 2, 4, 8][usize::from(config % 4)],
    };
    let frames = match toc & 0x03 {
        0 => 1,
        1 | 2 => 2,
        _ => u32::from(*packet.get(1)? & 0x3f),
    };
    (frames > 0).then_some(frames * quarter_units * 120)
}

/// Collects whole packets from Ogg pages as they arrive.
#[derive(Debug, Default)]
pub struct OggPackets {
    buffer: Vec<u8>,
    packet: Vec<u8>,
}

impl OggPackets {
    /// Adds bytes and returns the packets they finished.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        self.buffer.extend_from_slice(bytes);
        let mut packets = Vec::new();
        loop {
            if self.buffer.len() < PAGE_HEADER {
                break;
            }
            if !self.buffer.starts_with(b"OggS") {
                // Out of step: look for the next page.
                match self
                    .buffer
                    .windows(4)
                    .skip(1)
                    .position(|window| window == b"OggS")
                {
                    Some(at) => {
                        self.buffer.drain(..=at);
                        self.packet.clear();
                        continue;
                    }
                    None => {
                        let keep = self.buffer.len().saturating_sub(3);
                        self.buffer.drain(..keep);
                        break;
                    }
                }
            }
            let segments = usize::from(self.buffer[26]);
            let Some(table) = self.buffer.get(PAGE_HEADER..PAGE_HEADER + segments) else {
                break;
            };
            let body: usize = table.iter().map(|lace| usize::from(*lace)).sum();
            let total = PAGE_HEADER + segments + body;
            if self.buffer.len() < total {
                break;
            }
            let mut at = PAGE_HEADER + segments;
            for &lace in &self.buffer[PAGE_HEADER..PAGE_HEADER + segments] {
                let size = usize::from(lace);
                self.packet.extend_from_slice(&self.buffer[at..at + size]);
                at += size;
                if lace < 255 {
                    packets.push(std::mem::take(&mut self.packet));
                }
            }
            self.buffer.drain(..total);
        }
        packets
    }
}

/// FFmpeg turning AAC into Opus while the broadcast runs.
pub struct Transcoder {
    /// The FFmpeg process; dropping it stops FFmpeg.
    pub child: Child,
    /// Where ADTS frames go.
    pub input: ChildStdin,
    /// Where Ogg Opus comes out.
    pub output: ChildStdout,
}

impl Transcoder {
    /// Starts FFmpeg for AAC in ADTS on stdin and Ogg Opus on stdout, one page per packet so no
    /// sound waits for a full page.
    ///
    /// # Errors
    /// Fails when FFmpeg cannot be started.
    pub fn start(ffmpeg: &str, kbps: u32) -> std::io::Result<Self> {
        let mut child = Command::new(ffmpeg)
            .args(transcoder_args(kbps))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let input = child
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::other("no stdin"))?;
        let output = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("no stdout"))?;
        Ok(Self {
            child,
            input,
            output,
        })
    }
}

/// FFmpeg's arguments: almost no probing so the sound starts at once (the first Opus packet
/// comes about 60 ms after the first AAC frame, against 110 ms with a 2 KiB probe),
/// 48 kHz stereo Opus in 20 ms packets.
#[must_use]
pub fn transcoder_args(kbps: u32) -> Vec<String> {
    [
        "-hide_banner",
        "-loglevel",
        "error",
        "-probesize",
        "32",
        "-analyzeduration",
        "0",
        "-fflags",
        "nobuffer",
        "-f",
        "aac",
        "-i",
        "pipe:0",
        "-vn",
        "-c:a",
        "libopus",
        "-application",
        "audio",
        "-frame_duration",
        "20",
        "-ar",
        "48000",
        "-ac",
        "2",
        "-b:a",
    ]
    .iter()
    .map(ToString::to_string)
    .chain([
        format!("{}k", kbps.clamp(32, 510)),
        "-flush_packets".into(),
        "1".into(),
        "-page_duration".into(),
        "20000".into(),
        "-f".into(),
        "ogg".into(),
        "pipe:1".into(),
    ])
    .collect()
}

/// Reads Opus packets with their length in samples until FFmpeg stops, skipping the two header
/// packets every Ogg Opus stream starts with.
pub async fn read_opus(mut output: ChildStdout, mut each: impl FnMut(Vec<u8>, u32) -> bool) {
    let mut pages = OggPackets::default();
    let mut buffer = vec![0_u8; 16 * 1024];
    loop {
        let Ok(count) = output.read(&mut buffer).await else {
            return;
        };
        if count == 0 {
            return;
        }
        for packet in pages.push(&buffer[..count]) {
            if packet.starts_with(b"OpusHead") || packet.starts_with(b"OpusTags") {
                continue;
            }
            let Some(samples) = opus_samples(&packet) else {
                continue;
            };
            if !each(packet, samples) {
                return;
            }
        }
    }
}

/// Writes one AAC frame as ADTS; `false` once FFmpeg no longer takes any.
pub async fn write_aac(input: &mut ChildStdin, config: AacConfig, frame: &[u8]) -> bool {
    let Some(header) = config.adts_header(frame.len()) else {
        return true;
    };
    input.write_all(&header).await.is_ok() && input.write_all(frame).await.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_of_obs_gives_an_adts_header() {
        // AAC LC, 48 kHz (index 3), stereo: what OBS sends.
        let config = AacConfig::parse(&[0x11, 0x90]).unwrap();
        assert_eq!(
            config,
            AacConfig {
                profile: 2,
                rate_index: 3,
                channels: 2
            }
        );
        let header = config.adts_header(371).unwrap();
        assert_eq!(header, [0xFF, 0xF1, 0x4C, 0x80, 0x2F, 0x5F, 0xFC]);
        assert_eq!(
            ((usize::from(header[3] & 3) << 11)
                | (usize::from(header[4]) << 3)
                | usize::from(header[5] >> 5)),
            378
        );
        assert!(config.adts_header(9_000).is_none(), "too long for ADTS");
        assert!(
            AacConfig::parse(&[0xF8, 0x00]).is_none(),
            "an escaped object type"
        );
        assert_eq!(
            AacConfig::parse(&[0x2B, 0x92]).map(|config| config.profile),
            Some(2),
            "HE-AAC"
        );
    }

    #[test]
    fn opus_packets_tell_their_length() {
        // CELT 20 ms, one frame: config 31.
        assert_eq!(opus_samples(&[31 << 3]), Some(960));
        // SILK 60 ms, two frames.
        assert_eq!(opus_samples(&[(3 << 3) | 1]), Some(5_760));
        // CELT 2.5 ms, code 3 with four frames.
        assert_eq!(opus_samples(&[(16 << 3) | 3, 4]), Some(480));
        assert_eq!(opus_samples(&[]), None);
    }

    fn page(segments: &[u8], body: &[u8]) -> Vec<u8> {
        let mut page = b"OggS".to_vec();
        page.extend_from_slice(&[0; 22]);
        page.push(u8::try_from(segments.len()).unwrap());
        page.extend_from_slice(segments);
        page.extend_from_slice(body);
        page
    }

    #[test]
    fn packets_come_out_of_pages_in_pieces() {
        let long = vec![7_u8; 300];
        let mut stream = page(&[3, 255], &[[1, 2, 3].as_slice(), &long[..255]].concat());
        stream.extend(page(&[45], &long[255..]));
        let mut reader = OggPackets::default();
        let mut packets = Vec::new();
        for piece in stream.chunks(10) {
            packets.extend(reader.push(piece));
        }
        assert_eq!(packets, vec![vec![1, 2, 3], long]);
        // Noise before a page is skipped.
        let mut noisy = b"garbage".to_vec();
        noisy.extend(page(&[2], &[9, 9]));
        assert_eq!(OggPackets::default().push(&noisy), vec![vec![9, 9]]);
    }

    /// Any bytes at all: nothing panics and nothing reads past the end.
    #[test]
    fn any_bytes_are_safe() {
        let mut state = 0x2545_F491_4F6C_DD1D_u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..20_000 {
            let length = usize::try_from(next() % 64).unwrap_or(0);
            let bytes: Vec<u8> = (0..length).map(|_| next().to_le_bytes()[0]).collect();
            if let Some(config) = AacConfig::parse(&bytes) {
                let header = config.adts_header(bytes.len()).unwrap();
                assert_eq!(header[0], 0xFF);
            }
            let _ = opus_samples(&bytes);
            let mut pages = OggPackets::default();
            let mut fed = b"OggS".to_vec();
            fed.extend_from_slice(&bytes);
            let _ = pages.push(&fed);
            let _ = pages.push(&bytes);
        }
    }
}
