//! Reading the FLV stream FFmpeg writes, tag by tag, so each tag can go to Twitch or YouTube as
//! one RTMP message (Adobe «Video File Format Specification», version 10, annex E).

/// Kinds of FLV tags, the same numbers as RTMP message types.
pub const TAG_AUDIO: u8 = 8;
/// A video tag.
pub const TAG_VIDEO: u8 = 9;
/// Script data, such as `onMetaData`.
pub const TAG_SCRIPT: u8 = 18;
/// A keyframe of 8K at 100 Mbit/s stays below this; a larger tag means the stream is broken.
/// The size field itself can say up to 16 MB.
const MAX_TAG: usize = 12 * 1024 * 1024;
const HEADER: usize = 9;
const TAG_HEADER: usize = 11;
const PREVIOUS_SIZE: usize = 4;

/// One FLV tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    /// [`TAG_AUDIO`], [`TAG_VIDEO`] or [`TAG_SCRIPT`].
    pub kind: u8,
    /// Milliseconds since the start.
    pub timestamp: u32,
    /// The tag body as RTMP carries it.
    pub data: Vec<u8>,
}

impl Tag {
    /// Whether this video tag holds a keyframe, or the decoder's set-up, which must not be lost.
    #[must_use]
    pub fn is_video_keyframe(&self) -> bool {
        self.kind == TAG_VIDEO && self.data.first().is_some_and(|byte| byte >> 4 == 1)
    }
}

/// Why the FLV stream cannot be read further.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FlvError {
    /// The stream does not start with an FLV header.
    #[error("not an FLV stream")]
    NotFlv,
    /// A tag claims an impossible size.
    #[error("broken FLV tag")]
    Broken,
}

/// Collects bytes and hands out whole tags.
#[derive(Default)]
pub struct Reader {
    buffer: Vec<u8>,
    header_done: bool,
}

impl Reader {
    /// Adds bytes and returns the tags they completed.
    ///
    /// # Errors
    /// Fails when the stream is not FLV or a tag is broken; nothing more can be read then.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<Tag>, FlvError> {
        self.buffer.extend_from_slice(bytes);
        let mut at = 0;
        if !self.header_done {
            if self.buffer.len() < HEADER + PREVIOUS_SIZE {
                return Ok(Vec::new());
            }
            if &self.buffer[..3] != b"FLV" {
                return Err(FlvError::NotFlv);
            }
            let size = u32::from_be_bytes([
                self.buffer[5],
                self.buffer[6],
                self.buffer[7],
                self.buffer[8],
            ]) as usize;
            if !(HEADER..=1024).contains(&size) {
                return Err(FlvError::NotFlv);
            }
            if self.buffer.len() < size + PREVIOUS_SIZE {
                return Ok(Vec::new());
            }
            at = size + PREVIOUS_SIZE;
            self.header_done = true;
        }
        let mut tags = Vec::new();
        while self.buffer.len() >= at + TAG_HEADER {
            let header = &self.buffer[at..at + TAG_HEADER];
            let kind = header[0] & 0x1f;
            let size =
                usize::from(header[1]) << 16 | usize::from(header[2]) << 8 | usize::from(header[3]);
            if size > MAX_TAG {
                return Err(FlvError::Broken);
            }
            let timestamp = u32::from(header[7]) << 24
                | u32::from(header[4]) << 16
                | u32::from(header[5]) << 8
                | u32::from(header[6]);
            let end = at + TAG_HEADER + size + PREVIOUS_SIZE;
            if self.buffer.len() < end {
                break;
            }
            tags.push(Tag {
                kind,
                timestamp,
                data: self.buffer[at + TAG_HEADER..at + TAG_HEADER + size].to_vec(),
            });
            at = end;
        }
        self.buffer.drain(..at);
        Ok(tags)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag_bytes(kind: u8, timestamp: u32, data: &[u8]) -> Vec<u8> {
        let size = data.len() as u32;
        let mut out = vec![kind];
        out.extend_from_slice(&size.to_be_bytes()[1..]);
        out.extend_from_slice(&timestamp.to_be_bytes()[1..]);
        out.push((timestamp >> 24) as u8);
        out.extend_from_slice(&[0, 0, 0]);
        out.extend_from_slice(data);
        out.extend_from_slice(&(size + 11).to_be_bytes());
        out
    }

    fn stream() -> Vec<u8> {
        let mut out = b"FLV\x01\x05\x00\x00\x00\x09\x00\x00\x00\x00".to_vec();
        out.extend(tag_bytes(TAG_SCRIPT, 0, b"meta"));
        out.extend(tag_bytes(TAG_VIDEO, 33, &[0x17, 0, 0, 0, 0]));
        out.extend(tag_bytes(TAG_AUDIO, 0x0123_4567, &[0xaf, 1, 2]));
        out
    }

    #[test]
    fn tags_come_out_whole_however_the_bytes_arrive() {
        let bytes = stream();
        for step in [1, 2, 7, 13, bytes.len()] {
            let mut reader = Reader::default();
            let mut tags = Vec::new();
            for piece in bytes.chunks(step) {
                tags.extend(reader.push(piece).unwrap());
            }
            assert_eq!(tags.len(), 3, "in pieces of {step}");
            assert_eq!(tags[0].data, b"meta");
            assert!(tags[1].is_video_keyframe());
            assert_eq!(tags[1].timestamp, 33);
            assert_eq!(tags[2].timestamp, 0x0123_4567, "extended timestamp byte");
            assert!(!tags[2].is_video_keyframe());
        }
    }

    #[test]
    fn something_else_than_flv_is_refused() {
        let mut reader = Reader::default();
        assert_eq!(reader.push(b"RIFF0000WAVEfmt "), Err(FlvError::NotFlv));
        let mut reader = Reader::default();
        let mut bytes = b"FLV\x01\x05\x00\x00\x00\x09\x00\x00\x00\x00".to_vec();
        bytes.extend_from_slice(&[TAG_VIDEO, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(reader.push(&bytes), Err(FlvError::Broken));
    }
}
