//! The streamer's own typefaces and the space behind the chat (В-322…В-325): a font file
//! uploaded to this server, so every viewer sees it at once whatever is installed on their device,
//! a separate font for the chat, and a colour, gradient or picture behind the messages.
//!
//! Viewers keep the last word: `web/assets/look.js` marks the page with `data-streamer-fonts="off"`
//! or `data-streamer-chat-bg="off"` (or turns off the whole streamer layout), and the rules this
//! module writes stop applying.

use crate::alerts::valid_hash;
use crate::look::{FontChoice, Rgb};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// Family name of the streamer's site font inside the style sheet.
pub const SITE_FAMILY: &str = "SyrnykStreamerFont";
/// Family name of the streamer's chat font inside the style sheet.
pub const CHAT_FAMILY: &str = "SyrnykStreamerChatFont";
/// Highest opacity, percent.
const MAX_OPACITY: u8 = 100;
/// Largest gradient angle, degrees.
const MAX_ANGLE: u16 = 359;

/// What lies behind the chat messages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatFill {
    /// The theme's panel colour, as without this setting.
    #[default]
    Theme,
    /// One colour.
    Color,
    /// A gradient of two colours.
    Gradient,
    /// The streamer's picture or GIF.
    Image,
}

/// Fonts and the chat background the streamer chose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnLook {
    /// Uploaded font file (stored hash) for the whole site; none keeps the layout's font.
    pub font_file: Option<String>,
    /// Font of the chat; none uses the site's font.
    pub chat_font: Option<FontChoice>,
    /// Uploaded font file for the chat, used instead of `chat_font`.
    pub chat_font_file: Option<String>,
    /// What lies behind the messages.
    pub chat_fill: ChatFill,
    /// Colour, or the gradient's start.
    pub chat_color: Rgb,
    /// Gradient end.
    pub chat_color_to: Rgb,
    /// Gradient direction, degrees.
    pub chat_angle: u16,
    /// Picture or GIF (stored hash).
    pub chat_image: Option<String>,
    /// How much of the background shows, percent; the text always stays solid.
    pub chat_opacity: u8,
}

impl Default for OwnLook {
    fn default() -> Self {
        Self {
            font_file: None,
            chat_font: None,
            chat_font_file: None,
            chat_fill: ChatFill::Theme,
            chat_color: Rgb(0x1b, 0x16, 0x2a),
            chat_color_to: Rgb(0x0f, 0x2a, 0x3a),
            chat_angle: 180,
            chat_image: None,
            chat_opacity: 100,
        }
    }
}

impl OwnLook {
    /// Drops malformed file names and brings numbers into range, so the style sheet built from
    /// these settings can never break out of its declarations.
    pub fn sanitize(&mut self) {
        for file in [
            &mut self.font_file,
            &mut self.chat_font_file,
            &mut self.chat_image,
        ] {
            if file.as_deref().is_some_and(|hash| !valid_hash(hash)) {
                *file = None;
            }
        }
        if self.chat_fill == ChatFill::Image && self.chat_image.is_none() {
            self.chat_fill = ChatFill::Theme;
        }
        self.chat_opacity = self.chat_opacity.min(MAX_OPACITY);
        self.chat_angle = self.chat_angle.min(MAX_ANGLE);
    }

    /// Whether viewers have anything of this to switch off.
    #[must_use]
    pub const fn has_fonts(&self) -> bool {
        self.font_file.is_some() || self.chat_font.is_some() || self.chat_font_file.is_some()
    }

    /// Whether the chat has a background of its own.
    #[must_use]
    pub fn has_chat_background(&self) -> bool {
        self.chat_fill != ChatFill::Theme
    }

    /// Style rules for the streamer's page look. `site_stack` is the layout's own font, used
    /// behind the uploaded one for letters the file lacks.
    #[must_use]
    pub fn css(&self, site_stack: &str) -> String {
        let mut css = String::new();
        for (family, file) in [
            (SITE_FAMILY, &self.font_file),
            (CHAT_FAMILY, &self.chat_font_file),
        ] {
            if let Some(hash) = file {
                let _ = writeln!(
                    css,
                    "@font-face {{ font-family: \"{family}\"; src: url(\"/avatars/{hash}\"); font-display: swap; }}"
                );
            }
        }
        let site = self.font_file.as_ref().map_or_else(
            || site_stack.to_owned(),
            |_| format!("\"{SITE_FAMILY}\", {site_stack}"),
        );
        let chat = match (&self.chat_font_file, self.chat_font) {
            (Some(_), _) => Some(format!("\"{CHAT_FAMILY}\", {site}")),
            (None, Some(choice)) => Some(choice.stack().to_owned()),
            (None, None) => None,
        };
        let fonts = ":root:not([data-streamer-layout=\"off\"]):not([data-streamer-fonts=\"off\"])";
        if self.font_file.is_some() || chat.is_some() {
            let _ = write!(css, "{fonts} {{ ");
            if self.font_file.is_some() {
                let _ = write!(css, "--font: {site}; ");
            }
            if let Some(chat) = chat {
                let _ = write!(css, "--chat-font: {chat}; ");
            }
            css.push_str("}\n");
        }
        if let Some(background) = self.chat_background() {
            let _ = writeln!(
                css,
                ":root:not([data-streamer-layout=\"off\"]):not([data-streamer-chat-bg=\"off\"]) {{ --chat-bg: {background}; --chat-bg-opacity: {}; }}",
                f32::from(self.chat_opacity) / 100.0
            );
        }
        css
    }

    fn chat_background(&self) -> Option<String> {
        match self.chat_fill {
            ChatFill::Theme => None,
            ChatFill::Color => Some(self.chat_color.to_hex()),
            ChatFill::Gradient => Some(format!(
                "linear-gradient({}deg, {}, {})",
                self.chat_angle,
                self.chat_color.to_hex(),
                self.chat_color_to.to_hex()
            )),
            ChatFill::Image => self
                .chat_image
                .as_ref()
                .map(|hash| format!("url(\"/avatars/{hash}\") center / cover no-repeat")),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const FONT: &str = "1111111111111111111111111111111111111111111111111111111111111111";
    const PICTURE: &str = "2222222222222222222222222222222222222222222222222222222222222222";

    #[test]
    fn nothing_chosen_adds_no_rules() {
        assert_eq!(OwnLook::default().css("serif"), "");
        assert!(!OwnLook::default().has_fonts());
        assert!(!OwnLook::default().has_chat_background());
    }

    #[test]
    fn an_uploaded_font_reaches_every_viewer_and_falls_back_to_the_layout_font() {
        let look = OwnLook {
            font_file: Some(FONT.into()),
            ..OwnLook::default()
        };
        let css = look.css("\"Fixel Text\", sans-serif");
        assert!(css.contains(&format!(
            "@font-face {{ font-family: \"SyrnykStreamerFont\"; src: url(\"/avatars/{FONT}\"); font-display: swap; }}"
        )));
        assert!(css.contains(":not([data-streamer-fonts=\"off\"]) { --font: \"SyrnykStreamerFont\", \"Fixel Text\", sans-serif; }"));
        assert!(!css.contains("--chat-font"));
    }

    #[test]
    fn the_chat_may_have_a_font_of_its_own() {
        let chosen = OwnLook {
            chat_font: Some(FontChoice::Mono),
            ..OwnLook::default()
        };
        assert!(
            chosen
                .css("serif")
                .contains(&format!("--chat-font: {};", FontChoice::Mono.stack()))
        );
        let uploaded = OwnLook {
            chat_font: Some(FontChoice::Mono),
            chat_font_file: Some(PICTURE.into()),
            ..OwnLook::default()
        };
        let css = uploaded.css("serif");
        assert!(
            css.contains("--chat-font: \"SyrnykStreamerChatFont\", serif;"),
            "{css}"
        );
        assert!(uploaded.has_fonts());
    }

    #[test]
    fn the_chat_background_is_switched_off_apart_from_the_fonts() {
        let look = OwnLook {
            chat_fill: ChatFill::Gradient,
            chat_opacity: 40,
            ..OwnLook::default()
        };
        let css = look.css("serif");
        assert!(css.contains(":not([data-streamer-chat-bg=\"off\"]) { --chat-bg: linear-gradient(180deg, #1b162a, #0f2a3a); --chat-bg-opacity: 0.4; }"), "{css}");
        assert!(!css.contains("data-streamer-fonts"));
        let picture = OwnLook {
            chat_fill: ChatFill::Image,
            chat_image: Some(PICTURE.into()),
            ..OwnLook::default()
        };
        assert!(
            picture
                .css("serif")
                .contains(&format!("url(\"/avatars/{PICTURE}\")"))
        );
    }

    #[test]
    fn malformed_files_and_numbers_cannot_reach_the_style_sheet() {
        let mut look: OwnLook = serde_json::from_str(
            r#"{"font_file": "x\"); } body { display: none", "chat_fill": "image", "chat_image": "../secret.key", "chat_opacity": 250, "chat_angle": 999}"#,
        )
        .unwrap();
        look.sanitize();
        assert_eq!(look.font_file, None);
        assert_eq!(look.chat_image, None);
        assert_eq!(
            look.chat_fill,
            ChatFill::Theme,
            "a picture background without a picture"
        );
        assert_eq!(look.chat_opacity, 100);
        assert_eq!(look.chat_angle, 359);
        assert_eq!(look.css("serif"), "");
        // Colours cannot carry CSS either: they are read only as #rrggbb.
        assert!(serde_json::from_str::<OwnLook>(r##"{"chat_color": "red;}body{"}"##).is_err());
    }
}
