//! Profile pictures copied to this server, so viewers never contact other services.

use crate::app::{App, AppError};
use crate::crypto::sha256_hex;
use crate::netguard::GuardError;
use rusqlite::OptionalExtension;
use syrnyk_bridge::now_ms;
use url::Url;

/// Largest accepted picture.
pub const MAX_AVATAR_BYTES: usize = 2 * 1024 * 1024;

/// Recognises safe raster formats from their first bytes. SVG is refused because it can carry
/// scripts, and the sender's `Content-Type` is ignored because it can lie.
#[must_use]
pub fn sniff_image(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some("image/gif"),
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
        ] => Some("image/webp"),
        _ => None,
    }
}

/// Why a picture could not be used.
#[derive(Debug, thiserror::Error)]
pub enum AvatarError {
    /// Download failed.
    #[error("не вдалося завантажити зображення: {0}")]
    Fetch(#[from] GuardError),
    /// Not a supported picture.
    #[error("підтримуються лише PNG, JPEG, GIF і WebP")]
    Format,
    /// The linked account has no picture.
    #[error("у цього акаунта немає зображення")]
    Missing,
    /// Storage failed.
    #[error(transparent)]
    App(#[from] AppError),
}

/// Downloads a picture and stores it under its content hash.
pub async fn import(app: &App, source: &str) -> Result<String, AvatarError> {
    let url = Url::parse(source).map_err(|_| AvatarError::Missing)?;
    let data = app
        .guarded
        .fetch(
            &url,
            "image/png,image/jpeg,image/gif,image/webp",
            MAX_AVATAR_BYTES,
        )
        .await?;
    // A picture from another site is rebuilt like an upload (В-713).
    let data = syrnyk_core::image_clean::clean(&data)
        .map_err(|_| AvatarError::Format)?
        .bytes;
    let mime = sniff_image(&data).ok_or(AvatarError::Format)?;
    let hash = sha256_hex(&data);
    let row = (hash.clone(), mime, data, now_ms());
    app.db
        .run(move |db| db.execute("INSERT OR IGNORE INTO avatars (hash, mime, data, created_at) VALUES (?1, ?2, ?3, ?4)", row).map(|_| ()))
        .await
        .map_err(AppError::from)?;
    Ok(hash)
}

/// Reads a stored picture.
pub async fn load(app: &App, hash: String) -> Result<Option<(String, Vec<u8>)>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT mime, data FROM avatars WHERE hash = ?1",
                [hash],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
        })
        .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_raster_images_are_accepted() {
        assert_eq!(sniff_image(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(sniff_image(b"\xff\xd8\xff\xe0"), Some("image/jpeg"));
        assert_eq!(sniff_image(b"GIF89a"), Some("image/gif"));
        assert_eq!(sniff_image(b"RIFF1234WEBPVP8 "), Some("image/webp"));
        assert_eq!(
            sniff_image(b"<svg xmlns='http://www.w3.org/2000/svg'>"),
            None
        );
        assert_eq!(sniff_image(b"<html>"), None);
    }
}
