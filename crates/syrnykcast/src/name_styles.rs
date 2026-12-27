//! Paid subscribers' name styles (В-525): a gradient of two to four colour
//! zones and an optional texture over the name. Saving needs a running paid subscription, and the
//! chat shows the style only while it lasts (`chat::SELECT_VIEW`), so an ended subscription brings
//! back the plain colour by itself.

use crate::app::{App, AppError};
use syrnyk_core::name_style::NameStyle;

/// Why a style was refused; the text is for the person.
#[derive(Debug, thiserror::Error)]
pub enum StyleError {
    /// Only paid subscribers have styles.
    #[error("Градієнт і текстура імені — для передплатників каналу.")]
    NotSubscriber,
    /// Not two to four plain colours, or a strange picture.
    #[error("Виберіть від 2 до 4 кольорів.")]
    Invalid,
    /// The texture is not a picture of this site.
    #[error("Такої картинки немає. Завантажте текстуру ще раз.")]
    UnknownTexture,
    /// The database failed.
    #[error(transparent)]
    App(#[from] AppError),
}

/// Whether the person may use what subscribers get: a running subscription, or a free site where
/// everybody has it (requirement В-588).
///
/// # Errors
/// Fails when the database fails.
pub async fn subscribed(app: &App, person_id: &str) -> Result<bool, AppError> {
    if app.site().free_site {
        return Ok(true);
    }
    Ok(crate::subscriptions::status(app, person_id.to_owned())
        .await?
        .is_some())
}

/// Stores the person's name font (В-587); an empty id removes it.
///
/// # Errors
/// Refuses people without a subscription and fonts the site does not have.
pub async fn save_font(app: &App, person_id: String, font: String) -> Result<(), StyleError> {
    if !font.is_empty() {
        if syrnyk_core::name_font::find(&font).is_none() {
            return Err(StyleError::Invalid);
        }
        if !subscribed(app, &person_id).await? {
            return Err(StyleError::NotSubscriber);
        }
    }
    app.db
        .run(move |db| {
            db.execute(
                "UPDATE people SET name_font = ?2 WHERE id = ?1",
                (person_id, font),
            )
            .map(|_| ())
        })
        .await
        .map_err(AppError::from)?;
    Ok(())
}

/// Stores the person's style; an empty one removes it.
///
/// # Errors
/// Refuses people without a subscription, invalid styles and unknown pictures.
pub async fn save(app: &App, person_id: String, style: NameStyle) -> Result<(), StyleError> {
    if !style.is_empty() {
        if !style.is_valid() {
            return Err(StyleError::Invalid);
        }
        if !subscribed(app, &person_id).await? {
            return Err(StyleError::NotSubscriber);
        }
        if let Some(texture) = style.texture.clone() {
            let known: bool = app
                .db
                .run(move |db| {
                    db.query_row(
                        &format!(
                            "SELECT EXISTS(SELECT 1 FROM avatars WHERE hash = ?1) AND NOT {}",
                            crate::avatars::HIDDEN
                        ),
                        [texture],
                        |row| row.get(0),
                    )
                })
                .await
                .map_err(AppError::from)?;
            if !known {
                return Err(StyleError::UnknownTexture);
            }
        }
    }
    let text = if style.is_empty() {
        String::new()
    } else {
        serde_json::to_string(&style).map_err(AppError::from)?
    };
    app.db
        .run(move |db| {
            db.execute(
                "UPDATE people SET name_style = ?2 WHERE id = ?1",
                (person_id, text),
            )
            .map(|_| ())
        })
        .await
        .map_err(AppError::from)?;
    Ok(())
}
