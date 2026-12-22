// The emoji here are what the wall flies across the stream, not interface icons. avoid-ai-design-ignore-file: I2, I3
// Emote wall for OBS: emoji written in chat on any platform fly across a transparent page, and
// channel events (subscriptions, raids, gifts, follows, rewards) set off a burst of them.
// Everything is set in the page address, for example
//   /emotes?style=rise&size=96&max=80
// style: mix, rise, fall, bounce, zoom; size: 24–256 px; max: emoji on screen at once;
// per: emoji taken from one message; life: seconds; events=0 turns bursts off; emoji=0 leaves
// out ordinary emoji and keeps the site's own; demo=1 shows test emoji without a chat.

import { ownEmojiById, ownEmojiForFlag, ownEmojiSrc } from './own-emoji.js';

const params = new URLSearchParams(location.search);
const number = (name, fallback, min, max) => {
  const value = Number(params.get(name));
  return Number.isFinite(value) && params.has(name) ? Math.min(max, Math.max(min, value)) : fallback;
};
const STYLES = ['rise', 'fall', 'bounce', 'zoom'];
const settings = {
  style: [...STYLES, 'mix'].includes(params.get('style')) ? params.get('style') : 'mix',
  size: number('size', 72, 24, 256),
  max: number('max', 60, 1, 300),
  per: number('per', 6, 1, 30),
  life: number('life', 6, 2, 30) * 1000,
  burst: number('burst', 40, 5, 150),
  events: params.get('events') !== '0',
  emoji: params.get('emoji') !== '0',
  demo: params.get('demo') === '1',
};
/** The same emoji this many times within COMBO_MS makes one big one. */
const COMBO_COUNT = 3;
const COMBO_MS = 2500;
const MAX_RECONNECT_MS = 15000;
/** Shown when a burst has nothing of its own to throw. */
const FALLBACK = ['🎉', '✨', '💛', '💙', '🧀'];
const BURST_KINDS = new Set(['subscription', 'gift', 'raid', 'follow', 'support', 'membership', 'milestone']);

const wall = document.getElementById('wall');
const emotes = new Map();
const recent = new Map();
const segmenter = new Intl.Segmenter(undefined, { granularity: 'grapheme' });
// Pictographs, and flags such as 🇺🇦, which are a pair of regional indicator letters.
const pictographic = /\p{Extended_Pictographic}|\p{Regional_Indicator}{2}/u;
let active = 0;

async function loadEmotes() {
  try {
    const response = await fetch('/api/v1/emotes', { credentials: 'omit' });
    const { emotes: list, kept_for_subscribers: kept } = await response.json();
    emotes.clear();
    // Kept for subscribers (В-745): only the channel emoji a message carries fly.
    if (!kept) for (const emote of list) emotes.set(emote.name, emote);
  } catch { /* the wall still shows ordinary emoji */ }
}

/** Site emoji written as `:name:` and ordinary emoji, in the order they appear; `own` are the
 * emoji the message carries (the author's packs, or the channel's while kept for subscribers). */
function pick(text, own = []) {
  const carried = new Map((own || []).map((emote) => [emote.name, emote]));
  const found = [];
  let cursor = 0;
  const plain = (part) => {
    if (!settings.emoji) return;
    for (const { segment } of segmenter.segment(part)) {
      // 🇧🇾 and 🇷🇺 fly as the site's own pictures, not as the fonts' regime flags (В-660, В-661).
      const drawn = ownEmojiForFlag(segment);
      if (drawn) found.push({ image: ownEmojiSrc(drawn), key: drawn.id });
      else if (pictographic.test(segment)) found.push({ text: segment });
    }
  };
  for (const match of text.matchAll(/:([\p{L}\p{N}_]{2,32}):/gu)) {
    const drawn = ownEmojiById(match[1]);
    const emote = drawn ? null : emotes.get(match[1]) || carried.get(match[1]);
    if (!emote && !drawn) continue;
    plain(text.slice(cursor, match.index));
    found.push(emote ? { image: `/avatars/${emote.hash}`, key: match[1] } : { image: ownEmojiSrc(drawn), key: drawn.id });
    cursor = match.index + match[0].length;
  }
  plain(text.slice(cursor));
  return found;
}

function face(item, size) {
  const node = document.createElement('div');
  node.className = 'flyer';
  node.style.setProperty('--size', `${size}px`);
  node.style.width = `${size}px`;
  node.style.height = `${size}px`;
  if (item.image) {
    const img = document.createElement('img');
    img.src = item.image;
    img.alt = '';
    node.append(img);
  } else {
    const span = document.createElement('span');
    span.textContent = item.text;
    node.append(span);
  }
  return node;
}

const random = (min, max) => min + Math.random() * (max - min);
const at = (x, y, extra = '') => `translate(${x}px, ${y}px) ${extra}`;

/** Keyframes for one flight; the screen size is read each time so a resized source still works. */
function path(style, size, life) {
  const width = innerWidth;
  const height = innerHeight;
  if (style === 'rise' || style === 'fall') {
    const x = random(0, width - size);
    const sway = random(20, 70);
    const turns = random(1, 2.5);
    const frames = [];
    for (let step = 0; step <= 20; step += 1) {
      const share = step / 20;
      const y = style === 'rise' ? height + size - share * (height + 2 * size) : -size + share * (height + 2 * size);
      frames.push({ transform: at(x + Math.sin(share * Math.PI * 2 * turns) * sway, y), opacity: share > 0.85 ? (1 - share) / 0.15 : 1, offset: share });
    }
    return frames;
  }
  if (style === 'zoom') {
    const x = random(0, width - size);
    const y = random(0, height - size);
    const spin = random(-30, 30);
    return [
      { transform: at(x, y, 'scale(0) rotate(0deg)'), opacity: 0 },
      { transform: at(x, y, `scale(1.25) rotate(${spin / 2}deg)`), opacity: 1, offset: 0.2 },
      { transform: at(x, y, `scale(1) rotate(${spin}deg)`), opacity: 1, offset: 0.8 },
      { transform: at(x, y, `scale(0) rotate(${spin * 2}deg)`), opacity: 0 },
    ];
  }
  // Bounce: a straight line that turns at the edges, worked out ahead as keyframes.
  let x = random(0, width - size);
  let y = random(0, height - size);
  let dx = random(-1, 1) * width * 0.6;
  let dy = random(-1, 1) * height * 0.6;
  const frames = [];
  const steps = 60;
  const seconds = life / 1000 / steps;
  for (let step = 0; step <= steps; step += 1) {
    const share = step / steps;
    frames.push({ transform: at(x, y), opacity: share > 0.9 ? (1 - share) / 0.1 : 1, offset: share });
    x += dx * seconds;
    y += dy * seconds;
    if (x < 0 || x > width - size) { dx = -dx; x = Math.min(Math.max(x, 0), width - size); }
    if (y < 0 || y > height - size) { dy = -dy; y = Math.min(Math.max(y, 0), height - size); }
  }
  return frames;
}

/** Thrown out of one point with a little gravity, for channel events. */
function burstPath(originX, originY, size, life) {
  const angle = random(0, Math.PI * 2);
  const speed = random(0.35, 1) * Math.max(innerWidth, innerHeight);
  let x = originX;
  let y = originY;
  let dx = Math.cos(angle) * speed;
  let dy = Math.sin(angle) * speed - speed * 0.4;
  const gravity = speed * 0.9;
  const frames = [];
  const steps = 30;
  const seconds = life / 1000 / steps;
  const spin = random(-360, 360);
  for (let step = 0; step <= steps; step += 1) {
    const share = step / steps;
    frames.push({ transform: at(x, y, `rotate(${spin * share}deg)`), opacity: share > 0.7 ? (1 - share) / 0.3 : 1, offset: share });
    x += dx * seconds;
    y += dy * seconds;
    dy += gravity * seconds;
  }
  return frames;
}

function launch(item, { style, size = settings.size, life = settings.life, frames } = {}) {
  if (active >= settings.max) return;
  const chosen = style || (settings.style === 'mix' ? STYLES[Math.floor(Math.random() * STYLES.length)] : settings.style);
  const node = face(item, size);
  wall.append(node);
  active += 1;
  const flight = node.animate(frames || path(chosen, size, life), { duration: life, easing: chosen === 'zoom' ? 'ease-in-out' : 'linear', fill: 'forwards' });
  flight.onfinish = () => { node.remove(); active -= 1; };
}

/** Repeated emoji within a short time become one big one, like a crowd cheering together. */
function countCombo(item) {
  const key = item.key || item.text;
  const now = Date.now();
  const times = (recent.get(key) || []).filter((time) => now - time < COMBO_MS);
  times.push(now);
  recent.set(key, times);
  if (times.length >= COMBO_COUNT) {
    recent.delete(key);
    launch(item, { style: 'zoom', size: Math.min(settings.size * 3, 400), life: Math.max(settings.life / 2, 2500) });
  }
}

function fromMessage(text, own) {
  for (const item of pick(text, own).slice(0, settings.per)) {
    launch(item);
    countCombo(item);
  }
}

function burst(text) {
  let items = pick(text || '');
  if (!items.length) items = [...emotes.values()].map((emote) => ({ image: `/avatars/${emote.hash}`, key: emote.name }));
  if (!items.length) items = FALLBACK.map((emoji) => ({ text: emoji }));
  const x = innerWidth / 2 - settings.size / 2;
  const y = innerHeight / 2 - settings.size / 2;
  for (let index = 0; index < settings.burst; index += 1) {
    const item = items[index % items.length];
    launch(item, { frames: burstPath(x, y, settings.size, settings.life), life: settings.life });
  }
}

function handle(event) {
  if (event.t === 'message') {
    const message = event.message;
    if (message.hidden) return;
    if (message.notice) {
      if (settings.events && BURST_KINDS.has(message.notice.kind)) burst(message.text);
      return;
    }
    fromMessage(message.text, message.own_emotes);
  } else if (event.t === 'redemption' && settings.events) {
    burst(event.redemption?.input || '');
  } else if (event.t === 'deleted' || event.t === 'user_cleared') {
    // A removed message has already flown; nothing to take back.
  }
}

let delay = 1000;
function connect() {
  const socket = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/v1/ws`);
  socket.onopen = () => { delay = 1000; };
  socket.onmessage = (frame) => { try { handle(JSON.parse(frame.data)); } catch { /* ignore a broken frame */ } };
  socket.onclose = () => {
    setTimeout(connect, delay);
    delay = Math.min(delay * 2, MAX_RECONNECT_MS);
  };
}

function demo() {
  const note = document.createElement('div');
  note.className = 'wall-note';
  note.textContent = 'Перевірка стіни емоджі: так вона виглядатиме в OBS.';
  document.body.append(note);
  const samples = ['😂', '🔥', '💛', '👏', '🧀', '🎮'];
  const names = [...emotes.keys()];
  let tick = 0;
  setInterval(() => {
    tick += 1;
    const name = names.length ? names[tick % names.length] : null;
    fromMessage(name && tick % 2 ? `:${name}:` : samples[tick % samples.length]);
    if (tick % 25 === 0) burst('');
  }, 500);
}

await loadEmotes();
connect();
if (settings.demo) demo();
