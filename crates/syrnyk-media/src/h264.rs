//! Just enough H.264 for server-made quality layers (requirement В-482): the picture size from a
//! sequence parameter set, and splitting FFmpeg's raw output into access units.
//!
//! Field order follows ITU-T H.264, section 7.3.2.1.1 (sequence parameter set RBSP syntax).

/// NAL unit types used here.
const NAL_IDR: u8 = 5;
const NAL_SPS: u8 = 7;
const NAL_PPS: u8 = 8;
const NAL_AUD: u8 = 9;

/// Splits Annex B data into NAL units without their start codes.
pub fn nal_units(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut starts = Vec::new();
    let mut index = 0;
    while index + 3 <= data.len() {
        if data[index] == 0 && data[index + 1] == 0 && data[index + 2] == 1 {
            starts.push(index + 3);
            index += 3;
        } else {
            index += 1;
        }
    }
    let ends: Vec<usize> = starts
        .iter()
        .skip(1)
        .map(|next| {
            // The start code before the next unit is three bytes, or four with a leading zero.
            let mut end = next - 3;
            while end > 0 && data[end - 1] == 0 {
                end -= 1;
            }
            end
        })
        .chain(std::iter::once(data.len()))
        .collect();
    starts
        .into_iter()
        .zip(ends)
        .filter(|(start, end)| start < end)
        .map(move |(start, end)| &data[start..end])
}

/// The type of one NAL unit.
fn nal_type(unit: &[u8]) -> Option<u8> {
    unit.first().map(|byte| byte & 0x1f)
}

/// True when the access unit holds an IDR picture, where a decoder can start.
#[must_use]
pub fn is_keyframe(access_unit: &[u8]) -> bool {
    nal_units(access_unit).any(|unit| nal_type(unit) == Some(NAL_IDR))
}

/// Stands between the two copies of the parameter sets: a note of 16 bytes that decoders pass over
/// (user data, section D.1.7). Without it the packetizer would take the second copy for the first.
const SPARE_NOTE: &[u8] = b"\0\0\0\x01\x06\x05\x10syrnykcast-spare\x80";

/// A keyframe with its parameter sets twice, or `None` when it does not begin with them. They travel in
/// one small packet, and Chromium throws the whole keyframe away when that packet is late: the pictures
/// come before it knows how to read them. With a second copy right behind, both must be lost for that.
#[must_use]
pub fn with_spare_parameter_sets(keyframe: &[u8]) -> Option<Vec<u8>> {
    let mut sets = Vec::new();
    let (mut sequence, mut picture) = (false, false);
    for unit in nal_units(keyframe) {
        match nal_type(unit) {
            Some(NAL_SPS) => sequence = true,
            Some(NAL_PPS) => picture = true,
            Some(NAL_AUD) => continue,
            _ => break,
        }
        sets.extend_from_slice(&[0, 0, 0, 1]);
        sets.extend_from_slice(unit);
    }
    (sequence && picture).then(|| [&sets, SPARE_NOTE, keyframe].concat())
}

/// Picture width and height from the first sequence parameter set in the data.
#[must_use]
pub fn picture_size(data: &[u8]) -> Option<(u32, u32)> {
    let sps = nal_units(data).find(|unit| nal_type(unit) == Some(NAL_SPS))?;
    parse_sps_size(&unescape(&sps[1..]))
}

/// Removes emulation prevention bytes (`00 00 03` becomes `00 00`).
fn unescape(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut zeros = 0;
    for &byte in data {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        out.push(byte);
    }
    out
}

struct Bits<'a> {
    data: &'a [u8],
    position: usize,
}

impl Bits<'_> {
    fn bit(&mut self) -> Option<u32> {
        let byte = self.data.get(self.position / 8)?;
        let bit = (byte >> (7 - self.position % 8)) & 1;
        self.position += 1;
        Some(u32::from(bit))
    }

    fn bits(&mut self, count: u32) -> Option<u32> {
        (0..count).try_fold(0, |value, _| Some((value << 1) | self.bit()?))
    }

    /// Unsigned Exp-Golomb code, `ue(v)`.
    fn ue(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        let rest = self.bits(zeros)?;
        ((1_u64 << zeros) - 1 + u64::from(rest)).try_into().ok()
    }

    /// Signed Exp-Golomb code, `se(v)`.
    fn se(&mut self) -> Option<i64> {
        let code = i64::from(self.ue()?);
        Some(if code % 2 == 1 {
            (code + 1) / 2
        } else {
            -(code / 2)
        })
    }

    fn skip_scaling_list(&mut self, size: usize) -> Option<()> {
        let (mut last, mut next) = (8_i64, 8_i64);
        for _ in 0..size {
            if next != 0 {
                next = (last + self.se()? + 256).rem_euclid(256);
            }
            if next != 0 {
                last = next;
            }
        }
        Some(())
    }
}

fn parse_sps_size(rbsp: &[u8]) -> Option<(u32, u32)> {
    let mut bits = Bits {
        data: rbsp,
        position: 0,
    };
    let profile = bits.bits(8)?;
    bits.bits(16)?; // constraint flags and level
    bits.ue()?; // seq_parameter_set_id
    let mut chroma_format = 1;
    let mut separate_planes = false;
    if matches!(
        profile,
        100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135
    ) {
        chroma_format = bits.ue()?;
        if chroma_format == 3 {
            separate_planes = bits.bit()? == 1;
        }
        bits.ue()?; // bit_depth_luma_minus8
        bits.ue()?; // bit_depth_chroma_minus8
        bits.bit()?; // qpprime_y_zero_transform_bypass_flag
        if bits.bit()? == 1 {
            let lists = if chroma_format == 3 { 12 } else { 8 };
            for list in 0..lists {
                if bits.bit()? == 1 {
                    bits.skip_scaling_list(if list < 6 { 16 } else { 64 })?;
                }
            }
        }
    }
    bits.ue()?; // log2_max_frame_num_minus4
    match bits.ue()? {
        0 => {
            bits.ue()?; // log2_max_pic_order_cnt_lsb_minus4
        }
        1 => {
            bits.bit()?;
            bits.se()?;
            bits.se()?;
            for _ in 0..bits.ue()?.min(255) {
                bits.se()?;
            }
        }
        _ => {}
    }
    bits.ue()?; // max_num_ref_frames
    bits.bit()?; // gaps_in_frame_num_value_allowed_flag
    let width_mbs = bits.ue()?.checked_add(1)?;
    let height_units = bits.ue()?.checked_add(1)?;
    let frame_only = bits.bit()? == 1;
    if !frame_only {
        bits.bit()?; // mb_adaptive_frame_field_flag
    }
    bits.bit()?; // direct_8x8_inference_flag
    let field_factor = if frame_only { 1 } else { 2 };
    let mut width = width_mbs.checked_mul(16)?;
    let mut height = height_units.checked_mul(16 * field_factor)?;
    if bits.bit()? == 1 {
        let (left, right, top, bottom) = (bits.ue()?, bits.ue()?, bits.ue()?, bits.ue()?);
        let array_type = if separate_planes { 0 } else { chroma_format };
        let (unit_x, unit_y) = match array_type {
            1 => (2, 2 * field_factor),
            2 => (2, field_factor),
            _ => (1, field_factor),
        };
        width = width.checked_sub(left.checked_add(right)?.checked_mul(unit_x)?)?;
        height = height.checked_sub(top.checked_add(bottom)?.checked_mul(unit_y)?)?;
    }
    (width > 0 && height > 0).then_some((width, height))
}

/// Collects FFmpeg's raw H.264 output and hands out whole access units. FFmpeg is told to put an
/// access unit delimiter in front of each picture, so a picture is complete once the next one
/// starts.
#[derive(Default)]
pub struct AccessUnits {
    buffer: Vec<u8>,
}

impl AccessUnits {
    /// Adds bytes and returns the access units completed by them, delimiters removed.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        self.buffer.extend_from_slice(bytes);
        let delimiters = delimiter_positions(&self.buffer);
        if delimiters.len() < 2 {
            return Vec::new();
        }
        let mut units = Vec::with_capacity(delimiters.len() - 1);
        for pair in delimiters.windows(2) {
            if let Some(unit) = without_delimiters(&self.buffer[pair[0]..pair[1]]) {
                units.push(unit);
            }
        }
        let last = delimiters[delimiters.len() - 1];
        self.buffer.drain(..last);
        units
    }
}

/// Offsets of the start codes of access unit delimiters.
fn delimiter_positions(data: &[u8]) -> Vec<usize> {
    let mut positions = Vec::new();
    let mut index = 0;
    while index + 4 <= data.len() {
        if data[index] == 0
            && data[index + 1] == 0
            && data[index + 2] == 1
            && data[index + 3] & 0x1f == NAL_AUD
        {
            // Include the leading zero of a four-byte start code.
            let start = if index > 0 && data[index - 1] == 0 {
                index - 1
            } else {
                index
            };
            positions.push(start);
            index += 4;
        } else {
            index += 1;
        }
    }
    positions
}

/// Rebuilds an access unit with four-byte start codes and without the delimiter.
fn without_delimiters(data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len());
    for unit in nal_units(data).filter(|unit| nal_type(unit) != Some(NAL_AUD)) {
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(unit);
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&text[index..index + 2], 16).unwrap_or(0))
            .collect()
    }

    fn annex_b(sps: &str) -> Vec<u8> {
        let mut data = vec![0, 0, 0, 1];
        data.extend(hex(sps));
        data.extend([0, 0, 1, 0x68, 0xce, 0x38, 0x80]);
        data
    }

    #[test]
    fn a_keyframe_carries_its_parameter_sets_twice() {
        let types = |data: &[u8]| nal_units(data).filter_map(nal_type).collect::<Vec<_>>();
        let sets = annex_b("6742c01fd9005005bb0110000003001000000303c0f1832480");
        // A delimiter before them and the note of x264 after them, as OBS sends.
        let picture = [
            &[0, 0, 1, 6, 5, 1, 1, 0x80, 0, 0, 1, 0x65][..],
            &[0x88; 3000],
        ]
        .concat();
        let keyframe = [&[0, 0, 0, 1, 9, 0xf0][..], &sets, &picture].concat();
        let spare = with_spare_parameter_sets(&keyframe).unwrap();
        assert_eq!(types(&spare), [7, 8, 6, 9, 7, 8, 6, 5]);
        assert!(spare.starts_with(&sets[..30]) && spare.ends_with(&keyframe));
        assert_eq!(picture_size(&spare), picture_size(&keyframe));
        // Nothing to double: no sets, or only after the picture.
        assert_eq!(with_spare_parameter_sets(&picture), None);
        assert_eq!(
            with_spare_parameter_sets(&[&picture[..], &sets].concat()),
            None
        );
        assert_eq!(with_spare_parameter_sets(&[]), None);
    }

    // Parameter sets written by FFmpeg 9 with libx264 for test pictures of known size.
    #[test]
    fn sizes_come_from_real_parameter_sets() {
        let high_1080 = "67640028acb200f0044fcb8088000003000800000301e078c19240";
        let baseline_720 = "6742c01fd9005005bb0110000003001000000303c0f1832480";
        let main_480 = "674d401feca06c1ef3780880000003008000001e078c18cb";
        assert_eq!(picture_size(&annex_b(high_1080)), Some((1920, 1080)));
        assert_eq!(picture_size(&annex_b(baseline_720)), Some((1280, 720)));
        // 854 is not a multiple of 16, so this one is cropped on the right.
        assert_eq!(picture_size(&annex_b(main_480)), Some((854, 480)));
    }

    #[test]
    fn broken_data_gives_no_size() {
        assert_eq!(picture_size(&[]), None);
        assert_eq!(picture_size(&[0, 0, 1, 0x67]), None);
        assert_eq!(picture_size(&[0, 0, 1, 0x67, 0x64, 0, 0x28]), None);
        assert_eq!(picture_size(&[0, 0, 1, 0x65, 1, 2, 3]), None);
    }

    #[test]
    fn units_are_found_with_both_start_codes() {
        let data = [
            0, 0, 0, 1, 0x09, 0xf0, 0, 0, 1, 0x65, 1, 2, 0, 0, 0, 1, 0x41, 7,
        ];
        let units: Vec<&[u8]> = nal_units(&data).collect();
        assert_eq!(
            units,
            vec![&[0x09, 0xf0][..], &[0x65, 1, 2][..], &[0x41, 7][..]]
        );
        assert!(is_keyframe(&data));
        assert!(!is_keyframe(&[0, 0, 1, 0x41, 7]));
    }

    #[test]
    fn access_units_come_out_whole_whatever_the_chunks() {
        let stream = [
            0, 0, 0, 1, 0x09, 0x10, 0, 0, 0, 1, 0x67, 1, 0, 0, 1, 0x65, 2, 2, // first
            0, 0, 0, 1, 0x09, 0x30, 0, 0, 0, 1, 0x41, 3, 3, // second
            0, 0, 0, 1, 0x09, 0x30, 0, 0, 0, 1, 0x41, 4, // third, still open
        ];
        for chunk in [1, 2, 5, 7, stream.len()] {
            let mut splitter = AccessUnits::default();
            let units: Vec<Vec<u8>> = stream
                .chunks(chunk)
                .flat_map(|part| splitter.push(part))
                .collect();
            assert_eq!(
                units,
                vec![
                    vec![0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x65, 2, 2],
                    vec![0, 0, 0, 1, 0x41, 3, 3],
                ],
                "chunks of {chunk}"
            );
            assert!(is_keyframe(&units[0]) && !is_keyframe(&units[1]));
        }
    }
}
