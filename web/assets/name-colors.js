// Colours of names and badges in the chat. Every colour is built in OKLCH: one lightness for all
// hues, so no name looks louder than another, and one rule that keeps a colour readable on the
// theme: its lightness moves away from the surface until the WCAG contrast is reached, while its
// hue stays as it was. The same rule limits a colour a person chose for their name, and the
// colours from Twitch. No DOM here: the chat, the OBS chat and the tests share this module.

/** WCAG AA for normal text; names and badges are small, so they get no large-text discount. */
export const MIN_CONTRAST = 4.5;

/**
 * Ten hues, about 36° apart, so two names next to each other are told apart; red is left out
 * because it reads as an error or the live mark.
 */
export const NAME_HUES = [45, 75, 105, 140, 170, 200, 235, 265, 300, 335];

/**
 * Lightness and chroma of the name colours. On dark surfaces light colours, on light surfaces
 * dark ones; the chroma is a share of what sRGB allows at that lightness and hue, so blue is as
 * vivid as yellow, and is capped so no hue turns neon.
 */
const NAME_TONE = { dark: { lightness: 0.78, chroma: 0.14 }, light: { lightness: 0.48, chroma: 0.14 } };
const CHROMA_SHARE = 0.85;

/**
 * Hues of the badge glyphs, by meaning; `null` is the text colour's grey. They keep away from the
 * colours of Twitch's own badges (green moderator, pink VIP, violet subscriber), so a badge of this
 * site is not taken for a Twitch one (В-694).
 */
export const BADGE_HUES = {
  owner: 75, moderator: 185, vip: 45, subscriber: 235, member: 235, verified: null, bot: null,
};

/** Tone of the plates under role badges in the OBS chat: a middle lightness, so a white or a dark glyph reads on it. */
const PLATE_TONE = { lightness: 0.64, chroma: 0.15 };

/**
 * The plate colour of a role in the OBS chat: the role's own hue (BADGE_HUES), the same on every
 * platform, so a role reads the same everywhere and never in Twitch's colours (В-694). The logo
 * before the name already says which platform the message comes from.
 */
export function plateColor(role) {
  const hue = BADGE_HUES[role];
  const { lightness, chroma } = PLATE_TONE;
  if (hue === null || hue === undefined) return oklchToHex(lightness, 0, 0);
  return oklchToHex(lightness, Math.min(chroma, maxChroma(lightness, hue) * CHROMA_SHARE), hue);
}

/** Brand colours of the platform logos. */
const BRAND_COLORS = { twitch: '#9146ff', youtube: '#ff0033' };
/** Logos are graphics, so 3:1 against the surface is enough for them (WCAG 1.4.11). */
const GRAPHIC_CONTRAST = 3;

const clamp01 = (value) => Math.min(1, Math.max(0, value));

/** `#rrggbb` → [r, g, b] in 0…1, or null for anything else. */
function parseHex(hex) {
  const match = /^#([0-9a-f]{6})$/i.exec(hex || '');
  if (!match) return null;
  const value = Number.parseInt(match[1], 16);
  return [(value >> 16) & 255, (value >> 8) & 255, value & 255].map((channel) => channel / 255);
}

const toLinear = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const toGamma = (c) => (c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055);

/** OKLab → linear sRGB (Björn Ottosson's matrices). */
function oklabToLinear(l, a, b) {
  const l1 = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m1 = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s1 = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * l1 - 3.3077115913 * m1 + 0.2309699292 * s1,
    -1.2684380046 * l1 + 2.6097574011 * m1 - 0.3413193965 * s1,
    -0.0041960863 * l1 - 0.7034186147 * m1 + 1.707614701 * s1,
  ];
}

const inGamut = (rgb) => rgb.every((channel) => channel >= -1e-4 && channel <= 1 + 1e-4);

function linearFromOklch(lightness, chroma, hue) {
  const radians = (hue * Math.PI) / 180;
  return oklabToLinear(lightness, chroma * Math.cos(radians), chroma * Math.sin(radians));
}

/** The largest chroma sRGB can show at this lightness and hue. */
export function maxChroma(lightness, hue) {
  let [low, high] = [0, 0.4];
  for (let step = 0; step < 24; step += 1) {
    const middle = (low + high) / 2;
    if (inGamut(linearFromOklch(lightness, middle, hue))) low = middle; else high = middle;
  }
  return low;
}

// An arrow in a doc comment, not on a button. avoid-ai-design-ignore: CP3
/** OKLCH → `#rrggbb`; a chroma sRGB cannot show is lowered to the edge, the hue is kept. */
export function oklchToHex(lightness, chroma, hue) {
  const fitted = Math.min(chroma, maxChroma(lightness, hue));
  const rgb = linearFromOklch(lightness, fitted, hue).map((channel) => Math.round(clamp01(toGamma(clamp01(channel))) * 255));
  return `#${rgb.map((channel) => channel.toString(16).padStart(2, '0')).join('')}`;
}

/** `#rrggbb` → [lightness, chroma, hue], or null. */
export function hexToOklch(hex) {
  const rgb = parseHex(hex);
  if (!rgb) return null;
  const [r, g, b] = rgb.map(toLinear);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const lightness = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  const chroma = Math.hypot(a, bb);
  const hue = chroma < 1e-4 ? 0 : ((Math.atan2(bb, a) * 180) / Math.PI + 360) % 360;
  return [lightness, chroma, hue];
}

function luminance(hex) {
  const [r, g, b] = (parseHex(hex) || [0, 0, 0]).map(toLinear);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG contrast ratio of two `#rrggbb` colours. */
export function contrast(first, second) {
  const [a, b] = [luminance(first), luminance(second)];
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

/** True when black reads better than white on this colour. */
export const isLight = (hex) => contrast(hex, '#000000') >= contrast(hex, '#ffffff');

/**
 * `colour` as close to itself as it can stay while reading on every surface: the hue and chroma
 * are kept, the lightness moves away from the first surface (darker on a light one) in steps of
 * 0.01 until the contrast holds everywhere. A colour that already reads is returned unchanged.
 */
export function readableColor(colour, surfaces, minimum = MIN_CONTRAST) {
  const surfacesOk = surfaces.filter((surface) => parseHex(surface));
  const reads = (candidate) => surfacesOk.every((surface) => contrast(candidate, surface) >= minimum);
  const start = hexToOklch(colour);
  if (!start || !surfacesOk.length || reads(colour)) return colour;
  const [lightness, chroma, hue] = start;
  const direction = isLight(surfacesOk[0]) ? -0.01 : 0.01;
  for (let next = lightness + direction; next >= 0 && next <= 1; next += direction) {
    const candidate = oklchToHex(next, chroma, hue);
    if (reads(candidate)) return candidate;
  }
  return direction < 0 ? '#000000' : '#ffffff';
}

/** The tone of colours for these surfaces: light colours on dark ones and the other way round. */
const toneFor = (light) => NAME_TONE[light ? 'light' : 'dark'];

/** One colour of the set at the tone for light or dark surfaces; `null` hue is a neutral grey. */
export function toneColor(hue, light) {
  const { lightness, chroma } = toneFor(light);
  if (hue === null) return oklchToHex(lightness, 0, 0);
  return oklchToHex(lightness, Math.min(chroma, maxChroma(lightness, hue) * CHROMA_SHARE), hue);
}

/** The whole name set for light or dark surfaces. */
export const namePalette = (light) => NAME_HUES.map((hue) => toneColor(hue, light));

/**
 * Colours of badges and platform logos for a theme, by name (`owner`, `twitch`…): the
 * same tone as names, fitted to the surfaces the same way.
 */
export function badgeTints(light, surfaces) {
  const tints = {};
  const tint = (hue) => readableColor(toneColor(hue, light), surfaces);
  for (const [role, hue] of Object.entries(BADGE_HUES)) tints[role] = tint(hue);
  for (const [platform, colour] of Object.entries(BRAND_COLORS)) tints[platform] = readableColor(colour, surfaces, GRAPHIC_CONTRAST);
  return tints;
}

/** Puts badge colours on an element as `--tint-*`; app.css paints the glyphs with them. */
export function setBadgeTints(target, light, surfaces) {
  for (const [name, colour] of Object.entries(badgeTints(light, surfaces))) target.style.setProperty(`--tint-${name}`, colour);
}

/** A steady index into the set for a key such as `twitch:12345`. */
export function nameIndex(key) {
  let hash = 0;
  for (const char of key) hash = (hash * 31 + char.codePointAt(0)) >>> 0;
  return hash % NAME_HUES.length;
}
