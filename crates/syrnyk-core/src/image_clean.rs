//! Rebuilds every stored picture from the parts a picture needs (В-713), so an upload cannot
//! carry anything else: no data after the end of the picture (where a polyglot hides HTML or a
//! script), no text, EXIF, XMP or colour-profile blocks, no unknown blocks, and no more frames than
//! a chat picture needs.
//!
//! The parser reads only the container structure, never the compressed pixels, and every length
//! is checked against what is left, so a damaged or hostile file is refused, not misread. Pixels
//! are decoded only by FFmpeg in the server's isolated helper, after [`check_pixels`] refused
//! sizes that would exhaust memory. The parser lives here, without I/O, so it can be fuzzed alone
//! (`fuzz/`, В-714). The type is decided by the content, never by the
//! file name. SVG is never accepted: it is a document that may carry scripts.

/// Most frames one animation may have.
pub const MAX_FRAMES: usize = 1_000;
/// Largest picture FFmpeg is asked to decode, in pixels (about 8000 × 5000).
pub const MAX_SOURCE_PIXELS: u64 = 40_000_000;
/// Most pixels of all frames together FFmpeg is asked to decode.
pub const MAX_TOTAL_PIXELS: u64 = 400_000_000;

/// A picture rebuilt from its own parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cleaned {
    /// The rebuilt file.
    pub bytes: Vec<u8>,
    /// Frames it shows; 1 for a still picture.
    pub frames: usize,
}

const NOT_A_PICTURE: &str = "Це не картинка PNG, GIF, WebP чи JPEG. Сайт визначає тип за вмістом файлу, а не за його назвою.";
const DAMAGED: &str =
    "Файл картинки пошкоджений або обрізаний. Збережіть його ще раз у графічному редакторі.";
const SVG: &str =
    "SVG не приймається: такий файл може містити код. Збережіть картинку як PNG або WebP.";

fn too_many_frames() -> String {
    format!("Забагато кадрів: дозволено щонайбільше {MAX_FRAMES}.")
}

/// Rebuilds a picture, or explains in plain words why it is refused.
///
/// # Errors
/// Returns a message for the person uploading the file.
pub fn clean(bytes: &[u8]) -> Result<Cleaned, String> {
    match bytes {
        [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, ..] => png(bytes),
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => gif(bytes),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => webp(bytes),
        [0xFF, 0xD8, 0xFF, ..] => jpeg(bytes),
        _ if looks_like_svg(bytes) => Err(SVG.into()),
        _ => Err(NOT_A_PICTURE.into()),
    }
}

fn looks_like_svg(bytes: &[u8]) -> bool {
    let start = &bytes[..bytes.len().min(1024)];
    let text = String::from_utf8_lossy(start).to_lowercase();
    text.trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('<')
        && text.contains("<svg")
}

/// Refuses sizes that would make the decoder allocate too much: a small compressed file can
/// claim 50 000 × 50 000 pixels.
///
/// # Errors
/// Returns a message for the person uploading the file.
pub fn check_pixels(width: u32, height: u32, frames: usize) -> Result<(), String> {
    let one = u64::from(width) * u64::from(height);
    let all = one.saturating_mul(u64::try_from(frames.max(1)).unwrap_or(u64::MAX));
    if width == 0 || height == 0 {
        return Err(DAMAGED.into());
    }
    if one > MAX_SOURCE_PIXELS || all > MAX_TOTAL_PIXELS {
        return Err(format!(
            "Картинка завелика для обробки: {width}×{height} пікселів, кадрів: {frames}. Зменште її до 8000×5000 або менше кадрів."
        ));
    }
    Ok(())
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    let part = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([part[0], part[1], part[2], part[3]]))
}

fn le32(bytes: &[u8], at: usize) -> Option<u32> {
    let part = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([part[0], part[1], part[2], part[3]]))
}

fn le24(bytes: &[u8], at: usize) -> Option<u32> {
    let part = bytes.get(at..at.checked_add(3)?)?;
    Some(u32::from_le_bytes([part[0], part[1], part[2], 0]))
}

/// Whether a frame of an animation lies inside the picture. A larger frame would make a decoder
/// allocate far more than the picture's own size, which [`check_pixels`] limits.
fn frame_fits(canvas: (u32, u32), offset: (u32, u32), size: (u32, u32)) -> bool {
    size.0 > 0
        && size.1 > 0
        && u64::from(offset.0) + u64::from(size.0) <= u64::from(canvas.0)
        && u64::from(offset.1) + u64::from(size.1) <= u64::from(canvas.1)
}

/// CRC-32 as PNG uses it.
#[must_use]
pub fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for byte in parts.iter().flat_map(|part| part.iter()) {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// PNG blocks a picture needs: the image, its palette and transparency, colour basics and the
/// animation blocks of APNG. Text, EXIF, time, colour profiles and private blocks are dropped.
const PNG_KEEP: [&[u8; 4]; 11] = [
    b"IHDR", b"PLTE", b"IDAT", b"IEND", b"tRNS", b"gAMA", b"cHRM", b"sRGB", b"acTL", b"fcTL",
    b"fdAT",
];

fn png(bytes: &[u8]) -> Result<Cleaned, String> {
    let mut out = bytes[..8].to_vec();
    let mut at = 8;
    let mut frames = 0;
    let mut first = true;
    let mut canvas = (0, 0);
    loop {
        let length = be32(bytes, at).ok_or(DAMAGED)?;
        let length = usize::try_from(length)
            .ok()
            .filter(|&length| length <= 0x7FFF_FFFF)
            .ok_or(DAMAGED)?;
        let end = at
            .checked_add(12)
            .and_then(|end| end.checked_add(length))
            .filter(|&end| end <= bytes.len())
            .ok_or(DAMAGED)?;
        let kind = &bytes[at + 4..at + 8];
        let data = &bytes[at + 8..at + 8 + length];
        if !kind.iter().all(u8::is_ascii_alphabetic)
            || be32(bytes, at + 8 + length) != Some(crc32(&[kind, data]))
            || (first && (kind != b"IHDR" || length != 13))
        {
            return Err(DAMAGED.into());
        }
        if first {
            canvas = (be32(data, 0).ok_or(DAMAGED)?, be32(data, 4).ok_or(DAMAGED)?);
        }
        first = false;
        if kind == b"fcTL" {
            frames += 1;
            if frames > MAX_FRAMES {
                return Err(too_many_frames());
            }
            // Sequence number, width, height, x and y offsets, then timing and disposal.
            let field = |at| be32(data, at).ok_or(DAMAGED);
            if length != 26 || !frame_fits(canvas, (field(12)?, field(16)?), (field(4)?, field(8)?))
            {
                return Err(DAMAGED.into());
            }
        }
        if PNG_KEEP.iter().any(|keep| kind == keep.as_slice()) {
            out.extend_from_slice(&bytes[at..end]);
        }
        if kind == b"IEND" {
            // Whatever follows the end of the picture is not part of it.
            return Ok(Cleaned {
                bytes: out,
                frames: frames.max(1),
            });
        }
        at = end;
    }
}

/// Copies GIF sub-blocks up to and including the empty one that ends them.
fn gif_blocks(bytes: &[u8], mut at: usize, out: Option<&mut Vec<u8>>) -> Result<usize, String> {
    let start = at;
    loop {
        let size = usize::from(*bytes.get(at).ok_or(DAMAGED)?);
        at = at.checked_add(1 + size).ok_or(DAMAGED)?;
        if at > bytes.len() {
            return Err(DAMAGED.into());
        }
        if size == 0 {
            if let Some(out) = out {
                out.extend_from_slice(&bytes[start..at]);
            }
            return Ok(at);
        }
    }
}

fn gif(bytes: &[u8]) -> Result<Cleaned, String> {
    let screen = bytes.get(..13).ok_or(DAMAGED)?;
    let (width, height) = (
        u16::from_le_bytes([screen[6], screen[7]]),
        u16::from_le_bytes([screen[8], screen[9]]),
    );
    let mut at = 13;
    if screen[10] & 0x80 != 0 {
        at += 3 << ((screen[10] & 7) + 1);
    }
    let mut out = bytes.get(..at).ok_or(DAMAGED)?.to_vec();
    let mut frames = 0;
    loop {
        match *bytes.get(at).ok_or(DAMAGED)? {
            0x21 => {
                let label = *bytes.get(at + 1).ok_or(DAMAGED)?;
                let keep = match label {
                    0xF9 => true,
                    // Only the loop count of animations; other application blocks carry data.
                    0xFF => matches!(
                        bytes.get(at + 2..at + 14),
                        Some([11, rest @ ..]) if rest == b"NETSCAPE2.0" || rest == b"ANIMEXTS1.0"
                    ),
                    _ => false,
                };
                if keep {
                    out.extend_from_slice(&bytes[at..at + 2]);
                }
                at = gif_blocks(bytes, at + 2, keep.then_some(&mut out))?;
            }
            0x2C => {
                let descriptor = bytes.get(at..at + 10).ok_or(DAMAGED)?;
                let left = u16::from_le_bytes([descriptor[1], descriptor[2]]);
                let top = u16::from_le_bytes([descriptor[3], descriptor[4]]);
                let frame_width = u16::from_le_bytes([descriptor[5], descriptor[6]]);
                let frame_height = u16::from_le_bytes([descriptor[7], descriptor[8]]);
                // A frame larger than the picture would make decoders allocate for nothing.
                if u32::from(left) + u32::from(frame_width) > u32::from(width)
                    || u32::from(top) + u32::from(frame_height) > u32::from(height)
                {
                    return Err(DAMAGED.into());
                }
                frames += 1;
                if frames > MAX_FRAMES {
                    return Err(too_many_frames());
                }
                let mut next = at + 10;
                if descriptor[9] & 0x80 != 0 {
                    next += 3 << ((descriptor[9] & 7) + 1);
                }
                // The LZW code size, then the picture data.
                next += 1;
                if next > bytes.len() {
                    return Err(DAMAGED.into());
                }
                out.extend_from_slice(&bytes[at..next]);
                at = gif_blocks(bytes, next, Some(&mut out))?;
            }
            0x3B if frames > 0 => {
                out.push(0x3B);
                return Ok(Cleaned { bytes: out, frames });
            }
            _ => return Err(DAMAGED.into()),
        }
    }
}

fn webp(bytes: &[u8]) -> Result<Cleaned, String> {
    let size = usize::try_from(le32(bytes, 4).ok_or(DAMAGED)?).map_err(|_| DAMAGED)?;
    let end = size
        .checked_add(8)
        .filter(|&end| end <= bytes.len() && end >= 12)
        .ok_or(DAMAGED)?;
    let mut chunks = Vec::new();
    let mut at = 12;
    let mut frames = 0;
    let mut picture = false;
    let mut canvas = None;
    while at < end {
        let length = usize::try_from(le32(bytes, at + 4).ok_or(DAMAGED)?).map_err(|_| DAMAGED)?;
        let next = at
            .checked_add(8)
            .and_then(|next| next.checked_add(length))
            .and_then(|next| next.checked_add(length % 2))
            .filter(|&next| next <= end)
            .ok_or(DAMAGED)?;
        let kind = &bytes[at..at + 4];
        match kind {
            b"VP8 " | b"VP8L" | b"ALPH" | b"ANIM" => {
                picture |= kind != b"ANIM" && kind != b"ALPH";
                chunks.extend_from_slice(&bytes[at..next]);
            }
            b"ANMF" => {
                frames += 1;
                if frames > MAX_FRAMES {
                    return Err(too_many_frames());
                }
                // Offsets are stored halved and sizes less one, three bytes each.
                let frame = &bytes[at + 8..next];
                let field = |at| le24(frame, at).ok_or(DAMAGED);
                let offset = (field(0)? * 2, field(3)? * 2);
                let size = (field(6)? + 1, field(9)? + 1);
                if !canvas.is_some_and(|canvas| frame_fits(canvas, offset, size)) {
                    return Err(DAMAGED.into());
                }
                picture = true;
                chunks.extend_from_slice(&bytes[at..next]);
            }
            b"VP8X" => {
                let payload = &bytes[at + 8..next];
                canvas = Some((
                    le24(payload, 4).ok_or(DAMAGED)? + 1,
                    le24(payload, 7).ok_or(DAMAGED)? + 1,
                ));
                let mut header = bytes[at..next].to_vec();
                // The colour profile, EXIF and XMP blocks are dropped, so their flags go too.
                if let Some(flags) = header.get_mut(8) {
                    *flags &= !(0x20 | 0x08 | 0x04);
                }
                chunks.extend_from_slice(&header);
            }
            _ => {}
        }
        at = next;
    }
    if !picture {
        return Err(DAMAGED.into());
    }
    let mut out = b"RIFF".to_vec();
    out.extend(
        u32::try_from(chunks.len() + 4)
            .map_err(|_| DAMAGED)?
            .to_le_bytes(),
    );
    out.extend_from_slice(b"WEBP");
    out.extend(chunks);
    Ok(Cleaned {
        bytes: out,
        frames: frames.max(1),
    })
}

/// JPEG segments a picture needs: tables, frame and scan headers and the JFIF and Adobe colour
/// markers. EXIF, XMP, ICC profiles, comments and other application segments are dropped.
fn jpeg_keeps(marker: u8) -> bool {
    matches!(marker, 0xC0..=0xCF | 0xDB | 0xDD | 0xE0 | 0xEE)
}

fn jpeg(bytes: &[u8]) -> Result<Cleaned, String> {
    let mut out = vec![0xFF, 0xD8];
    let mut at = 2;
    let mut frame = false;
    loop {
        if *bytes.get(at).ok_or(DAMAGED)? != 0xFF {
            return Err(DAMAGED.into());
        }
        let marker = *bytes.get(at + 1).ok_or(DAMAGED)?;
        match marker {
            0xFF => at += 1,
            0xD9 if frame => {
                out.extend_from_slice(&[0xFF, 0xD9]);
                return Ok(Cleaned {
                    bytes: out,
                    frames: 1,
                });
            }
            0xD0..=0xD8 | 0x01 | 0xD9 => return Err(DAMAGED.into()),
            _ => {
                let length = usize::from(u16::from_be_bytes([
                    *bytes.get(at + 2).ok_or(DAMAGED)?,
                    *bytes.get(at + 3).ok_or(DAMAGED)?,
                ]));
                let end = at + 2 + length;
                if length < 2 || end > bytes.len() {
                    return Err(DAMAGED.into());
                }
                frame |= matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF);
                if jpeg_keeps(marker) || marker == 0xDA {
                    out.extend_from_slice(&bytes[at..end]);
                }
                at = end;
                if marker == 0xDA {
                    // Compressed data runs to the next marker other than a restart or a stuffed
                    // 0xFF; progressive pictures have several scans.
                    let start = at;
                    while at + 1 < bytes.len()
                        && !(bytes[at] == 0xFF
                            && !matches!(bytes[at + 1], 0x00 | 0xD0..=0xD7 | 0xFF))
                    {
                        at += 1;
                    }
                    out.extend_from_slice(&bytes[start..at]);
                }
            }
        }
    }
}

/// Width and height from a JPEG frame header.
#[must_use]
pub fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    while at + 9 < bytes.len() {
        if bytes[at] != 0xFF {
            return None;
        }
        let marker = bytes[at + 1];
        let length = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        if matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) {
            let height = u16::from_be_bytes([bytes[at + 5], bytes[at + 6]]);
            let width = u16::from_be_bytes([bytes[at + 7], bytes[at + 8]]);
            return Some((u32::from(width), u32::from(height)));
        }
        if marker == 0xDA || length < 2 {
            return None;
        }
        at += 2 + length;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = u32::try_from(data.len()).unwrap().to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend(crc32(&[kind, data]).to_be_bytes());
        out
    }

    fn png_of(width: u32, height: u32, extra: &[Vec<u8>]) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut header = width.to_be_bytes().to_vec();
        header.extend(height.to_be_bytes());
        header.extend([8, 6, 0, 0, 0]);
        out.extend(chunk(b"IHDR", &header));
        for part in extra {
            out.extend(part);
        }
        out.extend(chunk(
            b"IDAT",
            &[0x78, 0x01, 0x01, 0x00, 0x00, 0xFF, 0xFF, 0, 0, 0, 1],
        ));
        out.extend(chunk(b"IEND", &[]));
        out
    }

    const SCRIPT: &[u8] = b"<html><script>fetch('/api/v1/me')</script></html>";

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle)
    }

    #[test]
    fn crc_matches_the_png_standard() {
        assert_eq!(crc32(&[b"IEND"]), 0xAE42_6082);
    }

    #[test]
    fn a_png_loses_its_tail_and_its_text_blocks() {
        let clean_picture = png_of(64, 64, &[chunk(b"tRNS", &[0, 0])]);
        let mut polyglot = png_of(
            64,
            64,
            &[
                chunk(b"tRNS", &[0, 0]),
                chunk(b"tEXt", SCRIPT),
                chunk(b"eXIf", b"MM\0*"),
                chunk(b"zzZz", SCRIPT),
            ],
        );
        polyglot.extend_from_slice(SCRIPT);
        let cleaned = clean(&polyglot).unwrap();
        assert_eq!(cleaned.bytes, clean_picture);
        assert!(!contains(&cleaned.bytes, b"<script"));
        // A clean picture stays exactly as it was.
        assert_eq!(clean(&clean_picture).unwrap().bytes, clean_picture);
    }

    #[test]
    fn a_damaged_png_is_refused() {
        let good = png_of(8, 8, &[]);
        let mut wrong_crc = good.clone();
        let last = wrong_crc.len() - 13;
        wrong_crc[last] ^= 1;
        assert!(clean(&wrong_crc).is_err());
        assert!(clean(&good[..good.len() - 12]).is_err(), "no IEND");
        let mut huge_length = good.clone();
        huge_length[8..12].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(clean(&huge_length).is_err());
        assert!(clean(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").is_err());
    }

    #[test]
    fn a_gif_loses_comments_foreign_blocks_and_its_tail() {
        let picture: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\xff\xff\x00\x00\x00!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";
        let mut polyglot = picture[..19].to_vec();
        polyglot.extend_from_slice(b"!\xfe\x0b<script>x()\x00");
        polyglot.extend_from_slice(b"!\xff\x0bXMP DataXMP\x05<svg>\x00");
        polyglot.extend_from_slice(&picture[19..]);
        polyglot.extend_from_slice(SCRIPT);
        let cleaned = clean(&polyglot).unwrap();
        assert_eq!(cleaned.bytes, picture);
        assert_eq!(cleaned.frames, 1);
    }

    #[test]
    fn a_gif_with_too_many_or_oversized_frames_is_refused() {
        let frame: &[u8] = b",\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00";
        let mut many = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\xff\xff\x00\x00\x00".to_vec();
        for _ in 0..=MAX_FRAMES {
            many.extend_from_slice(frame);
        }
        many.push(b';');
        assert_eq!(clean(&many).unwrap_err(), too_many_frames());
        let mut wide = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\xff\xff\x00\x00\x00".to_vec();
        wide.extend_from_slice(b",\x00\x00\x00\x00\x50\xc3\x50\xc3\x00\x02\x02D\x01\x00;");
        assert!(
            clean(&wide).is_err(),
            "a 50000 × 50000 frame in a 1 × 1 GIF"
        );
    }

    #[test]
    fn an_animation_frame_larger_than_its_picture_is_refused() {
        let frame = |width: u32, height: u32| {
            let mut data = 0_u32.to_be_bytes().to_vec();
            for value in [width, height, 0, 0] {
                data.extend(value.to_be_bytes());
            }
            data.extend([0, 1, 0, 10, 0, 0]);
            chunk(b"fcTL", &data)
        };
        let control = chunk(b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0]);
        let fits = png_of(8, 8, &[control.clone(), frame(8, 8)]);
        assert_eq!(clean(&fits).unwrap().frames, 1);
        let huge = png_of(8, 8, &[control, frame(50_000, 50_000)]);
        assert_eq!(
            clean(&huge).unwrap_err(),
            DAMAGED,
            "a 50000 × 50000 APNG frame"
        );

        let webp = |frame_width: u32| {
            let vp8x = [0x12, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            let mut anmf = vec![0; 6];
            anmf.extend(&(frame_width - 1).to_le_bytes()[..3]);
            anmf.extend([0, 0, 0, 100, 0, 0, 0]);
            let mut inner = Vec::new();
            for (kind, data) in [(b"VP8X", &vp8x[..]), (b"ANMF", &anmf[..])] {
                inner.extend_from_slice(kind);
                inner.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
                inner.extend_from_slice(data);
            }
            let mut out = b"RIFF".to_vec();
            out.extend(u32::try_from(inner.len() + 4).unwrap().to_le_bytes());
            out.extend_from_slice(b"WEBP");
            out.extend(inner);
            out
        };
        assert_eq!(clean(&webp(1)).unwrap().frames, 1);
        assert_eq!(
            clean(&webp(50_000)).unwrap_err(),
            DAMAGED,
            "a 50000 px WebP frame"
        );
    }

    #[test]
    fn a_webp_loses_metadata_flags_and_its_tail() {
        let mut vp8x = vec![0x2C, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        vp8x[0] |= 0x10;
        let body = |chunks: &[(&[u8; 4], &[u8])]| {
            let mut inner = Vec::new();
            for (kind, data) in chunks {
                inner.extend_from_slice(*kind);
                inner.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
                inner.extend_from_slice(data);
                if data.len() % 2 == 1 {
                    inner.push(0);
                }
            }
            let mut out = b"RIFF".to_vec();
            out.extend(u32::try_from(inner.len() + 4).unwrap().to_le_bytes());
            out.extend_from_slice(b"WEBP");
            out.extend(inner);
            out
        };
        let picture_data = [0x2F, 0, 0, 0, 0];
        let mut polyglot = body(&[
            (b"VP8X", &vp8x),
            (b"EXIF", SCRIPT),
            (b"VP8L", &picture_data),
            (b"XMP ", SCRIPT),
        ]);
        polyglot.extend_from_slice(SCRIPT);
        let mut expected_header = vp8x.clone();
        expected_header[0] = 0x10;
        let expected = body(&[(b"VP8X", &expected_header), (b"VP8L", &picture_data)]);
        assert_eq!(clean(&polyglot).unwrap().bytes, expected);
        assert!(
            clean(&body(&[(b"EXIF", SCRIPT)])).is_err(),
            "no picture inside"
        );
    }

    #[test]
    fn a_jpeg_keeps_its_picture_only() {
        let mut picture = vec![0xFF, 0xD8];
        picture.extend([0xFF, 0xE0, 0, 4, b'J', b'F']);
        picture.extend([0xFF, 0xC0, 0, 11, 8, 0, 2, 0, 3, 1, 1, 0x11, 0]);
        picture.extend([0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0]);
        picture.extend([0x12, 0xFF, 0x00, 0x34, 0xFF, 0xD0, 0x56]);
        picture.extend([0xFF, 0xD9]);
        let mut polyglot = picture[..2].to_vec();
        polyglot.extend([0xFF, 0xE1, 0, 6, b'E', b'x', b'i', b'f']);
        polyglot.extend([0xFF, 0xFE, 0, 9]);
        polyglot.extend_from_slice(b"<script");
        polyglot.extend_from_slice(&picture[2..]);
        polyglot.extend_from_slice(SCRIPT);
        assert_eq!(clean(&polyglot).unwrap().bytes, picture);
        assert_eq!(jpeg_size(&picture), Some((3, 2)));
    }

    #[test]
    fn svg_html_and_other_files_are_refused_whatever_their_name() {
        let svg = b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>";
        assert_eq!(clean(svg).unwrap_err(), SVG);
        assert_eq!(
            clean(b"\xef\xbb\xbf  <svg onload=alert(1)>").unwrap_err(),
            SVG
        );
        assert_eq!(clean(SCRIPT).unwrap_err(), NOT_A_PICTURE);
        assert_eq!(
            clean(b"PK\x03\x04 a zip named .png").unwrap_err(),
            NOT_A_PICTURE
        );
        assert!(clean(&[]).is_err());
    }

    /// Small real pictures of every kind the site accepts: the starting points for random damage.
    fn seeds() -> Vec<Vec<u8>> {
        let gif = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\xff\xff\x00\x00\x00!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";
        let mut frame = 0_u32.to_be_bytes().to_vec();
        for value in [8_u32, 8, 0, 0] {
            frame.extend(value.to_be_bytes());
        }
        frame.extend([0, 1, 0, 10, 0, 0]);
        let apng = png_of(
            8,
            8,
            &[
                chunk(b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0]),
                chunk(b"fcTL", &frame),
            ],
        );
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, b'J', b'F'];
        jpeg.extend([0xFF, 0xC0, 0, 11, 8, 0, 2, 0, 3, 1, 1, 0x11, 0]);
        jpeg.extend([0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0, 0x12, 0xFF, 0x00, 0x34]);
        jpeg.extend([0xFF, 0xD0, 0x56, 0xFF, 0xD9]);
        let mut webp = b"RIFF\x2e\x00\x00\x00WEBPVP8X\x0a\x00\x00\x00\x12".to_vec();
        webp.extend([0; 9]);
        webp.extend(b"ANMF\x10\x00\x00\x00");
        webp.extend([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 100, 0, 0, 0]);
        vec![
            png_of(8, 8, &[chunk(b"tEXt", b"k\0v")]),
            apng,
            gif.to_vec(),
            jpeg,
            webp,
        ]
    }

    #[test]
    fn the_seeds_are_accepted() {
        for (index, seed) in seeds().iter().enumerate() {
            assert!(clean(seed).is_ok(), "seed {index}: {:?}", clean(seed));
        }
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(3_000))]
        /// Random damage to real pictures (the same check as the fuzz target in `fuzz/`, В-714):
        /// never a panic, and whatever is accepted is no longer than the input, rebuilds to
        /// exactly itself and has at least one frame.
        #[test]
        fn damaged_pictures_never_break_the_rebuilder(
            seed in 0..5_usize,
            edits in proptest::collection::vec(
                (0..256_usize, proptest::prelude::any::<u8>(), 0..3_u8),
                0..8,
            ),
            cut in proptest::option::of(0..256_usize),
        ) {
            let mut data = seeds()[seed].clone();
            for (at, byte, how) in edits {
                let at = at % (data.len() + 1);
                match how {
                    0 if at < data.len() => data[at] = byte,
                    1 => data.insert(at, byte),
                    _ if at < data.len() => {
                        data.remove(at);
                    }
                    _ => {}
                }
            }
            if let Some(cut) = cut {
                data.truncate(cut);
            }
            let _ = jpeg_size(&data);
            if let Ok(cleaned) = clean(&data) {
                proptest::prop_assert!(cleaned.bytes.len() <= data.len());
                proptest::prop_assert!(cleaned.frames >= 1);
                proptest::prop_assert_eq!(clean(&cleaned.bytes), Ok(cleaned));
            }
        }
    }

    #[test]
    fn decompression_bombs_are_refused_before_decoding() {
        assert!(check_pixels(50_000, 50_000, 1).is_err());
        assert!(check_pixels(4_000, 4_000, 100).is_err());
        assert!(check_pixels(1_920, 1_080, 60).is_ok());
        assert!(check_pixels(0, 10, 1).is_err());
    }
}
