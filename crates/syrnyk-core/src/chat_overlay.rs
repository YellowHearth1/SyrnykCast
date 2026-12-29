//! The chat on the stream screen: one column of messages from this site, Twitch and YouTube that
//! OBS shows over the picture.
//!
//! Streamers know this from chat boxes of streaming services: a transparent page with the latest
//! messages, a few lines of settings. Here every platform can look different — its own font,
//! colours and logo — so viewers see at a glance who writes from where, and the channel's own bot
//! keeps the one name the streamer gave it. Pictures and fonts are the
//! streamer's own files on this server; the page draws them through `web/assets/chat-overlay-render.js`,
//! and this module keeps every setting inside sane bounds, so a broken setting never breaks the
//! stream.

use crate::alerts::{Fit, valid_font_name, valid_hash};
use crate::chat::Platform;
use crate::look::Rgb;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use thiserror::Error;

/// Messages kept on screen at once.
pub const MESSAGES_RANGE: RangeInclusive<u32> = 1..=50;
/// Seconds before a message fades away; zero keeps it until newer ones push it out.
pub const HIDE_AFTER_RANGE: RangeInclusive<u32> = 0..=600;
/// Text size, CSS pixels at the size of the OBS source.
pub const FONT_SIZE_RANGE: RangeInclusive<u32> = 12..=72;
/// Line height, hundredths of the text size. Below 1.2 the descenders of Д, Ц, Щ, у, р touch the
/// diacritics of Й and Ї on the next line (see the typography skill).
pub const LINE_HEIGHT_RANGE: RangeInclusive<u32> = 120..=200;
/// Space between messages, pixels.
pub const GAP_RANGE: RangeInclusive<u32> = 0..=40;
/// Size of emoji, percent of the text size.
pub const EMOTE_RANGE: RangeInclusive<u32> = 100..=300;
/// Boldness of a font.
pub const WEIGHT_RANGE: RangeInclusive<u32> = 100..=900;
/// Outline width, hundredths of the text size: past a fifth of a letter the letters fill in.
pub const STROKE_RANGE: RangeInclusive<u32> = 0..=20;
/// Shadow blur, hundredths of the text size.
pub const SHADOW_RANGE: RangeInclusive<u32> = 0..=100;
/// Shadow offset, hundredths of the text size, in each direction.
pub const OFFSET_RANGE: RangeInclusive<i32> = -50..=50;
/// Extra space between letters, hundredths of the text size.
pub const SPACING_RANGE: RangeInclusive<i32> = -10..=50;
/// Inner space of a message box, pixels.
pub const PADDING_RANGE: RangeInclusive<u32> = 0..=40;
/// Corner rounding, pixels.
pub const RADIUS_RANGE: RangeInclusive<u32> = 0..=60;
/// Frame width, pixels.
pub const BORDER_RANGE: RangeInclusive<u32> = 0..=12;
/// Opacity, percent.
pub const OPACITY_RANGE: RangeInclusive<u32> = 0..=100;
/// Gradient direction, degrees.
pub const ANGLE_RANGE: RangeInclusive<u32> = 0..=359;
/// Names whose messages never reach the screen, such as other bots of the channel.
pub const MAX_HIDDEN_NAMES: usize = 50;
/// Longest hidden name; platform names are shorter.
pub const MAX_NAME_CHARS: usize = 40;
/// Longest own CSS of the page.
pub const MAX_CSS_CHARS: usize = 20_000;
/// How far a badge moves from its place, hundredths of the name's capital height in each
/// direction: one capital height either way keeps it on its own line (В-705).
pub const MARK_SHIFT_RANGE: RangeInclusive<i32> = -100..=100;
/// A badge's size, percent of its optical size (В-695): half to double.
pub const MARK_SCALE_RANGE: RangeInclusive<u32> = 50..=200;
/// A badge's turn, degrees clockwise.
pub const MARK_ROTATE_RANGE: RangeInclusive<i32> = -180..=180;

/// Where new messages appear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Newest {
    /// At the bottom; older ones move up, as in every chat.
    Bottom,
    /// At the top; older ones move down.
    Top,
}

/// Which side of the source the column keeps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// Left edge.
    Left,
    /// Right edge, text aligned right too.
    Right,
}

/// How a name and its text are arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arrangement {
    /// `Name: text` in one flowing line.
    Inline,
    /// The name above, the text under it.
    Stacked,
}

/// How a new message comes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Entrance {
    /// Appears at once.
    None,
    /// Fades in.
    Fade,
    /// Slides in from the column's side.
    Slide,
    /// Rises from below.
    Rise,
    /// Pops up slightly larger, then settles.
    Pop,
}

/// What shows which platform a message came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlatformMark {
    /// The platform's logo in front of the name.
    Logo,
    /// The platform's logo on a coloured round plate.
    Plate,
    /// A stripe of the platform's colour along the message.
    Stripe,
    /// Only the platform's own look tells it.
    Nothing,
}

/// Colours of the role badges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BadgeColors {
    /// Each platform's familiar colours: a green sword on Twitch, a blue wrench on YouTube.
    Platform,
    /// The accent colour of the platform's look.
    Accent,
    /// The colour of the text.
    Plain,
}

/// Where the colour of a name comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameColors {
    /// The colour a person chose on this site, otherwise a steady colour per person.
    Person,
    /// The platform look's name colour for everybody from that platform.
    Platform,
    /// One colour for every name.
    Single,
}

/// What lies under the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fill {
    /// Nothing: the stream shows through.
    Clear,
    /// One colour.
    Color,
    /// A gradient of two colours.
    Gradient,
    /// The streamer's own picture or GIF.
    Image,
}

/// The letters of the column. Sizes are hundredths of the text size, so they grow with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextLook {
    /// Font installed on the computer with OBS, or a generic family; empty uses the site's font.
    pub font: String,
    /// Uploaded font file (stored hash), used instead of `font`.
    pub font_file: Option<String>,
    /// Size, pixels.
    pub size: u32,
    /// Boldness of the messages.
    pub weight: u32,
    /// Boldness of the names.
    pub name_weight: u32,
    /// Line height, hundredths.
    pub line_height: u32,
    /// Extra space between letters.
    pub letter_spacing: i32,
    /// Names in capitals.
    pub uppercase_names: bool,
    /// Colour of the messages.
    pub color: Rgb,
    /// Outline around the letters, so text stays readable over any game.
    pub stroke: u32,
    /// Outline colour.
    pub stroke_color: Rgb,
    /// Shadow blur.
    pub shadow: u32,
    /// Shadow colour.
    pub shadow_color: Rgb,
    /// Shadow offset to the right.
    pub shadow_x: i32,
    /// Shadow offset down.
    pub shadow_y: i32,
}

impl Default for TextLook {
    fn default() -> Self {
        Self {
            font: String::new(),
            font_file: None,
            size: 22,
            weight: 500,
            name_weight: 800,
            line_height: 135,
            letter_spacing: 0,
            uppercase_names: false,
            color: Rgb::WHITE,
            stroke: 0,
            stroke_color: Rgb::BLACK,
            shadow: 18,
            shadow_color: Rgb::BLACK,
            shadow_x: 0,
            shadow_y: 6,
        }
    }
}

/// A box under each message, or the background of the whole column.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Surface {
    /// What it is made of.
    pub fill: Fill,
    /// Colour, or the gradient's start.
    pub color: Rgb,
    /// Gradient end.
    pub color_to: Rgb,
    /// Gradient direction, degrees.
    pub angle: u32,
    /// Picture or GIF (stored hash), for [`Fill::Image`].
    pub image: Option<String>,
    /// How the picture fills the space.
    pub fit: Fit,
    /// Opacity, percent.
    pub opacity: u32,
    /// Corner rounding, pixels.
    pub radius: u32,
    /// Frame width, pixels.
    pub border: u32,
    /// Frame colour.
    pub border_color: Rgb,
    /// Inner space, pixels.
    pub padding: u32,
    /// A soft shadow under it.
    pub shadow: bool,
}

impl Surface {
    /// The default box under each message: dark, half transparent, rounded.
    #[must_use]
    pub const fn bubble() -> Self {
        Self {
            fill: Fill::Color,
            color: Rgb(0x14, 0x12, 0x1c),
            color_to: Rgb(0x2a, 0x1f, 0x3d),
            angle: 90,
            image: None,
            fit: Fit::Cover,
            opacity: 62,
            radius: 12,
            border: 0,
            border_color: Rgb::WHITE,
            padding: 8,
            shadow: false,
        }
    }

    /// The default background of the whole column: none, so the stream shows through.
    #[must_use]
    pub const fn clear() -> Self {
        Self {
            fill: Fill::Clear,
            color: Rgb(0x10, 0x10, 0x18),
            color_to: Rgb(0x30, 0x20, 0x48),
            angle: 180,
            image: None,
            fit: Fit::Cover,
            opacity: 70,
            radius: 0,
            border: 0,
            border_color: Rgb::WHITE,
            padding: 12,
            shadow: false,
        }
    }
}

impl Default for Surface {
    fn default() -> Self {
        Self::bubble()
    }
}

/// How one platform's messages differ from the shared look. Empty fields keep the shared one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlatformLook {
    /// Font of this platform's names and messages; empty keeps the shared font.
    pub font: String,
    /// Uploaded font file (stored hash) for this platform.
    pub font_file: Option<String>,
    /// Colour of the logo, the stripe and the accent badges.
    pub accent: Rgb,
    /// Names of this platform, when names take the platform's colour.
    pub name_color: Rgb,
    /// Messages of this platform in their own colour.
    pub text_color: Option<Rgb>,
    /// Boxes of this platform's messages in their own colour.
    pub bubble_color: Option<Rgb>,
}

impl PlatformLook {
    /// The colours people already connect with each platform.
    #[must_use]
    pub fn for_platform(platform: Platform) -> Self {
        let (accent, name_color) = match platform {
            Platform::SyrnykCast => (Rgb(0xff, 0xc2, 0x3d), Rgb(0xff, 0xd8, 0x7a)),
            Platform::Twitch => (Rgb(0x91, 0x46, 0xff), Rgb(0xbf, 0x94, 0xff)),
            Platform::YouTube => (Rgb(0xff, 0x00, 0x33), Rgb(0xff, 0x8a, 0x8a)),
        };
        Self {
            font: String::new(),
            font_file: None,
            accent,
            name_color,
            text_color: None,
            bubble_color: None,
        }
    }
}

impl Default for PlatformLook {
    fn default() -> Self {
        Self::for_platform(Platform::SyrnykCast)
    }
}

/// A picture before a name that the streamer can place: the platform logo or a role badge. The
/// wire names are the role names of `web/assets/badges.js` (`ROLE_GLYPHS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    /// The logo of the platform a message came from.
    Logo,
    /// The channel's owner.
    Owner,
    /// A moderator.
    Moderator,
    /// A VIP on Twitch.
    Vip,
    /// A subscriber on Twitch or this site.
    Subscriber,
    /// A channel member on YouTube.
    Member,
    /// Somebody who follows this site's channel.
    Follower,
    /// A verified account.
    Verified,
    /// A bot.
    Bot,
}

/// Where a badge sits relative to its aligned place (В-705): the page moves, scales and turns
/// the picture without moving the line, so the aligned look of В-695 stays the starting point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Placement {
    /// Shift to the right, hundredths of the capital height.
    pub dx: i32,
    /// Shift down, hundredths of the capital height.
    pub dy: i32,
    /// Size, percent of the aligned size.
    pub scale: u32,
    /// Turn, degrees clockwise.
    pub rotate: i32,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            dx: 0,
            dy: 0,
            scale: 100,
            rotate: 0,
        }
    }
}

/// Every setting of the chat on the stream screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlaySettings {
    /// Platforms whose messages are shown.
    pub platforms: Vec<Platform>,
    /// Messages on screen at once.
    pub max_messages: u32,
    /// Seconds before a message fades; zero keeps it.
    pub hide_after: u32,
    /// Where new messages appear.
    pub newest: Newest,
    /// Which edge the column keeps to.
    pub side: Side,
    /// Name and text in one line or stacked.
    pub arrangement: Arrangement,
    /// How new messages come in.
    pub entrance: Entrance,
    /// What tells the platform.
    pub platform_mark: PlatformMark,
    /// Role badges: owner, moderator, VIP, subscriber, member, verified, bot, achievements.
    pub show_badges: bool,
    /// Colours of those badges.
    pub badge_colors: BadgeColors,
    /// Pictures of people signed in on this site; other platforms' pictures live on their servers,
    /// which the page may not load.
    pub show_avatars: bool,
    /// The plate under a person's name, when names keep the
    /// person's own colours.
    pub show_name_plates: bool,
    /// The time of each message.
    pub show_time: bool,
    /// The line saying whom a message answers.
    pub show_replies: bool,
    /// Subscriptions, raids, follows and support.
    pub show_notices: bool,
    /// Rewards bought with channel points.
    pub show_redemptions: bool,
    /// Messages of the channel's bot.
    pub hide_bot: bool,
    /// Messages that start with `!`, the chat commands of bots.
    pub hide_commands: bool,
    /// Names whose messages are never shown, compared without case.
    pub hidden_names: Vec<String>,
    /// Emoji size, percent of the text.
    pub emote_size: u32,
    /// Space between messages, pixels.
    pub gap: u32,
    /// Where name colours come from.
    pub name_colors: NameColors,
    /// The one colour of names for [`NameColors::Single`].
    pub name_color: Rgb,
    /// Colour of the bot's name; none treats it like everybody else.
    pub bot_color: Option<Rgb>,
    /// The letters.
    pub text: TextLook,
    /// The box under each message.
    pub bubble: Surface,
    /// The background of the whole column.
    pub background: Surface,
    /// Each platform's own look.
    pub platform_looks: BTreeMap<Platform, PlatformLook>,
    /// Badges moved, resized or turned by the streamer; a badge not listed keeps the aligned place.
    pub marks: BTreeMap<Mark, Placement>,
    /// The streamer's own CSS for the page.
    pub custom_css: String,
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            platforms: Platform::ALL.to_vec(),
            max_messages: 12,
            hide_after: 0,
            newest: Newest::Bottom,
            side: Side::Left,
            arrangement: Arrangement::Inline,
            entrance: Entrance::Slide,
            platform_mark: PlatformMark::Logo,
            show_badges: true,
            badge_colors: BadgeColors::Platform,
            show_avatars: true,
            show_name_plates: true,
            show_time: false,
            show_replies: true,
            show_notices: true,
            show_redemptions: true,
            hide_bot: false,
            hide_commands: false,
            hidden_names: Vec::new(),
            emote_size: 160,
            gap: 6,
            name_colors: NameColors::Person,
            name_color: Rgb(0xff, 0xd8, 0x7a),
            bot_color: Some(Rgb(0x7e, 0xe0, 0xc3)),
            text: TextLook::default(),
            bubble: Surface::bubble(),
            background: Surface::clear(),
            platform_looks: Platform::ALL
                .into_iter()
                .map(|platform| (platform, PlatformLook::for_platform(platform)))
                .collect(),
            marks: BTreeMap::new(),
            custom_css: String::new(),
        }
    }
}

/// Why settings were refused. Messages are shown to the streamer.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum OverlayError {
    /// A font name has characters no font name has.
    #[error(
        "Назва шрифту може мати лише літери, цифри, пробіли, дефіс, крапку й підкреслення, до 64 символів."
    )]
    BadFont,
    /// A stored file name is malformed.
    #[error("Невідомий файл картинки чи шрифту.")]
    BadFile,
    /// Too many hidden names, or one too long.
    #[error("Прихованих імен може бути до {MAX_HIDDEN_NAMES}, кожне до {MAX_NAME_CHARS} символів.")]
    BadNames,
    /// The own CSS is too long.
    #[error("Свій CSS довший за {MAX_CSS_CHARS} символів.")]
    CssTooLong,
}

fn clamp(value: u32, range: &RangeInclusive<u32>) -> u32 {
    value.clamp(*range.start(), *range.end())
}

fn clamp_signed(value: i32, range: &RangeInclusive<i32>) -> i32 {
    value.clamp(*range.start(), *range.end())
}

fn check_font(font: &mut String, file: Option<&String>) -> Result<(), OverlayError> {
    *font = font.trim().to_owned();
    if !valid_font_name(font) {
        return Err(OverlayError::BadFont);
    }
    check_file(file)
}

fn check_file(file: Option<&String>) -> Result<(), OverlayError> {
    match file {
        Some(hash) if !valid_hash(hash) => Err(OverlayError::BadFile),
        _ => Ok(()),
    }
}

fn normalize_text(text: &mut TextLook) -> Result<(), OverlayError> {
    check_font(&mut text.font, text.font_file.as_ref())?;
    text.size = clamp(text.size, &FONT_SIZE_RANGE);
    text.weight = clamp(text.weight, &WEIGHT_RANGE);
    text.name_weight = clamp(text.name_weight, &WEIGHT_RANGE);
    text.line_height = clamp(text.line_height, &LINE_HEIGHT_RANGE);
    text.letter_spacing = clamp_signed(text.letter_spacing, &SPACING_RANGE);
    text.stroke = clamp(text.stroke, &STROKE_RANGE);
    text.shadow = clamp(text.shadow, &SHADOW_RANGE);
    text.shadow_x = clamp_signed(text.shadow_x, &OFFSET_RANGE);
    text.shadow_y = clamp_signed(text.shadow_y, &OFFSET_RANGE);
    Ok(())
}

fn normalize_surface(surface: &mut Surface) -> Result<(), OverlayError> {
    check_file(surface.image.as_ref())?;
    if surface.fill == Fill::Image && surface.image.is_none() {
        surface.fill = Fill::Clear;
    }
    surface.angle = clamp(surface.angle, &ANGLE_RANGE);
    surface.opacity = clamp(surface.opacity, &OPACITY_RANGE);
    surface.radius = clamp(surface.radius, &RADIUS_RANGE);
    surface.border = clamp(surface.border, &BORDER_RANGE);
    surface.padding = clamp(surface.padding, &PADDING_RANGE);
    Ok(())
}

/// Trims and deduplicates hidden names, keeping their first spelling.
fn normalize_names(names: &mut Vec<String>) -> Result<(), OverlayError> {
    let mut seen = std::collections::HashSet::new();
    let mut kept = Vec::new();
    for name in names.drain(..) {
        let name = name.trim().trim_start_matches('@').trim().to_owned();
        if name.is_empty() || !seen.insert(name.to_lowercase()) {
            continue;
        }
        if name.chars().count() > MAX_NAME_CHARS || name.chars().any(char::is_control) {
            return Err(OverlayError::BadNames);
        }
        kept.push(name);
    }
    if kept.len() > MAX_HIDDEN_NAMES {
        return Err(OverlayError::BadNames);
    }
    *names = kept;
    Ok(())
}

/// Checks settings, brings every number inside its range and fills in missing platforms.
///
/// # Errors
/// Fails on a bad font name, a malformed file name, too many hidden names or too long CSS.
pub fn normalize(mut settings: OverlaySettings) -> Result<OverlaySettings, OverlayError> {
    let mut platforms = Vec::new();
    for platform in Platform::ALL {
        if settings.platforms.contains(&platform) {
            platforms.push(platform);
        }
    }
    settings.platforms = platforms;
    settings.max_messages = clamp(settings.max_messages, &MESSAGES_RANGE);
    settings.hide_after = clamp(settings.hide_after, &HIDE_AFTER_RANGE);
    settings.emote_size = clamp(settings.emote_size, &EMOTE_RANGE);
    settings.gap = clamp(settings.gap, &GAP_RANGE);
    normalize_names(&mut settings.hidden_names)?;
    normalize_text(&mut settings.text)?;
    normalize_surface(&mut settings.bubble)?;
    normalize_surface(&mut settings.background)?;
    for platform in Platform::ALL {
        let look = settings
            .platform_looks
            .entry(platform)
            .or_insert_with(|| PlatformLook::for_platform(platform));
        check_font(&mut look.font, look.font_file.as_ref())?;
    }
    normalize_marks(&mut settings.marks);
    if settings.custom_css.chars().count() > MAX_CSS_CHARS {
        return Err(OverlayError::CssTooLong);
    }
    Ok(settings)
}

/// Brings every placement inside its ranges and forgets those that change nothing, so «Скинути»
/// and an untouched badge both mean the aligned place.
pub fn normalize_marks(marks: &mut BTreeMap<Mark, Placement>) {
    for placement in marks.values_mut() {
        placement.dx = clamp_signed(placement.dx, &MARK_SHIFT_RANGE);
        placement.dy = clamp_signed(placement.dy, &MARK_SHIFT_RANGE);
        placement.scale = clamp(placement.scale, &MARK_SCALE_RANGE);
        placement.rotate = clamp_signed(placement.rotate, &MARK_ROTATE_RANGE);
    }
    marks.retain(|_, placement| *placement != Placement::default());
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn defaults_are_already_normal() {
        let settings = OverlaySettings::default();
        assert_eq!(normalize(settings.clone()).unwrap(), settings);
    }

    #[test]
    fn numbers_are_brought_inside_their_ranges() {
        let mut settings = OverlaySettings {
            max_messages: 0,
            hide_after: 10_000,
            emote_size: 5,
            gap: 999,
            ..OverlaySettings::default()
        };
        settings.text.size = 400;
        settings.text.line_height = 90;
        settings.text.shadow_x = -900;
        settings.text.letter_spacing = 500;
        settings.bubble.opacity = 250;
        settings.background.padding = 999;
        let settings = normalize(settings).unwrap();
        assert_eq!(settings.max_messages, 1);
        assert_eq!(settings.hide_after, 600);
        assert_eq!(settings.emote_size, 100);
        assert_eq!(settings.gap, 40);
        assert_eq!(settings.text.size, 72);
        // Cyrillic descenders and the marks of Й and Ї need at least 1.2 of the size.
        assert_eq!(settings.text.line_height, 120);
        assert_eq!(settings.text.shadow_x, -50);
        assert_eq!(settings.text.letter_spacing, 50);
        assert_eq!(settings.bubble.opacity, 100);
        assert_eq!(settings.background.padding, 40);
    }

    #[test]
    fn platforms_keep_their_order_once_each_and_every_look_exists() {
        let mut settings = OverlaySettings {
            platforms: vec![Platform::YouTube, Platform::Twitch, Platform::YouTube],
            ..OverlaySettings::default()
        };
        settings.platform_looks.clear();
        let settings = normalize(settings).unwrap();
        assert_eq!(settings.platforms, [Platform::Twitch, Platform::YouTube]);
        assert_eq!(settings.platform_looks.len(), 3);
        assert_eq!(
            settings.platform_looks[&Platform::Twitch].accent,
            Rgb(0x91, 0x46, 0xff)
        );
    }

    #[test]
    fn fonts_and_files_cannot_break_out_of_css() {
        for bad in ["Arial\", serif; color: red", "a{}", "x".repeat(65).as_str()] {
            let mut settings = OverlaySettings::default();
            settings.text.font = bad.to_owned();
            assert_eq!(normalize(settings), Err(OverlayError::BadFont));
        }
        let mut settings = OverlaySettings::default();
        settings
            .platform_looks
            .get_mut(&Platform::Twitch)
            .unwrap()
            .font = "Comic\"".into();
        assert_eq!(normalize(settings), Err(OverlayError::BadFont));
        let mut settings = OverlaySettings::default();
        settings.bubble.image = Some("../secret.key".into());
        assert_eq!(normalize(settings), Err(OverlayError::BadFile));
        let mut settings = OverlaySettings::default();
        settings.text.font = "  Fixel Text  ".into();
        settings.text.font_file = Some(HASH.into());
        assert_eq!(normalize(settings).unwrap().text.font, "Fixel Text");
    }

    #[test]
    fn a_picture_fill_without_a_picture_shows_nothing() {
        let mut settings = OverlaySettings::default();
        settings.background.fill = Fill::Image;
        assert_eq!(normalize(settings).unwrap().background.fill, Fill::Clear);
    }

    #[test]
    fn hidden_names_are_trimmed_deduplicated_and_limited() {
        let settings = OverlaySettings {
            hidden_names: vec![
                " Nightbot ".into(),
                "@nightbot".into(),
                String::new(),
                "StreamElements".into(),
            ],
            ..OverlaySettings::default()
        };
        assert_eq!(
            normalize(settings).unwrap().hidden_names,
            ["Nightbot", "StreamElements"]
        );
        let too_many = OverlaySettings {
            hidden_names: (0..=MAX_HIDDEN_NAMES).map(|n| format!("bot{n}")).collect(),
            ..OverlaySettings::default()
        };
        assert_eq!(normalize(too_many), Err(OverlayError::BadNames));
        let too_long = OverlaySettings {
            hidden_names: vec!["ї".repeat(MAX_NAME_CHARS + 1)],
            ..OverlaySettings::default()
        };
        assert_eq!(normalize(too_long), Err(OverlayError::BadNames));
    }

    #[test]
    fn settings_saved_before_a_field_existed_still_load() {
        let stored =
            r#"{"max_messages":5,"text":{"size":30},"platform_looks":{"twitch":{"font":"serif"}}}"#;
        let settings = normalize(serde_json::from_str(stored).unwrap()).unwrap();
        assert_eq!(settings.max_messages, 5);
        assert_eq!(settings.text.size, 30);
        assert_eq!(settings.text.line_height, 135);
        assert_eq!(settings.platform_looks[&Platform::Twitch].font, "serif");
        assert_eq!(settings.platforms, Platform::ALL);
    }

    #[test]
    fn the_wire_names_match_the_overlay_page() {
        let value = serde_json::to_value(OverlaySettings::default()).unwrap();
        assert_eq!(value["newest"], "bottom");
        assert_eq!(value["platform_mark"], "logo");
        assert_eq!(value["bubble"]["fill"], "color");
        assert_eq!(value["bubble"]["color"], "#14121c");
        assert_eq!(value["platforms"][0], "syrnykcast");
        assert!(value["platform_looks"]["youtube"].is_object());
    }

    #[test]
    fn placed_badges_stay_in_range_and_untouched_ones_are_forgotten() {
        let stored = r#"{"marks":{"logo":{"dx":500,"dy":-7,"scale":20,"rotate":-400},
            "vip":{"scale":100},"bot":{"rotate":15}}}"#;
        let settings = normalize(serde_json::from_str(stored).unwrap()).unwrap();
        assert_eq!(
            settings.marks[&Mark::Logo],
            Placement {
                dx: 100,
                dy: -7,
                scale: 50,
                rotate: -180
            }
        );
        assert_eq!(
            settings.marks[&Mark::Bot],
            Placement {
                rotate: 15,
                ..Placement::default()
            }
        );
        assert!(!settings.marks.contains_key(&Mark::Vip));
        assert!(OverlaySettings::default().marks.is_empty());
        let value = serde_json::to_value(&settings).unwrap();
        assert_eq!(value["marks"]["logo"]["dx"], 100);
        let unknown = r#"{"marks":{"sticker":{"dx":1}}}"#;
        assert!(serde_json::from_str::<OverlaySettings>(unknown).is_err());
    }

    #[test]
    fn too_long_css_is_refused() {
        let settings = OverlaySettings {
            custom_css: "a".repeat(MAX_CSS_CHARS + 1),
            ..OverlaySettings::default()
        };
        assert_eq!(normalize(settings), Err(OverlayError::CssTooLong));
    }
}
