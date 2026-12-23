//! H.264 as RTMP and FLV carry it (ISO/IEC 14496-15, «AVC file format»): the decoder's set-up in
//! an `AVCDecoderConfigurationRecord`, and pictures as NAL units with a length before each. WebRTC
//! wants Annex B instead, start codes before each unit and the parameter sets before a keyframe,
//! so a broadcast received over RTMP is turned into that for the relay.

/// Codec id of H.264 in an FLV video tag.
pub const FLV_H264: u8 = 7;
const START: [u8; 4] = [0, 0, 0, 1];
const NAL_SPS: u8 = 7;
const NAL_PPS: u8 = 8;
/// More parameter sets than this in one record means it is broken.
const MAX_SETS: usize = 32;

/// The decoder's set-up from the stream's first video tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvcConfig {
    /// Bytes of the length before each NAL unit: 1, 2 or 4.
    pub length_size: usize,
    /// Sequence parameter sets.
    pub sps: Vec<Vec<u8>>,
    /// Picture parameter sets.
    pub pps: Vec<Vec<u8>>,
}

impl AvcConfig {
    /// Reads an `AVCDecoderConfigurationRecord`.
    #[must_use]
    pub fn parse(record: &[u8]) -> Option<Self> {
        let mut at = 5;
        if record.first() != Some(&1) {
            return None;
        }
        let length_size = usize::from(record.get(4)? & 0x03) + 1;
        if length_size == 3 {
            return None;
        }
        let sets = |at: &mut usize, count: usize| -> Option<Vec<Vec<u8>>> {
            if count > MAX_SETS {
                return None;
            }
            let mut found = Vec::with_capacity(count);
            for _ in 0..count {
                let size = usize::from(u16::from_be_bytes([
                    *record.get(*at)?,
                    *record.get(*at + 1)?,
                ]));
                let set = record.get(*at + 2..*at + 2 + size)?.to_vec();
                *at += 2 + size;
                found.push(set);
            }
            Some(found)
        };
        let sps_count = usize::from(record.get(at)? & 0x1f);
        at += 1;
        let sps = sets(&mut at, sps_count)?;
        let pps_count = usize::from(*record.get(at)?);
        at += 1;
        let pps = sets(&mut at, pps_count)?;
        (!sps.is_empty() && !pps.is_empty()).then_some(Self {
            length_size,
            sps,
            pps,
        })
    }

    /// The units of one picture in Annex B; a keyframe gets the parameter sets first unless it
    /// already carries them. `None` when a length points past the end.
    #[must_use]
    pub fn to_annex_b(&self, units: &[u8], keyframe: bool) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(units.len() + 64);
        let mut at = 0;
        let mut nals = Vec::new();
        while at < units.len() {
            let mut size = 0_usize;
            for byte in units.get(at..at + self.length_size)? {
                size = (size << 8) | usize::from(*byte);
            }
            at += self.length_size;
            let nal = units.get(at..at.checked_add(size)?)?;
            at += size;
            if !nal.is_empty() {
                nals.push(nal);
            }
        }
        let carries_sets = nals.iter().any(|nal| nal[0] & 0x1f == NAL_SPS)
            && nals.iter().any(|nal| nal[0] & 0x1f == NAL_PPS);
        if keyframe && !carries_sets {
            for set in self.sps.iter().chain(&self.pps) {
                out.extend_from_slice(&START);
                out.extend_from_slice(set);
            }
        }
        for nal in nals {
            out.extend_from_slice(&START);
            out.extend_from_slice(nal);
        }
        Some(out)
    }
}

/// An FLV video tag with H.264 in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoTag<'a> {
    /// Frame type 1: a keyframe.
    pub keyframe: bool,
    /// True for the decoder's set-up, false for a picture.
    pub config: bool,
    /// Milliseconds from decoding to showing (B-frames), which may be negative.
    pub composition_ms: i32,
    /// The record or the units.
    pub body: &'a [u8],
}

impl<'a> VideoTag<'a> {
    /// Reads the tag header; `None` for another codec or an end-of-sequence tag.
    #[must_use]
    pub fn parse(data: &'a [u8]) -> Option<Self> {
        let first = *data.first()?;
        if first & 0x0f != FLV_H264 {
            return None;
        }
        let kind = *data.get(1)?;
        if kind > 1 {
            return None;
        }
        let raw = (u32::from(*data.get(2)?) << 16)
            | (u32::from(*data.get(3)?) << 8)
            | u32::from(*data.get(4)?);
        // A signed 24-bit number.
        let composition_ms = ((raw << 8) as i32) >> 8;
        Some(Self {
            keyframe: first >> 4 == 1,
            config: kind == 0,
            composition_ms,
            body: data.get(5..)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record as x264 writes it: one SPS and one PPS, four-byte lengths.
    fn record() -> Vec<u8> {
        let mut record = vec![1, 0x42, 0xC0, 0x1F, 0xFF, 0xE1];
        record.extend_from_slice(&[0, 4, 0x67, 0x42, 0xC0, 0x1F]);
        record.push(1);
        record.extend_from_slice(&[0, 3, 0x68, 0xCE, 0x3C]);
        record
    }

    #[test]
    fn the_set_up_gives_the_parameter_sets() {
        let config = AvcConfig::parse(&record()).unwrap();
        assert_eq!(config.length_size, 4);
        assert_eq!(config.sps, vec![vec![0x67, 0x42, 0xC0, 0x1F]]);
        assert_eq!(config.pps, vec![vec![0x68, 0xCE, 0x3C]]);
        assert!(AvcConfig::parse(&record()[..8]).is_none(), "a cut record");
        assert!(
            AvcConfig::parse(&[2, 0, 0, 0, 0xFF, 0xE1]).is_none(),
            "another version"
        );
    }

    #[test]
    fn a_keyframe_gets_the_sets_and_start_codes() {
        let config = AvcConfig::parse(&record()).unwrap();
        let units = [0, 0, 0, 3, 0x65, 0x88, 0x84, 0, 0, 0, 2, 0x06, 0x05];
        let annex = config.to_annex_b(&units, true).unwrap();
        assert_eq!(
            annex,
            [
                0, 0, 0, 1, 0x67, 0x42, 0xC0, 0x1F, 0, 0, 0, 1, 0x68, 0xCE, 0x3C, 0, 0, 0, 1, 0x65,
                0x88, 0x84, 0, 0, 0, 1, 0x06, 0x05
            ]
        );
        let plain = config.to_annex_b(&[0, 0, 0, 2, 0x41, 0x9A], false).unwrap();
        assert_eq!(plain, [0, 0, 0, 1, 0x41, 0x9A]);
        assert!(
            config.to_annex_b(&[0, 0, 0, 9, 0x41], false).is_none(),
            "a length past the end"
        );
    }

    #[test]
    fn the_tag_header_says_what_it_holds() {
        let tag = VideoTag::parse(&[0x17, 1, 0xFF, 0xFF, 0xDF, 0, 0, 0, 1, 0x65]).unwrap();
        assert!(tag.keyframe && !tag.config);
        assert_eq!(tag.composition_ms, -33);
        assert_eq!(tag.body.len(), 5);
        assert!(
            VideoTag::parse(&[0x12, 1, 0, 0, 0]).is_none(),
            "Sorenson H.263 is not H.264"
        );
        assert!(
            VideoTag::parse(&[0x17, 2, 0, 0, 0]).is_none(),
            "the end of the sequence"
        );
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
            if let Some(config) = AvcConfig::parse(&bytes) {
                let _ = config.to_annex_b(&bytes, true);
            }
            let tag = VideoTag::parse(&bytes);
            if let Some(tag) = tag {
                assert!(tag.body.len() + 5 == bytes.len());
            }
            let config = AvcConfig {
                length_size: [1, 2, 4][usize::from(bytes.first().copied().unwrap_or(0) % 3)],
                sps: vec![vec![0x67]],
                pps: vec![vec![0x68]],
            };
            let _ = config.to_annex_b(&bytes, bytes.len().is_multiple_of(2));
        }
    }
}
