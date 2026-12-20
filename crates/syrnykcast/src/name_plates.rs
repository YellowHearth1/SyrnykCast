//! The plate under a name in chat (В-531…В-534). A plate of one colour
//! is for everybody signed in, a gradient for paid subscribers; the chat shows a gradient only
//! while the subscription lasts (`chat::view_from_row`). A plate the name would vanish into is
//! refused here, and so is a later name colour that would vanish into the saved plate.

use crate::achievements::parse_color;
use crate::app::{App, AppError};
use crate::name_styles::subscribed;
use serde::Deserialize;
use syrnyk_core::name_plate::{NamePlate, PlateError, outline_for};
use syrnyk_core::name_style::NameStyle;

/// Why a plate or a name was refused; the text is for the person.
#[derive(Debug, thiserror::Error)]
pub enum PlateSaveError {
    /// A plate of several colours without a subscription.
    #[error("Плашка з кількох кольорів — для передплатників каналу.")]
    NotSubscriber,
    /// A gradient name without a subscription.
    #[error("Градієнт імені — для передплатників каналу.")]
    NameNotSubscriber,
    /// A malformed colour.
    #[error("Колір має бути у вигляді #ff8800, а градієнт імені — від 2 до 4 кольорів.")]
    InvalidName,
    /// A malformed or unreadable plate.
    #[error(transparent)]
    Plate(#[from] PlateError),
    /// A new name colour vanishes into the saved plate.
    #[error("На вашій плашці таке ім'я не видно. Змініть колір імені або плашку.")]
    VanishesOnPlate,
    /// The database failed.
    #[error(transparent)]
    App(#[from] AppError),
}

/// A name saved together with the plate: a ready-made look sets both at once.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct NameChoice {
    /// One colour, or empty for none.
    pub color: String,
    /// Zones of a gradient name, or empty for none.
    pub zones: Vec<String>,
}

/// The name's saved colour and style, and whether the style is on show.
async fn current_name(
    app: &App,
    person_id: &str,
) -> Result<(Option<String>, Option<NameStyle>), AppError> {
    let person = person_id.to_owned();
    let (color, style): (String, String) = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT name_color, name_style FROM people WHERE id = ?1",
                [person],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
        })
        .await?;
    let style = serde_json::from_str::<NameStyle>(&style)
        .ok()
        .filter(NameStyle::is_valid);
    let style = match style {
        Some(style) if subscribed(app, person_id).await? => Some(style),
        _ => None,
    };
    Ok(((!color.is_empty()).then_some(color), style))
}

/// The colours the chat paints a name with: the gradient's zones, else the one colour.
fn painted(color: Option<&String>, style: Option<&NameStyle>) -> Vec<String> {
    match (style, color) {
        (Some(style), _) => style.zones.clone(),
        (None, Some(color)) => vec![color.clone()],
        (None, None) => Vec::new(),
    }
}

/// Stores the person's plate, and the name with it when `name` is given; an empty plate removes
/// it.
///
/// # Errors
/// Refuses a gradient without a subscription, malformed colours and a name that would vanish
/// into the plate.
pub async fn save(
    app: &App,
    person_id: String,
    plate: NamePlate,
    name: Option<NameChoice>,
) -> Result<(), PlateSaveError> {
    if plate.is_gradient() && !subscribed(app, &person_id).await? {
        return Err(PlateSaveError::NotSubscriber);
    }
    let (color, style) = match &name {
        Some(choice) => {
            let color = parse_color(&choice.color).map_err(|_| PlateSaveError::InvalidName)?;
            let style = if choice.zones.is_empty() {
                None
            } else {
                let style = NameStyle {
                    zones: choice
                        .zones
                        .iter()
                        .map(|zone| zone.to_ascii_lowercase())
                        .collect(),
                    texture: None,
                };
                if !style.is_valid() {
                    return Err(PlateSaveError::InvalidName);
                }
                if !subscribed(app, &person_id).await? {
                    return Err(PlateSaveError::NameNotSubscriber);
                }
                Some(style)
            };
            (color, style)
        }
        None => current_name(app, &person_id).await?,
    };
    if !plate.is_empty() {
        let colours = painted(color.as_ref(), style.as_ref());
        if colours.is_empty() {
            // Nobody's colour to compare with: the chat picks black or white; only the plate's
            // own colours are checked.
            outline_for(&plate, &["#000000".to_owned()])
                .or_else(|_| outline_for(&plate, &["#ffffff".to_owned()]))?;
        } else {
            outline_for(&plate, &colours)?;
        }
    }
    let plate_text = if plate.is_empty() {
        String::new()
    } else {
        serde_json::to_string(&plate).map_err(AppError::from)?
    };
    let name_texts = match name {
        Some(_) => Some((
            color.unwrap_or_default(),
            match style {
                Some(style) => serde_json::to_string(&style).map_err(AppError::from)?,
                None => String::new(),
            },
        )),
        None => None,
    };
    app.db
        .run(move |db| {
            let transaction = db.transaction()?;
            transaction.execute(
                "UPDATE people SET name_plate = ?2 WHERE id = ?1",
                (&person_id, plate_text),
            )?;
            if let Some((color, style)) = name_texts {
                transaction.execute(
                    "UPDATE people SET name_color = ?2, name_style = ?3 WHERE id = ?1",
                    (&person_id, color, style),
                )?;
            }
            transaction.commit()
        })
        .await
        .map_err(AppError::from)?;
    Ok(())
}

/// Checks that a new name colour (or a gradient's zones) still reads on the person's saved plate.
///
/// # Errors
/// [`PlateSaveError::VanishesOnPlate`] when it would not; database errors.
pub async fn fits(app: &App, person_id: &str, colours: Vec<String>) -> Result<(), PlateSaveError> {
    if colours.is_empty() {
        return Ok(());
    }
    let person = person_id.to_owned();
    let saved: String = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT name_plate FROM people WHERE id = ?1",
                [person],
                |row| row.get(0),
            )
        })
        .await
        .map_err(AppError::from)?;
    let Some(plate) = serde_json::from_str::<NamePlate>(&saved)
        .ok()
        .filter(|plate| !plate.is_empty())
    else {
        return Ok(());
    };
    // A gradient plate is not on show without a subscription, so nothing to vanish into.
    if plate.is_gradient() && !subscribed(app, person_id).await? {
        return Ok(());
    }
    match outline_for(&plate, &colours) {
        Err(PlateError::Unreadable) => Err(PlateSaveError::VanishesOnPlate),
        _ => Ok(()),
    }
}
