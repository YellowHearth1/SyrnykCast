//! Fonts for a paid subscriber's name (В-587, owner's decision of 25 December 2026): a small set,
//! each easy to read and with Ukrainian letters, so a person is known by their name's font as well
//! as its colour. Everybody sees the chosen font; a viewer cannot turn it off. The messages
//! themselves keep the site's one font.
//!
//! The files are in `web/assets/fonts/names/`, one per alphabet (Cyrillic, Latin), and a browser
//! fetches only the alphabet a name uses, only for a font someone in the chat has chosen.

/// One font: its id in settings, the CSS family name, and its names in Ukrainian and English.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NameFont {
    /// Stable id, stored with the person.
    pub id: &'static str,
    /// The `font-family` the site's style sheet declares.
    pub family: &'static str,
    /// Ukrainian name in the picker.
    pub name_uk: &'static str,
    /// English name in the picker.
    pub name_en: &'static str,
}

/// The fonts a subscriber may choose.
pub const FONTS: &[NameFont] = &[
    NameFont {
        id: "caveat",
        family: "SyrnykName Caveat",
        name_uk: "Рукописний (Caveat)",
        name_en: "Handwritten (Caveat)",
    },
    NameFont {
        id: "pacifico",
        family: "SyrnykName Pacifico",
        name_uk: "Каліграфічний (Pacifico)",
        name_en: "Calligraphic (Pacifico)",
    },
    NameFont {
        id: "unbounded",
        family: "SyrnykName Unbounded",
        name_uk: "Широкий (Unbounded)",
        name_en: "Wide (Unbounded)",
    },
    NameFont {
        id: "jura",
        family: "SyrnykName Jura",
        name_uk: "Технічний (Jura)",
        name_en: "Technical (Jura)",
    },
    NameFont {
        id: "montserrat-alternates",
        family: "SyrnykName Montserrat Alternates",
        name_uk: "Геометричний (Montserrat Alternates)",
        name_en: "Geometric (Montserrat Alternates)",
    },
];

/// The font with this id, if it is one of [`FONTS`].
#[must_use]
pub fn find(id: &str) -> Option<&'static NameFont> {
    FONTS.iter().find(|font| font.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_plain_and_unique() {
        for (index, font) in FONTS.iter().enumerate() {
            assert!(font.id.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'));
            assert!(FONTS[index + 1..].iter().all(|other| other.id != font.id));
        }
        assert!(find("caveat").is_some());
        assert!(find("comic").is_none());
        assert!(find("").is_none());
    }
}
