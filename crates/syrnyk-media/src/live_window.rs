//! The live window of a recording (requirement В-733): while a broadcast is recorded, FFmpeg also
//! writes the last minutes as short pieces of fragmented MP4 with an HLS playlist, so a viewer can
//! go back to a moment the current five-minute part does not yet hold — an unfinished ordinary
//! MP4 has no index and does not play. The pieces are deleted as the window moves on and when the
//! recording ends; the parts stay the recording.
//!
//! This module reads the window: the playlist, the time of its first piece and the codecs the
//! browser has to be told about. It only reads files FFmpeg wrote and never trusts a name it
//! did not check.

use serde::Serialize;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The window's folder inside the recording's folder.
pub const LIVE_FOLDER: &str = "live";
/// The playlist FFmpeg keeps up to date.
pub const LIVE_PLAYLIST: &str = "live.m3u8";
/// The piece that tells a player the codecs and the picture size.
pub const LIVE_INIT: &str = "init.mp4";
/// Seconds of each piece; a piece always begins at a keyframe, so it can be longer.
pub const LIVE_SEGMENT_SECONDS: u32 = 2;
/// The window keeps the part being written and this much before it.
pub const LIVE_EXTRA_SECONDS: u32 = 120;
/// The most of a piece read to find its time: the boxes before its pictures are small.
const HEAD_BYTES: u64 = 1 << 20;

/// One piece of the window.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Piece {
    /// File name inside the window's folder.
    pub file: String,
    /// Where it begins on the recording's timeline, in seconds.
    pub start: f64,
    /// Where it ends.
    pub end: f64,
}

/// The window as a player needs it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LiveWindow {
    /// The type to give the browser's media source, such as `video/mp4; codecs="avc1.64001f,opus"`.
    pub mime: String,
    /// The pieces, oldest first.
    pub pieces: Vec<Piece>,
    /// FFmpeg has written the last piece: the broadcast or the recording ended.
    pub ended: bool,
}

/// How many pieces the window keeps for parts of `part_seconds`.
#[must_use]
pub fn window_pieces(part_seconds: u32) -> u32 {
    (part_seconds + LIVE_EXTRA_SECONDS)
        .div_ceil(LIVE_SEGMENT_SECONDS)
        .max(10)
}

/// Whether `name` is a piece's file name as FFmpeg writes it (`seg-00012.m4s`), or the window's
/// init piece, so a name from a request or a playlist never leads outside the folder.
#[must_use]
pub fn is_window_file(name: &str) -> bool {
    name == LIVE_INIT
        || name
            .strip_prefix("seg-")
            .and_then(|rest| rest.strip_suffix(".m4s"))
            .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// Reads the window of a recording's folder; `None` while FFmpeg has not written its first piece
/// or when the files cannot be understood.
#[must_use]
pub fn read_window(recording: &Path) -> Option<LiveWindow> {
    let folder = recording.join(LIVE_FOLDER);
    let playlist = std::fs::read_to_string(folder.join(LIVE_PLAYLIST)).ok()?;
    let (listed, ended) = parse_playlist(&playlist);
    let first = listed.first()?;
    let init = read_head(&folder.join(LIVE_INIT))?;
    let tracks = read_tracks(&init)?;
    let video = tracks.iter().find(|track| track.handler == *b"vide")?;
    let head = read_head(&folder.join(&first.0))?;
    let decode_time = first_decode_time(&head, video.id)?;
    #[expect(
        clippy::cast_precision_loss,
        reason = "media times stay far below 2^52 ticks"
    )]
    let mut start = decode_time as f64 / f64::from(video.timescale);
    let pieces = listed
        .into_iter()
        .map(|(file, duration)| {
            let piece = Piece {
                file,
                start,
                end: start + duration,
            };
            start += duration;
            piece
        })
        .collect();
    let codecs: Vec<&str> = tracks.iter().map(|track| track.codec.as_str()).collect();
    Some(LiveWindow {
        mime: format!("video/mp4; codecs=\"{}\"", codecs.join(",")),
        pieces,
        ended,
    })
}

/// Whether all of a piece reached the disk: after a power cut the newest files may be empty or end
/// in the middle of a box.
#[must_use]
pub fn is_whole(path: &Path) -> bool {
    let walk = || -> std::io::Result<bool> {
        let mut file = std::fs::File::open(path)?;
        let length = file.metadata()?.len();
        let (mut at, mut media) = (0_u64, false);
        while at < length {
            let mut head = [0_u8; 16];
            file.seek(SeekFrom::Start(at))?;
            file.read_exact(&mut head[..8])?;
            let size = match be_u32(&head, 0) {
                Some(1) => {
                    file.read_exact(&mut head[8..])?;
                    be_u64(&head, 8).unwrap_or(0)
                }
                Some(size) => u64::from(size),
                None => 0,
            };
            if size < 8 {
                return Ok(false);
            }
            media |= head[4..8] == *b"mdat";
            at = at.saturating_add(size);
        }
        Ok(media && at == length)
    };
    walk().unwrap_or(false)
}

/// The pieces of an HLS playlist with their lengths, and whether it is complete. Lines that are
/// not understood are skipped; a piece with a name that is not FFmpeg's is left out.
#[must_use]
pub fn parse_playlist(text: &str) -> (Vec<(String, f64)>, bool) {
    let mut pieces = Vec::new();
    let mut duration: Option<f64> = None;
    let mut ended = false;
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            duration = rest
                .split(',')
                .next()
                .and_then(|value| value.parse().ok())
                .filter(|value: &f64| value.is_finite() && *value > 0.0);
        } else if line == "#EXT-X-ENDLIST" {
            ended = true;
        } else if !line.is_empty()
            && !line.starts_with('#')
            // The length belongs to this line only, whatever its name.
            && let Some(length) = duration.take()
            && is_window_file(line)
            && line != LIVE_INIT
        {
            pieces.push((line.to_owned(), length));
        }
    }
    (pieces, ended)
}

fn read_head(path: &Path) -> Option<Vec<u8>> {
    let mut head = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(HEAD_BYTES)
        .read_to_end(&mut head)
        .ok()?;
    Some(head)
}

/// The boxes of an MP4 byte range: type and contents. A box that runs past the end stops the walk.
fn boxes(mut data: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        let size = u32::from_be_bytes(data.get(0..4)?.try_into().ok()?);
        let kind: [u8; 4] = data.get(4..8)?.try_into().ok()?;
        let (header, total) = match size {
            0 => (8, data.len()),
            1 => (
                16,
                usize::try_from(u64::from_be_bytes(data.get(8..16)?.try_into().ok()?)).ok()?,
            ),
            _ => (8, usize::try_from(size).ok()?),
        };
        if total < header || total > data.len() {
            return None;
        }
        let contents = &data[header..total];
        data = &data[total..];
        Some((kind, contents))
    })
}

fn child<'a>(data: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(data)
        .find(|(found, _)| found == kind)
        .map(|(_, contents)| contents)
}

fn be_u32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn be_u64(data: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(data.get(at..at + 8)?.try_into().ok()?))
}

/// One track of the init piece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Track {
    pub(crate) id: u32,
    pub(crate) handler: [u8; 4],
    pub(crate) timescale: u32,
    pub(crate) codec: String,
}

/// The tracks of an init piece: id, kind (`vide`, `soun`), clock and the codec as RFC 6381 names it.
pub(crate) fn read_tracks(init: &[u8]) -> Option<Vec<Track>> {
    let moov = child(init, b"moov")?;
    let tracks: Vec<Track> = boxes(moov)
        .filter(|(kind, _)| kind == b"trak")
        .filter_map(|(_, trak)| {
            let tkhd = child(trak, b"tkhd")?;
            let id = be_u32(tkhd, if tkhd.first()? == &1 { 20 } else { 12 })?;
            let mdia = child(trak, b"mdia")?;
            let mdhd = child(mdia, b"mdhd")?;
            let timescale = be_u32(mdhd, if mdhd.first()? == &1 { 20 } else { 12 })?;
            let handler: [u8; 4] = child(mdia, b"hdlr")?.get(8..12)?.try_into().ok()?;
            let stsd = child(child(child(mdia, b"minf")?, b"stbl")?, b"stsd")?;
            // A full box: version and flags, the number of entries, then the entries.
            let (entry, contents) = boxes(stsd.get(8..)?).next()?;
            let codec = codec_name(entry, contents)?;
            (timescale > 0).then_some(Track {
                id,
                handler,
                timescale,
                codec,
            })
        })
        .collect();
    (!tracks.is_empty()).then_some(tracks)
}

/// The codec name a browser expects for a sample entry. H.264 carries its profile and level;
/// for the others the common profile is named, which browsers accept for checking support.
fn codec_name(entry: [u8; 4], contents: &[u8]) -> Option<String> {
    // A visual sample entry has 78 bytes of fields before its child boxes.
    const VISUAL: usize = 78;
    match &entry {
        b"avc1" | b"avc3" => {
            let avcc = child(contents.get(VISUAL..)?, b"avcC")?;
            Some(format!(
                "avc1.{:02x}{:02x}{:02x}",
                avcc.get(1)?,
                avcc.get(2)?,
                avcc.get(3)?
            ))
        }
        b"hvc1" | b"hev1" => Some("hvc1.1.6.L120.90".to_owned()),
        b"av01" => Some("av01.0.08M.08".to_owned()),
        b"Opus" => Some("opus".to_owned()),
        b"mp4a" => Some("mp4a.40.2".to_owned()),
        _ => None,
    }
}

/// When the first sample of `track` in a media piece is decoded, in the track's clock.
pub(crate) fn first_decode_time(piece: &[u8], track: u32) -> Option<u64> {
    let moof = child(piece, b"moof")?;
    boxes(moof)
        .filter(|(kind, _)| kind == b"traf")
        .find_map(|(_, traf)| {
            let tfhd = child(traf, b"tfhd")?;
            if be_u32(tfhd, 4)? != track {
                return None;
            }
            let tfdt = child(traf, b"tfdt")?;
            if tfdt.first()? == &1 {
                be_u64(tfdt, 4)
            } else {
                be_u32(tfdt, 4).map(u64::from)
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_playlist_gives_its_pieces_and_refuses_strange_names() {
        let text = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:12\n\
            #EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:2.000000,\nseg-00012.m4s\n#EXTINF:2.5,\nseg-00013.m4s\n\
            #EXTINF:2.0,\n../secret.m4s\n#EXTINF:2.0,\nhttps://example.com/seg-1.m4s\n#EXTINF:nan,\nseg-00014.m4s\n";
        let (pieces, ended) = parse_playlist(text);
        assert_eq!(
            pieces,
            vec![
                ("seg-00012.m4s".to_owned(), 2.0),
                ("seg-00013.m4s".to_owned(), 2.5)
            ]
        );
        assert!(!ended);
        let (_, ended) = parse_playlist(&format!("{text}#EXT-X-ENDLIST\n"));
        assert!(ended);
    }

    #[test]
    fn only_ffmpegs_own_names_are_window_files() {
        assert!(is_window_file("seg-00001.m4s"));
        assert!(is_window_file(LIVE_INIT));
        for bad in [
            "seg-.m4s",
            "seg-1.mp4",
            "../seg-1.m4s",
            "live.m3u8",
            "seg-1a.m4s",
        ] {
            assert!(!is_window_file(bad), "{bad}");
        }
        assert_eq!(window_pieces(300), 210);
        assert_eq!(window_pieces(4), 62);
    }

    #[test]
    fn broken_boxes_are_not_read_past_their_end() {
        // A box claiming more bytes than there are, then garbage.
        let broken = [0, 0, 0, 200, b'm', b'o', b'o', b'v', 1, 2, 3];
        assert!(boxes(&broken).next().is_none());
        assert!(read_tracks(&broken).is_none());
        assert!(first_decode_time(&[0, 0, 0, 8, b'm', b'o', b'o', b'f'], 1).is_none());
        // A box smaller than its own header.
        assert!(
            boxes(&[0, 0, 0, 4, b'f', b'r', b'e', b'e'])
                .next()
                .is_none()
        );
    }
}
