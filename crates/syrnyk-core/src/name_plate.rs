//! The plate under a name in chat (В-531…В-534): a coloured
//! background behind the name, square or rounded, of one colour for everybody signed in or a
//! gradient of two to four colours for paid subscribers. Whatever is chosen, the name stays
//! readable: a plate the name disappears into is refused, and a weak contrast gets an outline
//! around the letters, black or white, whichever stands out from the name's own colours.

use crate::look::{Rgb, contrast};
use serde::{Deserialize, Serialize};

/// Most colours in a gradient plate.
pub const MAX_COLOURS: usize = 4;
/// When no part of the name reaches this contrast with any part of the plate, the name vanishes
/// into it (white on white) and the plate is refused.
pub const REFUSED_BELOW: f64 = 1.5;
/// From this contrast up the name reads well without help: the WCAG AA level for text, the same
/// the site's themes keep.
pub const READABLE_FROM: f64 = 4.5;

/// The plate's corners.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    /// Slightly rounded corners, like a tag.
    #[default]
    Square,
    /// Fully rounded ends, like a pill.
    Round,
}

/// The plate as stored and sent to pages. No colours means no plate.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NamePlate {
    /// The corners.
    pub shape: Shape,
    /// One colour, or two to four from the start of the name to its end, `#rrggbb`.
    pub colours: Vec<String>,
}

/// Why a plate is not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PlateError {
    /// Not one to four plain colours, or no name colour to compare with.
    #[error("Плашка має від 1 до 4 кольорів у вигляді #rrggbb.")]
    Invalid,
    /// The name would vanish into the plate.
    #[error("На такій плашці ім'я не видно. Виберіть плашку, контрастнішу з кольором імені.")]
    Unreadable,
}

impl NamePlate {
    /// No plate at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.colours.is_empty()
    }

    /// Two colours or more: for paid subscribers only.
    #[must_use]
    pub fn is_gradient(&self) -> bool {
        self.colours.len() > 1
    }

    fn parsed(&self) -> Option<Vec<Rgb>> {
        if !(1..=MAX_COLOURS).contains(&self.colours.len()) {
            return None;
        }
        self.colours
            .iter()
            .map(|colour| Rgb::parse(colour))
            .collect()
    }
}

/// Checks the plate against the colours the chat paints the name with (its one colour, or the
/// zones of a gradient name). `Ok(None)` — the name reads as it is; `Ok(Some(colour))` — it needs
/// an outline of that colour.
///
/// # Errors
/// [`PlateError::Invalid`] for a malformed plate or no name colour, [`PlateError::Unreadable`]
/// when the name would vanish into the plate.
pub fn outline_for(plate: &NamePlate, name_colours: &[String]) -> Result<Option<Rgb>, PlateError> {
    let plate = plate.parsed().ok_or(PlateError::Invalid)?;
    let name: Vec<Rgb> = name_colours
        .iter()
        .map(|colour| Rgb::parse(colour))
        .collect::<Option<_>>()
        .filter(|colours: &Vec<Rgb>| !colours.is_empty())
        .ok_or(PlateError::Invalid)?;
    let pairs = || {
        name.iter()
            .flat_map(|letters| plate.iter().map(move |under| contrast(*letters, *under)))
    };
    // A rainbow name on a rainbow plate meets its own colours somewhere, yet reads with an
    // outline; only a plate the whole name blends into is refused.
    if pairs().fold(0.0, f64::max) < REFUSED_BELOW {
        return Err(PlateError::Unreadable);
    }
    if pairs().fold(f64::INFINITY, f64::min) >= READABLE_FROM {
        return Ok(None);
    }
    let weakest_against = |edge: Rgb| {
        name.iter()
            .map(|letters| contrast(*letters, edge))
            .fold(f64::INFINITY, f64::min)
    };
    let (black, white) = (Rgb::from_hex(0x00_00_00), Rgb::from_hex(0xff_ff_ff));
    Ok(Some(if weakest_against(black) >= weakest_against(white) {
        black
    } else {
        white
    }))
}

/// Black or white, whichever reads best on every colour of the plate: the name of a person who
/// chose no colour, so a plate never makes it unreadable.
fn best_text(plate: &[Rgb]) -> Rgb {
    let (black, white) = (Rgb::from_hex(0x00_00_00), Rgb::from_hex(0xff_ff_ff));
    let weakest = |letters: Rgb| {
        plate
            .iter()
            .map(|under| contrast(letters, *under))
            .fold(f64::INFINITY, f64::min)
    };
    if weakest(black) >= weakest(white) {
        black
    } else {
        white
    }
}

/// A plate as the chat paints it: the plate, the text colour when the chat must pick it, and the
/// outline when the letters need one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShownPlate {
    /// The corners.
    pub shape: Shape,
    /// The plate's colours.
    pub colours: Vec<String>,
    /// Set when the name is painted this colour instead of the person's own: they chose none, or
    /// their colours no longer read on the plate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Outline around the letters, `#000000` or `#ffffff`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<String>,
}

/// How the chat shows `plate` under a name painted with `name_colours` (empty when the person
/// chose no colour). `None` for a malformed plate. Whatever the colours, the result reads: when
/// the person's colours vanish into the plate, the chat paints the name black or white instead.
#[must_use]
pub fn shown(plate: &NamePlate, name_colours: &[String]) -> Option<ShownPlate> {
    let parsed = plate.parsed()?;
    let (text, outline) = match outline_for(plate, name_colours) {
        Ok(outline) if !name_colours.is_empty() => (None, outline),
        _ => {
            let text = best_text(&parsed);
            let outline = outline_for(plate, &[text.to_hex()]).ok().flatten();
            (Some(text.to_hex()), outline)
        }
    };
    Some(ShownPlate {
        shape: plate.shape,
        colours: plate.colours.clone(),
        text,
        outline: outline.map(Rgb::to_hex),
    })
}

/// Which set of ready-made looks a preset belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    /// Light plates with dark names.
    Light,
    /// Dark plates with light names.
    Dark,
    /// Bright colours, gradients and the rainbow.
    Multi,
}

/// A ready-made name and plate that read well together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Preset {
    /// Stable id for pages.
    pub id: &'static str,
    /// The set it is shown in.
    pub category: Category,
    /// The plate's corners.
    pub shape: Shape,
    /// The name's colour, or the zones of a gradient name.
    pub name: &'static [&'static str],
    /// The plate's colours.
    pub plate: &'static [&'static str],
}

impl Preset {
    /// A gradient name or plate: for paid subscribers only.
    #[must_use]
    pub const fn for_subscribers(&self) -> bool {
        self.name.len() > 1 || self.plate.len() > 1
    }

    /// The preset as a plate to save.
    #[must_use]
    pub fn plate(&self) -> NamePlate {
        NamePlate {
            shape: self.shape,
            colours: self.plate.iter().map(|&colour| colour.to_owned()).collect(),
        }
    }
}

const RAINBOW: &[&str] = &["#ef4444", "#facc15", "#22c55e", "#3b82f6"];

/// The ready-made looks: «Світлі кольори», «Темні кольори», «Різнокольорові». Each pair reads
/// without an outline except the rainbow, which gets one by itself (tested below).
pub const PRESETS: &[Preset] = &[
    preset(
        "light-graphite",
        Category::Light,
        Shape::Square,
        &["#1f2937"],
        &["#f3f4f6"],
    ),
    preset(
        "light-peach",
        Category::Light,
        Shape::Round,
        &["#7c2d12"],
        &["#ffedd5"],
    ),
    preset(
        "light-mint",
        Category::Light,
        Shape::Square,
        &["#14532d"],
        &["#dcfce7"],
    ),
    preset(
        "light-sky",
        Category::Light,
        Shape::Round,
        &["#1e3a8a"],
        &["#dbeafe"],
    ),
    preset(
        "light-lavender",
        Category::Light,
        Shape::Square,
        &["#581c87"],
        &["#f3e8ff"],
    ),
    preset(
        "light-rose",
        Category::Light,
        Shape::Round,
        &["#831843"],
        &["#fce7f3"],
    ),
    preset(
        "light-dawn",
        Category::Light,
        Shape::Round,
        &["#3b0764"],
        &["#fde68a", "#fbcfe8"],
    ),
    preset(
        "dark-night",
        Category::Dark,
        Shape::Square,
        &["#f9fafb"],
        &["#111827"],
    ),
    preset(
        "dark-navy",
        Category::Dark,
        Shape::Round,
        &["#fde68a"],
        &["#1e3a8a"],
    ),
    preset(
        "dark-forest",
        Category::Dark,
        Shape::Square,
        &["#a7f3d0"],
        &["#064e3b"],
    ),
    preset(
        "dark-wine",
        Category::Dark,
        Shape::Round,
        &["#fbcfe8"],
        &["#500724"],
    ),
    preset(
        "dark-violet",
        Category::Dark,
        Shape::Square,
        &["#ddd6fe"],
        &["#2e1065"],
    ),
    preset(
        "dark-cocoa",
        Category::Dark,
        Shape::Round,
        &["#fed7aa"],
        &["#431407"],
    ),
    preset(
        "dark-space",
        Category::Dark,
        Shape::Round,
        &["#e0e7ff"],
        &["#1e1b4b", "#312e81", "#0f172a"],
    ),
    preset(
        "multi-red",
        Category::Multi,
        Shape::Square,
        &["#ffffff"],
        &["#dc2626"],
    ),
    preset(
        "multi-blue",
        Category::Multi,
        Shape::Round,
        &["#ffffff"],
        &["#2563eb"],
    ),
    preset(
        "multi-yellow",
        Category::Multi,
        Shape::Square,
        &["#111111"],
        &["#facc15"],
    ),
    preset(
        "multi-green",
        Category::Multi,
        Shape::Round,
        &["#052e16"],
        &["#22c55e"],
    ),
    preset(
        "multi-purple",
        Category::Multi,
        Shape::Square,
        &["#ffffff"],
        &["#9333ea"],
    ),
    preset(
        "multi-orange",
        Category::Multi,
        Shape::Round,
        &["#1c1917"],
        &["#f97316"],
    ),
    preset(
        "multi-sunset",
        Category::Multi,
        Shape::Round,
        &["#1c1917"],
        &["#fb923c", "#f472b6"],
    ),
    preset(
        "multi-sea",
        Category::Multi,
        Shape::Square,
        &["#0c0a09"],
        &["#22d3ee", "#60a5fa"],
    ),
    preset(
        "multi-rainbow",
        Category::Multi,
        Shape::Round,
        RAINBOW,
        RAINBOW,
    ),
];

const fn preset(
    id: &'static str,
    category: Category,
    shape: Shape,
    name: &'static [&'static str],
    plate: &'static [&'static str],
) -> Preset {
    Preset {
        id,
        category,
        shape,
        name,
        plate,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plate(colours: &[&str]) -> NamePlate {
        NamePlate {
            shape: Shape::Round,
            colours: colours.iter().map(|&colour| colour.to_owned()).collect(),
        }
    }

    fn name(colours: &[&str]) -> Vec<String> {
        colours.iter().map(|&colour| colour.to_owned()).collect()
    }

    const BLACK: Rgb = Rgb(0, 0, 0);
    const WHITE: Rgb = Rgb(255, 255, 255);

    #[test]
    fn a_white_name_on_a_white_plate_is_refused() {
        let refused = outline_for(&plate(&["#ffffff"]), &name(&["#ffffff"]));
        assert_eq!(refused, Err(PlateError::Unreadable));
        // Nearly white is no better.
        let refused = outline_for(&plate(&["#f4f4f4", "#ffffff"]), &name(&["#fafafa"]));
        assert_eq!(refused, Err(PlateError::Unreadable));
    }

    #[test]
    fn a_strong_contrast_needs_no_outline() {
        assert_eq!(
            outline_for(&plate(&["#ffffff"]), &name(&["#000000"])),
            Ok(None)
        );
        assert_eq!(
            outline_for(&plate(&["#1a1a2e"]), &name(&["#ffd166"])),
            Ok(None)
        );
    }

    #[test]
    fn a_weak_contrast_gets_the_outline_that_stands_out() {
        // White letters on light grey: a black outline.
        assert_eq!(
            outline_for(&plate(&["#cccccc"]), &name(&["#ffffff"])),
            Ok(Some(BLACK))
        );
        // Dark blue letters on mid grey (contrast about 2.4): a white outline.
        assert_eq!(
            outline_for(&plate(&["#5a5a5a"]), &name(&["#10105a"])),
            Ok(Some(WHITE))
        );
    }

    #[test]
    fn a_rainbow_name_on_a_rainbow_plate_reads_with_an_outline() {
        let rainbow = ["#ff3b30", "#ffcc00", "#34c759", "#007aff"];
        let outline = outline_for(&plate(&rainbow), &name(&rainbow));
        assert!(matches!(outline, Ok(Some(_))), "{outline:?}");
    }

    #[test]
    fn malformed_plates_are_refused() {
        let five = ["#000000", "#111111", "#222222", "#333333", "#444444"];
        for bad in [
            plate(&[]),
            plate(&five),
            plate(&["red"]),
            plate(&["#12345"]),
        ] {
            assert_eq!(
                outline_for(&bad, &name(&["#ffffff"])),
                Err(PlateError::Invalid),
                "{bad:?}"
            );
        }
        assert_eq!(
            outline_for(&plate(&["#000000"]), &[]),
            Err(PlateError::Invalid)
        );
    }

    #[test]
    fn a_gradient_plate_is_told_apart_and_the_shape_reads_from_json() {
        assert!(!plate(&["#000000"]).is_gradient());
        assert!(plate(&["#000000", "#ffffff"]).is_gradient());
        let stored: NamePlate =
            serde_json::from_str(r##"{"shape":"round","colours":["#ff0000"]}"##).unwrap();
        assert_eq!(stored.shape, Shape::Round);
        assert!(serde_json::from_str::<NamePlate>("{}").unwrap().is_empty());
    }

    #[test]
    fn every_preset_reads_and_only_the_rainbow_needs_an_outline() {
        for preset in PRESETS {
            let name: Vec<String> = preset.name.iter().map(|&c| c.to_owned()).collect();
            let outline = outline_for(&preset.plate(), &name);
            if preset.id == "multi-rainbow" {
                assert!(matches!(outline, Ok(Some(_))), "{}: {outline:?}", preset.id);
            } else {
                assert_eq!(outline, Ok(None), "{} needs help to read", preset.id);
            }
        }
        for category in [Category::Light, Category::Dark, Category::Multi] {
            assert!(PRESETS.iter().filter(|p| p.category == category).count() >= 6);
        }
        let mut ids: Vec<_> = PRESETS.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), PRESETS.len(), "preset ids repeat");
        assert!(PRESETS.iter().any(Preset::for_subscribers));
        assert!(!PRESETS[0].for_subscribers());
    }

    #[test]
    fn a_name_without_colour_or_lost_on_the_plate_is_painted_to_read() {
        // No colour chosen: black on a light plate, white on a dark one, nothing else needed.
        let light = shown(&plate(&["#fde68a"]), &[]).unwrap();
        assert_eq!(
            (light.text.as_deref(), light.outline),
            (Some("#000000"), None)
        );
        let dark = shown(&plate(&["#1e1b4b"]), &[]).unwrap();
        assert_eq!(dark.text.as_deref(), Some("#ffffff"));
        // A colour that vanishes (saved before the plate changed) gives way to black or white.
        let lost = shown(&plate(&["#ffffff"]), &name(&["#fefefe"])).unwrap();
        assert_eq!(lost.text.as_deref(), Some("#000000"));
        // The person's own colour stays when it reads, with an outline when it needs one.
        let own = shown(&plate(&["#cccccc"]), &name(&["#ffffff"])).unwrap();
        assert_eq!((own.text, own.outline.as_deref()), (None, Some("#000000")));
        assert!(shown(&plate(&["nope"]), &[]).is_none());
    }
}
