//! On-screen alerts for OBS: what each kind of channel event looks and sounds like.
//!
//! The set of options follows what streamers know from Streamlabs' Alert Box and Twitch's own
//! alerts — a text with variables per event, a picture or an animated GIF, a sound with its volume,
//! duration, entrance and exit animations, effects on the text, particles, thresholds and variations
//! — re-implemented from that behaviour, nothing copied. On top of that the streamer can shape the
//! text itself: any font of the computer or an uploaded one, a fill of colour, gradient or picture,
//! an outline, shadows, depth, smoothing, a background of its own under the text and a picture laid
//! over the letters. The overlay page (`web/assets/alert-render.js`) draws them; this module keeps
//! the settings valid, so a broken setting can never break the stream.

use crate::chat::Platform;
use crate::look::Rgb;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use thiserror::Error;

/// Longest alert text template.
pub const MAX_TEMPLATE_CHARS: usize = 200;
/// Shortest and longest time one alert stays on screen, seconds.
pub const DURATION_RANGE: RangeInclusive<u32> = 2..=60;
/// Scale of all alerts, percent of the normal size.
pub const SCALE_RANGE: RangeInclusive<u32> = 50..=300;
/// Size of one kind next to the others, percent.
pub const SIZE_RANGE: RangeInclusive<u32> = 50..=200;
/// Width and height of the scene places are counted on, pixels. A source of another size shows
/// the same picture, larger or smaller.
pub const SCENE: (i32, i32) = (1920, 1080);
/// Size of an alert put on the scene in the constructor, percent.
pub const PLACE_SCALE_RANGE: RangeInclusive<u32> = 30..=300;
/// Turn of an alert put on the scene, degrees.
pub const PLACE_TURN_RANGE: RangeInclusive<i32> = -180..=180;
/// Pause between two alerts, tenths of a second (up to 10 s).
pub const GAP_RANGE: RangeInclusive<u32> = 0..=100;
/// Delay before the text appears after the picture, tenths of a second.
pub const MAX_TEXT_DELAY: u32 = 50;
/// Highest threshold: more raiders, gifts or months than any channel sees.
pub const MAX_THRESHOLD: u32 = 1_000_000;
/// How many particles one alert may throw.
pub const PARTICLE_RANGE: RangeInclusive<u32> = 5..=150;
/// Longest set of the streamer's own particle emoji, in characters.
pub const MAX_PARTICLE_CHARS: usize = 40;
/// Variations of one kind.
pub const MAX_VARIANTS: usize = 10;
/// Longest name of a variation.
pub const MAX_LABEL_CHARS: usize = 60;
/// Longest font name.
pub const MAX_FONT_CHARS: usize = 64;
/// Longest custom style sheet.
pub const MAX_CSS_CHARS: usize = 20_000;
/// Longest piece of the streamer's own song an alert plays, milliseconds.
pub const MAX_CLIP_MS: u32 = 60_000;
/// Longest fade in or out, milliseconds.
pub const MAX_FADE_MS: u32 = 10_000;
/// The built-in library of alert jingles: Kenney's «Music Jingles» (CC0), kept in
/// `web/assets/sounds/<group>-<nn>.ogg`, by group and how many each has.
pub const SOUND_LIBRARY: [(&str, u32); 5] = [
    ("8bit", 17),
    ("hit", 17),
    ("pizzicato", 17),
    ("sax", 17),
    ("steel", 17),
];
/// Words a template may use inside braces.
pub const VARIABLES: [&str; 10] = [
    "name", "count", "months", "gifts", "viewers", "amount", "level", "platform", "reward",
    "message",
];

/// The kinds of events an alert can be set up for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertKind {
    /// Someone follows the channel: here, on Twitch, or subscribes on YouTube.
    Follow,
    /// A first subscription.
    Subscription,
    /// A renewed subscription, with months.
    Resub,
    /// Gifted subscriptions.
    Gift,
    /// Another channel brings its viewers.
    Raid,
    /// Money: Super Chat, bits, donations.
    Support,
    /// A new YouTube channel member.
    Membership,
    /// An anniversary on the channel.
    Milestone,
    /// A channel point reward was redeemed.
    Redemption,
    /// A viewer shows a clip in the site's chat (requirement В-121). Off until the streamer
    /// switches it on: clips are already in the chat.
    Clip,
}

impl AlertKind {
    /// Every kind, in the order the panel shows them.
    pub const ALL: [Self; 10] = [
        Self::Follow,
        Self::Subscription,
        Self::Resub,
        Self::Gift,
        Self::Raid,
        Self::Support,
        Self::Membership,
        Self::Milestone,
        Self::Redemption,
        Self::Clip,
    ];

    /// What the alert says unless the streamer writes their own words. Present tense keeps it
    /// right for everyone, whatever their gender.
    #[must_use]
    pub const fn default_template(self) -> &'static str {
        match self {
            Self::Follow => "{name} стежить за каналом!",
            Self::Subscription => "{name} підписується!",
            Self::Resub => "{name} з нами вже {months}!",
            Self::Gift => "{name} дарує {gifts}!",
            Self::Raid => "Рейд від {name}: {viewers}!",
            Self::Support => "{name} підтримує канал: {amount}!",
            Self::Membership => "{name} стає учасником каналу!",
            Self::Milestone => "{name} з нами {months}!",
            Self::Redemption => "{name}: {reward}",
            Self::Clip => "{name} показує кліп!",
        }
    }

    /// Icon of the alert when it has no picture of its own (Material Design Icons in `icons.svg`).
    #[must_use]
    pub const fn default_icon(self) -> &'static str {
        match self {
            Self::Follow => "heart-outline",
            Self::Subscription | Self::Resub => "star-four-points-outline",
            Self::Gift => "gift-outline",
            Self::Raid => "share-variant-outline",
            Self::Support => "star",
            Self::Membership => "star-outline",
            Self::Milestone => "calendar-clock",
            Self::Redemption => "star-four-points-outline",
            Self::Clip => "video-outline",
        }
    }

    /// Built-in sound that suits the event.
    #[must_use]
    pub const fn default_sound(self) -> Sound {
        match self {
            Self::Follow | Self::Redemption | Self::Clip => Sound::Chime,
            Self::Subscription | Self::Resub | Self::Membership | Self::Milestone => Sound::Fanfare,
            Self::Gift | Self::Support => Sound::Coins,
            Self::Raid => Sound::Horn,
        }
    }

    /// Particles that suit the event.
    #[must_use]
    pub const fn default_particles(self) -> Particles {
        match self {
            Self::Follow => Particles::Hearts,
            Self::Subscription | Self::Resub | Self::Milestone => Particles::Confetti,
            Self::Gift | Self::Membership => Particles::Stars,
            Self::Raid => Particles::Fireworks,
            Self::Support | Self::Redemption | Self::Clip => Particles::Sparkles,
        }
    }
}

/// Sounds the overlay makes itself (no files, nothing from outside), or the streamer's own file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Sound {
    /// Silence.
    None,
    /// Two soft bell notes.
    Chime,
    /// A rising major arpeggio.
    Fanfare,
    /// Quick bright notes, like coins.
    Coins,
    /// A low, long horn for raids.
    Horn,
    /// A file uploaded by the streamer (OGG, MP3, WAV or FLAC), by the SHA-256 it is stored
    /// under, and the piece of it that plays, trimmed in the panel.
    File {
        /// Stored hash, 64 lowercase hexadecimal digits.
        name: String,
        /// Where the piece starts, milliseconds from the beginning.
        #[serde(default)]
        start_ms: u32,
        /// Where it ends; zero plays to the end (but never longer than [`MAX_CLIP_MS`]).
        #[serde(default)]
        end_ms: u32,
        /// Fade in, milliseconds.
        #[serde(default)]
        fade_in_ms: u32,
        /// Fade out, milliseconds.
        #[serde(default)]
        fade_out_ms: u32,
    },
    /// A jingle from [`SOUND_LIBRARY`], such as `steel-04`.
    Library {
        /// `<group>-<nn>`.
        id: String,
    },
}

/// Whether `id` names a jingle of [`SOUND_LIBRARY`].
#[must_use]
pub fn library_sound(id: &str) -> bool {
    let Some((group, number)) = id.rsplit_once('-') else {
        return false;
    };
    number.len() == 2
        && number.bytes().all(|byte| byte.is_ascii_digit())
        && number.parse::<u32>().is_ok_and(|number| {
            SOUND_LIBRARY
                .iter()
                .any(|(name, count)| *name == group && (1..=*count).contains(&number))
        })
}

/// How an alert enters the screen; played backwards, how it leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Animation {
    /// Fades in.
    Fade,
    /// Slides in from below.
    SlideUp,
    /// Slides in from above.
    SlideDown,
    /// Slides in from the left.
    SlideLeft,
    /// Slides in from the right.
    SlideRight,
    /// Grows from small with a little overshoot.
    Pop,
    /// Drops in and bounces.
    Bounce,
    /// Grows from a point.
    Zoom,
    /// Turns over like a card.
    Flip,
    /// Spins in while growing.
    Spin,
    /// Swings down from the top edge like a sign.
    Swing,
    /// Springs out like a jack-in-the-box.
    Jack,
    /// Rushes in from the side, leaning.
    Speed,
    /// Rolls in from the left.
    Roll,
    /// Unfolds from a thin line.
    Unfold,
}

/// An effect on the text: on the highlighted words, or on all letters for the typewriter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextEffect {
    /// Plain highlighted words.
    None,
    /// Letters rise one after another.
    Wave,
    /// Letters jiggle.
    Wiggle,
    /// A soft glow pulses.
    Glow,
    /// Letters jump.
    Bounce,
    /// Words breathe: grow and shrink.
    Pulse,
    /// Letters run through the colours of the rainbow.
    Rainbow,
    /// Letters tremble.
    Shake,
    /// Words wobble like jelly.
    Jello,
    /// The whole text is typed letter by letter.
    Typewriter,
    /// Words flicker like an old neon sign.
    Flicker,
    /// Letters float slowly up and down.
    Float,
}

/// Particles thrown when an alert appears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Particles {
    /// Nothing.
    None,
    /// Coloured paper falls.
    Confetti,
    /// Hearts float up.
    Hearts,
    /// Stars fly out of the alert.
    Stars,
    /// Sparkles twinkle around it.
    Sparkles,
    /// Snow falls.
    Snow,
    /// Fireworks burst.
    Fireworks,
    /// Bubbles rise.
    Bubbles,
    /// The streamer's own emoji fall.
    Emoji,
}

/// An effect on the whole screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenEffect {
    /// Nothing.
    None,
    /// The alert shakes the picture.
    Shake,
    /// A bright flash.
    Flash,
    /// The edges glow in the accent colour.
    Glow,
}

/// Where the picture is in relation to the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    /// Picture above the text.
    Above,
    /// Picture on the left.
    Side,
    /// Text over the picture.
    Over,
}

/// Where on the canvas alerts appear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    /// Top centre.
    Top,
    /// Centre.
    Center,
    /// Bottom centre.
    Bottom,
}

/// The edge of a card that stays where it is when the words get longer or shorter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hold {
    /// The left or the top edge: the card grows right or down.
    Start,
    /// The middle: the card grows both ways.
    Middle,
    /// The right or the bottom edge: the card grows left or up.
    End,
}

/// Where the streamer put a card on the scene of [`SCENE`] pixels (requirements В-705, В-709).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    /// The point the card holds on to, pixels from the left edge of the scene.
    pub x: i32,
    /// The same from the top edge.
    pub y: i32,
    /// Which side of the card stands at `x`.
    pub hold_x: Hold,
    /// Which side of the card stands at `y`.
    pub hold_y: Hold,
    /// Size, percent of the normal one.
    pub scale: u32,
    /// Turn clockwise, degrees.
    #[serde(default)]
    pub rotate: i32,
}

impl Place {
    /// The place with every number in range: a card never stands off the scene.
    #[must_use]
    pub(crate) fn kept_in_range(self) -> Self {
        Self {
            x: self.x.clamp(0, SCENE.0),
            y: self.y.clamp(0, SCENE.1),
            scale: clamp(self.scale, &PLACE_SCALE_RANGE),
            rotate: self
                .rotate
                .clamp(*PLACE_TURN_RANGE.start(), *PLACE_TURN_RANGE.end()),
            ..self
        }
    }
}

/// How lines of text are aligned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    /// Centred.
    Center,
    /// To the left.
    Left,
    /// To the right.
    Right,
}

/// How smooth the edges of letters are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Smoothing {
    /// No smoothing at all: hard pixel edges, for a retro look.
    Pixel,
    /// Sharper than usual.
    Crisp,
    /// As the system draws text.
    Normal,
    /// Slightly soft.
    Soft,
    /// Dreamy, blurred.
    Blurry,
}

/// What the letters are filled with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextFill {
    /// One colour.
    Color,
    /// A gradient of two colours.
    Gradient,
    /// A picture inside the letters.
    Image,
}

/// What is under the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Card {
    /// The panel colour of the site's theme.
    Theme,
    /// One colour.
    Solid,
    /// A gradient from the colour to a darker one.
    Gradient,
    /// The streamer's own picture or GIF.
    Image,
    /// Nothing: text right over the video.
    Clear,
    /// A stripe across the whole width, like a lower third.
    Banner,
}

/// How a background picture fills the space under the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Covers everything, cut at the edges.
    Cover,
    /// Fits whole, with empty space.
    Contain,
    /// Repeats as tiles.
    Tile,
    /// Stretched to the exact size.
    Stretch,
}

/// How a layer mixes with what is under it (CSS `mix-blend-mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Blend {
    /// Simply on top.
    Normal,
    /// Darkens like ink.
    Multiply,
    /// Lightens like light.
    Screen,
    /// Contrast of both.
    Overlay,
    /// The darker of both.
    Darken,
    /// The lighter of both.
    Lighten,
    /// Bright, burning light.
    ColorDodge,
    /// Deep, burnt shadows.
    ColorBurn,
    /// Hard light.
    HardLight,
    /// Soft light.
    SoftLight,
    /// Inverts where bright.
    Difference,
    /// A softer difference.
    Exclusion,
    /// Takes the hue.
    Hue,
    /// Takes the saturation.
    Saturation,
    /// Takes the colour.
    Color,
    /// Takes the brightness.
    Luminosity,
}

/// How the text and the space under it look. Sizes are in hundredths of the text size, so they
/// grow with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// A font installed on the computer that shows the overlay, or a generic family such as
    /// `serif`; empty uses the site's font.
    pub font: String,
    /// An uploaded font file (stored hash); used instead of `font` when set.
    pub font_file: Option<String>,
    /// Boldness, 100–900.
    pub weight: u32,
    /// Slanted letters.
    pub italic: bool,
    /// Capital letters only.
    pub uppercase: bool,
    /// Extra space between letters, hundredths of the text size (may be negative).
    pub letter_spacing: i32,
    /// Alignment of lines.
    pub align: Align,
    /// Edges of letters.
    pub smoothing: Smoothing,
    /// What the letters are filled with.
    pub fill: TextFill,
    /// Colour of the text; none uses the theme's.
    pub text_color: Option<Rgb>,
    /// Gradient start.
    pub gradient_from: Rgb,
    /// Gradient end.
    pub gradient_to: Rgb,
    /// Gradient direction, degrees.
    pub gradient_angle: u32,
    /// Picture inside the letters (stored hash), for `TextFill::Image`.
    pub text_image: Option<String>,
    /// Outline width, hundredths of the text size; zero has none.
    pub stroke: u32,
    /// Outline colour.
    pub stroke_color: Rgb,
    /// Shadow blur, hundredths of the text size; zero with no offset has no shadow.
    pub shadow: u32,
    /// Shadow colour.
    pub shadow_color: Rgb,
    /// Shadow offset to the right, hundredths of the text size.
    pub shadow_x: i32,
    /// Shadow offset down, hundredths of the text size.
    pub shadow_y: i32,
    /// Layers of a 3D extrusion under the letters, in the shadow colour.
    pub depth: u32,
    /// How the text mixes with the background under it.
    pub text_blend: Blend,
    /// What is under the text.
    pub card: Card,
    /// Colour of the background; none uses the theme's panel.
    pub card_color: Option<Rgb>,
    /// Picture or GIF under the text (stored hash), for `Card::Image`.
    pub card_image: Option<String>,
    /// How that picture fills the space.
    pub card_fit: Fit,
    /// Opacity of the background, percent.
    pub card_opacity: u32,
    /// Corner rounding, pixels.
    pub radius: u32,
    /// Frame width, pixels.
    pub border: u32,
    /// Frame colour; none uses the accent.
    pub border_color: Option<Rgb>,
    /// A shadow under the background.
    pub card_shadow: bool,
    /// Picture laid over the text (stored hash): sparkles, grain, a frame.
    pub overlay_image: Option<String>,
    /// How that picture mixes with the text.
    pub overlay_blend: Blend,
    /// Opacity of that picture, percent.
    pub overlay_opacity: u32,
    /// Size of the alert's main picture, percent.
    pub image_size: u32,
    /// A small logo of the platform the event came from.
    pub platform_badge: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            font: String::new(),
            font_file: None,
            weight: 800,
            italic: false,
            uppercase: false,
            letter_spacing: 0,
            align: Align::Center,
            smoothing: Smoothing::Normal,
            fill: TextFill::Color,
            text_color: None,
            gradient_from: Rgb(0xff, 0xd7, 0x00),
            gradient_to: Rgb(0x00, 0x57, 0xb7),
            gradient_angle: 90,
            text_image: None,
            stroke: 0,
            stroke_color: Rgb::BLACK,
            shadow: 0,
            shadow_color: Rgb::BLACK,
            shadow_x: 0,
            shadow_y: 0,
            depth: 0,
            text_blend: Blend::Normal,
            card: Card::Theme,
            card_color: None,
            card_image: None,
            card_fit: Fit::Cover,
            card_opacity: 90,
            radius: 14,
            border: 0,
            border_color: None,
            card_shadow: true,
            overlay_image: None,
            overlay_blend: Blend::Normal,
            overlay_opacity: 100,
            image_size: 100,
            platform_badge: false,
        }
    }
}

/// A variation of one kind for some events: from one platform, or from a number up. The fields
/// that are set replace the kind's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Variant {
    /// Name in the panel, such as «Великий рейд».
    pub label: String,
    /// Used at all.
    pub enabled: bool,
    /// Only events from this platform; none means any.
    pub platform: Option<Platform>,
    /// Only from this number of raiders, gifts or months up.
    pub min_count: u32,
    /// Own text; empty keeps the kind's.
    pub template: String,
    /// Own picture.
    pub image: Option<String>,
    /// Own sound.
    pub sound: Option<Sound>,
    /// Own entrance.
    pub animation: Option<Animation>,
    /// Own text effect.
    pub effect: Option<TextEffect>,
    /// Own particles.
    pub particles: Option<Particles>,
    /// Own screen effect.
    pub screen: Option<ScreenEffect>,
    /// Own accent colour.
    pub accent: Option<Rgb>,
}

impl Default for Variant {
    fn default() -> Self {
        Self {
            label: String::new(),
            enabled: true,
            platform: None,
            min_count: 0,
            template: String::new(),
            image: None,
            sound: None,
            animation: None,
            effect: None,
            particles: None,
            screen: None,
            accent: None,
        }
    }
}

/// One kind of alert.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KindStyle {
    /// Shown at all.
    pub enabled: bool,
    /// Text with `{name}` and other variables; empty means the built-in text.
    pub template: String,
    /// Picture or animated GIF (stored hash); none shows the icon.
    pub image: Option<String>,
    /// Icon when there is no picture.
    pub icon: String,
    /// Sound.
    pub sound: Sound,
    /// Loudness, 0–100.
    pub volume: u32,
    /// Seconds on screen.
    pub duration: u32,
    /// Entrance.
    pub animation: Animation,
    /// Exit; none plays the entrance backwards.
    pub exit: Option<Animation>,
    /// Effect on the text.
    pub effect: TextEffect,
    /// Particles.
    pub particles: Particles,
    /// The streamer's own particles, for `Particles::Emoji`.
    pub particle_emoji: String,
    /// How many particles.
    pub particle_count: u32,
    /// Effect on the whole screen.
    pub screen: ScreenEffect,
    /// The text appears this long after the picture, tenths of a second.
    pub text_delay: u32,
    /// Size of this kind, percent.
    pub size: u32,
    /// Smallest number that shows an alert: raiders, gifts or months. Zero shows every event.
    pub min_count: u32,
    /// Platforms whose events show this alert; empty means all.
    pub platforms: Vec<Platform>,
    /// Show the text the viewer wrote with the event.
    pub show_message: bool,
    /// Colour of the highlighted words; none uses the theme's accent.
    pub accent: Option<Rgb>,
    /// A look of its own instead of the shared one.
    pub look: Option<Look>,
    /// A place of its own on the scene instead of the shared one.
    pub place: Option<Place>,
    /// Variations; the matching one with the highest number wins.
    pub variants: Vec<Variant>,
}

impl KindStyle {
    /// The built-in look of one kind.
    #[must_use]
    pub fn for_kind(kind: AlertKind) -> Self {
        Self {
            enabled: kind != AlertKind::Clip,
            template: kind.default_template().to_owned(),
            image: None,
            icon: kind.default_icon().to_owned(),
            sound: kind.default_sound(),
            volume: 70,
            duration: if kind == AlertKind::Follow { 5 } else { 8 },
            animation: Animation::Pop,
            exit: None,
            effect: if kind == AlertKind::Follow {
                TextEffect::None
            } else {
                TextEffect::Wave
            },
            particles: kind.default_particles(),
            particle_emoji: "🧀💛💙".to_owned(),
            particle_count: 40,
            screen: if kind == AlertKind::Raid {
                ScreenEffect::Shake
            } else {
                ScreenEffect::None
            },
            text_delay: 0,
            size: 100,
            min_count: 0,
            platforms: Vec::new(),
            show_message: true,
            accent: None,
            look: None,
            place: None,
            variants: Vec::new(),
        }
    }
}

impl Default for KindStyle {
    fn default() -> Self {
        Self::for_kind(AlertKind::Follow)
    }
}

/// All alert settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlertSettings {
    /// Where alerts appear, unless `place` says it to the pixel.
    pub position: Position,
    /// The place of all alerts set in the constructor; none keeps `position` and `scale`.
    pub place: Option<Place>,
    /// The place of the card about the film that has just been put on (requirement В-417); none
    /// keeps the lower left corner.
    pub film_place: Option<Place>,
    /// Picture and text arrangement.
    pub layout: Layout,
    /// Size, percent.
    pub scale: u32,
    /// Pause between alerts, tenths of a second.
    pub gap: u32,
    /// The shared look of the text and what is under it.
    pub look: Look,
    /// The streamer's own CSS for the overlay page, for those who know it.
    pub custom_css: String,
    /// Every kind's look.
    #[serde(deserialize_with = "kinds_with_their_own_defaults")]
    pub kinds: BTreeMap<AlertKind, KindStyle>,
    /// Donatello donations appear as «Підтримка» alerts too. Off by default: donation alerts are set
    /// up in Donatello itself and shown by its own OBS widget, so a donation is
    /// not shown twice; the chat line stays either way.
    pub donatello: bool,
}

/// Reads stored kinds so that a field missing from one (saved before the field existed) takes that
/// kind's own default — a raid keeps its fireworks — not the defaults of some other kind.
fn kinds_with_their_own_defaults<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<AlertKind, KindStyle>, D::Error> {
    let stored = BTreeMap::<AlertKind, serde_json::Value>::deserialize(deserializer)?;
    stored
        .into_iter()
        .map(|(kind, value)| {
            let serde_json::Value::Object(given) = value else {
                return Err(D::Error::custom("an alert kind must be an object"));
            };
            let mut style =
                serde_json::to_value(KindStyle::for_kind(kind)).map_err(D::Error::custom)?;
            if let Some(fields) = style.as_object_mut() {
                fields.extend(given);
            }
            serde_json::from_value(style)
                .map(|style| (kind, style))
                .map_err(D::Error::custom)
        })
        .collect()
}

impl Default for AlertSettings {
    fn default() -> Self {
        Self {
            position: Position::Top,
            place: None,
            film_place: None,
            layout: Layout::Above,
            scale: 100,
            gap: 10,
            look: Look::default(),
            custom_css: String::new(),
            kinds: AlertKind::ALL
                .into_iter()
                .map(|kind| (kind, KindStyle::for_kind(kind)))
                .collect(),
            donatello: false,
        }
    }
}

/// Why alert settings were refused. Messages are shown to the streamer.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AlertError {
    /// The text is too long.
    #[error("Текст сповіщення довший за {MAX_TEMPLATE_CHARS} символів.")]
    TemplateTooLong,
    /// The text names a variable that does not exist.
    #[error(
        "У тексті невідома змінна {{{0}}}. Можна: {{name}}, {{count}}, {{months}}, {{gifts}}, {{viewers}}, {{amount}}, {{level}}, {{platform}}, {{reward}}, {{message}}."
    )]
    UnknownVariable(String),
    /// A stored file name is malformed.
    #[error("Невідомий файл сповіщення.")]
    BadFile,
    /// The icon is not a known name.
    #[error("Невідомий значок.")]
    BadIcon,
    /// The font name has characters no font name has.
    #[error(
        "Назва шрифту може мати лише літери, цифри, пробіли, дефіс, крапку й підкреслення, до {MAX_FONT_CHARS} символів."
    )]
    BadFont,
    /// The own particles are too long or hold control characters.
    #[error("Свої частинки — до {MAX_PARTICLE_CHARS} символів, без розривів рядка.")]
    BadParticles,
    /// Too many variations or a too long name of one.
    #[error(
        "Варіантів може бути до {MAX_VARIANTS}, назва варіанта — до {MAX_LABEL_CHARS} символів."
    )]
    BadVariant,
    /// The own CSS is too long.
    #[error("Свій CSS довший за {MAX_CSS_CHARS} символів.")]
    CssTooLong,
    /// A sound of the library that does not exist.
    #[error("Такого звуку в бібліотеці немає.")]
    UnknownSound,
}

/// Stored media (pictures, sounds and fonts) are named by the SHA-256 of their content.
#[must_use]
pub fn valid_hash(name: &str) -> bool {
    name.len() == 64
        && name
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// A font name the overlay can put into CSS as it is: letters of any script, digits, spaces and a
/// few marks; never quotes, commas or brackets.
#[must_use]
pub fn valid_font_name(name: &str) -> bool {
    name.chars().count() <= MAX_FONT_CHARS
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
}

/// Variables used in a template, in order.
#[must_use]
pub fn variables(template: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else { break };
        found.push(&after[..close]);
        rest = &after[close + 1..];
    }
    found
}

fn clamp(value: u32, range: &RangeInclusive<u32>) -> u32 {
    value.clamp(*range.start(), *range.end())
}

/// Collapses spaces and checks the length and the variables of a template. An empty template
/// stays empty: the caller decides what that means.
fn check_template(template: &mut String) -> Result<(), AlertError> {
    *template = template.split_whitespace().collect::<Vec<_>>().join(" ");
    if template.chars().count() > MAX_TEMPLATE_CHARS {
        return Err(AlertError::TemplateTooLong);
    }
    if let Some(unknown) = variables(template)
        .into_iter()
        .find(|name| !VARIABLES.contains(name))
    {
        return Err(AlertError::UnknownVariable(unknown.to_owned()));
    }
    Ok(())
}

fn check_file(file: Option<&str>) -> Result<(), AlertError> {
    if file.is_some_and(|file| !valid_hash(file)) {
        return Err(AlertError::BadFile);
    }
    Ok(())
}

/// A sound that may be played: a known one, or a stored file with its piece within [`MAX_CLIP_MS`].
///
/// # Errors
/// Refuses a file name that is not a stored hash and a jingle the library does not have.
pub fn checked_sound(mut sound: Sound) -> Result<Sound, AlertError> {
    normalize_sound(&mut sound)?;
    Ok(sound)
}

/// Checks a sound and keeps the piece of a song within [`MAX_CLIP_MS`].
fn normalize_sound(sound: &mut Sound) -> Result<(), AlertError> {
    match sound {
        Sound::File {
            name,
            start_ms,
            end_ms,
            fade_in_ms,
            fade_out_ms,
        } => {
            check_file(Some(name))?;
            if *end_ms != 0 {
                *end_ms = (*end_ms).clamp(
                    start_ms.saturating_add(1),
                    start_ms.saturating_add(MAX_CLIP_MS),
                );
            }
            *fade_in_ms = (*fade_in_ms).min(MAX_FADE_MS);
            *fade_out_ms = (*fade_out_ms).min(MAX_FADE_MS);
            Ok(())
        }
        Sound::Library { id } if !library_sound(id) => Err(AlertError::UnknownSound),
        _ => Ok(()),
    }
}

/// Checks a look and keeps its numbers in range.
fn normalize_look(look: &mut Look) -> Result<(), AlertError> {
    look.font = look.font.trim().to_owned();
    if !valid_font_name(&look.font) {
        return Err(AlertError::BadFont);
    }
    for file in [
        &look.font_file,
        &look.text_image,
        &look.card_image,
        &look.overlay_image,
    ] {
        check_file(file.as_deref())?;
    }
    look.weight = (look.weight.clamp(100, 900) / 100) * 100;
    look.letter_spacing = look.letter_spacing.clamp(-10, 50);
    look.gradient_angle %= 360;
    look.stroke = look.stroke.min(20);
    look.shadow = look.shadow.min(100);
    look.shadow_x = look.shadow_x.clamp(-50, 50);
    look.shadow_y = look.shadow_y.clamp(-50, 50);
    look.depth = look.depth.min(12);
    look.card_opacity = look.card_opacity.min(100);
    look.radius = look.radius.min(60);
    look.border = look.border.min(12);
    look.overlay_opacity = look.overlay_opacity.min(100);
    look.image_size = clamp(look.image_size, &SIZE_RANGE);
    Ok(())
}

fn normalize_variant(variant: &mut Variant) -> Result<(), AlertError> {
    variant.label = variant
        .label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if variant.label.chars().count() > MAX_LABEL_CHARS {
        return Err(AlertError::BadVariant);
    }
    check_template(&mut variant.template)?;
    check_file(variant.image.as_deref())?;
    if let Some(sound) = &mut variant.sound {
        normalize_sound(sound)?;
    }
    variant.min_count = variant.min_count.min(MAX_THRESHOLD);
    Ok(())
}

/// Checks one kind and keeps its numbers in range.
fn normalize_kind(kind: AlertKind, style: &mut KindStyle) -> Result<(), AlertError> {
    check_template(&mut style.template)?;
    if style.template.is_empty() {
        kind.default_template().clone_into(&mut style.template);
    }
    check_file(style.image.as_deref())?;
    normalize_sound(&mut style.sound)?;
    if style.icon.is_empty() {
        kind.default_icon().clone_into(&mut style.icon);
    }
    if style.icon.len() > 40
        || !style
            .icon
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte == b'-')
    {
        return Err(AlertError::BadIcon);
    }
    style.particle_emoji = style.particle_emoji.trim().to_owned();
    if style.particle_emoji.chars().count() > MAX_PARTICLE_CHARS
        || style.particle_emoji.chars().any(char::is_control)
    {
        return Err(AlertError::BadParticles);
    }
    if style.variants.len() > MAX_VARIANTS {
        return Err(AlertError::BadVariant);
    }
    for variant in &mut style.variants {
        normalize_variant(variant)?;
    }
    if let Some(look) = &mut style.look {
        normalize_look(look)?;
    }
    style.place = style.place.map(Place::kept_in_range);
    style.platforms.sort_unstable();
    style.platforms.dedup();
    if style.platforms.len() == Platform::ALL.len() {
        style.platforms.clear();
    }
    style.volume = style.volume.min(100);
    style.duration = clamp(style.duration, &DURATION_RANGE);
    style.particle_count = clamp(style.particle_count, &PARTICLE_RANGE);
    style.text_delay = style.text_delay.min(MAX_TEXT_DELAY);
    style.size = clamp(style.size, &SIZE_RANGE);
    style.min_count = style.min_count.min(MAX_THRESHOLD);
    Ok(())
}

/// Checks the settings, keeps numbers in range and fills in kinds that are missing.
///
/// # Errors
/// Returns the first problem the streamer has to fix.
pub fn normalize(mut settings: AlertSettings) -> Result<AlertSettings, AlertError> {
    settings.scale = clamp(settings.scale, &SCALE_RANGE);
    settings.place = settings.place.map(Place::kept_in_range);
    settings.film_place = settings.film_place.map(Place::kept_in_range);
    settings.gap = settings.gap.min(*GAP_RANGE.end());
    normalize_look(&mut settings.look)?;
    if settings.custom_css.chars().count() > MAX_CSS_CHARS {
        return Err(AlertError::CssTooLong);
    }
    settings.custom_css = settings.custom_css.replace('\0', "");
    for kind in AlertKind::ALL {
        settings
            .kinds
            .entry(kind)
            .or_insert_with(|| KindStyle::for_kind(kind));
    }
    for (kind, style) in &mut settings.kinds {
        normalize_kind(*kind, style)?;
    }
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_cover_every_kind_and_are_valid() {
        let settings = normalize(AlertSettings::default()).unwrap();
        assert_eq!(settings, AlertSettings::default());
        assert_eq!(settings.kinds.len(), AlertKind::ALL.len());
        for kind in AlertKind::ALL {
            let style = &settings.kinds[&kind];
            assert!(style.template.contains("{name}"), "{kind:?}");
            assert!(
                variables(&style.template)
                    .iter()
                    .all(|name| VARIABLES.contains(name))
            );
        }
    }

    #[test]
    fn templates_are_checked_and_numbers_kept_in_range() {
        let mut settings = AlertSettings::default();
        let follow = settings.kinds.get_mut(&AlertKind::Follow).unwrap();
        follow.template = "  {name}   тепер\nз нами  ".into();
        follow.volume = 500;
        follow.duration = 1;
        follow.particle_count = 9000;
        follow.size = 1;
        follow.text_delay = 999;
        settings.scale = 9000;
        settings.look.weight = 1234;
        settings.look.letter_spacing = -400;
        settings.look.gradient_angle = 450;
        settings.look.card_opacity = 300;
        let fixed = normalize(settings.clone()).unwrap();
        let follow = &fixed.kinds[&AlertKind::Follow];
        assert_eq!(follow.template, "{name} тепер з нами");
        assert_eq!((follow.volume, follow.duration, fixed.scale), (100, 2, 300));
        assert_eq!(
            (follow.particle_count, follow.size, follow.text_delay),
            (150, 50, 50)
        );
        let look = &fixed.look;
        assert_eq!(
            (
                look.weight,
                look.letter_spacing,
                look.gradient_angle,
                look.card_opacity
            ),
            (900, -10, 90, 100)
        );

        let mut unknown = AlertSettings::default();
        unknown.kinds.get_mut(&AlertKind::Raid).unwrap().template = "{name} і {nme}".into();
        assert_eq!(
            normalize(unknown),
            Err(AlertError::UnknownVariable("nme".into()))
        );

        let mut empty = AlertSettings::default();
        empty.kinds.get_mut(&AlertKind::Gift).unwrap().template = "   ".into();
        assert_eq!(
            normalize(empty).unwrap().kinds[&AlertKind::Gift].template,
            AlertKind::Gift.default_template()
        );

        let mut long = AlertSettings::default();
        long.kinds.get_mut(&AlertKind::Gift).unwrap().template = "я".repeat(MAX_TEMPLATE_CHARS + 1);
        assert_eq!(normalize(long), Err(AlertError::TemplateTooLong));
    }

    #[test]
    fn only_stored_files_and_known_icons_are_accepted() {
        let hash = "a".repeat(64);
        let mut settings = AlertSettings::default();
        let style = settings.kinds.get_mut(&AlertKind::Raid).unwrap();
        style.image = Some(hash.clone());
        style.sound = Sound::File {
            name: hash.clone(),
            start_ms: 0,
            end_ms: 0,
            fade_in_ms: 0,
            fade_out_ms: 0,
        };
        settings.look.card_image = Some(hash.clone());
        settings.look.font_file = Some(hash.clone());
        assert!(normalize(settings.clone()).is_ok());
        for bad in [
            "../../etc/passwd",
            "x",
            &format!("{hash}.ogg"),
            &"A".repeat(64),
        ] {
            let mut broken = settings.clone();
            broken.kinds.get_mut(&AlertKind::Raid).unwrap().sound = Sound::File {
                name: bad.to_owned(),
                start_ms: 0,
                end_ms: 0,
                fade_in_ms: 0,
                fade_out_ms: 0,
            };
            assert_eq!(normalize(broken), Err(AlertError::BadFile), "{bad}");
            let mut overlay = settings.clone();
            overlay.look.overlay_image = Some(bad.to_owned());
            assert_eq!(normalize(overlay), Err(AlertError::BadFile), "{bad}");
        }
        let mut image = settings.clone();
        image.kinds.get_mut(&AlertKind::Raid).unwrap().image = Some(format!("{hash}.webp"));
        assert_eq!(normalize(image), Err(AlertError::BadFile));
        let mut icon = settings;
        icon.kinds.get_mut(&AlertKind::Raid).unwrap().icon = "x\" onload=\"".into();
        assert_eq!(normalize(icon), Err(AlertError::BadIcon));
    }

    #[test]
    fn any_installed_font_name_but_nothing_that_breaks_out_of_css() {
        for good in [
            "",
            "Noto Sans",
            "JetBrains Mono",
            "Ubuntu-Bold",
            "e-Ukraine",
            "Шрифт Дмитра",
            "monospace",
        ] {
            assert!(valid_font_name(good), "{good}");
        }
        for bad in [
            "Arial\"; color: red",
            "a, serif",
            "x)",
            "url(x)",
            "line\nbreak",
            &"a".repeat(MAX_FONT_CHARS + 1),
        ] {
            assert!(!valid_font_name(bad), "{bad}");
            let mut settings = AlertSettings::default();
            settings.look.font = bad.to_owned();
            assert_eq!(normalize(settings), Err(AlertError::BadFont), "{bad}");
        }
    }

    #[test]
    fn variants_platforms_particles_and_css_are_checked() {
        let mut settings = AlertSettings::default();
        let raid = settings.kinds.get_mut(&AlertKind::Raid).unwrap();
        raid.platforms = vec![Platform::YouTube, Platform::Twitch, Platform::Twitch];
        raid.variants.push(Variant {
            label: "  Великий   рейд ".into(),
            min_count: 50,
            template: "ВЕЛИКИЙ рейд від {name}!".into(),
            particles: Some(Particles::Fireworks),
            ..Variant::default()
        });
        let fixed = normalize(settings.clone()).unwrap();
        let raid = &fixed.kinds[&AlertKind::Raid];
        assert_eq!(raid.platforms, vec![Platform::Twitch, Platform::YouTube]);
        assert_eq!(raid.variants[0].label, "Великий рейд");

        // Every platform chosen is the same as none chosen.
        let mut all = settings.clone();
        all.kinds.get_mut(&AlertKind::Raid).unwrap().platforms = Platform::ALL.to_vec();
        assert!(
            normalize(all).unwrap().kinds[&AlertKind::Raid]
                .platforms
                .is_empty()
        );

        let mut variable = settings.clone();
        variable.kinds.get_mut(&AlertKind::Raid).unwrap().variants[0].template = "{nam}".into();
        assert_eq!(
            normalize(variable),
            Err(AlertError::UnknownVariable("nam".into()))
        );
        let mut many = settings.clone();
        many.kinds.get_mut(&AlertKind::Raid).unwrap().variants =
            vec![Variant::default(); MAX_VARIANTS + 1];
        assert_eq!(normalize(many), Err(AlertError::BadVariant));
        let mut sound = settings.clone();
        sound.kinds.get_mut(&AlertKind::Raid).unwrap().variants[0].sound = Some(Sound::File {
            name: "../x".into(),
            start_ms: 0,
            end_ms: 0,
            fade_in_ms: 0,
            fade_out_ms: 0,
        });
        assert_eq!(normalize(sound), Err(AlertError::BadFile));

        let mut emoji = settings.clone();
        emoji
            .kinds
            .get_mut(&AlertKind::Follow)
            .unwrap()
            .particle_emoji = "🧀\n🥞".into();
        assert_eq!(normalize(emoji), Err(AlertError::BadParticles));

        let mut own_look = settings.clone();
        own_look.kinds.get_mut(&AlertKind::Gift).unwrap().look = Some(Look {
            font: "x\"y".into(),
            ..Look::default()
        });
        assert_eq!(normalize(own_look), Err(AlertError::BadFont));

        let mut css = settings;
        css.custom_css = "a".repeat(MAX_CSS_CHARS + 1);
        assert_eq!(normalize(css), Err(AlertError::CssTooLong));
    }

    #[test]
    fn library_sounds_exist_and_songs_play_at_most_a_minute() {
        for good in ["8bit-01", "steel-17", "sax-09"] {
            assert!(library_sound(good), "{good}");
        }
        for bad in [
            "8bit-00",
            "steel-18",
            "drums-01",
            "../hit-01",
            "hit-1",
            "hit-01.ogg",
            "",
        ] {
            assert!(!library_sound(bad), "{bad}");
            let mut settings = AlertSettings::default();
            settings.kinds.get_mut(&AlertKind::Raid).unwrap().sound =
                Sound::Library { id: bad.into() };
            assert_eq!(normalize(settings), Err(AlertError::UnknownSound), "{bad}");
        }
        // Every file of the library is there.
        let folder =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/assets/sounds");
        for (group, count) in SOUND_LIBRARY {
            for number in 1..=count {
                assert!(
                    folder.join(format!("{group}-{number:02}.ogg")).is_file(),
                    "{group}-{number:02}"
                );
            }
        }

        let mut settings = AlertSettings::default();
        settings.kinds.get_mut(&AlertKind::Raid).unwrap().sound = Sound::File {
            name: "b".repeat(64),
            start_ms: 5_000,
            end_ms: 600_000,
            fade_in_ms: 99_999,
            fade_out_ms: 1_500,
        };
        let fixed = normalize(settings).unwrap();
        assert_eq!(
            fixed.kinds[&AlertKind::Raid].sound,
            Sound::File {
                name: "b".repeat(64),
                start_ms: 5_000,
                end_ms: 5_000 + MAX_CLIP_MS,
                fade_in_ms: MAX_FADE_MS,
                fade_out_ms: 1_500,
            }
        );
        // A file saved before trimming existed still reads, as the whole file.
        let old: Sound =
            serde_json::from_str(&format!(r#"{{"type":"file","name":"{}"}}"#, "c".repeat(64)))
                .unwrap();
        assert!(matches!(
            old,
            Sound::File {
                start_ms: 0,
                end_ms: 0,
                ..
            }
        ));
    }

    #[test]
    fn a_place_on_the_scene_stays_on_it() {
        let far = Place {
            x: -500,
            y: 99_999,
            hold_x: Hold::End,
            hold_y: Hold::Middle,
            scale: 5_000,
            rotate: -400,
        };
        let mut settings = AlertSettings {
            place: Some(far),
            film_place: Some(Place { scale: 1, ..far }),
            ..AlertSettings::default()
        };
        settings.kinds.get_mut(&AlertKind::Raid).unwrap().place = Some(Place {
            x: 960,
            y: 540,
            scale: 130,
            rotate: 15,
            ..far
        });
        let kept = normalize(settings).unwrap();
        let place = kept.place.unwrap();
        assert_eq!(
            (place.x, place.y, place.scale, place.rotate),
            (0, SCENE.1, 300, -180)
        );
        assert_eq!((place.hold_x, place.hold_y), (Hold::End, Hold::Middle));
        assert_eq!(kept.film_place.unwrap().scale, 30);
        let raid = kept.kinds[&AlertKind::Raid].place.unwrap();
        assert_eq!(
            (raid.x, raid.y, raid.scale, raid.rotate),
            (960, 540, 130, 15)
        );
        assert_eq!(kept.kinds[&AlertKind::Follow].place, None);

        // The words the pages use, and a place without a turn.
        let read: Place = serde_json::from_str(
            r#"{"x":32,"y":1048,"hold_x":"start","hold_y":"end","scale":100}"#,
        )
        .unwrap();
        assert_eq!(
            (read.hold_x, read.hold_y, read.rotate),
            (Hold::Start, Hold::End, 0)
        );
        assert!(serde_json::from_str::<Place>(r#"{"x":32,"y":1048,"hold_x":"left"}"#).is_err());
    }

    #[test]
    fn the_stored_format_reads_back() {
        let text = serde_json::to_string(&AlertSettings::default()).unwrap();
        assert!(text.contains("\"follow\""));
        assert!(text.contains("\"type\":\"fanfare\""));
        let back: AlertSettings = serde_json::from_str(&text).unwrap();
        assert_eq!(back, AlertSettings::default());
        // Settings saved before a kind or a field existed still load, with it filled in.
        let old: AlertSettings = serde_json::from_str(
            r#"{"position":"bottom","kinds":{"raid":{"template":"{name}!","animation":"zoom"}}}"#,
        )
        .unwrap();
        let filled = normalize(old).unwrap();
        assert_eq!(filled.position, Position::Bottom);
        assert_eq!((filled.place, filled.film_place), (None, None));
        assert_eq!(filled.kinds.len(), AlertKind::ALL.len());
        let raid = &filled.kinds[&AlertKind::Raid];
        assert_eq!(raid.animation, Animation::Zoom);
        // Fields the stored raid did not have are the raid's own, not the follow's.
        assert_eq!(
            (raid.particles, raid.screen, raid.duration),
            (Particles::Fireworks, ScreenEffect::Shake, 8)
        );
        assert_eq!(raid.sound, Sound::Horn);
        assert_eq!(filled.look, Look::default());
        assert!(serde_json::from_str::<AlertSettings>(r#"{"kinds":{"raid":7}}"#).is_err());
        let variant: Variant =
            serde_json::from_str(r#"{"platform":"youtube","min_count":10}"#).unwrap();
        assert!(variant.enabled);
        assert_eq!(variant.platform, Some(Platform::YouTube));
    }
}
