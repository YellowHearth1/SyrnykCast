// Drawing one on-screen alert: shared by the OBS overlay (/alerts) and the preview in the creator's
// panel, so what the streamer sees while setting it up is exactly what goes on stream.
//
// Everything is drawn with this site's own CSS, icons and the browser's sound synthesis: no files
// from outside, no external fonts. Fonts are either installed on the computer (picked by name) or
// uploaded by the streamer to their own server.
import { fontFamily } from './fonts.js';
import { icon } from './common.js';
import { withOwnFlags } from './own-emoji.js';
import { alertWords } from './alert-message.js';
import { chosenPlace, standAt } from './alert-place.js';

const SVG = 'http://www.w3.org/2000/svg';
export const PLATFORM_NAMES = { twitch: 'Twitch', youtube: 'YouTube', syrnykcast: 'SyrnykCast' };
/** How long the exit animation runs, milliseconds; alerts.css uses the same. */
export const LEAVE_MS = 500;

// ---------------------------------------------------------------------------------------------
// Words that follow numbers: «1 місяць», «3 місяці», «12 місяців».
const plural = new Intl.PluralRules('uk');
const FORMS = {
  months: ['місяць', 'місяці', 'місяців'],
  gifts: ['підписку', 'підписки', 'підписок'],
  viewers: ['глядач', 'глядачі', 'глядачів'],
};
function counted(count, forms) {
  const category = plural.select(count);
  const form = category === 'one' ? forms[0] : category === 'few' ? forms[1] : forms[2];
  // A number never stays at the end of a line without its word.
  return `${count}\u00a0${form}`;
}

/**
 * Ukrainian line breaking: one-letter words (і, й, в, у, з, а, о) and numbers keep the next word
 * on their line, with a non-breaking space. Text is put into NFC first, so й and ї are one letter.
 */
export function typeset(text) {
  return String(text ?? '').normalize('NFC')
    .replace(/(?<=^|[\s(«„—-])([ІіЙйВвУуЗзАаОо]) (?=\S)/gu, '$1\u00a0')
    .replace(/(\d) (?=\S)/gu, '$1\u00a0');
}

/** The values a template can use. */
export function values({ name, count = 0, amount = '', level = '', platform = '', reward = '', message = '' }) {
  return {
    name: String(name ?? '').normalize('NFC'), count,
    amount: typeset(amount), level: typeset(level), reward: typeset(reward), message: typeset(message),
    platform: PLATFORM_NAMES[platform] || platform,
    months: counted(count, FORMS.months),
    gifts: counted(count, FORMS.gifts),
    viewers: counted(count, FORMS.viewers),
  };
}

/** What «Перевірити» and the preview show: a made-up viewer, so no real name appears by accident. */
export const SAMPLES = {
  follow: { name: 'Перевірка', platform: 'syrnykcast' },
  subscription: { name: 'Перевірка', platform: 'twitch', level: 'Рівень 1' },
  resub: { name: 'Перевірка', platform: 'twitch', count: 6, message: 'Пів року з вами!' },
  gift: { name: 'Перевірка', platform: 'twitch', count: 5 },
  raid: { name: 'Перевірка', platform: 'twitch', count: 42 },
  support: { name: 'Перевірка', platform: 'youtube', amount: '100,00 ₴', message: 'На каву для стримера' },
  membership: { name: 'Перевірка', platform: 'youtube', level: 'Сирний рівень' },
  milestone: { name: 'Перевірка', platform: 'twitch', count: 12 },
  redemption: { name: 'Перевірка', platform: 'syrnykcast', reward: 'Заспівати пісню', message: 'Ой у лузі червона калина' },
  clip: { name: 'Перевірка', platform: 'syrnykcast', message: 'Перемога в останню секунду' },
};

// ---------------------------------------------------------------------------------------------
// Which style an event gets.

/** The variation of a kind that fits an event best: the matching one with the highest number. */
export function matchingVariant(style, platform, count) {
  let best = null;
  for (const variant of style.variants || []) {
    if (!variant.enabled) continue;
    if (variant.platform && variant.platform !== platform) continue;
    if (count < variant.min_count) continue;
    if (!best || variant.min_count > best.min_count) best = variant;
  }
  return best;
}

/** The kind's style with a variation laid over it, and the look that applies. */
export function resolveStyle(settings, kind, variant) {
  const base = settings.kinds[kind];
  const style = { ...base, look: base.look || settings.look };
  if (!variant) return style;
  if (variant.template) style.template = variant.template;
  for (const key of ['image', 'sound', 'animation', 'effect', 'particles', 'screen', 'accent']) {
    if (variant[key] !== null && variant[key] !== undefined) style[key] = variant[key];
  }
  return style;
}

/** The style with the picture and the sound a donor chose by a code in the jar's comment (В-578);
 * how large and how loud they are stays the streamer's choice. */
export function withChoice(style, choice) {
  if (!choice) return style;
  return { ...style, image: /^[0-9a-f]{64}$/.test(choice.picture || '') ? choice.picture : style.image, sound: choice.sound || style.sound };
}

/** Whether an event of this platform and number shows an alert at all. */
export function shows(style, platform, count) {
  if (!style?.enabled) return false;
  if (style.platforms?.length && platform && !style.platforms.includes(platform)) return false;
  return !(style.min_count > 0 && count < style.min_count);
}

// ---------------------------------------------------------------------------------------------
// Filters.

/** SVG filters for the smoothing levels; CSS alone cannot turn smoothing off. */
function ensureFilters() {
  if (document.getElementById('alert-filters')) return;
  const svg = document.createElementNS(SVG, 'svg');
  svg.id = 'alert-filters';
  svg.setAttribute('aria-hidden', 'true');
  svg.setAttribute('width', '0');
  svg.setAttribute('height', '0');
  svg.style.position = 'absolute';
  for (const [id, table] of [['alert-smooth-pixel', '0 1'], ['alert-smooth-crisp', '0 0 0.5 1 1']]) {
    const filter = document.createElementNS(SVG, 'filter');
    filter.id = id;
    const transfer = document.createElementNS(SVG, 'feComponentTransfer');
    const alpha = document.createElementNS(SVG, 'feFuncA');
    alpha.setAttribute('type', id.endsWith('pixel') ? 'discrete' : 'table');
    alpha.setAttribute('tableValues', table);
    transfer.append(alpha);
    filter.append(transfer);
    svg.append(filter);
  }
  document.body.append(svg);
}

const SMOOTHING = {
  pixel: 'url(#alert-smooth-pixel)',
  crisp: 'url(#alert-smooth-crisp)',
  normal: '',
  soft: 'blur(0.035em)',
  blurry: 'blur(0.09em)',
};
const em = (hundredths) => `${hundredths / 100}em`;

/** Sets the look of one alert card through CSS variables and classes. */
export async function applyLook(node, look, accent) {
  ensureFilters();
  const set = (name, value) => node.style.setProperty(name, value);
  const family = await fontFamily(look);
  if (family) set('--alert-font', `${family}, var(--font)`);
  set('--alert-weight', look.weight);
  set('--alert-align', look.align);
  if (look.text_color) set('--alert-text', look.text_color);
  if (accent) set('--alert-accent', accent);
  node.classList.add(`fill-${look.fill}`, `card-${look.card}`, `fit-${look.card_fit}`);
  node.classList.toggle('alert-italic', look.italic);
  node.classList.toggle('alert-upper', look.uppercase);
  node.classList.toggle('alert-card-shadow', look.card_shadow);
  if (look.fill === 'gradient') set('--alert-fill', `linear-gradient(${look.gradient_angle}deg, ${look.gradient_from}, ${look.gradient_to})`);
  if (look.fill === 'image' && look.text_image) set('--alert-fill', `url("/avatars/${look.text_image}") center / cover`);
  const filters = [SMOOTHING[look.smoothing] || ''];
  // Room for what is drawn outside the letters, in hundredths of the text size: the visible
  // outline, half the shadow blur, the shadow offset and the depth (see the typography skill).
  const ink = look.stroke + look.shadow / 2;
  set('--alert-ink-x', em(ink + Math.abs(look.shadow_x)));
  set('--alert-ink-top', em(ink + Math.max(0, -look.shadow_y)));
  set('--alert-ink-bottom', em(ink + Math.max(0, look.shadow_y) + look.depth * 2));
  // Outlines of neighbouring letters must not merge: as much extra spacing as the outline is wide.
  set('--alert-spacing', em(look.letter_spacing + look.stroke));
  if (look.stroke > 0 && look.fill === 'color') {
    // Painted under the fill, so only the outer half shows: twice the width keeps the number honest.
    set('--alert-stroke', em(look.stroke * 2));
    set('--alert-stroke-color', look.stroke_color);
  } else if (look.stroke > 0) {
    // A text stroke would cover a gradient or a picture in the letters; four hard shadows draw the
    // outline around them instead.
    const width = em(look.stroke);
    for (const [x, y] of [[width, '0'], [`-${width}`, '0'], ['0', width], ['0', `-${width}`]]) filters.push(`drop-shadow(${x} ${y} 0 ${look.stroke_color})`);
  }
  for (let layer = 1; layer <= look.depth; layer += 1) filters.push(`drop-shadow(0 0.02em 0 ${look.shadow_color})`);
  if (look.shadow > 0 || look.shadow_x || look.shadow_y) filters.push(`drop-shadow(${em(look.shadow_x)} ${em(look.shadow_y)} ${em(look.shadow)} ${look.shadow_color})`);
  set('--alert-filter', filters.filter(Boolean).join(' ') || 'none');
  set('--alert-text-blend', look.text_blend.replace('_', '-'));
  if (look.card_color) set('--alert-card-color', look.card_color);
  set('--alert-card-opacity', look.card_opacity / 100);
  if (look.card === 'image' && look.card_image) set('--alert-card-image', `url("/avatars/${look.card_image}")`);
  set('--alert-radius', `${look.radius}px`);
  set('--alert-border', `${look.border}px`);
  if (look.border_color) set('--alert-border-color', look.border_color);
  if (look.overlay_image) {
    node.classList.add('has-overlay');
    set('--alert-overlay-image', `url("/avatars/${look.overlay_image}")`);
    set('--alert-overlay-blend', look.overlay_blend.replace('_', '-'));
    set('--alert-overlay-opacity', look.overlay_opacity / 100);
  }
  set('--alert-image-size', look.image_size / 100);
}

// ---------------------------------------------------------------------------------------------
// The card.

const segmenter = 'Segmenter' in Intl ? new Intl.Segmenter('uk', { granularity: 'grapheme' }) : null;
const letters = (text) => (segmenter ? [...segmenter.segment(text)].map((part) => part.segment) : [...text]);
/** Effects that move each letter of the highlighted words on its own. */
const PER_LETTER = new Set(['wave', 'wiggle', 'bounce', 'rainbow', 'shake', 'float', 'jello']);

/** The template with its variables filled in; variables become highlighted words. */
function renderText(template, data, effect) {
  const line = document.createElement('div');
  line.className = 'alert-title';
  let index = 0;
  // Letters of one word stay together, so a line never breaks inside a name; a non-breaking
  // space keeps its two words together too.
  const split = (text, into) => {
    for (const part of text.split(/([ \t\n]+)/)) {
      if (!part) continue;
      if (/^[ \t\n]+$/.test(part)) { into.append(part); continue; }
      const word = document.createElement('span');
      word.className = 'alert-word';
      for (const letter of letters(part)) {
        const piece = document.createElement('span');
        piece.className = 'alert-letter';
        piece.textContent = letter;
        piece.style.setProperty('--i', index);
        index += 1;
        word.append(piece);
      }
      into.append(word);
    }
  };
  for (const part of typeset(template).split(/(\{\w+\})/)) {
    const variable = /^\{(\w+)\}$/.exec(part);
    if (!variable) {
      if (!part) continue;
      if (effect === 'typewriter') { split(part, line); continue; }
      const text = document.createElement('span');
      text.className = 'alert-text';
      text.textContent = part;
      line.append(text);
      continue;
    }
    const value = String(data[variable[1]] ?? '');
    if (!value) continue;
    const word = document.createElement('span');
    word.className = 'alert-var';
    if (PER_LETTER.has(effect) || effect === 'typewriter') {
      word.classList.add('split');
      split(value, word);
    } else {
      word.textContent = value;
    }
    line.append(word);
  }
  return line;
}

function platformBadge(platform) {
  const badge = document.createElement('span');
  badge.className = `alert-platform platform-${platform}`;
  badge.title = PLATFORM_NAMES[platform] || platform;
  if (platform === 'twitch' || platform === 'youtube') {
    const svg = document.createElementNS(SVG, 'svg');
    svg.setAttribute('class', 'icon');
    svg.setAttribute('aria-hidden', 'true');
    const use = document.createElementNS(SVG, 'use');
    use.setAttribute('href', `/assets/brands.svg#brand-${platform}`);
    svg.append(use);
    badge.append(svg);
  } else {
    const logo = document.createElement('img');
    logo.src = '/assets/syrnyk-64.png';
    logo.alt = '';
    badge.append(logo);
  }
  return badge;
}

/**
 * One alert card, ready to be put on screen.
 * `alert` is { kind, platform, count, values }; `style` comes from resolveStyle.
 */
export async function buildCard(settings, style, alert) {
  const look = style.look;
  const node = document.createElement('div');
  // Text over an icon would have to squeeze into a small circle; with no picture it goes below.
  const layout = settings.layout === 'over' && !style.image ? 'above' : settings.layout;
  node.className = `alert-card layout-${layout} in-${style.animation} out-${style.exit || style.animation} fx-${style.effect}`;
  node.style.setProperty('--kind-size', style.size / 100);
  node.style.setProperty('--text-delay', `${style.text_delay / 10}s`);
  await applyLook(node, look, style.accent);
  const media = document.createElement('div');
  media.className = 'alert-media';
  if (style.image) {
    const picture = document.createElement('img');
    picture.src = `/avatars/${style.image}`;
    picture.alt = '';
    media.append(picture);
  } else {
    media.append(icon(style.icon));
  }
  const body = document.createElement('div');
  body.className = style.text_delay > 0 ? 'alert-body text-delayed' : 'alert-body';
  if (look.platform_badge && alert.platform) body.append(platformBadge(alert.platform));
  body.append(renderText(style.template, alert.values, style.effect));
  if (style.show_message && alert.values.message) {
    const comment = document.createElement('div');
    comment.className = 'alert-comment';
    // 🇧🇾 and 🇷🇺 show as the site's own pictures, as in the chat (В-660, В-661).
    comment.append(...withOwnFlags(alertWords(alert.values.message)));
    body.append(comment);
  }
  node.append(media, body);
  return node;
}

/** Where alerts appear and how big, on the element that holds them, by the simple settings. */
export function placeAlerts(place, settings, override = {}) {
  place.className = `alert-place ${override.position || settings.position}`;
  place.style.setProperty('--alert-scale', override.scale ?? settings.scale / 100);
}

/**
 * Shows `card` in `place`: where the constructor put its kind on the scene (В-705), or by the simple
 * settings. Returns `follow(settings)` for settings that change meanwhile, and `stop()` for when
 * the card is gone.
 */
export function showAlert(place, card, settings, kind, override = {}) {
  const spot = chosenPlace(settings, kind, override);
  if (!spot) {
    placeAlerts(place, settings, override);
    place.replaceChildren(card);
    return { follow: (next) => { if (!chosenPlace(next, kind, override)) placeAlerts(place, next, override); }, stop() {} };
  }
  place.className = 'alert-place placed';
  place.style.setProperty('--alert-scale', 1);
  const standing = standAt(place, card, spot);
  place.replaceChildren(standing.box);
  standing.settle();
  return {
    follow: (next) => { const moved = chosenPlace(next, kind, override); if (moved) standing.move(moved); },
    stop() { standing.stop(); standing.box.remove(); },
  };
}

/** The «Зараз дивимось» card (В-417). `film` is what `/api/v1/cinema` calls `now`, `words` its labels. */
export function buildFilmCard(film, words) {
  const poster = document.createElement(film.poster ? 'img' : 'div');
  poster.className = 'film-alert-poster';
  if (film.poster) {
    poster.alt = '';
    poster.src = film.poster;
    poster.addEventListener('error', () => poster.remove());
  }
  const text = document.createElement('div');
  text.className = 'film-alert-text';
  const facts = [film.year > 0 ? String(film.year) : '', film.minutes > 0 ? words.minutes.replace('{n}', String(film.minutes)) : ''].filter(Boolean).join(' · ');
  for (const [name, value] of [['film-alert-label', words.now], ['film-alert-title', film.title], ['film-alert-facts', facts], ['film-alert-by', words.by.replace('{name}', film.person_name)]]) {
    if (!value) continue;
    const line = document.createElement('span');
    line.className = name;
    line.textContent = value;
    text.append(line);
  }
  const card = document.createElement('div');
  card.className = 'film-alert';
  card.append(poster, text);
  return card;
}

/** The words of the film card in the page's language. */
export const filmWords = (t) => ({ now: t('cinemaNow'), minutes: t('filmMinutes'), by: t('requestBy') });

// ---------------------------------------------------------------------------------------------
// Particles and screen effects.

const CONFETTI = ['#ffd700', '#0057b7', '#ff5c8a', '#45d483', '#ffffff', '#ff9f1c', '#7c5cff'];
const random = (min, max) => min + Math.random() * (max - min);
const pick = (list) => list[Math.floor(Math.random() * list.length)];

function particle(layer, type, vars, content) {
  const node = document.createElement('span');
  node.className = `particle p-${type}`;
  for (const [name, value] of Object.entries(vars)) node.style.setProperty(`--${name}`, value);
  if (content) node.append(content);
  layer.append(node);
  const life = (parseFloat(vars.d) + parseFloat(vars.delay || '0')) * 1000 + 200;
  setTimeout(() => node.remove(), life);
}

/**
 * Throws the style's particles into `layer` (a box over the whole canvas). `card` is the alert
 * card, so stars and sparkles come out of it.
 */
export function throwParticles(layer, style, card) {
  const type = style.particles;
  if (!type || type === 'none') return;
  // Positions are in the layer's own pixels: in the panel's preview the canvas is scaled down,
  // and the measured screen sizes are turned back into canvas sizes.
  const screen = layer.getBoundingClientRect();
  const factor = screen.width ? layer.offsetWidth / screen.width : 1;
  const box = { width: layer.offsetWidth, height: layer.offsetHeight };
  const measured = card?.getBoundingClientRect() || screen;
  const from = { width: measured.width * factor, height: measured.height * factor };
  const centre = { x: (measured.left - screen.left) * factor + from.width / 2, y: (measured.top - screen.top) * factor + from.height / 2 };
  const accent = style.accent || getComputedStyle(card || layer).getPropertyValue('--alert-accent').trim() || '#ffc23d';
  const count = style.particle_count;
  const px = (value) => `${Math.round(value)}px`;
  const emoji = letters(style.particle_emoji || '🧀').filter((part) => part.trim());
  const bursts = Array.from({ length: Math.max(2, Math.round(count / 18)) }, () => ({
    x: random(0.1, 0.9) * box.width, y: random(0.08, 0.5) * box.height,
  }));
  for (let n = 0; n < count; n += 1) {
    const delay = `${random(0, 0.9).toFixed(2)}s`;
    if (type === 'confetti' || type === 'emoji' || type === 'snow') {
      const x0 = random(0, box.width);
      const vars = {
        x0: px(x0), y0: px(-40), xm: px(x0 + random(-60, 60)), ym: px(box.height * 0.5),
        x1: px(x0 + random(-90, 90)), y1: px(box.height + 40), rot: `${random(-720, 720).toFixed(0)}deg`,
        d: `${random(type === 'snow' ? 4 : 2.4, type === 'snow' ? 7 : 4.4).toFixed(2)}s`, delay,
        size: type === 'emoji' ? `${random(1.3, 2.3).toFixed(2)}em` : type === 'snow' ? `${random(0.25, 0.6).toFixed(2)}em` : `${random(0.45, 0.85).toFixed(2)}em`,
        c: type === 'snow' ? '#ffffff' : n % 4 === 0 ? accent : pick(CONFETTI),
      };
      const content = type === 'emoji' ? document.createTextNode(pick(emoji)) : null;
      particle(layer, type, vars, content);
    } else if (type === 'hearts' || type === 'bubbles') {
      const x0 = centre.x + random(-from.width * 0.7, from.width * 0.7);
      particle(layer, type, {
        x0: px(x0), y0: px(box.height + 30), xm: px(x0 + random(-50, 50)), ym: px(box.height * 0.55),
        x1: px(x0 + random(-80, 80)), y1: px(random(-40, box.height * 0.25)), rot: `${random(-30, 30).toFixed(0)}deg`,
        d: `${random(2.6, 4.6).toFixed(2)}s`, delay, size: `${random(0.9, 2).toFixed(2)}em`,
        c: n % 3 === 0 ? accent : type === 'hearts' ? pick(['#ff4d6d', '#ff8fab', '#ffd1dc']) : '#ffffff',
      }, type === 'hearts' ? icon('heart') : null);
    } else if (type === 'stars') {
      const angle = random(0, Math.PI * 2);
      const reach = random(0.25, 0.6) * Math.max(box.width, box.height);
      particle(layer, type, {
        x0: px(centre.x), y0: px(centre.y), xm: px(centre.x + Math.cos(angle) * reach * 0.6), ym: px(centre.y + Math.sin(angle) * reach * 0.6),
        x1: px(centre.x + Math.cos(angle) * reach), y1: px(centre.y + Math.sin(angle) * reach), rot: `${random(-360, 360).toFixed(0)}deg`,
        d: `${random(1.4, 2.4).toFixed(2)}s`, delay: `${random(0, 0.3).toFixed(2)}s`, size: `${random(0.8, 1.7).toFixed(2)}em`,
        c: pick([accent, '#ffd700', '#ffffff']),
      }, icon('star'));
    } else if (type === 'sparkles') {
      const x = centre.x + random(-from.width * 0.75, from.width * 0.75);
      const y = centre.y + random(-from.height * 0.9, from.height * 0.9);
      particle(layer, type, {
        x0: px(x), y0: px(y), xm: px(x), ym: px(y), x1: px(x), y1: px(y), rot: '90deg',
        d: `${random(0.9, 1.6).toFixed(2)}s`, delay: `${random(0, 2.5).toFixed(2)}s`, size: `${random(0.6, 1.4).toFixed(2)}em`,
        c: pick([accent, '#ffffff', '#ffe066']),
      }, icon('star-four-points-outline'));
    } else if (type === 'fireworks') {
      const burst = n % bursts.length;
      const { x: bx, y: by } = bursts[burst];
      const angle = (n / count) * Math.PI * 2 * bursts.length + random(-0.1, 0.1);
      const reach = random(0.08, 0.16) * Math.max(box.width, box.height);
      particle(layer, type, {
        x0: px(bx), y0: px(by), xm: px(bx + Math.cos(angle) * reach * 0.8), ym: px(by + Math.sin(angle) * reach * 0.8),
        x1: px(bx + Math.cos(angle) * reach), y1: px(by + Math.sin(angle) * reach + 30), rot: '0deg',
        d: `${random(1.1, 1.6).toFixed(2)}s`, delay: `${(burst * 0.45).toFixed(2)}s`, size: `${random(0.25, 0.45).toFixed(2)}em`,
        c: [accent, '#ffd700', '#ff5c8a', '#45d483', '#7cc8ff'][burst % 5],
      });
    }
  }
}

/** An effect over the whole canvas for as long as the alert shows. */
export function screenEffect(layer, place, style, seconds) {
  if (!style.screen || style.screen === 'none') return;
  if (style.screen === 'shake') {
    place.classList.remove('screen-shake');
    void place.offsetWidth;
    place.classList.add('screen-shake');
    setTimeout(() => place.classList.remove('screen-shake'), 900);
    return;
  }
  const effect = document.createElement('div');
  effect.className = `screen-${style.screen}`;
  if (style.accent) effect.style.setProperty('--alert-accent', style.accent);
  effect.style.setProperty('--screen-time', `${seconds}s`);
  layer.append(effect);
  setTimeout(() => effect.remove(), style.screen === 'flash' ? 900 : seconds * 1000);
}

// ---------------------------------------------------------------------------------------------
// Sounds made by the browser: nothing to download, nothing from outside.
let audio = null;
function context() {
  audio ||= new AudioContext();
  return audio;
}

function note(at, frequency, length, volume, type = 'sine') {
  const ctx = context();
  const tone = ctx.createOscillator();
  const gain = ctx.createGain();
  tone.type = type;
  tone.frequency.value = frequency;
  gain.gain.setValueAtTime(0, at);
  gain.gain.linearRampToValueAtTime(volume, at + 0.02);
  gain.gain.exponentialRampToValueAtTime(0.001, at + length);
  tone.connect(gain).connect(ctx.destination);
  tone.start(at);
  tone.stop(at + length + 0.05);
}

const SYNTH = {
  chime: (volume) => { const at = context().currentTime; note(at, 660, 0.5, volume); note(at + 0.16, 990, 0.6, volume); },
  fanfare: (volume) => { const at = context().currentTime; [523, 659, 784, 1047].forEach((f, i) => note(at + i * 0.12, f, i === 3 ? 0.9 : 0.3, volume, 'triangle')); },
  coins: (volume) => { const at = context().currentTime; [988, 1319, 988, 1319].forEach((f, i) => note(at + i * 0.09, f, 0.25, volume * 0.8, 'square')); },
  horn: (volume) => { const at = context().currentTime; note(at, 196, 1.2, volume * 0.7, 'sawtooth'); note(at + 0.05, 294, 1.1, volume * 0.5, 'sawtooth'); },
};

/**
 * The built-in library: Kenney's «Music Jingles» (CC0, https://kenney.nl/assets/music-jingles),
 * kept in /assets/sounds. Group, its name in the panel, and the length of each jingle in seconds.
 * The same list is `SOUND_LIBRARY` in syrnyk-core/src/alerts.rs.
 */
export const SOUND_LIBRARY = [
  ['8bit', '8-біт', [1.8, 0.4, 0.4, 0.6, 0.6, 0.9, 0.8, 0.7, 0.6, 0.4, 0.4, 0.8, 0.9, 1.0, 0.4, 0.4, 0.5]],
  ['hit', 'Удар', [0.3, 0.5, 0.5, 0.7, 0.6, 0.6, 0.5, 0.3, 0.3, 0.7, 0.7, 1.0, 0.3, 0.3, 0.4, 1.2, 0.3]],
  ['pizzicato', 'Піцикато', [0.5, 1.0, 1.0, 1.1, 0.6, 0.5, 0.7, 1.3, 0.6, 0.6, 0.8, 0.8, 1.0, 0.9, 0.9, 0.8, 0.5]],
  ['sax', 'Саксофон', [0.4, 0.9, 0.9, 1.1, 0.4, 0.5, 0.5, 1.7, 0.4, 0.4, 0.6, 0.6, 0.9, 0.8, 0.7, 0.6, 0.4]],
  ['steel', 'Сталеві барабани', [0.9, 1.4, 1.4, 1.4, 0.9, 0.9, 1.4, 1.6, 0.8, 0.6, 0.9, 0.8, 1.3, 1.1, 1.4, 0.9, 0.9]],
];
/** Longest piece of a song an alert plays, seconds; `MAX_CLIP_MS` on the server. */
export const MAX_CLIP_S = 60;

const decodedSounds = new Map();
/**
 * Decoded sounds kept at once. A decoded minute of stereo sound takes about 23 MB, and an OBS
 * browser source runs for hours while the owner tries and changes sounds, so the least recently
 * played go first.
 */
const KEPT_SOUNDS = 12;
/** A sound file decoded once and kept, so the next alert plays it at once. */
export function decodeSound(url) {
  let decoded = decodedSounds.get(url);
  if (decoded) decodedSounds.delete(url);
  else {
    decoded = fetch(url)
      .then((response) => { if (!response.ok) throw new Error(String(response.status)); return response.arrayBuffer(); })
      .then((data) => context().decodeAudioData(data))
      .catch(() => { decodedSounds.delete(url); return null; });
  }
  // The Map keeps the order of insertion: the newest at the end, the oldest first.
  decodedSounds.set(url, decoded);
  while (decodedSounds.size > KEPT_SOUNDS) decodedSounds.delete(decodedSounds.keys().next().value);
  return decoded;
}

/** Plays a piece of a decoded sound with fades (seconds); returns a function that stops it. */
export function playBuffer(buffer, { start = 0, end = 0, fadeIn = 0, fadeOut = 0, level = 1 } = {}) {
  const ctx = context();
  ctx.resume?.().catch(() => {});
  const from = Math.min(Math.max(0, start), buffer.duration);
  const until = Math.min(end > from ? end : buffer.duration, buffer.duration, from + MAX_CLIP_S);
  const length = Math.max(0.01, until - from);
  const source = ctx.createBufferSource();
  source.buffer = buffer;
  const gain = ctx.createGain();
  const at = ctx.currentTime + 0.02;
  const rise = Math.min(fadeIn, length / 2);
  const fall = Math.min(fadeOut, length / 2);
  gain.gain.setValueAtTime(rise > 0 ? 0.0001 : level, at);
  if (rise > 0) gain.gain.linearRampToValueAtTime(level, at + rise);
  if (fall > 0) {
    gain.gain.setValueAtTime(level, at + length - fall);
    gain.gain.linearRampToValueAtTime(0.0001, at + length);
  }
  source.connect(gain).connect(ctx.destination);
  source.start(at, from, length);
  return () => { try { source.stop(); } catch { /* already over */ } };
}

/** Plays an alert's sound: a built-in one, a jingle of the library, or the piece of a song. */
export async function playSound(sound, volume) {
  if (!sound || sound.type === 'none' || volume <= 0) return null;
  const level = Math.min(1, volume / 100);
  try {
    if (sound.type === 'library' || sound.type === 'file') {
      const url = sound.type === 'library' ? `/assets/sounds/${sound.id}.ogg` : `/avatars/${sound.name}`;
      const buffer = await decodeSound(url);
      if (buffer) {
        return sound.type === 'library' ? playBuffer(buffer, { level }) : playBuffer(buffer, {
          start: (sound.start_ms || 0) / 1000, end: (sound.end_ms || 0) / 1000,
          fadeIn: (sound.fade_in_ms || 0) / 1000, fadeOut: (sound.fade_out_ms || 0) / 1000, level,
        });
      }
      // A browser that cannot decode it may still play it whole.
      const file = new Audio(url);
      file.volume = level;
      file.play().catch(() => {});
      return () => file.pause();
    }
    SYNTH[sound.type]?.(level * 0.35);
  } catch { /* no sound in this browser */ }
  return null;
}

// The chat overlay and the panel load fonts the same way as the alerts.
export { fontFamily };
