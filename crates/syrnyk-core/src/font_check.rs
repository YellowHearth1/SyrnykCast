//! Checks the structure of an uploaded font (В-713), so a font file cannot carry anything but a
//! font: every table must lie inside the file, the directory must be whole, and nothing may hide
//! after the end of the font (where a polyglot keeps HTML or a script). Fonts of TTF and OTF lose
//! such a tail; WOFF and WOFF2 state their own length, so a tail there is a damaged file.
//!
//! Only the container is read, never the outlines or the compressed data: browsers check those
//! themselves before they draw a font. Every length is checked against what is left, so a damaged
//! or hostile file is refused, not misread. The checker has no I/O, so it can be fuzzed alone
//! (В-714). The type is decided by the content, never by the file name.

/// Most tables one font may have; real fonts have about twenty.
pub const MAX_TABLES: usize = 128;

const NOT_A_FONT: &str =
    "Це не шрифт WOFF2, WOFF, TTF чи OTF. Сайт визначає тип за вмістом файлу, а не за його назвою.";
const DAMAGED: &str = "Файл шрифту пошкоджений, обрізаний або має зайві дані. Завантажте шрифт ще раз із сайту, де його взяли.";
const NO_OUTLINES: &str =
    "У шрифті немає обрисів літер (таблиць glyf чи CFF), тож браузер його не намалює.";
const PRIVATE_DATA: &str = "Шрифт WOFF несе приватні дані того, хто його зробив. Перетворіть його в WOFF2 без них, наприклад на сайті перетворення шрифтів, і завантажте ще раз.";
const COLLECTION: &str = "Збірки шрифтів (TTC) не приймаються. Завантажте один шрифт зі збірки.";

/// What kind of font the file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontKind {
    /// WOFF 2.0, the usual web font.
    Woff2,
    /// WOFF 1.0.
    Woff,
    /// OpenType with CFF outlines.
    Otf,
    /// TrueType.
    Ttf,
}

impl FontKind {
    /// The media type the font is served with.
    #[must_use]
    pub const fn mime(self) -> &'static str {
        match self {
            Self::Woff2 => "font/woff2",
            Self::Woff => "font/woff",
            Self::Otf => "font/otf",
            Self::Ttf => "font/ttf",
        }
    }
}

/// A font that passed the check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckedFont {
    /// What kind of font it is.
    pub kind: FontKind,
    /// How many bytes from the start make the font; anything after them is dropped.
    pub len: usize,
}

/// Checks a font, or explains in plain words why it is refused.
///
/// # Errors
/// Returns the reason for anything that is not a whole font of a supported kind.
pub fn check_font(data: &[u8]) -> Result<CheckedFont, &'static str> {
    match data.get(..4).ok_or(NOT_A_FONT)? {
        b"wOF2" => woff2(data).map(|len| CheckedFont {
            kind: FontKind::Woff2,
            len,
        }),
        b"wOFF" => woff(data).map(|len| CheckedFont {
            kind: FontKind::Woff,
            len,
        }),
        b"OTTO" => sfnt(data).map(|len| CheckedFont {
            kind: FontKind::Otf,
            len,
        }),
        [0, 1, 0, 0] | b"true" => sfnt(data).map(|len| CheckedFont {
            kind: FontKind::Ttf,
            len,
        }),
        b"ttcf" => Err(COLLECTION),
        _ => Err(NOT_A_FONT),
    }
}

/// Reads big-endian numbers with every length checked.
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    const fn new(data: &'a [u8], at: usize) -> Self {
        Self { data, at }
    }

    fn bytes<const N: usize>(&mut self) -> Result<[u8; N], &'static str> {
        let end = self.at.checked_add(N).ok_or(DAMAGED)?;
        let slice = self.data.get(self.at..end).ok_or(DAMAGED)?;
        self.at = end;
        let mut out = [0; N];
        out.copy_from_slice(slice);
        Ok(out)
    }

    fn u8(&mut self) -> Result<u8, &'static str> {
        Ok(self.bytes::<1>()?[0])
    }

    fn u16(&mut self) -> Result<u16, &'static str> {
        Ok(u16::from_be_bytes(self.bytes()?))
    }

    fn u32(&mut self) -> Result<u32, &'static str> {
        Ok(u32::from_be_bytes(self.bytes()?))
    }

    fn offset(&mut self) -> Result<usize, &'static str> {
        usize::try_from(self.u32()?).map_err(|_| DAMAGED)
    }

    /// The variable-length number of WOFF2: at most five bytes, no leading zeros, no overflow.
    fn base128(&mut self) -> Result<usize, &'static str> {
        let mut value: u32 = 0;
        for index in 0..5 {
            let byte = self.u8()?;
            if index == 0 && byte == 0x80 {
                return Err(DAMAGED);
            }
            if value & 0xFE00_0000 != 0 {
                return Err(DAMAGED);
            }
            value = (value << 7) | u32::from(byte & 0x7F);
            if byte & 0x80 == 0 {
                return usize::try_from(value).map_err(|_| DAMAGED);
            }
        }
        Err(DAMAGED)
    }
}

const fn round4(value: usize) -> Option<usize> {
    match value.checked_add(3) {
        Some(sum) => Some(sum & !3),
        None => None,
    }
}

/// Collects the table tags, refusing odd or repeated ones, and checks that the font has outlines.
#[derive(Default)]
struct Tags(Vec<[u8; 4]>);

impl Tags {
    fn add(&mut self, tag: [u8; 4]) -> Result<(), &'static str> {
        if !tag.iter().all(|byte| (0x20..=0x7E).contains(byte)) || self.0.contains(&tag) {
            return Err(DAMAGED);
        }
        self.0.push(tag);
        Ok(())
    }

    fn has(&self, tag: &[u8; 4]) -> bool {
        self.0.contains(tag)
    }

    fn finish(&self) -> Result<(), &'static str> {
        if !self.has(b"head") || !self.has(b"cmap") {
            return Err(DAMAGED);
        }
        if (self.has(b"glyf") && self.has(b"loca")) || self.has(b"CFF ") || self.has(b"CFF2") {
            Ok(())
        } else {
            Err(NO_OUTLINES)
        }
    }
}

fn table_count(count: u16) -> Result<usize, &'static str> {
    let count = usize::from(count);
    if count == 0 || count > MAX_TABLES {
        return Err(DAMAGED);
    }
    Ok(count)
}

/// TrueType and OpenType: the table directory, then the tables. Returns where the font ends.
fn sfnt(data: &[u8]) -> Result<usize, &'static str> {
    let mut reader = Reader::new(data, 4);
    let count = table_count(reader.u16()?)?;
    reader.at = 12;
    let directory_end = 12 + 16 * count;
    if directory_end > data.len() {
        return Err(DAMAGED);
    }
    let mut tags = Tags::default();
    let mut end = directory_end;
    for _ in 0..count {
        tags.add(reader.bytes()?)?;
        let _checksum = reader.u32()?;
        let offset = reader.offset()?;
        let length = reader.offset()?;
        let table_end = offset.checked_add(length).ok_or(DAMAGED)?;
        if offset < directory_end || table_end > data.len() {
            return Err(DAMAGED);
        }
        end = end.max(table_end);
    }
    tags.finish()?;
    // Tables are padded to four bytes; whatever lies after the last one is not the font's.
    Ok(round4(end).ok_or(DAMAGED)?.min(data.len()))
}

/// Checks the metadata and private blocks of WOFF and WOFF2 and returns where they end.
fn extra_blocks(
    data: &[u8],
    after: usize,
    (meta_offset, meta_length): (usize, usize),
    (private_offset, private_length): (usize, usize),
) -> Result<usize, &'static str> {
    if private_length > 0 || private_offset > 0 {
        return Err(PRIVATE_DATA);
    }
    if meta_length == 0 {
        return Ok(after);
    }
    let meta_end = meta_offset.checked_add(meta_length).ok_or(DAMAGED)?;
    if meta_offset < after || meta_end > data.len() {
        return Err(DAMAGED);
    }
    Ok(meta_end)
}

/// The file's own length must match, and only padding may follow the last block.
fn whole(data: &[u8], stated: usize, end: usize) -> Result<usize, &'static str> {
    if stated != data.len() || round4(end).ok_or(DAMAGED)? < data.len() {
        return Err(DAMAGED);
    }
    Ok(data.len())
}

/// WOFF 1.0: a header, a table directory and the (perhaps compressed) tables.
fn woff(data: &[u8]) -> Result<usize, &'static str> {
    let mut reader = Reader::new(data, 4);
    let flavor: [u8; 4] = reader.bytes()?;
    if flavor == *b"ttcf" {
        return Err(COLLECTION);
    }
    let stated = reader.offset()?;
    let count = table_count(reader.u16()?)?;
    if reader.u16()? != 0 {
        return Err(DAMAGED);
    }
    reader.at = 24;
    let meta = (reader.offset()?, reader.offset()?);
    let _meta_original = reader.u32()?;
    let private = (reader.offset()?, reader.offset()?);
    let directory_end = 44 + 20 * count;
    if directory_end > data.len() {
        return Err(DAMAGED);
    }
    let mut tags = Tags::default();
    let mut end = directory_end;
    for _ in 0..count {
        tags.add(reader.bytes()?)?;
        let offset = reader.offset()?;
        let compressed = reader.offset()?;
        let original = reader.offset()?;
        let _checksum = reader.u32()?;
        let table_end = offset.checked_add(compressed).ok_or(DAMAGED)?;
        if compressed > original || offset < directory_end || table_end > data.len() {
            return Err(DAMAGED);
        }
        end = end.max(table_end);
    }
    tags.finish()?;
    let end = extra_blocks(data, end, meta, private)?;
    whole(data, stated, end)
}

/// Tags WOFF2 names by number (the WOFF2 specification, table 5.1).
const KNOWN_TAGS: [&[u8; 4]; 63] = [
    b"cmap", b"head", b"hhea", b"hmtx", b"maxp", b"name", b"OS/2", b"post", b"cvt ", b"fpgm",
    b"glyf", b"loca", b"prep", b"CFF ", b"VORG", b"EBDT", b"EBLC", b"gasp", b"hdmx", b"kern",
    b"LTSH", b"PCLT", b"VDMX", b"vhea", b"vmtx", b"BASE", b"GDEF", b"GPOS", b"GSUB", b"EBSC",
    b"JSTF", b"MATH", b"CBDT", b"CBLC", b"COLR", b"CPAL", b"SVG ", b"sbix", b"acnt", b"avar",
    b"bdat", b"bloc", b"bsln", b"cvar", b"fdsc", b"feat", b"fmtx", b"fvar", b"gvar", b"hsty",
    b"just", b"lcar", b"mort", b"morx", b"opbd", b"prop", b"trak", b"Zapf", b"Silf", b"Glat",
    b"Gloc", b"Feat", b"Sill",
];

/// WOFF 2.0: a header, a packed table directory and one compressed block of all the tables.
fn woff2(data: &[u8]) -> Result<usize, &'static str> {
    let mut reader = Reader::new(data, 4);
    let flavor: [u8; 4] = reader.bytes()?;
    if flavor == *b"ttcf" {
        return Err(COLLECTION);
    }
    let stated = reader.offset()?;
    let count = table_count(reader.u16()?)?;
    if reader.u16()? != 0 {
        return Err(DAMAGED);
    }
    let _sfnt_size = reader.u32()?;
    let compressed = reader.offset()?;
    reader.at = 28;
    let meta = (reader.offset()?, reader.offset()?);
    let _meta_original = reader.u32()?;
    let private = (reader.offset()?, reader.offset()?);
    let mut tags = Tags::default();
    for _ in 0..count {
        let flags = reader.u8()?;
        let tag = match KNOWN_TAGS.get(usize::from(flags & 0x3F)) {
            Some(tag) => **tag,
            None => reader.bytes()?,
        };
        let _original = reader.base128()?;
        let version = flags >> 6;
        let null_transform = if tag == *b"glyf" || tag == *b"loca" {
            version == 3
        } else {
            version == 0
        };
        if !null_transform {
            let _transformed = reader.base128()?;
        }
        tags.add(tag)?;
    }
    tags.finish()?;
    let end = reader.at.checked_add(compressed).ok_or(DAMAGED)?;
    if compressed == 0 || end > data.len() {
        return Err(DAMAGED);
    }
    let end = extra_blocks(data, end, meta, private)?;
    whole(data, stated, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXEL: &[u8] = include_bytes!("../../../web/assets/fonts/FixelText-Regular.woff2");
    const UBUNTU: &[u8] = include_bytes!("../../../web/assets/fonts/UbuntuSans-latin.woff2");

    /// A small TrueType font: only a directory and four tables of zeros, enough for the checker.
    fn ttf() -> Vec<u8> {
        let tables: [(&[u8; 4], usize); 4] =
            [(b"cmap", 6), (b"glyf", 8), (b"head", 54), (b"loca", 4)];
        let mut out = vec![0, 1, 0, 0, 0, 4, 0, 64, 0, 2, 0, 0];
        let mut offset = 12 + 16 * tables.len();
        for (tag, length) in tables {
            out.extend_from_slice(tag);
            out.extend_from_slice(&[0; 4]);
            out.extend_from_slice(&u32::try_from(offset).unwrap().to_be_bytes());
            out.extend_from_slice(&u32::try_from(length).unwrap().to_be_bytes());
            offset = round4(offset + length).unwrap();
        }
        for (_, length) in tables {
            out.resize(round4(out.len() + length).unwrap(), 0);
        }
        out
    }

    /// The same tables as WOFF 1.0, stored uncompressed.
    fn woff_of(font: &[u8]) -> Vec<u8> {
        let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
        let directory_end = 44 + 20 * count;
        let mut header = b"wOFF".to_vec();
        header.extend_from_slice(&font[..4]);
        let mut directory = Vec::new();
        let mut body = Vec::new();
        for index in 0..count {
            let record = &font[12 + 16 * index..28 + 16 * index];
            let offset =
                usize::try_from(u32::from_be_bytes(record[8..12].try_into().unwrap())).unwrap();
            let length =
                usize::try_from(u32::from_be_bytes(record[12..16].try_into().unwrap())).unwrap();
            directory.extend_from_slice(&record[..4]);
            directory.extend_from_slice(
                &u32::try_from(directory_end + body.len())
                    .unwrap()
                    .to_be_bytes(),
            );
            directory.extend_from_slice(&record[12..16]);
            directory.extend_from_slice(&record[12..16]);
            directory.extend_from_slice(&record[4..8]);
            body.extend_from_slice(&font[offset..offset + length]);
            body.resize(round4(body.len()).unwrap(), 0);
        }
        let total = directory_end + body.len();
        header.extend_from_slice(&u32::try_from(total).unwrap().to_be_bytes());
        header.extend_from_slice(&u16::try_from(count).unwrap().to_be_bytes());
        header.resize(44, 0);
        [header, directory, body].concat()
    }

    #[test]
    fn real_web_fonts_pass_whole() {
        for font in [FIXEL, UBUNTU] {
            assert_eq!(
                check_font(font),
                Ok(CheckedFont {
                    kind: FontKind::Woff2,
                    len: font.len()
                })
            );
        }
    }

    #[test]
    fn a_truetype_font_loses_what_follows_it() {
        let font = ttf();
        assert_eq!(
            check_font(&font),
            Ok(CheckedFont {
                kind: FontKind::Ttf,
                len: font.len()
            })
        );
        let mut polyglot = font.clone();
        polyglot.extend_from_slice(b"<html><script>alert(1)</script>");
        assert_eq!(check_font(&polyglot).map(|font| font.len), Ok(font.len()));
    }

    #[test]
    fn woff_passes_and_a_tail_or_private_data_is_refused() {
        let font = woff_of(&ttf());
        assert_eq!(
            check_font(&font).map(|checked| checked.kind),
            Ok(FontKind::Woff)
        );
        let mut tail = font.clone();
        tail.extend_from_slice(b"<script>");
        assert_eq!(check_font(&tail), Err(DAMAGED));
        let mut private = font;
        private[36..40].copy_from_slice(&40_u32.to_be_bytes());
        private[40..44].copy_from_slice(&4_u32.to_be_bytes());
        assert_eq!(check_font(&private), Err(PRIVATE_DATA));
    }

    #[test]
    fn a_woff2_with_anything_after_it_is_refused() {
        let mut tail = FIXEL.to_vec();
        tail.extend_from_slice(b"<html><script>alert(1)</script>");
        assert_eq!(check_font(&tail), Err(DAMAGED));
        // Even when the stated length is fixed up to cover the tail.
        let stated = u32::try_from(tail.len()).unwrap().to_be_bytes();
        tail[8..12].copy_from_slice(&stated);
        assert_eq!(check_font(&tail), Err(DAMAGED));
    }

    #[test]
    fn wrong_or_broken_files_are_refused() {
        assert_eq!(check_font(b"<svg onload=alert(1)>"), Err(NOT_A_FONT));
        assert_eq!(check_font(b"wOF"), Err(NOT_A_FONT));
        assert_eq!(check_font(b"ttcf\0\x01\0\0"), Err(COLLECTION));
        assert_eq!(check_font(&FIXEL[..FIXEL.len() / 2]), Err(DAMAGED));
        let mut fake = b"wOF2\0\x01\0\0".to_vec();
        fake.extend(std::iter::repeat_n(3_u8, 300));
        assert_eq!(check_font(&fake), Err(DAMAGED));
        let mut outside = ttf();
        outside[12 + 8..12 + 12].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(check_font(&outside), Err(DAMAGED));
        let mut no_outlines = ttf();
        no_outlines[12 + 16..12 + 20].copy_from_slice(b"kern");
        assert_eq!(check_font(&no_outlines), Err(NO_OUTLINES));
    }

    #[test]
    fn base128_refuses_leading_zeros_and_overflow() {
        assert_eq!(Reader::new(&[0x3F], 0).base128(), Ok(63));
        assert_eq!(Reader::new(&[0x81, 0x00], 0).base128(), Ok(128));
        assert_eq!(Reader::new(&[0x80, 0x01], 0).base128(), Err(DAMAGED));
        assert_eq!(
            Reader::new(&[0x90, 0x80, 0x80, 0x80, 0x00], 0).base128(),
            Err(DAMAGED)
        );
        assert_eq!(
            Reader::new(&[0x8F, 0xFF, 0xFF, 0xFF, 0x7F], 0).base128(),
            Ok(usize::try_from(u32::MAX).unwrap())
        );
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(3_000))]

        /// Any change to a real font or a built one never panics, and a font that passes keeps
        /// no more than the file had and passes again as it is kept.
        #[test]
        fn damaged_fonts_never_panic(
            which in 0..3_usize,
            edits in proptest::collection::vec(
                (0..512_usize, proptest::prelude::any::<u8>()),
                0..8,
            ),
            cut in proptest::option::of(0..4096_usize),
        ) {
            let mut data = match which {
                0 => FIXEL.to_vec(),
                1 => ttf(),
                _ => woff_of(&ttf()),
            };
            for (at, byte) in edits {
                if let Some(slot) = data.get_mut(at) {
                    *slot = byte;
                }
            }
            if let Some(cut) = cut {
                data.truncate(cut);
            }
            if let Ok(checked) = check_font(&data) {
                proptest::prop_assert!(checked.len <= data.len());
                proptest::prop_assert_eq!(check_font(&data[..checked.len]), Ok(checked));
            }
        }
    }
}
