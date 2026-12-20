//! Just enough MPEG transport stream to hand a broadcast to FFmpeg with exact timestamps:
//! one H.264 video stream and one Opus sound stream (requirement В-483).
//!
//! The forwarder to Twitch and YouTube gives FFmpeg the pictures and the sound together, each
//! with the timestamp it had in OBS, so FFmpeg only has to turn Opus into AAC and keeps both in
//! step. The layout follows ISO/IEC 13818-1 (program association and program map tables,
//! PES packets) and, for Opus, ETSI TS 102 366 Annex-style framing as FFmpeg writes and reads it:
//! a registration descriptor `Opus`, an extension descriptor with the channel configuration, and
//! an `opus_control_header` in front of each packet.

/// Size of one transport stream packet.
pub const PACKET: usize = 188;
/// Bytes of a packet after its four-byte header.
const PAYLOAD: usize = PACKET - 4;
const SYNC: u8 = 0x47;
const PID_PAT: u16 = 0x0000;
const PID_PMT: u16 = 0x1000;
/// Elementary stream of the pictures; it also carries the program clock.
const PID_VIDEO: u16 = 0x0100;
const PID_AUDIO: u16 = 0x0101;
const STREAM_TYPE_H264: u8 = 0x1b;
/// Private data: Opus is recognised by its registration descriptor.
const STREAM_TYPE_PRIVATE: u8 = 0x06;
const STREAM_ID_VIDEO: u8 = 0xe0;
const STREAM_ID_PRIVATE_1: u8 = 0xbd;
/// Timestamps have 33 bits.
const TIMESTAMP_MASK: u64 = (1 << 33) - 1;
/// The program clock runs this far behind the pictures, so FFmpeg never sees a picture whose
/// time has already passed: 100 ms at 90 kHz.
const PCR_LEAD: u64 = 9_000;
/// An access unit delimiter for any kind of picture; H.264 in a transport stream starts every
/// access unit with one (ISO/IEC 13818-1, section 2.14).
const AUD: [u8; 6] = [0, 0, 0, 1, 0x09, 0xf0];

/// Writes the transport stream of one broadcast. Timestamps are in 90 kHz units for both
/// streams and must start a little above zero (the caller adds an offset).
pub struct TsWriter {
    audio_channels: u8,
    continuity: [u8; 4],
    tables_written: bool,
}

impl TsWriter {
    /// A writer for Opus sound with this many channels (1 or 2; more counts as 2).
    #[must_use]
    pub fn new(audio_channels: u8) -> Self {
        Self {
            audio_channels: audio_channels.clamp(1, 2),
            continuity: [0; 4],
            tables_written: false,
        }
    }

    /// Appends one H.264 access unit in Annex B form. The tables go in front of every keyframe,
    /// so a reader may start there.
    pub fn video(&mut self, out: &mut Vec<u8>, access_unit: &[u8], pts: u64, keyframe: bool) {
        if keyframe || !self.tables_written {
            self.tables(out);
        }
        let mut pes = Vec::with_capacity(access_unit.len() + 20);
        pes.extend_from_slice(&[0, 0, 1, STREAM_ID_VIDEO]);
        // Zero length: allowed for video, and access units may exceed 64 KB.
        pes.extend_from_slice(&[0, 0]);
        pes.extend_from_slice(&[0x80, 0x80, 5]);
        pes.extend_from_slice(&timestamp(pts));
        if !starts_with_delimiter(access_unit) {
            pes.extend_from_slice(&AUD);
        }
        pes.extend_from_slice(access_unit);
        let pcr = pts.wrapping_sub(PCR_LEAD) & TIMESTAMP_MASK;
        self.packets(out, PID_VIDEO, &pes, Some(pcr), keyframe);
    }

    /// Appends one Opus packet.
    pub fn audio(&mut self, out: &mut Vec<u8>, packet: &[u8], pts: u64) {
        if !self.tables_written {
            self.tables(out);
        }
        let mut body = Vec::with_capacity(packet.len() + 8);
        // opus_control_header: the 11-bit prefix 0x3ff, no trimming, no extension.
        body.extend_from_slice(&[0x7f, 0xe0]);
        let mut size = packet.len();
        while size >= 255 {
            body.push(0xff);
            size -= 255;
        }
        body.push(u8::try_from(size).unwrap_or(0));
        body.extend_from_slice(packet);
        let mut pes = Vec::with_capacity(body.len() + 14);
        pes.extend_from_slice(&[0, 0, 1, STREAM_ID_PRIVATE_1]);
        // The length counts everything after the length field; an Opus packet is far below
        // 64 KB, and a larger one is cut rather than written with a wrong length.
        let length = u16::try_from(body.len() + 8).unwrap_or(u16::MAX);
        pes.extend_from_slice(&length.to_be_bytes());
        pes.extend_from_slice(&[0x80, 0x80, 5]);
        pes.extend_from_slice(&timestamp(pts));
        let room = usize::from(length) - 8;
        pes.extend_from_slice(&body[..room.min(body.len())]);
        self.packets(out, PID_AUDIO, &pes, None, false);
    }

    fn tables(&mut self, out: &mut Vec<u8>) {
        self.tables_written = true;
        // Program association: program 1 is described at PID_PMT.
        let mut pat = vec![0, 1, 0xc1, 0, 0];
        pat.extend_from_slice(&1u16.to_be_bytes());
        pat.extend_from_slice(&(0xe000 | PID_PMT).to_be_bytes());
        self.section(out, PID_PAT, 0x00, &pat);

        let mut pmt = vec![0, 1, 0xc1, 0, 0];
        pmt.extend_from_slice(&(0xe000 | PID_VIDEO).to_be_bytes());
        pmt.extend_from_slice(&0xf000u16.to_be_bytes());
        pmt.push(STREAM_TYPE_H264);
        pmt.extend_from_slice(&(0xe000 | PID_VIDEO).to_be_bytes());
        pmt.extend_from_slice(&0xf000u16.to_be_bytes());
        // Opus: registration descriptor «Opus» and extension descriptor 0x80 with the channel
        // configuration code, which equals the channel count for mono and stereo.
        let descriptors = [
            0x05,
            4,
            b'O',
            b'p',
            b'u',
            b's',
            0x7f,
            2,
            0x80,
            self.audio_channels,
        ];
        pmt.push(STREAM_TYPE_PRIVATE);
        pmt.extend_from_slice(&(0xe000 | PID_AUDIO).to_be_bytes());
        pmt.extend_from_slice(&(0xf000 | descriptors.len() as u16).to_be_bytes());
        pmt.extend_from_slice(&descriptors);
        self.section(out, PID_PMT, 0x02, &pmt);
    }

    /// One table section in one packet: pointer field, table id, length, the body and its CRC.
    /// The body here starts at the table id extension (transport stream or program number).
    fn section(&mut self, out: &mut Vec<u8>, pid: u16, table_id: u8, body: &[u8]) {
        let mut section = vec![table_id];
        // Section syntax indicator, reserved bits, then the length after this field.
        let length = (body.len() + 4) as u16;
        section.extend_from_slice(&(0xb000 | length).to_be_bytes());
        section.extend_from_slice(body);
        let crc = crc32_mpeg2(&section);
        section.extend_from_slice(&crc.to_be_bytes());
        let mut payload = vec![0];
        payload.extend_from_slice(&section);
        self.packets(out, pid, &payload, None, false);
    }

    /// Cuts a PES packet or section into transport packets. The first one carries the start
    /// flag and, for pictures, the program clock; the last one is filled up with an adaptation
    /// field of stuffing bytes.
    fn packets(
        &mut self,
        out: &mut Vec<u8>,
        pid: u16,
        data: &[u8],
        pcr: Option<u64>,
        random_access: bool,
    ) {
        let counter = &mut self.continuity[counter_index(pid)];
        let mut rest = data;
        let mut first = true;
        while first || !rest.is_empty() {
            // Adaptation field contents after its length byte.
            let mut field = Vec::new();
            if first && (pcr.is_some() || random_access) {
                let mut flags = 0u8;
                if random_access {
                    flags |= 0x40;
                }
                field.push(flags);
                if let Some(pcr) = pcr {
                    field[0] |= 0x10;
                    field.extend_from_slice(&clock_reference(pcr));
                }
            }
            let used = if first && !field.is_empty() {
                1 + field.len()
            } else {
                0
            };
            let take = rest.len().min(PAYLOAD - used);
            let stuffing = PAYLOAD - used - take;
            let has_field = used > 0 || stuffing > 0;
            if stuffing > 0 {
                if used == 0 {
                    // The length byte alone fills one byte; with two or more a flags byte
                    // follows and the rest is stuffing.
                    if stuffing >= 2 {
                        field.push(0);
                        field.extend(std::iter::repeat_n(0xff, stuffing - 2));
                    }
                } else {
                    field.extend(std::iter::repeat_n(0xff, stuffing));
                }
            }
            let start = if first { 0x40 } else { 0 };
            out.push(SYNC);
            out.push(start | ((pid >> 8) as u8 & 0x1f));
            out.push((pid & 0xff) as u8);
            let control = if has_field { 0x30 } else { 0x10 };
            out.push(control | (*counter & 0x0f));
            *counter = (*counter + 1) & 0x0f;
            if has_field {
                out.push(field.len() as u8);
                out.extend_from_slice(&field);
            }
            out.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            first = false;
        }
    }
}

fn counter_index(pid: u16) -> usize {
    match pid {
        PID_PAT => 0,
        PID_PMT => 1,
        PID_VIDEO => 2,
        _ => 3,
    }
}

fn starts_with_delimiter(access_unit: &[u8]) -> bool {
    crate::h264::nal_units(access_unit)
        .next()
        .is_some_and(|unit| unit.first().is_some_and(|byte| byte & 0x1f == 9))
}

/// A presentation timestamp in PES form: «0010», then 33 bits split by marker bits.
fn timestamp(pts: u64) -> [u8; 5] {
    let pts = pts & TIMESTAMP_MASK;
    [
        0x21 | ((pts >> 29) as u8 & 0x0e),
        (pts >> 22) as u8,
        ((pts >> 14) as u8 & 0xfe) | 1,
        (pts >> 7) as u8,
        ((pts << 1) as u8 & 0xfe) | 1,
    ]
}

/// A program clock reference at 90 kHz, with no 27 MHz extension.
fn clock_reference(base: u64) -> [u8; 6] {
    let base = base & TIMESTAMP_MASK;
    [
        (base >> 25) as u8,
        (base >> 17) as u8,
        (base >> 9) as u8,
        (base >> 1) as u8,
        (((base & 1) as u8) << 7) | 0x7e,
        0,
    ]
}

/// The CRC of table sections: polynomial 0x04C11DB7, start value all ones, no reflection.
fn crc32_mpeg2(data: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in data {
        crc ^= u32::from(byte) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 == 0 {
                crc << 1
            } else {
                (crc << 1) ^ 0x04c1_1db7
            };
        }
    }
    crc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::h264::{AccessUnits, is_keyframe};
    use std::collections::HashMap;
    use std::process::{Command, Stdio};

    /// Reassembles the payload of every PES packet and section per PID, checking each packet's
    /// shape and continuity on the way.
    fn demux(stream: &[u8]) -> HashMap<u16, Vec<Vec<u8>>> {
        assert_eq!(stream.len() % PACKET, 0);
        let mut units: HashMap<u16, Vec<Vec<u8>>> = HashMap::new();
        let mut counters: HashMap<u16, u8> = HashMap::new();
        for packet in stream.chunks(PACKET) {
            assert_eq!(packet[0], SYNC);
            let pid = (u16::from(packet[1] & 0x1f) << 8) | u16::from(packet[2]);
            let start = packet[1] & 0x40 != 0;
            let control = packet[3] >> 4;
            let counter = packet[3] & 0x0f;
            if let Some(last) = counters.insert(pid, counter) {
                assert_eq!(counter, (last + 1) & 0x0f, "continuity of PID {pid:#x}");
            }
            let mut offset = 4;
            if control & 0x2 != 0 {
                offset += 1 + usize::from(packet[4]);
            }
            assert!(control & 0x1 != 0, "every packet here carries payload");
            assert!(offset <= PACKET);
            let list = units.entry(pid).or_default();
            if start {
                list.push(Vec::new());
            }
            list.last_mut()
                .unwrap()
                .extend_from_slice(&packet[offset..]);
        }
        units
    }

    fn read_pts(header: &[u8]) -> u64 {
        (u64::from(header[0] & 0x0e) << 29)
            | (u64::from(header[1]) << 22)
            | (u64::from(header[2] & 0xfe) << 14)
            | (u64::from(header[3]) << 7)
            | (u64::from(header[4]) >> 1)
    }

    #[test]
    fn crc_matches_the_mpeg2_check_value() {
        // The standard check value of CRC-32/MPEG-2 for the ASCII digits 1 to 9.
        assert_eq!(crc32_mpeg2(b"123456789"), 0x0376_e6e7);
    }

    #[test]
    fn timestamps_survive_all_33_bits() {
        for pts in [0, 1, 90_000, (1 << 32) + 12_345, TIMESTAMP_MASK] {
            assert_eq!(read_pts(&timestamp(pts)), pts);
            let bytes = timestamp(pts);
            assert_eq!(bytes[0] & 0xf1, 0x21);
            assert_eq!(bytes[2] & 1, 1);
            assert_eq!(bytes[4] & 1, 1);
        }
    }

    #[test]
    fn pictures_and_sound_come_back_whole_whatever_their_size() {
        let mut writer = TsWriter::new(2);
        let mut out = Vec::new();
        // Sizes around the packet boundaries, where stuffing has 0, 1, 2 or more bytes.
        let sizes = [
            1, 150, 155, 156, 157, 158, 170, 184, 183, 182, 368, 5_000, 70_000,
        ];
        let mut pictures = Vec::new();
        for (index, size) in sizes.iter().enumerate() {
            let mut picture = vec![0, 0, 0, 1, 0x65];
            picture.extend((0..*size).map(|value| (value % 251) as u8 + 1));
            writer.video(
                &mut out,
                &picture,
                90_000 + index as u64 * 3_000,
                index == 0,
            );
            pictures.push(picture);
            let sound = vec![0xfc; size % 700 + 1];
            writer.audio(&mut out, &sound, 90_000 + index as u64 * 1_800);
        }
        let units = demux(&out);
        let video = &units[&PID_VIDEO];
        assert_eq!(video.len(), sizes.len());
        for (index, (pes, picture)) in video.iter().zip(&pictures).enumerate() {
            assert_eq!(&pes[..4], &[0, 0, 1, STREAM_ID_VIDEO]);
            assert_eq!(read_pts(&pes[9..14]), 90_000 + index as u64 * 3_000);
            assert_eq!(&pes[14..20], &AUD, "a delimiter goes in front");
            assert_eq!(&pes[20..], picture.as_slice());
        }
        let audio = &units[&PID_AUDIO];
        assert_eq!(audio.len(), sizes.len());
        for (pes, size) in audio.iter().zip(sizes) {
            let length = usize::from(u16::from_be_bytes([pes[4], pes[5]]));
            assert_eq!(length, pes.len() - 6, "the PES length is exact");
            let body = &pes[14..];
            assert_eq!(&body[..2], &[0x7f, 0xe0]);
            let mut index = 2;
            let mut au_size = 0;
            while body[index] == 0xff {
                au_size += 255;
                index += 1;
            }
            au_size += usize::from(body[index]);
            assert_eq!(au_size, size % 700 + 1);
            assert_eq!(body.len() - index - 1, au_size);
        }
    }

    #[test]
    fn tables_precede_every_keyframe_with_valid_crcs() {
        let mut writer = TsWriter::new(2);
        let mut out = Vec::new();
        let picture = [0, 0, 0, 1, 0x65, 1, 2, 3];
        writer.video(&mut out, &picture, 1_000, true);
        writer.video(&mut out, &picture, 4_000, false);
        writer.video(&mut out, &picture, 7_000, true);
        let units = demux(&out);
        assert_eq!(units[&PID_PAT].len(), 2);
        assert_eq!(units[&PID_PMT].len(), 2);
        for section in units[&PID_PAT].iter().chain(&units[&PID_PMT]) {
            let pointer = usize::from(section[0]);
            let body = &section[1 + pointer..];
            let length = usize::from(u16::from_be_bytes([body[1], body[2]]) & 0x0fff);
            let whole = &body[..3 + length];
            let crc = u32::from_be_bytes(whole[whole.len() - 4..].try_into().unwrap());
            assert_eq!(crc32_mpeg2(&whole[..whole.len() - 4]), crc);
            assert!(body[3 + length..].iter().all(|byte| *byte == 0xff));
        }
        let pmt = &units[&PID_PMT][0];
        assert!(pmt.windows(4).any(|window| window == b"Opus"));
    }

    #[test]
    fn a_keyframe_tells_its_clock_and_that_a_reader_may_start() {
        let mut writer = TsWriter::new(1);
        let mut out = Vec::new();
        writer.video(&mut out, &[0, 0, 0, 1, 0x65, 9], 90_000, true);
        let packet = out
            .chunks(PACKET)
            .find(|packet| (u16::from(packet[1] & 0x1f) << 8 | u16::from(packet[2])) == PID_VIDEO)
            .unwrap();
        assert_eq!(packet[3] >> 4, 0x3);
        let flags = packet[5];
        assert_eq!(flags & 0x50, 0x50, "random access and clock reference");
        let base = (u64::from(packet[6]) << 25)
            | (u64::from(packet[7]) << 17)
            | (u64::from(packet[8]) << 9)
            | (u64::from(packet[9]) << 1)
            | (u64::from(packet[10]) >> 7);
        assert_eq!(base, 90_000 - PCR_LEAD);
    }

    /// FFmpeg itself reads what this writes: H.264 pictures made by FFmpeg and Opus packets of
    /// silence, both with their own timestamps; it finds both streams, every picture, and a
    /// duration that matches. Skipped without FFmpeg.
    #[test]
    fn real_ffmpeg_reads_pictures_and_opus_with_their_timestamps() {
        let found = Command::new("ffprobe")
            .arg("-version")
            .stdout(Stdio::null())
            .status();
        if !found.is_ok_and(|status| status.success()) {
            return;
        }
        let dir = std::env::temp_dir().join(format!("syrnyk-mpegts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("source.h264");
        let made = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi"])
            .args(["-i", "testsrc2=size=320x240:rate=30:duration=2"])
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
            .args(["-bsf:v", "h264_metadata=aud=insert", "-f", "h264"])
            .arg(&source)
            .status()
            .unwrap();
        assert!(made.success());
        let mut splitter = AccessUnits::default();
        let mut pictures = splitter.push(&std::fs::read(&source).unwrap());
        pictures.extend(splitter.push(&AUD));
        assert_eq!(pictures.len(), 60);

        let mut writer = TsWriter::new(2);
        let mut out = Vec::new();
        // 20 ms of stereo silence (TOC 0xfc: CELT full band, 20 ms, stereo, one frame).
        let silence = [0xfc, 0xff, 0xfe];
        let mut audio_pts = 90_000;
        for (index, picture) in pictures.iter().enumerate() {
            let pts = 90_000 + index as u64 * 3_000;
            while audio_pts <= pts {
                writer.audio(&mut out, &silence, audio_pts);
                audio_pts += 1_800;
            }
            writer.video(&mut out, picture, pts, is_keyframe(picture));
        }
        let ts = dir.join("broadcast.ts");
        std::fs::write(&ts, &out).unwrap();
        let probe = Command::new("ffprobe")
            .args(["-v", "error", "-count_frames", "-show_entries"])
            .args(["stream=codec_name,nb_read_frames,channels:format=duration"])
            .args(["-of", "json"])
            .arg(&ts)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            probe.status.success(),
            "{}",
            String::from_utf8_lossy(&probe.stderr)
        );
        let report: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
        let streams = report["streams"].as_array().unwrap();
        let video = streams.iter().find(|s| s["codec_name"] == "h264").unwrap();
        assert_eq!(video["nb_read_frames"], "60");
        let audio = streams.iter().find(|s| s["codec_name"] == "opus").unwrap();
        assert_eq!(audio["channels"], 2);
        let frames: u32 = audio["nb_read_frames"].as_str().unwrap().parse().unwrap();
        assert!((99..=101).contains(&frames), "{frames} sound packets");
        let duration: f64 = report["format"]["duration"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        assert!((1.95..=2.1).contains(&duration), "{duration} s");
    }
}
