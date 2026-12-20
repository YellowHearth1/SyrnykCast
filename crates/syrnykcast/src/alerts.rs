//! Settings of the on-screen alerts and the streamer's own alert sounds and fonts. The rules live
//! in `syrnyk_core::alerts`; the overlay page reads the settings from `/api/v1/alerts/settings`.

use crate::app::{App, AppError, ServerEvent};
use crate::crypto::{random_id, sha256_hex};
use crate::probe_helper::{ProbeRequest, uploads_dir};
use crate::sound_clean::{CLEAN_MIME, SoundFormat, clean_sound};
use syrnyk_core::alerts::{AlertError, AlertKind, AlertSettings, normalize};

/// Settings key of [`AlertSettings`].
const KEY: &str = "alerts";
/// Largest sound file: a whole song, of which the streamer trims the piece that plays.
pub const MAX_SOUND_BYTES: usize = 20 * 1024 * 1024;
/// Largest font file: enough for a full Cyrillic and Latin font with several styles.
pub const MAX_FONT_BYTES: usize = 4 * 1024 * 1024;

/// A request about alerts could not be carried out.
#[derive(Debug, thiserror::Error)]
pub enum AlertsError {
    /// The settings are invalid.
    #[error(transparent)]
    Invalid(#[from] AlertError),
    /// The sound file is not one the overlay can play.
    #[error("Підтримуються звуки й пісні OGG, MP3, WAV і FLAC до {} МіБ.", MAX_SOUND_BYTES / 1024 / 1024)]
    BadSound,
    /// The sound could not be rebuilt: damaged, not a sound, or the helper is busy.
    #[error("{0}")]
    DamagedSound(String),
    /// The font file is not one browsers can use.
    #[error("Підтримуються шрифти WOFF2, WOFF, TTF і OTF до {} МіБ.", MAX_FONT_BYTES / 1024 / 1024)]
    BadFont,
    /// The font is damaged or carries more than a font (В-713); the reason in plain words.
    #[error("{0}")]
    DamagedFont(&'static str),
    /// Server failure.
    #[error(transparent)]
    Internal(#[from] AppError),
}

impl From<crate::db::DbError> for AlertsError {
    fn from(error: crate::db::DbError) -> Self {
        Self::Internal(error.into())
    }
}

/// Current settings, with every kind filled in.
///
/// # Errors
/// Fails on database errors.
pub async fn settings(app: &App) -> Result<AlertSettings, AlertsError> {
    let stored: Option<AlertSettings> = app.load_setting(KEY).await?;
    // Stored settings were checked when saved; normalising again fills in kinds added since.
    Ok(normalize(stored.unwrap_or_default()).unwrap_or_default())
}

/// Checks and stores settings, then tells open overlays to reload them.
///
/// # Errors
/// Fails on invalid settings or database errors.
pub async fn save(app: &App, settings: AlertSettings) -> Result<AlertSettings, AlertsError> {
    let settings = normalize(settings)?;
    app.save_setting(KEY, &settings).await?;
    app.publish(ServerEvent::AlertsChanged);
    Ok(settings)
}

/// Shows a sample alert of one kind, or of one of its variations, in every open overlay.
pub fn test(app: &App, kind: AlertKind, variant: Option<usize>) {
    app.publish(ServerEvent::AlertTest { kind, variant });
}

/// The streamer's own CSS for the overlay page.
///
/// # Errors
/// Fails on database errors.
pub async fn custom_css(app: &App) -> Result<String, AlertsError> {
    Ok(settings(app).await?.custom_css)
}

/// The media type of a sound file from its first bytes; none for anything else.
#[must_use]
pub fn sound_type(bytes: &[u8]) -> Option<&'static str> {
    SoundFormat::of(bytes).map(SoundFormat::mime)
}

/// The media type of a font file from its first bytes; none for anything else.
#[must_use]
pub fn font_type(bytes: &[u8]) -> Option<&'static str> {
    match bytes.get(..4)? {
        b"wOF2" => Some("font/woff2"),
        b"wOFF" => Some("font/woff"),
        b"OTTO" => Some("font/otf"),
        [0, 1, 0, 0] | b"true" => Some("font/ttf"),
        _ => None,
    }
}

/// Rebuilds a sound without covers, tags or tail (requirement В-713), stores it with the other
/// media and returns its hash.
///
/// # Errors
/// Fails for files that are not OGG, MP3, WAV or FLAC, are too large, are damaged, or cannot be
/// stored.
pub async fn store_sound(app: &App, bytes: Vec<u8>) -> Result<String, AlertsError> {
    if bytes.len() > MAX_SOUND_BYTES {
        return Err(AlertsError::BadSound);
    }
    let format = SoundFormat::of(&bytes).ok_or(AlertsError::BadSound)?;
    let clean = rebuild_sound(app, format, &bytes).await?;
    if !clean.starts_with(b"OggS") || clean.len() > MAX_SOUND_BYTES {
        return Err(AlertsError::BadSound);
    }
    store(app, CLEAN_MIME, clean).await
}

/// Runs FFmpeg on the upload, in the isolated helper when it is available.
async fn rebuild_sound(
    app: &App,
    format: SoundFormat,
    bytes: &[u8],
) -> Result<Vec<u8>, AlertsError> {
    let folder = uploads_dir(&app.config.data_dir);
    let failed = |error: std::io::Error| AlertsError::Internal(error.into());
    tokio::fs::create_dir_all(&folder).await.map_err(failed)?;
    let name = random_id().map_err(|error| AlertsError::Internal(error.into()))?;
    let source = folder.join(format!("{name}.src"));
    let target = folder.join(format!("{name}.ogg"));
    tokio::fs::write(&source, bytes).await.map_err(failed)?;
    let result = match app.probe.get() {
        Some(helper) => {
            let answer = helper
                .request(&ProbeRequest::CleanSound {
                    format,
                    name: name.clone(),
                })
                .await;
            match answer {
                Some(value) if value["ok"] == true => Ok(()),
                Some(value) => Err(value["error"]
                    .as_str()
                    .unwrap_or("Не вдалося прочитати звук.")
                    .to_owned()),
                None => Err("Обробка звуків зараз недоступна.".to_owned()),
            }
        }
        None => clean_sound(&app.config.media.ffmpeg, format, &source, &target).await,
    };
    let clean = tokio::fs::read(&target).await;
    // Temporary files may be absent after a failed run.
    let _ = tokio::fs::remove_file(&source).await;
    let _ = tokio::fs::remove_file(&target).await;
    result.map_err(AlertsError::DamagedSound)?;
    clean.map_err(failed)
}

/// Stores a font with the other media and returns its hash.
///
/// # Errors
/// Fails for files that are not WOFF2, WOFF, TTF or OTF, are too large, are not whole fonts
/// ([`syrnyk_core::font_check`]), or cannot be stored. Whatever follows the end of a TTF or OTF
/// font is dropped before it is stored.
pub async fn store_font(app: &App, mut bytes: Vec<u8>) -> Result<String, AlertsError> {
    if bytes.len() > MAX_FONT_BYTES || font_type(&bytes).is_none() {
        return Err(AlertsError::BadFont);
    }
    let checked = syrnyk_core::font_check::check_font(&bytes).map_err(AlertsError::DamagedFont)?;
    bytes.truncate(checked.len);
    store(app, checked.kind.mime(), bytes).await
}

/// Keeps a checked file in the media table, named by its hash, and returns the hash.
async fn store(app: &App, mime: &'static str, bytes: Vec<u8>) -> Result<String, AlertsError> {
    let hash = sha256_hex(&bytes);
    let row = (hash.clone(), mime, bytes, syrnyk_bridge::now_ms());
    app.db
        .run(move |db| {
            db.execute(
                "INSERT OR IGNORE INTO avatars (hash, mime, data, created_at) VALUES (?1, ?2, ?3, ?4)",
                row,
            )
            .map(|_| ())
        })
        .await?;
    Ok(hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_recognised_by_their_first_bytes() {
        assert_eq!(sound_type(b"OggS\0\x02rest"), Some("audio/ogg"));
        assert_eq!(sound_type(b"RIFF\x24\0\0\0WAVEfmt "), Some("audio/wav"));
        assert_eq!(sound_type(b"ID3\x04\0\0"), Some("audio/mpeg"));
        assert_eq!(sound_type(&[0xFF, 0xFB, 0x90, 0x00]), Some("audio/mpeg"));
        assert_eq!(sound_type(b"fLaC\0\0\0\x22"), Some("audio/flac"));
        for wrong in [
            &b"<html><script>"[..],
            b"RIFF\x24\0\0\0AVI ",
            b"\x89PNG\r\n",
            b"",
        ] {
            assert_eq!(sound_type(wrong), None);
        }
    }

    #[test]
    fn fonts_are_recognised_by_their_first_bytes() {
        assert_eq!(font_type(b"wOF2\0\x01"), Some("font/woff2"));
        assert_eq!(font_type(b"wOFF\0\x01"), Some("font/woff"));
        assert_eq!(font_type(b"OTTO\0\x0a"), Some("font/otf"));
        assert_eq!(font_type(&[0, 1, 0, 0, 0, 0x10]), Some("font/ttf"));
        for wrong in [&b"<svg onload"[..], b"PK\x03\x04", b"wOF", b""] {
            assert_eq!(font_type(wrong), None);
        }
    }
}
