// Drawing the chat on the stream screen: shared by the OBS page (/chat-overlay) and the preview in
// the creator's panel, so what the streamer sees while setting it up is exactly what goes on stream.
//
// Each message carries the logo of its platform and the badges it has there, drawn with this
// site's own icons in this site's own role colours (never Twitch's); pictures of other platforms live
// on their servers, which the strict CSP does not let this page load. The look of every platform
// can differ: its own font, accent, name and text colours, its own box. Spacing follows the
// typography skill: the room for outlines and shadows is part of the padding, names never break
// inside, long words break only as the last resort.
import { el, icon } from './common.js';
import { PLATFORM_NAMES, ROLE_GLYPHS, glyph, platePicture, platformLogo, roleTitle } from './badges.js';
import { NOTICE_ICONS, achievementBadge, noticeText, richNodes, emotesWith } from './chat.js';
import { fontFamily } from './fonts.js';
import { paintPlate } from './name-plate.js';
import { NAME_HUES, nameIndex, plateColor, readableColor, toneColor } from './name-colors.js';

export { PLATFORM_NAMES, platformLogo };

const FIT = { cover: 'cover', contain: 'contain', tile: 'auto', stretch: '100% 100%' };
/** How long a message takes to leave, milliseconds; chat-overlay.css uses the same. */
export const LEAVE_MS = 400;

// ---------------------------------------------------------------------------------------------
// Samples: names and words that test the letters (see the typography skill), from every platform.

export const SAMPLES = [
  { platform: 'twitch', author: 'xX_Gamer_Xx', author_id: 's1', badges: ['subscriber'], text: 'Привіт усім! Ґанок, ЇЖАК, Щастя, Йосип' },
  { platform: 'youtube', author: 'Олександра-Анастасія', author_id: 's2', badges: ['member'], is_moderator: true, text: 'AVATAR TATA ГАДЮКА — а звук сьогодні чудовий 👍' },
  { platform: 'syrnykcast', author: 'Тарас', author_id: 's3', name_color: '#7ec8ff', text: 'Хто йде на наступний етер у п’ятницю?' },
  { platform: 'twitch', author: 'ЛисичкаVIP', author_id: 's4', badges: ['vip'], text: '@Тарас я буду! 42 глядачі вже тут' },
  { platform: 'syrnykcast', author: '{{BOT}}', author_id: 'bot', badges: ['bot'], text: 'Дякуємо за підписку! Команди чату: !правила, !гра' },
  { platform: 'youtube', author: 'Kyiv Night Owl', author_id: 's5', badges: ['verified'], text: 'Довге повідомлення, щоб перевірити перенесення рядків: найдовшеслововчатібезпробілівякенемаєкінця і далі звичайний текст.' },
  { platform: 'twitch', author: 'Streamer', author_id: 's6', is_owner: true, text: 'Дякую, що ви тут!', reply: { author: 'xX_Gamer_Xx', excerpt: 'Привіт усім!' } },
  { platform: 'twitch', author: 'Мирослава', author_id: 's7', text: '', notice: { kind: 'subscription', count: 6, amount: '', level: 'рівень 1', detail: '' } },
];

/** A sample message ready to draw, with the bot's real name. */
export function sampleMessage(index, botName) {
  const sample = SAMPLES[index % SAMPLES.length];
  return {
    ...sample,
    id: `sample-${index}-${Math.random().toString(36).slice(2)}`,
    author: sample.author === '{{BOT}}' ? botName : sample.author,
    badges: sample.badges || [],
    sent_at_ms: Date.now(),
    sample: true,
  };
}

// ---------------------------------------------------------------------------------------------
// Which messages go on screen.

/** Whether a chat message belongs on screen with these settings. */
export function shows(settings, message) {
  if (message.hidden || !settings.platforms.includes(message.platform)) return false;
  if (message.notice && !settings.show_notices) return false;
  const badges = message.badges || [];
  if (settings.hide_bot && badges.includes('bot')) return false;
  if (settings.hide_commands && message.text.trimStart().startsWith('!')) return false;
  const name = message.author.toLowerCase();
  const handle = (message.handle || '').toLowerCase();
  return !settings.hidden_names.some((hidden) => {
    const key = hidden.toLowerCase();
    return key === name || (handle && key === handle);
  });
}

// ---------------------------------------------------------------------------------------------
// The look of the whole column, as CSS variables and classes.

const em = (hundredths) => `${hundredths / 100}em`;

function luminance(hex) {
  const [r, g, b] = [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16) / 255)
    .map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** A readable colour on a plate of `hex`. */
const onPlate = (hex) => (luminance(hex) > 0.45 ? '#111111' : '#ffffff');

/** Names on the stream screen are large and bold, so 3:1 against their box is enough (WCAG, large text). */
const NAME_CONTRAST = 3;

/**
 * A name colour that reads on `box`: its hue stays, its lightness moves away from the box
 * (name-colors.js); over the stream itself (no solid box) the outline and the shadow carry it, so
 * the colour stays as chosen.
 */
const readableOn = (color, box) => (box ? readableColor(color, [box], NAME_CONTRAST) : color);

/** The colour under a message's text, when its box is solid enough to matter. */
function boxColor(settings, platform) {
  const { bubble, background } = settings;
  const own = settings.platform_looks[platform]?.bubble_color;
  if (['color', 'gradient'].includes(bubble.fill) && bubble.opacity >= 50) return own || bubble.color;
  if (bubble.fill === 'clear' && ['color', 'gradient'].includes(background.fill) && background.opacity >= 50) return background.color;
  return null;
}

/**
 * Ukrainian line breaks for text on screen (typography skill, §4): a one-letter word stays with
 * the next word, a number with the word after it, and a chat command such as `!правила` is never
 * split after its «!».
 */
export function typeset(text) {
  return text
    .replace(/(^|[\s(«„])([ійвузаоІЙВУЗАО]) +/gu, '$1$2\u00a0')
    .replace(/(\d) +(?=\p{L})/gu, '$1\u00a0')
    .replace(/(^|\s)!(?=[\p{L}\p{N}_])/gu, '$1!\u2060');
}

/** `richNodes` with Ukrainian line breaks in its plain text parts. */
const richTypeset = (text, emotes) => richNodes(text, emotes).map((part) => (typeof part === 'string' ? typeset(part) : part));

/** The CSS background of a surface; `color` replaces its own colour (a platform's box colour). */
function surfaceBackground(surface, color = surface.color) {
  if (surface.fill === 'color') return color;
  if (surface.fill === 'gradient') return `linear-gradient(${surface.angle}deg, ${color}, ${surface.color_to})`;
  if (surface.fill === 'image' && surface.image) {
    const repeat = surface.fit === 'tile' ? 'repeat' : 'no-repeat';
    return `url("/avatars/${surface.image}") center / ${FIT[surface.fit] || 'cover'} ${repeat}`;
  }
  return 'none';
}

function setSurface(node, prefix, surface) {
  const set = (name, value) => node.style.setProperty(`--co-${prefix}-${name}`, value);
  set('bg', surfaceBackground(surface));
  set('opacity', surface.opacity / 100);
  set('radius', `${surface.radius}px`);
  set('border', `${surface.border}px`);
  set('border-color', surface.border_color);
  set('pad', `${surface.padding}px`);
  node.classList.toggle(`co-${prefix}-shadow`, surface.shadow);
  node.classList.toggle(`co-${prefix}-clear`, surface.fill === 'clear' && surface.border === 0);
}

/** Text shadow of the look, or none. */
function textShadow(text) {
  if (text.shadow === 0 && text.shadow_x === 0 && text.shadow_y === 0) return 'none';
  return `${em(text.shadow_x)} ${em(text.shadow_y)} ${em(text.shadow)} ${text.shadow_color}`;
}

/** Whether names need the colours made for light boxes. */
function lightBoxes(settings) {
  const surface = settings.bubble.fill === 'clear' ? settings.background : settings.bubble;
  return surface.fill !== 'clear' && surface.fill !== 'image' && surface.opacity >= 50 && luminance(surface.color) > 0.5;
}

/** Applies the column's look to `root`; the fonts load before the promise settles. */
export async function applyOverlay(root, settings) {
  const set = (name, value) => root.style.setProperty(name, value);
  const { text } = settings;
  const family = await fontFamily(text);
  set('--co-font', family ? `${family}, var(--font)` : 'var(--font)');
  set('--co-size', `${text.size}px`);
  set('--co-line', text.line_height / 100);
  set('--co-weight', text.weight);
  set('--co-name-weight', text.name_weight);
  set('--co-text', text.color);
  set('--co-gap', `${settings.gap}px`);
  set('--co-emote', em(settings.emote_size));
  set('--co-shadow', textShadow(text));
  // The outline is centred on the letter's edge, so it is drawn twice as wide and the fill is
  // painted over its inner half; neighbouring outlines must not merge, so letters move apart by
  // the visible width (typography skill, §2).
  set('--co-stroke', em(text.stroke * 2 / 100));
  set('--co-stroke-color', text.stroke_color);
  set('--co-spacing', em(text.letter_spacing + text.stroke));
  // Room for what is drawn outside the letters: the outline, half the blur and the offset.
  const ink = text.stroke + text.shadow / 2;
  set('--co-ink-x', em(ink + Math.abs(text.shadow_x)));
  set('--co-ink-y', em(ink + Math.abs(text.shadow_y)));
  setSurface(root, 'bubble', settings.bubble);
  setSurface(root, 'back', settings.background);
  root.dataset.newest = settings.newest;
  root.dataset.side = settings.side;
  root.dataset.arrangement = settings.arrangement;
  root.dataset.entrance = settings.entrance;
  root.dataset.mark = settings.platform_mark;
  root.classList.toggle('co-upper-names', text.uppercase_names);
  root.classList.toggle('co-stroked', text.stroke > 0);
  root.classList.toggle('co-light', lightBoxes(settings));
  await Promise.all(Object.entries(settings.platform_looks).map(async ([platform, look]) => {
    const own = await fontFamily(look);
    set(`--co-${platform}-font`, own ? `${own}, var(--co-font)` : 'var(--co-font)');
  }));
}

// ---------------------------------------------------------------------------------------------
// One message.

/**
 * Moves, scales and turns a badge the streamer placed in the badge constructor (В-705). The
 * shift is in hundredths of the capital height, so it follows the text size; `transform` leaves
 * the line where it is. A badge without a placement keeps the aligned place of В-695 untouched.
 */
export function placeMark(node, key, settings) {
  node.dataset.markKey = key;
  const placement = settings.marks?.[key];
  node.classList.toggle('co-placed', Boolean(placement));
  if (!placement) return node;
  node.style.setProperty('--mark-dx', String((placement.dx ?? 0) / 100));
  node.style.setProperty('--mark-dy', String((placement.dy ?? 0) / 100));
  node.style.setProperty('--mark-scale', String((placement.scale ?? 100) / 100));
  node.style.setProperty('--mark-rot', `${placement.rotate ?? 0}deg`);
  return node;
}

function platformMark(platform, settings) {
  if (!['logo', 'plate'].includes(settings.platform_mark)) return null;
  const plate = settings.platform_mark === 'plate';
  return placeMark(el('span', { class: plate ? 'co-logo co-logo-plate' : 'co-logo', title: PLATFORM_NAMES[platform] || platform },
    plate ? platePicture(platform, 'circle') : platformLogo(platform),
    el('span', { class: 'visually-hidden', text: PLATFORM_NAMES[platform] || platform })), 'logo', settings);
}

/** The roles of a message's author, in the order platforms show them. */
function roles(message) {
  const list = [];
  if (message.is_owner) list.push('owner');
  else if (message.is_moderator) list.push('moderator');
  for (const badge of message.badges || []) if (ROLE_GLYPHS[badge] && !list.includes(badge)) list.push(badge);
  // A follower of this site's channel (В-780), when no role says more.
  if (message.follows && !list.length && !message.subscription) list.push('follower');
  return list;
}

function roleBadge(role, platform, settings) {
  // Role badges: one glyph per role from the site's own set (badges.js), on a plate in the role's
  // own colour (name-colors.js), or in the platform's accent from the settings.
  // The artist's badges are plates already (В-780): never a plate on a plate.
  const color = /\.(svg|png)$/.test(ROLE_GLYPHS[role]) ? null : plateColor(role);
  const plate = !color ? null : settings.badge_colors === 'platform' ? color
    : settings.badge_colors === 'accent' ? settings.platform_looks[platform]?.accent || color : null;
  const title = roleTitle(role);
  const badge = el('span', { class: plate ? 'co-badge' : 'co-badge co-badge-plain', title },
    plate ? platePicture(ROLE_GLYPHS[role], 'square') : glyph(ROLE_GLYPHS[role]),
    el('span', { class: 'visually-hidden', text: title }));
  if (plate) {
    badge.style.setProperty('--co-plate', plate);
    badge.style.setProperty('--co-on-plate', onPlate(plate));
  }
  return placeMark(badge, role, settings);
}

function chosenNameColor(message, settings, light) {
  if (settings.bot_color && (message.badges || []).includes('bot')) return settings.bot_color;
  if (settings.name_colors === 'single') return settings.name_color;
  if (settings.name_colors === 'platform') return settings.platform_looks[message.platform]?.name_color || settings.name_color;
  if (message.name_color) return message.name_color;
  return toneColor(NAME_HUES[nameIndex(`${message.platform}:${message.author_id}`)], light);
}

const nameColor = (message, settings, light) => readableOn(chosenNameColor(message, settings, light), boxColor(settings, message.platform));

const clock = new Intl.DateTimeFormat('uk', { hour: '2-digit', minute: '2-digit' });

/** Applies a platform's own look to one message. */
function platformLook(node, platform, settings) {
  const look = settings.platform_looks[platform];
  if (!look) return;
  node.style.setProperty('--co-accent', look.accent);
  node.style.setProperty('--co-message-font', `var(--co-${platform}-font)`);
  if (look.text_color) node.style.setProperty('--co-text', look.text_color);
  if (look.bubble_color && ['color', 'gradient'].includes(settings.bubble.fill)) node.style.setProperty('--co-bubble-bg', surfaceBackground(settings.bubble, look.bubble_color));
}

/** The words of the head: avatar, badges, name — kept on one line, never split. */
function head(message, settings, light) {
  const parts = [];
  if (settings.show_time && Number.isFinite(message.sent_at_ms)) parts.push(el('time', { class: 'co-time', text: clock.format(new Date(message.sent_at_ms)) }));
  const mark = platformMark(message.platform, settings);
  if (mark) parts.push(mark);
  if (settings.show_badges) {
    parts.push(...roles(message).map((role) => roleBadge(role, message.platform, settings)));
    for (const id of message.achievements || []) parts.push(achievementBadge(id));
  }
  if (settings.show_avatars && message.avatar) parts.push(el('img', { class: 'co-avatar', src: `/avatars/${message.avatar}`, alt: '' }));
  const name = el('span', { class: 'co-name', text: message.author.normalize('NFC') });
  if (message.name_font) name.dataset.nameFont = message.name_font;
  // The plate keeps the person's look only where names keep their own colours; its colours are
  // already readable on the plate (В-531…В-534).
  if (message.name_plate && settings.show_name_plates !== false && settings.name_colors === 'person') {
    paintPlate(name, message.author.normalize('NFC'), message.name_plate, { color: message.name_color, style: message.name_style });
  } else {
    name.style.color = nameColor(message, settings, light);
  }
  parts.push(name);
  return el('span', { class: 'co-head' }, ...parts);
}

/** One chat message or channel event, ready to put in the column. */
export function messageNode(message, settings, emotes, light = false) {
  const node = el('div', { class: 'co-msg', id: `co-${message.id}` });
  node.dataset.platform = message.platform;
  node.dataset.author = message.author_id;
  if (message.person_id) node.dataset.person = message.person_id;
  platformLook(node, message.platform, settings);
  const text = (message.text || '').normalize('NFC');
  if (message.notice) {
    node.classList.add('co-notice');
    node.append(el('span', { class: 'co-notice-line' }, icon(NOTICE_ICONS[message.notice.kind] || NOTICE_ICONS.other),
      platformMark(message.platform, settings), el('b', { text: typeset(noticeText({ ...message, author: message.author.normalize('NFC') })) })));
    if (text) node.append(el('span', { class: 'co-text' }, ...richTypeset(text, emotes)));
    return node;
  }
  if (settings.show_replies && message.reply) {
    node.append(el('span', { class: 'co-reply' }, icon('reply-outline'), el('span', { text: `${message.reply.author}: ${message.reply.excerpt}`.normalize('NFC') })));
  }
  const body = message.sticker
    ? el('span', { class: 'co-text' }, el('img', { class: 'co-sticker', src: `/avatars/${message.sticker.hash}`, alt: message.sticker.name }))
    : el('span', { class: 'co-text' }, ...richTypeset(text, emotesWith(emotes, message.own_emotes)));
  // The colon sticks to the name; the space after it is an ordinary one, so the text may start
  // on the next line instead of breaking its first word.
  const colon = settings.arrangement === 'inline' ? [el('span', { class: 'co-colon', text: ':' }), ' '] : [];
  node.append(head(message, settings, light), ...colon, body);
  return node;
}

/** A reward bought with channel points, in the reward's colour. */
export function redemptionNode(redemption, settings) {
  const node = el('div', { class: 'co-msg co-notice co-redemption', id: `co-r-${redemption.id}` });
  node.dataset.platform = 'syrnykcast';
  platformLook(node, 'syrnykcast', settings);
  node.style.setProperty('--co-accent', redemption.color || 'var(--co-accent)');
  node.append(el('span', { class: 'co-notice-line' }, icon('gift-outline'),
    el('b', { text: `${redemption.display_name}: «${redemption.reward_title}»`.normalize('NFC') })));
  if (redemption.input) node.append(el('span', { class: 'co-text', text: typeset(redemption.input.normalize('NFC')) }));
  return node;
}

/** Whether the column should use the name colours made for light boxes. */
export const usesLightNames = lightBoxes;
