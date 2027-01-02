//! Rebuilds an uploaded sound (requirement В-713). FFmpeg decodes only the first audio track and
//! encodes it again as Opus in Ogg, so cover pictures, tags, chapters, other tracks and anything
//! hidden after the end of the file are left behind, and a damaged file is refused.

use crate::aside;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::time::timeout;

/// The longest sound kept; anything longer is cut, so a tiny file cannot unpack into hours.
pub const MAX_SOUND_SECONDS: u32 = 20 * 60;
/// Bit rate of the rebuilt sound: clear for songs, and 20 minutes stay under the upload limit.
const BIT_RATE: &str = "96k";
/// Encoding 20 minutes takes seconds; this stays under the isolated helper's own wait.
const FFMPEG_TIMEOUT: Duration = Duration::from_secs(80);

/// What an uploaded sound is, by its first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundFormat {
    /// Ogg (Vorbis, Opus or FLAC inside).
    Ogg,
    /// MP3, with or without an ID3 tag.
    Mp3,
    /// WAV.
    Wav,
    /// FLAC.
    Flac,
}

impl SoundFormat {
    /// The format of a sound file from its first bytes; none for anything else.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"OggS") {
            Some(Self::Ogg)
        } else if bytes.starts_with(b"fLaC") {
            Some(Self::Flac)
        } else if bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WAVE" {
            Some(Self::Wav)
        } else if bytes.starts_with(b"ID3")
            || (bytes.len() > 1 && bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0)
        {
            Some(Self::Mp3)
        } else {
            None
        }
    }

    /// Media type of the uploaded file.
    #[must_use]
    pub const fn mime(self) -> &'static str {
        match self {
            Self::Ogg => "audio/ogg",
            Self::Mp3 => "audio/mpeg",
            Self::Wav => "audio/wav",
            Self::Flac => "audio/flac",
        }
    }

    /// FFmpeg's reader for it, forced so a crafted file cannot pick another one.
    const fn demuxer(self) -> &'static str {
        match self {
            Self::Ogg => "ogg",
            Self::Mp3 => "mp3",
            Self::Wav => "wav",
            Self::Flac => "flac",
        }
    }
}

/// Media type of every rebuilt sound.
pub const CLEAN_MIME: &str = "audio/ogg";

/// Decodes `source` and writes the clean sound to `target`.
///
/// Only local files are allowed and the reader is forced, as for pictures.
///
/// # Errors
/// Returns a message for the person uploading the file.
pub async fn clean_sound(
    ffmpeg: &str,
    format: SoundFormat,
    source: &Path,
    target: &Path,
) -> Result<(), String> {
    let mut command = aside::command(ffmpeg, aside::LATER);
    command
        .args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-protocol_whitelist",
            "file",
            "-f",
            format.demuxer(),
            "-i",
        ])
        .arg(source)
        .args([
            "-map",
            "0:a:0",
            "-map_metadata",
            "-1",
            "-map_metadata:s:a:0",
            "-1",
            "-map_chapters",
            "-1",
            "-t",
            &MAX_SOUND_SECONDS.to_string(),
            "-af",
            "aformat=channel_layouts=mono|stereo",
            "-c:a",
            "libopus",
            "-b:a",
            BIT_RATE,
            "-vbr",
            "on",
            "-threads",
            "2",
            "-fflags",
            "+bitexact",
            "-flags:a",
            "+bitexact",
            "-f",
            "ogg",
        ])
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    match timeout(FFMPEG_TIMEOUT, aside::run(&mut command, aside::LATER)).await {
        Ok(Ok(status)) if status.success() => Ok(()),
        Ok(_) => Err("Не вдалося прочитати звук: файл пошкоджений або це не звук.".into()),
        Err(_) => Err("Звук обробляється занадто довго.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_format_comes_from_the_first_bytes() {
        assert_eq!(SoundFormat::of(b"OggS\0\x02rest"), Some(SoundFormat::Ogg));
        assert_eq!(
            SoundFormat::of(b"RIFF\x24\0\0\0WAVEfmt "),
            Some(SoundFormat::Wav)
        );
        assert_eq!(SoundFormat::of(b"ID3\x04\0\0"), Some(SoundFormat::Mp3));
        assert_eq!(
            SoundFormat::of(&[0xFF, 0xFB, 0x90, 0x00]),
            Some(SoundFormat::Mp3)
        );
        assert_eq!(SoundFormat::of(b"fLaC\0\0\0\x22"), Some(SoundFormat::Flac));
        assert_eq!(SoundFormat::of(b"<html>"), None);
        assert_eq!(SoundFormat::of(b"RIFF\x24\0\0\0AVI "), None);
    }
}
