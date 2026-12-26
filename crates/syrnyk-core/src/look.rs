//! Colour themes and the adjustable look of the site.
//!
//! The streamer picks a built-in theme or their own colours, a typeface and sizes. Viewers may
//! keep that look or replace any part of it on their own device. Every built-in theme is checked
//! against the WCAG 2.2 contrast minimums in the tests below, so a theme with unreadable text
//! cannot ship. The server turns these values into CSS custom properties, and apps read the same
//! values as JSON, so the site and the apps look alike.

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt::Write as _;

/// Theme used when nothing else is chosen: the colours of BuffyHunter21's chat badges and logo
/// (В-780, docs/THEME-BADGES.md).
pub const DEFAULT_PRESET: &str = "chornytsia";

/// The default before В-780. A site that still has it and no colours of its own was never given
/// a look by its streamer, so it moves to [`DEFAULT_PRESET`] once (see `SiteSettings` in the
/// server).
pub const PREVIOUS_DEFAULT_PRESET: &str = "siryi";

/// WCAG 2.2 level AA minimum for normal text.
pub const MIN_TEXT_CONTRAST: f64 = 4.5;
/// WCAG 2.2 level AAA minimum, required from the high-contrast themes.
pub const HIGH_TEXT_CONTRAST: f64 = 7.0;

/// An sRGB colour written as `#rrggbb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Pure black.
    pub const BLACK: Self = Self(0, 0, 0);
    /// Pure white.
    pub const WHITE: Self = Self(255, 255, 255);

    /// Builds a colour from `0xRRGGBB`.
    #[must_use]
    pub const fn from_hex(value: u32) -> Self {
        Self(
            ((value >> 16) & 0xff) as u8,
            ((value >> 8) & 0xff) as u8,
            (value & 0xff) as u8,
        )
    }

    /// Reads `#rrggbb`. Other notations are refused, so nothing but a colour reaches the CSS.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(digits, 16).ok().map(Self::from_hex)
    }

    /// The colour as lowercase `#rrggbb`.
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    /// Relative luminance as defined by WCAG.
    #[must_use]
    pub fn luminance(self) -> f64 {
        let channel = |value: u8| {
            let c = f64::from(value) / 255.0;
            if c <= 0.040_45 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.0722_f64.mul_add(
            channel(self.2),
            0.2126_f64.mul_add(channel(self.0), 0.7152 * channel(self.1)),
        )
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).ok_or_else(|| D::Error::custom("a colour must look like #rrggbb"))
    }
}

/// Contrast ratio between two colours, from 1 to 21.
#[must_use]
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (first, second) = (a.luminance(), b.luminance());
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}

/// Black or white, whichever reads better on `background`.
#[must_use]
pub fn readable_on(background: Rgb) -> Rgb {
    if contrast(Rgb::BLACK, background) >= contrast(Rgb::WHITE, background) {
        Rgb::BLACK
    } else {
        Rgb::WHITE
    }
}

/// The colours a theme sets. Text colours on coloured surfaces are derived, never chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Palette {
    /// Light theme; tells browsers how to draw scroll bars and form controls.
    pub light: bool,
    /// Page background.
    pub bg: Rgb,
    /// Chat, cards and bars.
    pub panel: Rgb,
    /// Buttons and raised surfaces.
    pub raised: Rgb,
    /// Borders and dividers.
    pub line: Rgb,
    /// Main text.
    pub text: Rgb,
    /// Secondary text.
    pub muted: Rgb,
    /// Links, main buttons, focus and the game strip.
    pub accent: Rgb,
    /// Errors and dangerous actions.
    pub danger: Rgb,
    /// Success.
    pub ok: Rgb,
    /// The «live» mark and the owner badge.
    pub live: Rgb,
}

/// A pair of colours that is harder to read than the guidelines allow.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContrastProblem {
    /// Name of the text colour.
    pub foreground: &'static str,
    /// Name of the surface colour.
    pub background: &'static str,
    /// Measured ratio, rounded to two decimals.
    pub ratio: f64,
    /// Required ratio.
    pub required: f64,
}

impl Palette {
    /// Every colour the CSS uses, including the derived ones, by CSS name.
    #[must_use]
    pub fn tokens(&self) -> Vec<(&'static str, Rgb)> {
        vec![
            ("bg", self.bg),
            ("panel", self.panel),
            ("raised", self.raised),
            ("line", self.line),
            ("text", self.text),
            ("muted", self.muted),
            ("accent", self.accent),
            ("on-accent", readable_on(self.accent)),
            ("danger", self.danger),
            ("ok", self.ok),
            ("on-ok", readable_on(self.ok)),
            ("live", self.live),
            ("on-live", readable_on(self.live)),
            ("own", self.accent),
            ("on-own", readable_on(self.accent)),
        ]
    }

    /// CSS declarations for this palette, ready to put inside a rule.
    #[must_use]
    pub fn css_declarations(&self) -> String {
        let mut css = format!(
            "color-scheme: {};",
            if self.light { "light" } else { "dark" }
        );
        for (name, colour) in self.tokens() {
            let _ = write!(css, " --{name}: {};", colour.to_hex());
        }
        css
    }

    /// Text and surface pairs that fall below `text_minimum` (or the AA minimum for the others).
    #[must_use]
    pub fn problems(&self, text_minimum: f64) -> Vec<ContrastProblem> {
        let pairs = [
            ("text", self.text, "bg", self.bg, text_minimum),
            ("text", self.text, "panel", self.panel, text_minimum),
            ("text", self.text, "raised", self.raised, text_minimum),
            ("muted", self.muted, "bg", self.bg, text_minimum),
            ("muted", self.muted, "panel", self.panel, text_minimum),
            ("muted", self.muted, "raised", self.raised, text_minimum),
            ("accent", self.accent, "bg", self.bg, MIN_TEXT_CONTRAST),
            (
                "accent",
                self.accent,
                "panel",
                self.panel,
                MIN_TEXT_CONTRAST,
            ),
            (
                "on-accent",
                readable_on(self.accent),
                "accent",
                self.accent,
                MIN_TEXT_CONTRAST,
            ),
            (
                "danger",
                self.danger,
                "panel",
                self.panel,
                MIN_TEXT_CONTRAST,
            ),
            (
                "danger",
                self.danger,
                "raised",
                self.raised,
                MIN_TEXT_CONTRAST,
            ),
            ("ok", self.ok, "panel", self.panel, MIN_TEXT_CONTRAST),
            ("ok", self.ok, "raised", self.raised, MIN_TEXT_CONTRAST),
            (
                "on-ok",
                readable_on(self.ok),
                "ok",
                self.ok,
                MIN_TEXT_CONTRAST,
            ),
            (
                "on-live",
                readable_on(self.live),
                "live",
                self.live,
                MIN_TEXT_CONTRAST,
            ),
        ];
        pairs
            .into_iter()
            .filter_map(|(foreground, front, background, back, required)| {
                let ratio = contrast(front, back);
                (ratio < required).then(|| ContrastProblem {
                    foreground,
                    background,
                    ratio: (ratio * 100.0).round() / 100.0,
                    required,
                })
            })
            .collect()
    }
}

/// A theme shipped with the program.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Preset {
    /// Stable identifier used in settings and CSS.
    pub id: &'static str,
    /// Ukrainian name.
    pub name_uk: &'static str,
    /// English name.
    pub name_en: &'static str,
    /// Must reach the AAA contrast level.
    pub high_contrast: bool,
    /// Colours.
    pub palette: Palette,
}

/// Shorthand for the theme table below: hexadecimal colours in the order of [`Palette`].
const fn palette(light: bool, colours: [u32; 10]) -> Palette {
    Palette {
        light,
        bg: Rgb::from_hex(colours[0]),
        panel: Rgb::from_hex(colours[1]),
        raised: Rgb::from_hex(colours[2]),
        line: Rgb::from_hex(colours[3]),
        text: Rgb::from_hex(colours[4]),
        muted: Rgb::from_hex(colours[5]),
        accent: Rgb::from_hex(colours[6]),
        danger: Rgb::from_hex(colours[7]),
        ok: Rgb::from_hex(colours[8]),
        live: Rgb::from_hex(colours[9]),
    }
}

const fn preset(
    id: &'static str,
    name_uk: &'static str,
    name_en: &'static str,
    palette: Palette,
) -> Preset {
    Preset {
        id,
        name_uk,
        name_en,
        high_contrast: false,
        palette,
    }
}

const fn high_contrast(mut theme: Preset) -> Preset {
    theme.high_contrast = true;
    theme
}

const DARK: bool = false;
const LIGHT: bool = true;

/// Built-in themes. Colours: bg, panel, raised, line, text, muted, accent, danger, ok, live.
pub const PRESETS: &[Preset] = &[
    preset(
        "chornytsia",
        "Сирник з чорницею",
        "Syrnyk with blueberries",
        // Taken from the artist's badges and logo (docs/THEME-BADGES.md): the black ink of her
        // outlines warmed towards the browned crust for the page, sour-cream text, the yellow of the
        // badge plates as the accent, and the red berry for the live mark.
        palette(
            DARK,
            [
                0x19110a, 0x22170d, 0x352414, 0x5a3d22, 0xfff0dc, 0xc8a67d, 0xffc339, 0xff8f7a,
                0x7cd89c, 0xc91203,
            ],
        ),
    ),
    preset(
        "smetana",
        "Сметана",
        "Sour cream",
        // The light pair of «Сирник з чорницею»: the sour cream of the logo for the page, the ink
        // for text, the blueberry for links and main buttons, the same red berry for live.
        palette(
            LIGHT,
            [
                0xfff3e2, 0xfffaf3, 0xfbe5c6, 0xe3c39b, 0x1b1209, 0x6b4a2a, 0x1a50b2, 0xb3261e,
                0x1e6b3a, 0xc91203,
            ],
        ),
    ),
    preset(
        "siryi",
        "Сіра",
        "Grey",
        // Plain and neutral: calm greys and a light grey accent, nothing of anyone's brand. The
        // default of new sites until В-780.
        palette(
            DARK,
            [
                0x161618, 0x1e1e21, 0x29292d, 0x3a3a3f, 0xf2f2f3, 0xa6a6ad, 0xc9ccd1, 0xf47171,
                0x5ccf8c, 0xd42a20,
            ],
        ),
    ),
    preset(
        "syrnyk",
        "Сирник",
        "Syrnyk",
        // Warm graphite like a browned crust, cream text and a golden accent: the owner's yellow
        // and black, without borrowing another platform's greys.
        palette(
            DARK,
            [
                0x14110d, 0x1c1814, 0x2a241e, 0x3a3229, 0xf6efe3, 0xb9ad9a, 0xffc23d, 0xff7262,
                0x5fd394, 0xcc2117,
            ],
        ),
    ),
    preset(
        "syrnyk-svitlyi",
        "Сирник світлий",
        "Syrnyk light",
        palette(
            LIGHT,
            [
                0xfbf7ec, 0xffffff, 0xf0e8d2, 0xddd1b0, 0x17140c, 0x57503d, 0x8a6100, 0xb3261e,
                0x1e6b3a, 0xc40000,
            ],
        ),
    ),
    preset(
        "vuhillia",
        "Вугілля для OLED",
        "Coal for OLED",
        palette(
            DARK,
            [
                0x000000, 0x0a0a0a, 0x171717, 0x262626, 0xf5f5f5, 0xa3a3a3, 0xffc83d, 0xff5c5c,
                0x4fd18b, 0xeb0400,
            ],
        ),
    ),
    preset(
        "nich",
        "Ніч",
        "Night",
        palette(
            DARK,
            [
                0x000000, 0x0d1117, 0x1b222c, 0x27303b, 0xefeff1, 0xadadb8, 0x58a6ff, 0xff6b6b,
                0x4fd18b, 0xeb0400,
            ],
        ),
    ),
    preset(
        "grafit",
        "Графіт",
        "Graphite",
        palette(
            DARK,
            [
                0x121212, 0x1e1e1e, 0x2c2c2c, 0x3a3a3a, 0xececec, 0xb0b0b0, 0xff9640, 0xff6b6b,
                0x5cd18f, 0xeb0400,
            ],
        ),
    ),
    preset(
        "med",
        "Мед",
        "Honey",
        palette(
            DARK,
            [
                0x17120b, 0x211a10, 0x2f2618, 0x3d3220, 0xf6ecd9, 0xc4b393, 0xf5a623, 0xff6f61,
                0x7bd389, 0xe81c00,
            ],
        ),
    ),
    preset(
        "kava",
        "Кава",
        "Coffee",
        palette(
            DARK,
            [
                0x140f0c, 0x1f1814, 0x2d241e, 0x3a2f27, 0xf3e9e0, 0xc2b2a4, 0xe8c39e, 0xff7b6b,
                0x86d19a, 0xe81c00,
            ],
        ),
    ),
    preset(
        "lis",
        "Ліс",
        "Forest",
        palette(
            DARK,
            [
                0x0c1410, 0x121d17, 0x1c2b22, 0x27382d, 0xe7f2ea, 0xa3b8aa, 0x7ed957, 0xff6b6b,
                0x57d9a3, 0xeb0400,
            ],
        ),
    ),
    preset(
        "miata",
        "М'ята",
        "Mint",
        palette(
            DARK,
            [
                0x0b1515, 0x112020, 0x1a2e2e, 0x243b3b, 0xe6f5f2, 0x9fbdb7, 0x5eead4, 0xff7a7a,
                0xa3e635, 0xeb0400,
            ],
        ),
    ),
    preset(
        "more",
        "Море",
        "Sea",
        palette(
            DARK,
            [
                0x08131c, 0x0e1c28, 0x172a3a, 0x213649, 0xe4f1fb, 0x9fb7ca, 0x3fd0e0, 0xff7070,
                0x4fd18b, 0xeb0400,
            ],
        ),
    ),
    preset(
        "buzok",
        "Бузок",
        "Lilac",
        palette(
            DARK,
            [
                0x120f18, 0x1b1724, 0x282235, 0x342d44, 0xf0ebfa, 0xb3a9c9, 0xc49bff, 0xff6b81,
                0x5fd39a, 0xeb0400,
            ],
        ),
    ),
    preset(
        "sutinky",
        "Сутінки",
        "Dusk",
        palette(
            DARK,
            [
                0x100d1f, 0x19152e, 0x262042, 0x322a55, 0xeeeaff, 0xada6d6, 0xff8fb8, 0xff7a7a,
                0x6ad3a0, 0xeb0400,
            ],
        ),
    ),
    preset(
        "vyshnia",
        "Вишня",
        "Cherry",
        palette(
            DARK,
            [
                0x150c0f, 0x201216, 0x301b21, 0x3e242c, 0xf8e9ec, 0xc8a7ae, 0xff6f91, 0xff8a5c,
                0x66d49a, 0xff2a2a,
            ],
        ),
    ),
    preset(
        "nichnyk",
        "Нічник: менше синього",
        "Night light: less blue",
        palette(
            DARK,
            [
                0x16110b, 0x1d170f, 0x2a2116, 0x382c1d, 0xf0dcbc, 0xbba98a, 0xffb347, 0xff8566,
                0xb5d17a, 0xe04000,
            ],
        ),
    ),
    preset(
        "chitki",
        "Чіткі кольори для дальтонізму",
        "Clear colours for colour blindness",
        palette(
            DARK,
            [
                0x0f1115, 0x181b21, 0x252a33, 0x323946, 0xf1f3f7, 0xb0b8c6, 0x56b4e9, 0xff9b4a,
                0x3fc1a5, 0xe8590c,
            ],
        ),
    ),
    high_contrast(preset(
        "kontrast",
        "Контраст",
        "High contrast",
        palette(
            DARK,
            [
                0x000000, 0x000000, 0x1c1c1c, 0x777777, 0xffffff, 0xdddddd, 0xffe600, 0xff6b6b,
                0x5ce39a, 0xeb0400,
            ],
        ),
    )),
    high_contrast(preset(
        "kontrast-svitlyi",
        "Контраст світлий",
        "High contrast light",
        palette(
            LIGHT,
            [
                0xffffff, 0xffffff, 0xececec, 0x6b6b6b, 0x000000, 0x2b2b2b, 0x0033cc, 0xa30000,
                0x005c2a, 0xb00000,
            ],
        ),
    )),
    preset(
        "papir",
        "Папір",
        "Paper",
        palette(
            LIGHT,
            [
                0xf7f7f8, 0xffffff, 0xe9e9ec, 0xd6d6dc, 0x0e0e10, 0x53535f, 0x0b57d0, 0xc81e1e,
                0x0b7340, 0xeb0400,
            ],
        ),
    ),
    preset(
        "soniakh",
        "Соняшник",
        "Sunflower",
        palette(
            LIGHT,
            [
                0xfff8e1, 0xfffdf5, 0xf6ebc2, 0xe6d79c, 0x1d1a12, 0x5c5338, 0x7a5c00, 0xb3261e,
                0x1e6b3a, 0xc40000,
            ],
        ),
    ),
    preset(
        "pisok",
        "Пісок",
        "Sand",
        palette(
            LIGHT,
            [
                0xf5efe6, 0xfbf8f3, 0xebe2d4, 0xd9cdb9, 0x2b241b, 0x645744, 0x8a4b14, 0xb3261e,
                0x2e6b30, 0xc40000,
            ],
        ),
    ),
    preset(
        "lavanda",
        "Лаванда",
        "Lavender",
        palette(
            LIGHT,
            [
                0xf5f2fb, 0xfdfcff, 0xe9e3f5, 0xd6cdea, 0x211a33, 0x5b5175, 0x6b3fc4, 0xb3261e,
                0x22703f, 0xc40000,
            ],
        ),
    ),
    preset(
        "ranok",
        "Ранок",
        "Morning",
        palette(
            LIGHT,
            [
                0xeef7f6, 0xfbfefe, 0xdcedeb, 0xc3dcd9, 0x0f2624, 0x46605d, 0x00766c, 0xb3261e,
                0x1f6f43, 0xc40000,
            ],
        ),
    ), // Many themes of their own character, not only colours.
    preset(
        "vyshyvanka",
        "Вишиванка",
        "Embroidery",
        // Linen, black thread and the red of Ukrainian embroidery.
        palette(
            LIGHT,
            [
                0xf6f1e7, 0xfffcf6, 0xece3d1, 0xd6c8ad, 0x1b1611, 0x564c40, 0xa8111b, 0x8f2d1f,
                0x2b6a3d, 0xc1121f,
            ],
        ),
    ),
    preset(
        "synio-zhovta",
        "Синьо-жовта",
        "Blue and yellow",
        // Deep flag blue with the yellow as the accent.
        palette(
            DARK,
            [
                0x0a1d36, 0x0f2747, 0x15335c, 0x234a7c, 0xf3f6fb, 0xb3c3dc, 0xffd500, 0xff8a80,
                0x63d697, 0xe5383b,
            ],
        ),
    ),
    preset(
        "hazeta",
        "Газета",
        "Newspaper",
        // Newsprint and ink, with a printer's red.
        palette(
            LIGHT,
            [
                0xf3f0e8, 0xfbf9f4, 0xe8e3d7, 0xcbc3b2, 0x121212, 0x4a4741, 0x9d2b18, 0xa1261b,
                0x2f5e2b, 0xc0001a,
            ],
        ),
    ),
    preset(
        "terminal",
        "Термінал",
        "Terminal",
        // Green phosphor on black.
        palette(
            DARK,
            [
                0x040704, 0x0a110a, 0x111d11, 0x1f361f, 0xc9f5c6, 0x86b883, 0x3ef06e, 0xff6b6b,
                0x3ef06e, 0xff3131,
            ],
        ),
    ),
    preset(
        "khmarynka",
        "Хмаринка",
        "Little cloud",
        // Soft sky and lavender for a calm, friendly channel.
        palette(
            LIGHT,
            [
                0xf2f4fb, 0xffffff, 0xe7ebf7, 0xd0d7ec, 0x1d2333, 0x535d75, 0x4b4bc8, 0xb4233f,
                0x1f7354, 0xcc1f3a,
            ],
        ),
    ),
    // Catppuccin (https://github.com/catppuccin/palette, MIT): the four flavours as their
    // palette gives them — base, mantle, surface0, surface1, text, subtext0, mauve, red, green —
    // with red as the live mark (owner's wish of 25 December 2026, THIRD-PARTY-NOTICES). Latte's
    // muted text is subtext1, and its mauve, red and green are a shade darker, so text in them
    // reads on every Latte surface (WCAG AA). Frappé's red is too light for surface0, so its page
    // is mantle, its panels base and its buttons crust.
    preset(
        "catppuccin-latte",
        "Catppuccin Latte",
        "Catppuccin Latte",
        palette(
            LIGHT,
            [
                0xeff1f5, 0xe6e9ef, 0xdce0e8, 0xccd0da, 0x4c4f69, 0x5c5f77, 0x7529d9, 0xb80d32,
                0x2b6e1e, 0xd20f39,
            ],
        ),
    ),
    preset(
        "catppuccin-frappe",
        "Catppuccin Frappé",
        "Catppuccin Frappé",
        palette(
            DARK,
            [
                0x292c3c, 0x303446, 0x232634, 0x414559, 0xc6d0f5, 0xa5adce, 0xca9ee6, 0xe78284,
                0xa6d189, 0xe78284,
            ],
        ),
    ),
    preset(
        "catppuccin-macchiato",
        "Catppuccin Macchiato",
        "Catppuccin Macchiato",
        palette(
            DARK,
            [
                0x24273a, 0x1e2030, 0x363a4f, 0x494d64, 0xcad3f5, 0xa5adcb, 0xc6a0f6, 0xed8796,
                0xa6da95, 0xed8796,
            ],
        ),
    ),
    preset(
        "catppuccin-mocha",
        "Catppuccin Mocha",
        "Catppuccin Mocha",
        palette(
            DARK,
            [
                0x1e1e2e, 0x181825, 0x313244, 0x45475a, 0xcdd6f4, 0xa6adc8, 0xcba6f7, 0xf38ba8,
                0xa6e3a1, 0xf38ba8,
            ],
        ),
    ),
    preset(
        "retro",
        "SyrnykCast98",
        "SyrnykCast98",
        // A pale desktop teal (dark names must read on it), grey windows with raised edges and a navy title bar, in the manner of the
        // desktops of 1998; the edges and the bar are in [`preset_extra_css`].
        palette(
            LIGHT,
            [
                0xc8e8e8, 0xe2e0da, 0xf2f1ec, 0x808080, 0x000000, 0x303030, 0x000080, 0x8b0000,
                0x005a00, 0xc00000,
            ],
        ),
    ),
    preset(
        "suchasna",
        "Сучасна",
        "Modern",
        // Near-black surfaces without lines between them, rounded panels and a clear blue; the
        // rounding is in [`preset_extra_css`].
        palette(
            DARK,
            [
                0x0b0c0f, 0x14161b, 0x1d2027, 0x2a2e37, 0xeef0f4, 0x9aa1ad, 0x5b9dff, 0xff6b6b,
                0x3ecf8e, 0xff3b30,
            ],
        ),
    ),
];

/// Light theme used by «as on my device» when the device prefers light: the pair of the default.
pub const AUTO_LIGHT_PRESET: &str = "smetana";

/// Finds a built-in theme.
#[must_use]
pub fn find_preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|theme| theme.id == id)
}

/// The default theme.
#[must_use]
pub fn default_preset() -> &'static Preset {
    // The table starts with the default theme; the test below keeps it that way.
    &PRESETS[0]
}

/// Rules beyond colours for the themes that change the shape of things too (the owner's wish of
/// 25 December 2026: themes that show how different the site can look). `scope` is the selector of
/// the element that carries the theme, for example `html[data-theme="retro"]`.
#[must_use]
pub fn preset_extra_css(id: &str, scope: &str) -> String {
    let rules: &[(&str, &str)] = match id {
        "retro" => &[
            (
                "button, .card, .panel, dialog, .side, .clip-panel",
                "border-radius: 0; border: 0; box-shadow: inset -1px -1px #0a0a0a, inset 1px 1px #ffffff, inset -2px -2px #808080, inset 2px 2px #dfdfdf;",
            ),
            ("button", "background: var(--panel); color: #000000;"),
            (
                "button:active",
                "box-shadow: inset 1px 1px #0a0a0a, inset -1px -1px #ffffff, inset 2px 2px #808080, inset -2px -2px #dfdfdf;",
            ),
            (
                "button.primary",
                "background: var(--panel); color: #000000; outline: 1px solid #000000; outline-offset: -1px;",
            ),
            (
                "input, select, textarea",
                "border-radius: 0; border: 0; background: #ffffff; color: #000000; box-shadow: inset -1px -1px #ffffff, inset 1px 1px #808080, inset -2px -2px #dfdfdf, inset 2px 2px #0a0a0a;",
            ),
            // The quality list on the video keeps `color-scheme: dark` for the other themes, and
            // WebKit then draws a dark list under this theme's black text.
            (".quality select", "color-scheme: light; padding: 0 6px;"),
            (
                ".topbar",
                "background: linear-gradient(90deg, #000080, #1084d0); color: #ffffff; border-bottom: 0;",
            ),
            (".topbar a, .topbar button.ghost", "color: #ffffff;"),
            (
                ".card > h2:first-child, .panel > h3:first-child, dialog h2:first-child",
                "margin: -4px -4px 10px; padding: 3px 6px; background: linear-gradient(90deg, #000080, #1084d0); color: #ffffff; font-size: 1rem;",
            ),
        ],
        "suchasna" => &[
            (
                ".card, .panel, dialog, .clip-panel",
                "border: 0; border-radius: 16px;",
            ),
            (".side", "border-radius: 16px; margin: 8px 8px 8px 0;"),
            (
                ".player",
                "width: calc(100% - 16px); border-radius: 16px; margin: 8px;",
            ),
            ("button, input, select, textarea", "border-radius: 999px;"),
            ("textarea", "border-radius: 14px;"),
            (".topbar", "border-bottom: 0;"),
        ],
        _ => &[],
    };
    let mut css = String::new();
    for (selectors, declarations) in rules {
        let scoped: Vec<String> = selectors
            .split(',')
            .map(|selector| format!("{scope} {}", selector.trim()))
            .collect();
        let _ = writeln!(css, "{} {{ {declarations} }}", scoped.join(", "));
    }
    css
}

/// CSS with one rule per built-in theme, plus `auto`, which follows the device.
#[must_use]
pub fn presets_css() -> String {
    let mut css = String::from("/* Built-in themes, generated from syrnyk-core/src/look.rs. */\n");
    for theme in PRESETS {
        let _ = writeln!(
            css,
            ":root[data-theme=\"{}\"] {{ {} }}",
            theme.id,
            theme.palette.css_declarations()
        );
    }
    for theme in PRESETS {
        css.push_str(&preset_extra_css(
            theme.id,
            &format!("html[data-theme=\"{}\"]", theme.id),
        ));
    }
    let light = find_preset(AUTO_LIGHT_PRESET).unwrap_or_else(|| default_preset());
    let _ = writeln!(
        css,
        ":root[data-theme=\"auto\"] {{ {} }}\n@media (prefers-color-scheme: light) {{ :root[data-theme=\"auto\"] {{ {} }} }}",
        default_preset().palette.css_declarations(),
        light.palette.css_declarations()
    );
    css
}

/// Typefaces. Fixel and Ubuntu Sans come with the site; the others are used only when the viewer's
/// device has them, nothing is downloaded from elsewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontChoice {
    /// Fixel by MacPaw, a Ukrainian typeface shipped with the site (SIL Open Font License).
    Fixel,
    /// Ubuntu Sans by Canonical, shipped with the site (Ubuntu Font Licence 1.0, unchanged files).
    /// The site's main font.
    #[default]
    Ubuntu,
    /// The device's interface font.
    System,
    /// Plain classic sans serif.
    Classic,
    /// Rounded letters.
    Rounded,
    /// Book-like serif.
    Serif,
    /// Fixed width.
    Mono,
    /// Fonts made for easy reading and dyslexia, when installed.
    Readable,
}

impl FontChoice {
    /// Every choice, in the order shown to people.
    pub const ALL: [Self; 8] = [
        Self::Ubuntu,
        Self::Fixel,
        Self::System,
        Self::Classic,
        Self::Rounded,
        Self::Serif,
        Self::Mono,
        Self::Readable,
    ];

    /// The CSS font stack.
    #[must_use]
    pub const fn stack(self) -> &'static str {
        match self {
            Self::Fixel => {
                "\"Fixel Text\", system-ui, -apple-system, \"Segoe UI\", Roboto, \"Noto Sans\", sans-serif"
            }
            Self::Ubuntu => {
                "\"Ubuntu Sans\", system-ui, -apple-system, \"Segoe UI\", Roboto, \"Noto Sans\", sans-serif"
            }
            Self::System => {
                "system-ui, -apple-system, \"Segoe UI\", Roboto, \"Noto Sans\", sans-serif"
            }
            Self::Classic => "\"Liberation Sans\", Arial, Helvetica, \"DejaVu Sans\", sans-serif",
            Self::Rounded => {
                "ui-rounded, Nunito, \"Varela Round\", Quicksand, Comfortaa, system-ui, sans-serif"
            }
            Self::Serif => "ui-serif, \"Noto Serif\", \"DejaVu Serif\", Georgia, serif",
            Self::Mono => {
                "ui-monospace, \"JetBrains Mono\", \"Fira Code\", \"DejaVu Sans Mono\", monospace"
            }
            Self::Readable => {
                "\"Atkinson Hyperlegible\", Lexend, OpenDyslexic, Verdana, \"DejaVu Sans\", sans-serif"
            }
        }
    }

    /// Identifier used in settings.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Fixel => "fixel",
            Self::Ubuntu => "ubuntu",
            Self::System => "system",
            Self::Classic => "classic",
            Self::Rounded => "rounded",
            Self::Serif => "serif",
            Self::Mono => "mono",
            Self::Readable => "readable",
        }
    }
}

/// How much room each chat message gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Density {
    /// More messages on screen.
    Compact,
    /// The usual spacing.
    #[default]
    Normal,
    /// Easier to tell messages apart.
    Roomy,
}

impl Density {
    /// Vertical padding of a message in pixels and its line height.
    #[must_use]
    pub const fn spacing(self) -> (u8, &'static str) {
        match self {
            Self::Compact => (0, "1.3"),
            Self::Normal => (2, "1.42"),
            Self::Roomy => (6, "1.55"),
        }
    }
}

/// Where the chat sits on wide screens. Phones in portrait always show it under the video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatSide {
    /// To the right of the video, as on every big platform. Always the default.
    #[default]
    Right,
    /// Under the video, with tabs for the chat and the description, as on phones.
    Below,
    /// Over the right edge of the video, see-through, for a wide picture with the chat in view.
    Overlay,
    /// To the left of the video, for those who prefer it.
    Left,
}

impl ChatSide {
    /// Every choice, in the order shown to people.
    pub const ALL: [Self; 4] = [Self::Right, Self::Below, Self::Overlay, Self::Left];

    /// Identifier used in settings and in the page's `data-chat` attribute.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Right => "right",
            Self::Below => "below",
            Self::Overlay => "overlay",
            Self::Left => "left",
        }
    }
}

/// Smallest and largest interface text, in percent.
pub const TEXT_SCALE_RANGE: (u16, u16) = (80, 160);
/// Smallest and largest chat text, in percent.
pub const CHAT_SCALE_RANGE: (u16, u16) = (80, 220);
/// Largest corner rounding, in pixels.
pub const MAX_RADIUS: u8 = 16;
/// Narrowest and widest chat column on wide screens, in pixels.
pub const CHAT_WIDTH_RANGE: (u16, u16) = (260, 520);

/// Typeface, sizes and arrangement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// Typeface.
    pub font: FontChoice,
    /// Interface text size, percent.
    pub text_scale: u16,
    /// Chat text size, percent.
    pub chat_scale: u16,
    /// Corner rounding, pixels.
    pub radius: u8,
    /// Spacing of chat messages.
    pub density: Density,
    /// Chat position on wide screens.
    pub chat_side: ChatSide,
    /// Chat column width on wide screens, pixels.
    pub chat_width: u16,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            font: FontChoice::Ubuntu,
            text_scale: 100,
            chat_scale: 100,
            radius: 6,
            density: Density::Normal,
            chat_side: ChatSide::Right,
            chat_width: 350,
        }
    }
}

impl Layout {
    /// Brings every number into its allowed range.
    pub fn clamp(&mut self) {
        self.text_scale = self
            .text_scale
            .clamp(TEXT_SCALE_RANGE.0, TEXT_SCALE_RANGE.1);
        self.chat_scale = self
            .chat_scale
            .clamp(CHAT_SCALE_RANGE.0, CHAT_SCALE_RANGE.1);
        self.radius = self.radius.min(MAX_RADIUS);
        self.chat_width = self
            .chat_width
            .clamp(CHAT_WIDTH_RANGE.0, CHAT_WIDTH_RANGE.1);
    }

    /// CSS declarations for this layout. The chat position is an attribute of the page instead,
    /// because it changes the arrangement and not just a value.
    #[must_use]
    pub fn css_declarations(&self) -> String {
        let (padding, line_height) = self.density.spacing();
        format!(
            "--font: {}; --ui-scale: {}; --chat-scale: {}; --radius: {}px; --msg-pad: {padding}px; --msg-line: {line_height}; --chat-width: {}px;",
            self.font.stack(),
            percent(self.text_scale),
            percent(self.chat_scale),
            self.radius,
            self.chat_width,
        )
    }
}

fn percent(value: u16) -> String {
    let whole = value / 100;
    let rest = value % 100;
    if rest == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{rest:02}")
            .trim_end_matches('0')
            .to_owned()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_read_only_in_one_notation() {
        assert_eq!(Rgb::parse("#FFc83d"), Some(Rgb(255, 200, 61)));
        assert_eq!(Rgb(255, 200, 61).to_hex(), "#ffc83d");
        for bad in [
            "ffc83d",
            "#fff",
            "#ffc83d00",
            "red",
            "#ffc83d;}body{",
            "#gggggg",
            "",
        ] {
            assert_eq!(Rgb::parse(bad), None, "{bad}");
        }
        let parsed: Result<Rgb, _> = serde_json::from_str("\"url(x)\"");
        assert!(parsed.is_err());
    }

    #[test]
    fn contrast_matches_the_published_examples() {
        assert!((contrast(Rgb::BLACK, Rgb::WHITE) - 21.0).abs() < 1e-9);
        assert!((contrast(Rgb::WHITE, Rgb::WHITE) - 1.0).abs() < 1e-9);
        // #767676 on white is the well-known lightest grey that still reaches 4.5:1.
        let grey = contrast(Rgb::from_hex(0x76_7676), Rgb::WHITE);
        assert!((4.5..4.6).contains(&grey), "{grey}");
        assert_eq!(readable_on(Rgb::from_hex(0xffc83d)), Rgb::BLACK);
        assert_eq!(readable_on(Rgb::from_hex(0x0b57d0)), Rgb::WHITE);
    }

    #[test]
    fn every_built_in_theme_is_readable() {
        for theme in PRESETS {
            let minimum = if theme.high_contrast {
                HIGH_TEXT_CONTRAST
            } else {
                MIN_TEXT_CONTRAST
            };
            let problems = theme.palette.problems(minimum);
            assert!(problems.is_empty(), "{}: {problems:?}", theme.id);
            assert!(
                contrast(theme.palette.line, theme.palette.panel) >= 1.2,
                "{}: dividers must be visible",
                theme.id
            );
        }
    }

    #[test]
    fn themes_are_many_unique_and_start_with_the_default() {
        assert_eq!(default_preset().id, DEFAULT_PRESET);
        assert!(PRESETS.len() >= 20);
        assert!(PRESETS.iter().filter(|theme| theme.palette.light).count() >= 5);
        assert!(PRESETS.iter().filter(|theme| theme.high_contrast).count() >= 2);
        for (index, theme) in PRESETS.iter().enumerate() {
            assert!(
                theme
                    .id
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte == b'-'),
                "{}",
                theme.id
            );
            assert!(
                PRESETS[index + 1..]
                    .iter()
                    .all(|other| other.id != theme.id),
                "{} twice",
                theme.id
            );
            assert!(!["auto", "custom", "streamer"].contains(&theme.id));
        }
        assert!(find_preset(AUTO_LIGHT_PRESET).is_some_and(|theme| theme.palette.light));
    }

    #[test]
    fn the_default_pair_keeps_the_colours_of_the_badges() {
        // The yellow of the badge plates, the red berry and the blueberry of the logo, measured
        // on the originals in art/ (docs/THEME-BADGES.md).
        let dark = default_preset().palette;
        let light = find_preset(AUTO_LIGHT_PRESET).unwrap().palette;
        assert!(!dark.light && light.light);
        assert_eq!(dark.accent, Rgb::from_hex(0xff_c339));
        assert_eq!(light.accent, Rgb::from_hex(0x1a_50b2));
        assert_eq!(dark.live, Rgb::from_hex(0xc9_1203));
        assert_eq!(light.live, dark.live);
        // A site still on the old default moves to the new one; the old theme stays choosable.
        assert_ne!(PREVIOUS_DEFAULT_PRESET, DEFAULT_PRESET);
        assert!(find_preset(PREVIOUS_DEFAULT_PRESET).is_some());
    }

    #[test]
    fn a_poor_palette_is_reported() {
        let mut grey = default_preset().palette;
        grey.text = Rgb::from_hex(0x44_4444);
        let problems = grey.problems(MIN_TEXT_CONTRAST);
        assert!(problems.iter().any(|problem| problem.foreground == "text"));
    }

    #[test]
    fn css_holds_only_known_names_and_colours() {
        let css = default_preset().palette.css_declarations();
        assert!(css.starts_with("color-scheme: dark;"));
        assert!(css.contains("--accent: #ffc339;"));
        assert!(css.contains("--on-accent: #000000;"));
        let all = presets_css();
        assert_eq!(all.matches(":root[data-theme=").count(), PRESETS.len() + 2);
        assert!(all.contains("prefers-color-scheme: light"));
    }

    #[test]
    fn layout_numbers_stay_in_range() {
        let mut layout = Layout {
            text_scale: 5,
            chat_scale: 9_000,
            radius: 200,
            chat_width: 10,
            ..Layout::default()
        };
        layout.clamp();
        assert_eq!(
            (
                layout.text_scale,
                layout.chat_scale,
                layout.radius,
                layout.chat_width
            ),
            (80, 220, 16, 260)
        );
        let css = Layout {
            text_scale: 125,
            chat_scale: 150,
            density: Density::Roomy,
            chat_side: ChatSide::Left,
            ..Layout::default()
        }
        .css_declarations();
        assert!(css.contains("--ui-scale: 1.25;"), "{css}");
        assert!(css.contains("--chat-scale: 1.5;"), "{css}");
        assert!(css.contains("--msg-pad: 6px;"));
        assert!(!css.contains("chat-order"));
        assert_eq!(
            Layout::default().chat_side,
            ChatSide::Right,
            "the chat is on the right unless chosen"
        );
    }

    #[test]
    fn unknown_layout_values_are_refused() {
        let parsed: Result<Layout, _> = serde_json::from_str("{\"font\":\"comic\"}");
        assert!(parsed.is_err());
        let partial: Layout = serde_json::from_str("{\"radius\":4}").unwrap();
        assert_eq!(partial.radius, 4);
        assert_eq!(partial.font, FontChoice::Ubuntu);
    }
}
