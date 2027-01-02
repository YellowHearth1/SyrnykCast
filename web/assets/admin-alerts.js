// The emoji here are what an alert scatters on stream, not interface icons. avoid-ai-design-ignore-file: I2
// «Сповіщення»: how each channel event looks and sounds on stream. The options follow what
// streamers know from Streamlabs' Alert Box and Twitch alerts — text with variables, a picture or a
// GIF, a sound, animations, effects, particles, thresholds, variations — and go further on the look
// of the text: any font of the computer or an uploaded one, fills, outlines, shadows, depth,
// smoothing, a background under the text and a picture over it. Every change shows at once in the
// preview, drawn by the same code as the OBS page (alert-render.js).
import { api, el, icon } from './common.js';
import { obsPageLine, sendSample } from './admin-obs-pages.js';
import { card, check, copyRow, field, flash, input, run } from './admin-ui.js';
import { placeInWords } from './admin-stage.js';
import { piperCard, ttsCard } from './admin-tts.js';
import { codeLine, manualPanel } from './manual-setup.js';
import {
  FITS, FONT_TYPES, GENERIC_FONTS, IMAGE_TYPES, WEIGHTS, choose, colour, fileSlot, grid, hasUkrainianLetters, listLocalFonts, options, section, shownWhen, slider, toggle, upload,
} from './style-controls.js';
import {
  MAX_CLIP_S, SAMPLES, SOUND_LIBRARY, buildCard, decodeSound, fontFamily, playBuffer, playSound, resolveStyle, screenEffect, showAlert, throwParticles, values,
} from './alert-render.js';

const KINDS = [
  ['follow', 'Новий послідовник', 'Стеження на цьому сайті й на Twitch, підписка на YouTube.'],
  ['subscription', 'Нова підписка', 'Перша підписка на Twitch.'],
  ['resub', 'Продовжена підписка', 'Підписка вже не перший місяць; {months} — скільки.'],
  ['gift', 'Подаровані підписки', '{gifts} — скільки подаровано.'],
  ['raid', 'Рейд', '{viewers} — скільки глядачів прийшло.'],
  ['support', 'Підтримка', 'Super Chat, біти, донати; {amount} — сума.'],
  ['membership', 'Учасник каналу', 'Нове членство на YouTube; {level} — рівень.'],
  ['milestone', 'Річниця', 'Людина з каналом {months}.'],
  ['redemption', 'Нагорода за бали', '{reward} — назва нагороди.'],
  ['clip', 'Кліп у чаті', 'Глядач показує кліп у чаті сайту; {message} — назва кліпу. Типово вимкнено: кліпи й так видно в чаті.'],
];
const VARIABLES = [['name', "ім'я"], ['months', 'місяці'], ['gifts', 'подарунки'], ['viewers', 'глядачі'], ['amount', 'сума'], ['level', 'рівень'], ['platform', 'платформа'], ['reward', 'нагорода'], ['message', 'текст глядача'], ['count', 'число']];
const ANIMATIONS = [
  ['pop', 'Вискакує'], ['fade', 'Проявляється'], ['slide_up', 'Знизу вгору'], ['slide_down', 'Згори вниз'], ['slide_left', 'Зліва'], ['slide_right', 'Справа'],
  ['bounce', 'Падає й підстрибує'], ['zoom', 'Наближається'], ['flip', 'Перевертається'], ['spin', 'Закручується'], ['swing', 'Гойдається на петлях'],
  ['jack', 'Вистрибує з коробки'], ['speed', 'Мчить збоку'], ['roll', 'Котиться'], ['unfold', 'Розгортається'],
];
const EFFECTS = [
  ['wave', 'Хвиля по літерах'], ['wiggle', 'Літери хитаються'], ['bounce', 'Літери стрибають'], ['float', 'Літери пливуть'], ['shake', 'Літери тремтять'],
  ['rainbow', 'Веселка'], ['glow', 'Світіння'], ['flicker', 'Неонове мерехтіння'], ['pulse', 'Дихання'], ['jello', 'Желе'], ['typewriter', 'Друкарська машинка'], ['none', 'Без ефекту'],
];
const PARTICLES = [['none', 'Без частинок'], ['confetti', 'Конфеті'], ['hearts', 'Сердечка'], ['stars', 'Зірки'], ['sparkles', 'Іскорки'], ['snow', 'Сніг'], ['fireworks', 'Феєрверк'], ['bubbles', 'Бульбашки'], ['emoji', 'Свої емоджі']];
const DEFAULT_PARTICLES = { follow: 'hearts', subscription: 'confetti', resub: 'confetti', milestone: 'confetti', gift: 'stars', membership: 'stars', raid: 'fireworks', support: 'sparkles', redemption: 'sparkles', clip: 'sparkles' };
const SCREENS = [['none', 'Нічого'], ['shake', 'Струс сповіщення'], ['flash', 'Спалах'], ['glow', 'Світло по краях екрана']];
const PLATFORMS = [['syrnykcast', 'Цей сайт'], ['twitch', 'Twitch'], ['youtube', 'YouTube']];
const SMOOTHING = [['pixel', 'Без згладжування, піксельно'], ['crisp', 'Чіткіше'], ['normal', 'Як у системі'], ['soft', "М'якше"], ['blurry', 'Розмито, як уві сні']];
const FILLS = [['color', 'Колір'], ['gradient', 'Градієнт із двох кольорів'], ['image', 'Картинка всередині літер']];
const CARDS = [['theme', 'Як панелі сайту'], ['solid', 'Свій колір'], ['gradient', 'Градієнт від кольору'], ['image', 'Своя картинка або GIF'], ['clear', 'Без підкладки'], ['banner', 'Смуга на всю ширину']];
const BLENDS = [
  ['normal', 'Звичайне'], ['multiply', 'Множення'], ['screen', 'Освітлення'], ['overlay', 'Перекриття'], ['soft_light', "М'яке світло"], ['hard_light', 'Жорстке світло'],
  ['color_dodge', 'Висвітлення основи'], ['color_burn', 'Затемнення основи'], ['darken', 'Темніше'], ['lighten', 'Світліше'], ['difference', 'Різниця'],
  ['exclusion', 'Виключення'], ['hue', 'Відтінок'], ['saturation', 'Насиченість'], ['color', 'Колір'], ['luminosity', 'Яскравість'],
];
const ALIGNS = [['center', 'По центру'], ['left', 'Ліворуч'], ['right', 'Праворуч']];
const ICONS = ['heart-outline', 'heart', 'star-four-points-outline', 'star', 'star-outline', 'gift-outline', 'share-variant-outline', 'calendar-clock', 'calendar-heart', 'crown', 'fire', 'emoticon-happy-outline', 'video-outline'];
/** Kinds whose number can have a threshold, and what the number means. */
const THRESHOLDS = { support: 'Від суми (ціле число, у валюті донату)', resub: 'Від скількох місяців', gift: 'Від скількох подарунків', raid: 'Від скількох глядачів', milestone: 'Від скількох місяців' };
const SOUND_TYPES = 'audio/ogg,audio/mpeg,audio/wav,audio/flac,.ogg,.oga,.opus,.mp3,.wav,.flac';

/** The built-in look; the same as `Look::default` in syrnyk-core/src/alerts.rs. */
const LOOK_DEFAULT = {
  font: '', font_file: null, weight: 800, italic: false, uppercase: false, letter_spacing: 0, align: 'center', smoothing: 'normal',
  fill: 'color', text_color: null, gradient_from: '#ffd700', gradient_to: '#0057b7', gradient_angle: 90, text_image: null,
  stroke: 0, stroke_color: '#000000', shadow: 0, shadow_color: '#000000', shadow_x: 0, shadow_y: 0, depth: 0, text_blend: 'normal',
  card: 'theme', card_color: null, card_image: null, card_fit: 'cover', card_opacity: 90, radius: 14, border: 0, border_color: null, card_shadow: true,
  overlay_image: null, overlay_blend: 'normal', overlay_opacity: 100, image_size: 100, platform_badge: false,
};

/**
 * Ready themes: a look and the motion of every kind at once. Texts, pictures, sounds and
 * variations stay as the streamer made them.
 */
const THEMES = [
  { name: 'Класика', look: {}, motion: { animation: 'pop', effect: 'wave' } },
  { name: 'Синьо-жовта', look: { card: 'gradient', card_color: '#0057b7', text_color: '#ffffff', radius: 18, border: 3, border_color: '#ffd700' },
    motion: { accent: '#ffd700', animation: 'slide_up', effect: 'wave', particles: 'emoji', emoji: '💙💛' } },
  { name: 'Сирна', look: { card: 'solid', card_color: '#3b2a12', text_color: '#fff4d6', font: 'ui-rounded', radius: 28 },
    motion: { accent: '#ffc23d', animation: 'bounce', effect: 'bounce', particles: 'emoji', emoji: '🧀🥞🧈' } },
  { name: 'Неон', look: { card: 'clear', card_shadow: false, text_color: '#ffffff', shadow: 30, shadow_color: '#00f0ff', uppercase: true, letter_spacing: 6, font: 'sans-serif' },
    motion: { accent: '#00f0ff', animation: 'zoom', effect: 'flicker', particles: 'sparkles' } },
  { name: 'Ретро-гра', look: { font: 'monospace', smoothing: 'pixel', uppercase: true, card: 'solid', card_color: '#1b1b2f', radius: 0, border: 4, border_color: '#ff4fd8', text_color: '#ffffff', depth: 4, shadow_color: '#ff4fd8' },
    motion: { accent: '#ffe600', animation: 'jack', effect: 'bounce', particles: 'stars' } },
  { name: 'Мінімал', look: { card: 'clear', card_shadow: false, text_color: '#ffffff', shadow: 14, shadow_y: 4, weight: 600 },
    motion: { animation: 'fade', effect: 'none', particles: 'none', raidScreen: 'none' } },
  { name: 'Зимова', look: { card: 'gradient', card_color: '#1e3a5f', text_color: '#eaf6ff', font: 'serif', radius: 22, border: 2, border_color: '#cfefff' },
    motion: { accent: '#9fd8ff', animation: 'fade', effect: 'glow', particles: 'snow' } },
  { name: 'Хелловін', look: { card: 'solid', card_color: '#1a0f1f', text_color: '#f3e9ff', font: 'cursive', radius: 10 },
    motion: { accent: '#ff7a00', animation: 'swing', effect: 'wiggle', particles: 'emoji', emoji: '🎃🦇👻', raidScreen: 'flash' } },
  { name: 'Свято', look: { card: 'gradient', card_color: '#5b2a86', text_color: '#ffffff', radius: 20 },
    motion: { accent: '#ffd700', animation: 'jack', effect: 'rainbow', particles: 'confetti' } },
  { name: 'Комікс', look: { card: 'clear', card_shadow: false, weight: 900, uppercase: true, stroke: 6, stroke_color: '#000000', depth: 6, shadow_color: '#000000', text_color: '#ffe600' },
    motion: { accent: '#ff3b3b', animation: 'pop', effect: 'pulse', particles: 'stars' } },
  { name: 'Кіберпанк', look: { font: 'monospace', uppercase: true, card: 'solid', card_color: '#0b0b0f', border: 2, border_color: '#fcee0a', radius: 0, text_color: '#00f0ff' },
    motion: { accent: '#fcee0a', animation: 'speed', effect: 'shake', particles: 'sparkles', raidScreen: 'glow' } },
  { name: 'Затишна', look: { font: 'serif', italic: true, card: 'solid', card_color: '#2d2424', card_opacity: 80, radius: 30, text_color: '#fdf0e0', smoothing: 'soft' },
    motion: { accent: '#f2b880', animation: 'fade', effect: 'float', particles: 'bubbles' } },
];

function applyTheme(settings, theme) {
  settings.look = { ...LOOK_DEFAULT, ...theme.look };
  for (const [kind, style] of Object.entries(settings.kinds)) {
    const motion = theme.motion;
    style.look = null;
    style.accent = motion.accent ?? null;
    style.animation = motion.animation;
    style.exit = null;
    style.effect = kind === 'follow' && motion.effect === 'wave' ? 'none' : motion.effect;
    style.particles = motion.particles ?? DEFAULT_PARTICLES[kind];
    if (motion.emoji) style.particle_emoji = motion.emoji;
    style.screen = kind === 'raid' ? motion.raidScreen ?? 'shake' : 'none';
  }
}

// ---------------------------------------------------------------------------------------------
// Sounds: built-in ones, the CC0 library and the streamer's own song with a trimming editor.

const BUILT_IN_SOUNDS = [['chime', 'Дзвіночок'], ['fanfare', 'Фанфари'], ['coins', 'Монетки'], ['horn', 'Сурма']];
const seconds = (value) => `${Math.floor(value / 60)}:${(value % 60).toFixed(2).padStart(5, '0').replace('.', ',')}`;
const soundValue = (sound) => (!sound ? '' : sound.type === 'library' ? `lib:${sound.id}` : sound.type);

function soundOptions(same, current) {
  const option = (value, text) => el('option', { value, text, selected: value === current });
  return [
    same ? option('', same) : null,
    option('none', 'Без звуку'),
    el('optgroup', { label: 'Створює браузер' }, ...BUILT_IN_SOUNDS.map(([id, name]) => option(id, name))),
    ...SOUND_LIBRARY.map(([group, name, lengths]) => el('optgroup', { label: `Бібліотека CC0 · ${name}` },
      ...lengths.map((length, index) => {
        const id = `${group}-${String(index + 1).padStart(2, '0')}`;
        return option(`lib:${id}`, `${name} ${index + 1} · ${String(length).replace('.', ',')} с`);
      }))),
    option('file', 'Своя пісня або звук…'),
  ].filter(Boolean);
}

/** The loudest stretch of `length` seconds: where the song is at its brightest. */
function loudestStretch(buffer, length) {
  const block = Math.max(1, Math.floor(buffer.sampleRate / 10));
  const data = buffer.getChannelData(0);
  const energy = [];
  for (let at = 0; at < data.length; at += block) {
    let sum = 0;
    const until = Math.min(data.length, at + block);
    for (let i = at; i < until; i += 4) sum += data[i] * data[i];
    energy.push(sum);
  }
  const width = Math.max(1, Math.round(length * 10));
  let best = 0;
  let window = energy.slice(0, width).reduce((a, b) => a + b, 0);
  let top = window;
  for (let i = width; i < energy.length; i += 1) {
    window += energy[i] - energy[i - width];
    if (window > top) { top = window; best = i - width + 1; }
  }
  return best / 10;
}

/**
 * The trimming editor: the waveform of the song, the chosen piece (drag on it, or move the
 * sliders), fades drawn as the volume line, and playback of exactly what the alert will play.
 */
async function songEditor(sound, changed, volumeOf) {
  const wrap = el('div', { class: 'song-editor stack' }, el('p', { class: 'note', text: 'Читаю пісню…' }));
  const buffer = await decodeSound(`/avatars/${sound.name}`);
  if (!buffer) {
    wrap.replaceChildren(el('p', { class: 'err', text: 'Браузер не зміг прочитати цей файл. Спробуйте OGG або MP3.' }));
    return wrap;
  }
  const total = buffer.duration;
  const piece = {
    start: (sound.start_ms || 0) / 1000,
    end: sound.end_ms ? sound.end_ms / 1000 : Math.min(total, MAX_CLIP_S),
    fadeIn: (sound.fade_in_ms || 0) / 1000,
    fadeOut: (sound.fade_out_ms || 0) / 1000,
  };
  const canvas = el('canvas', { class: 'song-wave', 'aria-label': 'Хвиля звуку: потягніть, щоб вибрати шматок' });
  const info = el('p', { class: 'song-info' });
  const startRange = el('input', { type: 'range', min: 0, max: total, step: 0.01, value: piece.start, 'aria-label': 'Початок' });
  const endRange = el('input', { type: 'range', min: 0, max: total, step: 0.01, value: piece.end, 'aria-label': 'Кінець' });
  const startLabel = el('span', { class: 'slider-value' });
  const endLabel = el('span', { class: 'slider-value' });
  const fadeIn = el('input', { type: 'range', min: 0, max: 5, step: 0.1, value: piece.fadeIn });
  const fadeOut = el('input', { type: 'range', min: 0, max: 5, step: 0.1, value: piece.fadeOut });
  const fadeInLabel = el('span', { class: 'slider-value' });
  const fadeOutLabel = el('span', { class: 'slider-value' });
  let stop = null;
  let playedAt = 0;
  let frame = 0;
  const play = el('button', { type: 'button', class: 'primary' });

  /** Writes the piece into the sound and redraws. */
  const commit = () => {
    piece.start = Math.min(Math.max(0, piece.start), total);
    piece.end = Math.min(Math.max(piece.start + 0.1, piece.end), total, piece.start + MAX_CLIP_S);
    sound.start_ms = Math.round(piece.start * 1000);
    sound.end_ms = Math.round(piece.end * 1000);
    sound.fade_in_ms = Math.round(piece.fadeIn * 1000);
    sound.fade_out_ms = Math.round(piece.fadeOut * 1000);
    startRange.value = piece.start;
    endRange.value = piece.end;
    startLabel.textContent = seconds(piece.start);
    endLabel.textContent = seconds(piece.end);
    fadeInLabel.textContent = `${piece.fadeIn.toFixed(1).replace('.', ',')} с`;
    fadeOutLabel.textContent = `${piece.fadeOut.toFixed(1).replace('.', ',')} с`;
    info.textContent = `Уся пісня ${seconds(total)} · грає ${seconds(piece.start)} – ${seconds(piece.end)}, це ${(piece.end - piece.start).toFixed(1).replace('.', ',')} с`;
    draw();
    changed();
  };

  // Peaks are counted once per width, then the drawing is cheap.
  let peaks = [];
  let peaksWidth = 0;
  const countPeaks = (width) => {
    const data = buffer.getChannelData(0);
    const other = buffer.numberOfChannels > 1 ? buffer.getChannelData(1) : data;
    const step = data.length / width;
    peaks = Array.from({ length: width }, (_, x) => {
      let top = 0;
      const from = Math.floor(x * step);
      const until = Math.min(data.length, Math.floor((x + 1) * step));
      for (let i = from; i < until; i += 8) top = Math.max(top, Math.abs(data[i]), Math.abs(other[i]));
      return top;
    });
    peaksWidth = width;
  };

  function draw(playhead = null) {
    const ratio = window.devicePixelRatio || 1;
    const width = Math.max(200, Math.round(canvas.clientWidth * ratio));
    const height = Math.round(130 * ratio);
    if (canvas.width !== width || canvas.height !== height) { canvas.width = width; canvas.height = height; }
    if (peaksWidth !== width) countPeaks(width);
    const g = canvas.getContext('2d');
    const css = getComputedStyle(canvas);
    const accent = css.getPropertyValue('--accent').trim() || '#ffc23d';
    const muted = css.getPropertyValue('--muted').trim() || '#888';
    const x = (time) => (time / total) * width;
    const middle = height / 2;
    g.clearRect(0, 0, width, height);
    for (let i = 0; i < width; i += 2) {
      const time = (i / width) * total;
      const inside = time >= piece.start && time <= piece.end;
      g.fillStyle = inside ? accent : muted;
      g.globalAlpha = inside ? 1 : 0.35;
      const h = Math.max(1, peaks[i] * (height * 0.46));
      g.fillRect(i, middle - h, 1.5 * ratio, h * 2);
    }
    g.globalAlpha = 1;
    // The volume line: silence, fade in, full, fade out.
    g.strokeStyle = '#ffffff';
    g.lineWidth = 2 * ratio;
    g.beginPath();
    const low = height - 6 * ratio;
    const high = 6 * ratio;
    g.moveTo(x(piece.start), piece.fadeIn > 0 ? low : high);
    g.lineTo(x(piece.start + Math.min(piece.fadeIn, (piece.end - piece.start) / 2)), high);
    g.lineTo(x(piece.end - Math.min(piece.fadeOut, (piece.end - piece.start) / 2)), high);
    g.lineTo(x(piece.end), piece.fadeOut > 0 ? low : high);
    g.stroke();
    for (const edge of [piece.start, piece.end]) {
      g.fillStyle = accent;
      g.fillRect(x(edge) - ratio, 0, 2 * ratio, height);
      g.fillRect(x(edge) - 5 * ratio, 0, 10 * ratio, 8 * ratio);
    }
    if (playhead !== null) {
      g.fillStyle = '#ffffff';
      g.fillRect(x(playhead) - ratio, 0, 2 * ratio, height);
    }
  }

  const stopPlaying = () => {
    stop?.();
    stop = null;
    cancelAnimationFrame(frame);
    play.textContent = 'Програти вибраний шматок';
    draw();
  };
  play.textContent = 'Програти вибраний шматок';
  play.addEventListener('click', () => {
    if (stop) { stopPlaying(); return; }
    const level = Math.min(1, volumeOf() / 100);
    stop = playBuffer(buffer, { start: piece.start, end: piece.end, fadeIn: piece.fadeIn, fadeOut: piece.fadeOut, level });
    playedAt = performance.now();
    play.textContent = 'Зупинити';
    const tick = () => {
      const at = piece.start + (performance.now() - playedAt) / 1000;
      if (at >= piece.end) { stopPlaying(); return; }
      draw(at);
      frame = requestAnimationFrame(tick);
    };
    tick();
  });

  // Dragging on the waveform chooses the piece; a click moves the nearer edge there.
  let drag = null;
  const timeAt = (event) => {
    const box = canvas.getBoundingClientRect();
    return Math.min(total, Math.max(0, ((event.clientX - box.left) / box.width) * total));
  };
  canvas.addEventListener('pointerdown', (event) => {
    canvas.setPointerCapture(event.pointerId);
    const time = timeAt(event);
    const box = canvas.getBoundingClientRect();
    const near = (edge) => Math.abs((edge / total) * box.width - (event.clientX - box.left)) < 10;
    drag = { anchor: time, moved: false, edge: near(piece.start) ? 'start' : near(piece.end) ? 'end' : null, x: event.clientX };
  });
  canvas.addEventListener('pointermove', (event) => {
    if (!drag) return;
    if (Math.abs(event.clientX - drag.x) > 3) drag.moved = true;
    if (!drag.moved) return;
    const time = timeAt(event);
    if (drag.edge === 'start') piece.start = Math.min(time, piece.end - 0.1);
    else if (drag.edge === 'end') piece.end = Math.max(time, piece.start + 0.1);
    else { piece.start = Math.min(drag.anchor, time); piece.end = Math.max(drag.anchor, time); }
    commit();
  });
  canvas.addEventListener('pointerup', (event) => {
    if (drag && !drag.moved) {
      const time = timeAt(event);
      if (Math.abs(time - piece.start) < Math.abs(time - piece.end)) piece.start = time; else piece.end = time;
      commit();
    }
    drag = null;
  });
  startRange.addEventListener('input', () => { piece.start = Math.min(Number(startRange.value), piece.end - 0.1); commit(); });
  endRange.addEventListener('input', () => { piece.end = Math.max(Number(endRange.value), piece.start + 0.1); commit(); });
  fadeIn.addEventListener('input', () => { piece.fadeIn = Number(fadeIn.value); commit(); });
  fadeOut.addEventListener('input', () => { piece.fadeOut = Number(fadeOut.value); commit(); });
  const loudest = el('button', { type: 'button', text: 'Знайти найгучніше місце', onclick: () => {
    const length = Math.min(piece.end - piece.start, MAX_CLIP_S);
    piece.start = loudestStretch(buffer, length);
    piece.end = piece.start + length;
    commit();
  } });
  const whole = el('button', { type: 'button', text: 'Від початку', onclick: () => {
    const length = piece.end - piece.start;
    piece.start = 0;
    piece.end = length;
    commit();
  } });
  new ResizeObserver(() => draw()).observe(canvas);

  wrap.replaceChildren(
    el('div', { class: 'song-wave-box' }, canvas), info,
    grid(field('Початок', el('div', { class: 'row slider' }, startRange, startLabel)), field('Кінець', el('div', { class: 'row slider' }, endRange, endLabel))),
    grid(field('Плавна поява', el('div', { class: 'row slider' }, fadeIn, fadeInLabel)), field('Плавне згасання', el('div', { class: 'row slider' }, fadeOut, fadeOutLabel))),
    el('div', { class: 'row wrap' }, play, loudest, whole),
    el('p', { class: 'note', text: `Потягніть по хвилі, щоб вибрати шматок, або посуньте край. Сповіщення грає до ${MAX_CLIP_S} с. Біла лінія — гучність із плавними переходами.` }));
  commit();
  return wrap;
}

/** A sound: built-in, from the library or own; with `same`, null keeps the kind's sound. */
export function soundChoice(obj, key, changed, same, volumeOf = () => 70) {
  const select = el('select', {}, ...soundOptions(same, soundValue(obj[key])));
  const listen = el('button', { type: 'button', text: 'Послухати', onclick: () => playSound(obj[key], volumeOf()) });
  const file = el('input', { type: 'file', accept: SOUND_TYPES });
  const editorPlace = el('div');
  const fileRow = el('div', { class: 'stack' }, field('Своя пісня або звук: OGG, MP3, WAV чи FLAC до 20 МіБ. Обріжете тут же.', file), editorPlace);
  let shownFor = null;
  const sync = async () => {
    fileRow.hidden = select.value !== 'file';
    listen.disabled = !obj[key] || obj[key].type === 'none';
    const sound = obj[key];
    if (sound?.type !== 'file') { editorPlace.replaceChildren(); shownFor = null; return; }
    if (shownFor === sound) return;
    shownFor = sound;
    editorPlace.replaceChildren(await songEditor(sound, changed, volumeOf));
  };
  select.addEventListener('input', () => {
    const value = select.value;
    if (value === '') obj[key] = null;
    else if (value.startsWith('lib:')) obj[key] = { type: 'library', id: value.slice(4) };
    else if (value !== 'file') obj[key] = { type: value };
    else if (obj[key]?.type !== 'file') obj[key] = { type: 'none' };
    sync();
    changed();
    if (obj[key] && obj[key].type !== 'none' && obj[key].type !== 'file') playSound(obj[key], volumeOf());
  });
  file.addEventListener('change', async () => {
    const [chosen] = file.files;
    if (!chosen) return;
    const result = await run(() => upload('/api/v1/admin/alerts/sound', chosen), 'Завантажено. Виберіть шматок і збережіть.');
    if (result) {
      obj[key] = { type: 'file', name: result.hash, start_ms: 0, end_ms: 0, fade_in_ms: 0, fade_out_ms: 0 };
      // A long song starts as its loudest ten seconds with a soft end; the streamer moves it as they like.
      const buffer = await decodeSound(`/avatars/${result.hash}`);
      if (buffer && buffer.duration > 12) {
        const start = loudestStretch(buffer, 10);
        Object.assign(obj[key], { start_ms: Math.round(start * 1000), end_ms: Math.round((start + 10) * 1000), fade_in_ms: 300, fade_out_ms: 1500 });
      }
      await sync();
      changed();
    }
    file.value = '';
  });
  sync();
  return [el('div', { class: 'row sound-row' }, select, listen), fileRow];
}

// ---------------------------------------------------------------------------------------------
// Preview: the same drawing as the OBS page, over a made-up video.

function preview(settings, kindOf, variantOf = () => null) {
  const place = el('div', { class: 'alert-place' });
  const effects = el('div', { class: 'alert-effects', 'aria-hidden': 'true' });
  const stage = el('div', { class: 'alert-stage' }, effects, place);
  const box = el('div', { class: 'alert-preview' }, stage);
  // The stage is an OBS scene of 1920×1080 scaled to the width of the panel.
  const fit = () => { if (box.clientWidth) stage.style.setProperty('--stage-scale', box.clientWidth / 1920); };
  new ResizeObserver(fit).observe(box);
  let timer = 0;
  let turn = 0;
  let shown = null;
  const draw = async (everything) => {
    const kind = kindOf();
    const variant = variantOf();
    const sample = SAMPLES[kind];
    const platform = variant?.platform || sample.platform;
    const count = Math.max(sample.count || 0, variant?.min_count || 0);
    const style = resolveStyle(settings, kind, variant);
    const mine = ++turn;
    const node = await buildCard(settings, style, { kind, platform, count, values: values({ ...sample, platform, count }) });
    if (mine !== turn) return;
    fit();
    shown?.stop();
    shown = showAlert(place, node, settings, kind);
    if (!everything) return;
    effects.replaceChildren();
    playSound(style.sound, style.volume);
    throwParticles(effects, style, node);
    screenEffect(effects, place, style, Math.min(style.duration, 4));
  };
  const light = check('Світле відео позаду', false);
  light.box.addEventListener('input', () => box.classList.toggle('light-video', light.box.checked));
  const node = el('div', { class: 'stack' }, box,
    el('div', { class: 'row' }, el('button', { type: 'button', text: 'Програти з частинками й звуком', onclick: () => draw(true) }), light));
  draw(false);
  return { node, refresh: () => { clearTimeout(timer); timer = setTimeout(() => draw(false), 120); }, replay: () => draw(true) };
}

// ---------------------------------------------------------------------------------------------
// The look of the text and what is under and over it.

function lookEditor(look, changed, datalist) {
  const updates = [];
  const coverage = el('small', { class: 'err', hidden: true });
  let checked = null;
  const checkFont = async () => {
    const key = `${look.font}|${look.font_file}`;
    if (key === checked) return;
    checked = key;
    const family = await fontFamily(look);
    const generic = !family || !family.startsWith('"');
    coverage.hidden = generic || hasUkrainianLetters(family);
    coverage.textContent = `У шрифті ${family} немає літер Ґ, Є, І чи Ї (або його немає на цьому комп'ютері): браузер підставить інші, і слова виглядатимуть зшитими з різних шрифтів. Виберіть шрифт із повною кирилицею.`;
  };
  const update = () => { for (const check of updates) check(); checkFont(); changed(); };
  const font = input(look.font, { maxLength: 64, placeholder: 'Шрифт сайту', autocomplete: 'off', list: datalist.id });
  font.addEventListener('input', () => { look.font = font.value.trim(); update(); });
  const fontNote = el('small', { class: 'note', text: '' });
  const findFonts = 'queryLocalFonts' in window
    ? el('button', { type: 'button', text: "Показати шрифти цього комп'ютера", onclick: () => listLocalFonts(datalist, fontNote) })
    : el('small', { class: 'note', text: "Список шрифтів комп'ютера показують Chromium і Chrome. Тут назву можна вписати: усі назви показує команда fc-list : family." });
  checkFont();
  return el('div', { class: 'stack' },
    section('Шрифт',
      field('Шрифт із системи', font, "Будь-який шрифт, установлений на комп'ютері з OBS, або загальний: serif, monospace, cursive, ui-rounded. Порожньо — шрифт сайту."),
      coverage, el('div', { class: 'row' }, findFonts), fontNote,
      field('Або свій файл шрифту (WOFF2, WOFF, TTF, OTF до 4 МіБ)', fileSlot(look, 'font_file', { path: '/api/v1/admin/alerts/font', accept: FONT_TYPES, empty: "Файл лежить на вашому сервері й працює на будь-якому комп'ютері.", picture: false }, update)),
      grid(field('Товщина', choose(look, 'weight', WEIGHTS, update)), field('Вирівнювання', choose(look, 'align', ALIGNS, update))),
      el('div', { class: 'row wrap' }, toggle(look, 'italic', 'Курсив', update), toggle(look, 'uppercase', 'Великі літери', update)),
      field('Відстань між літерами, % розміру', slider(look, 'letter_spacing', { min: -10, max: 50, unit: ' %' }, update)),
      field('Згладжування країв літер', choose(look, 'smoothing', SMOOTHING, update))),
    section('Заливка літер',
      field('Чим залити', choose(look, 'fill', FILLS, update)),
      shownWhen(colour(look, 'text_color', update, { optional: 'Свій колір тексту', fallback: '#ffffff' }), () => look.fill === 'color', updates),
      shownWhen(el('div', { class: 'stack-tight' },
        grid(field('Перший колір', colour(look, 'gradient_from', update)), field('Другий колір', colour(look, 'gradient_to', update))),
        field('Напрямок, градусів', slider(look, 'gradient_angle', { min: 0, max: 359, unit: '°' }, update))), () => look.fill === 'gradient', updates),
      shownWhen(field('Картинка всередині літер', fileSlot(look, 'text_image', { path: '/api/v1/admin/alerts/image', accept: IMAGE_TYPES, empty: 'Візерунок, текстура, фото: його видно крізь літери.' }, update)),
        () => look.fill === 'image', updates),
      field('Змішування тексту з підкладкою', choose(look, 'text_blend', BLENDS, update))),
    section("Обведення, тінь і об'єм",
      grid(field('Обведення, % розміру', slider(look, 'stroke', { min: 0, max: 20, unit: ' %' }, update)), field('Колір обведення', colour(look, 'stroke_color', update))),
      grid(field('Розмиття тіні', slider(look, 'shadow', { min: 0, max: 100, unit: ' %' }, update)), field("Колір тіні й об'єму", colour(look, 'shadow_color', update))),
      grid(field('Тінь праворуч', slider(look, 'shadow_x', { min: -50, max: 50, unit: ' %' }, update)), field('Тінь донизу', slider(look, 'shadow_y', { min: -50, max: 50, unit: ' %' }, update))),
      field("Об'єм: шари під літерами", slider(look, 'depth', { min: 0, max: 12 }, update))),
    section('Під текстом',
      field('Підкладка', choose(look, 'card', CARDS, update)),
      shownWhen(colour(look, 'card_color', update, { optional: 'Свій колір підкладки', fallback: '#1d1d2b' }), () => ['solid', 'gradient', 'banner'].includes(look.card), updates),
      shownWhen(el('div', { class: 'stack-tight' },
        field('Фон під текстом', fileSlot(look, 'card_image', { path: '/api/v1/admin/alerts/image', accept: IMAGE_TYPES, empty: 'Картинка або GIF лише під текстом, окремо від головної картинки.' }, update)),
        field('Як заповнити', choose(look, 'card_fit', FITS, update))), () => look.card === 'image', updates),
      grid(field('Непрозорість підкладки', slider(look, 'card_opacity', { min: 0, max: 100, unit: ' %' }, update)), field('Заокруглення кутів', slider(look, 'radius', { min: 0, max: 60, unit: ' px' }, update))),
      grid(field('Рамка', slider(look, 'border', { min: 0, max: 12, unit: ' px' }, update)), field('Колір рамки', colour(look, 'border_color', update, { optional: 'Свій, а не колір імені' }))),
      toggle(look, 'card_shadow', 'Тінь під підкладкою', update)),
    section('Поверх тексту',
      field('Картинка, накладена на літери', fileSlot(look, 'overlay_image', { path: '/api/v1/admin/alerts/image', accept: IMAGE_TYPES, empty: 'Іскри, зерно, подряпини, рамка: лягає зверху на текст.' }, update)),
      grid(field('Змішування', choose(look, 'overlay_blend', BLENDS, update)), field('Непрозорість', slider(look, 'overlay_opacity', { min: 0, max: 100, unit: ' %' }, update)))),
    section('Картинка й платформа',
      field('Розмір головної картинки', slider(look, 'image_size', { min: 50, max: 200, unit: ' %' }, update)),
      toggle(look, 'platform_badge', 'Значок платформи: Twitch, YouTube або цей сайт', update)));
}

// ---------------------------------------------------------------------------------------------
// One kind and its variations.

function templateInput(obj, changed, placeholder = '') {
  const template = input(obj.template, { maxLength: 200, placeholder });
  template.addEventListener('input', () => { obj.template = template.value; changed(); });
  const chips = el('div', { class: 'chips' }, ...VARIABLES.map(([name, label]) => el('button', {
    type: 'button', class: 'chip', title: label, text: `{${name}}`,
    onclick: () => { template.setRangeText(`{${name}}`, template.selectionStart, template.selectionEnd, 'end'); template.focus(); obj.template = template.value; changed(); },
  })));
  return [template, chips];
}

function variantCard(kind, style, variant, actions) {
  const [template, chips] = templateInput(variant, actions.changed, 'Як в основному');
  const [sound, soundFile] = soundChoice(variant, 'sound', actions.changed, 'Як в основному', () => style.volume);
  const label = input(variant.label, { maxLength: 60, placeholder: 'Наприклад, «Великий рейд»' });
  label.addEventListener('input', () => { variant.label = label.value; });
  const count = input(variant.min_count, { type: 'number', min: 0, max: 1000000, step: 1 });
  count.addEventListener('input', () => { variant.min_count = Number(count.value) || 0; actions.changed(); });
  return el('div', { class: 'card variant-card stack-tight' },
    grid(field('Назва варіанта', label), toggle(variant, 'enabled', 'Увімкнено', actions.changed)),
    grid(field('Лише з платформи', choose(variant, 'platform', PLATFORMS, actions.changed, 'Будь-якої')), field(THRESHOLDS[kind] || 'Від числа', count, '0 — будь-яке.')),
    field('Свій текст', template), chips,
    field('Своя картинка', fileSlot(variant, 'image', { path: '/api/v1/admin/alerts/image', accept: IMAGE_TYPES, empty: 'Як в основному.' }, actions.changed)),
    grid(field('Звук', sound), field('Поява', choose(variant, 'animation', ANIMATIONS, actions.changed, 'Як в основному'))), soundFile,
    grid(field('Ефект тексту', choose(variant, 'effect', EFFECTS, actions.changed, 'Як в основному')), field('Частинки', choose(variant, 'particles', PARTICLES, actions.changed, 'Як в основному'))),
    grid(field('На весь екран', choose(variant, 'screen', SCREENS, actions.changed, 'Як в основному')), field('Колір імені', colour(variant, 'accent', actions.changed, { optional: 'Свій колір' }))),
    el('div', { class: 'row wrap' },
      el('button', { type: 'button', text: 'Показати в перегляді', onclick: () => actions.show(variant) }),
      el('button', { type: 'button', text: 'Перевірити в OBS', onclick: () => actions.test(style.variants.indexOf(variant)) }),
      el('button', { type: 'button', class: 'danger', text: 'Видалити варіант', onclick: () => actions.remove(variant) })));
}

function kindEditor([kind, title, hint], settings, { save, test, datalist }) {
  const style = settings.kinds[kind];
  let shown = null;
  const view = preview(settings, () => kind, () => shown);
  const updates = [];
  const changed = () => { for (const check of updates) check(); view.refresh(); };

  const [template, chips] = templateInput(style, changed);
  const [sound, soundFile] = soundChoice(style, 'sound', changed, null, () => style.volume);
  const iconChoice = el('div', { class: 'alert-icons', role: 'radiogroup', 'aria-label': 'Значок' });
  const drawIcons = () => iconChoice.replaceChildren(...ICONS.map((name) => el('button', {
    type: 'button', class: 'icon-button', role: 'radio', 'aria-checked': String(style.icon === name), title: name,
    onclick: () => { style.icon = name; drawIcons(); changed(); },
  }, icon(name))));
  drawIcons();
  const duration = input(style.duration, { type: 'number', min: 2, max: 60, step: 1 });
  duration.addEventListener('input', () => { style.duration = Number(duration.value) || 8; });
  const threshold = THRESHOLDS[kind] ? input(style.min_count, { type: 'number', min: 0, max: 1000000, step: 1 }) : null;
  threshold?.addEventListener('input', () => { style.min_count = Number(threshold.value) || 0; });
  const emoji = input(style.particle_emoji, { maxLength: 40, placeholder: '🧀💛💙' });
  emoji.addEventListener('input', () => { style.particle_emoji = emoji.value; changed(); });

  const platforms = el('div', { class: 'row wrap' }, ...PLATFORMS.map(([id, name]) => {
    const box = check(name, !style.platforms.length || style.platforms.includes(id));
    box.box.addEventListener('input', () => {
      const all = style.platforms.length ? style.platforms : PLATFORMS.map(([each]) => each);
      style.platforms = box.box.checked ? [...new Set([...all, id])] : all.filter((each) => each !== id);
    });
    return box;
  }));

  const ownLook = check('Свій вигляд для цього виду замість спільного', Boolean(style.look));
  const ownLookPlace = el('div');
  const drawOwnLook = () => ownLookPlace.replaceChildren(...(style.look ? [lookEditor(style.look, changed, datalist)] : []));
  ownLook.box.addEventListener('input', () => {
    style.look = ownLook.box.checked ? structuredClone(settings.look) : null;
    drawOwnLook();
    changed();
  });
  drawOwnLook();

  const variants = el('div', { class: 'stack' });
  const actions = {
    changed,
    show: (variant) => { shown = variant; view.replay(); },
    test: (index) => test(kind, index),
    remove: (variant) => { style.variants = style.variants.filter((each) => each !== variant); if (shown === variant) shown = null; drawVariants(); changed(); },
  };
  const addVariant = el('button', { type: 'button', text: 'Додати варіант', onclick: () => {
    if (style.variants.length >= 10) { flash('Варіантів може бути до 10.', true); return; }
    style.variants.push({ label: '', enabled: true, platform: null, min_count: 0, template: '', image: null, sound: null, animation: null, effect: null, particles: null, screen: null, accent: null });
    drawVariants();
  } });
  function drawVariants() {
    variants.replaceChildren(...style.variants.map((variant) => variantCard(kind, style, variant, actions)), addVariant);
  }
  drawVariants();

  const box = el('details', { class: 'card alert-kind-card' },
    el('summary', {}, icon(style.icon), el('b', { text: title }), el('span', { class: 'note', text: style.enabled ? '' : ' вимкнено' })),
    el('div', { class: 'stack' },
      el('p', { class: 'note', text: hint }),
      view.node,
      section('Текст',
        toggle(style, 'enabled', 'Показувати', changed),
        field('Текст', template, 'Слова в дужках замінюються: натисніть, щоб вставити.'), chips,
        toggle(style, 'show_message', 'Показувати текст, який написав глядач', changed),
        grid(field('Колір імені', colour(style, 'accent', changed, { optional: 'Свій колір' })), field('Розмір цього виду', slider(style, 'size', { min: 50, max: 200, unit: ' %' }, changed)))),
      section('Картинка',
        field('Картинка або GIF', fileSlot(style, 'image', { path: '/api/v1/admin/alerts/image', accept: IMAGE_TYPES, empty: 'Без картинки показується значок. Буде стиснуто до 600×600, анімація лишається.' }, changed)),
        field('Значок, якщо картинки немає', iconChoice)),
      section('Звук',
        grid(field('Звук', sound), field('Гучність', slider(style, 'volume', { min: 0, max: 100, unit: ' %' }, changed))), soundFile),
      section('Рух',
        grid(field('Поява', choose(style, 'animation', ANIMATIONS, changed)), field('Зникнення', choose(style, 'exit', ANIMATIONS, changed, 'Поява навпаки'))),
        grid(field('Ефект тексту', choose(style, 'effect', EFFECTS, changed)), field("Текст з'являється пізніше", slider(style, 'text_delay', { min: 0, max: 50, format: (value) => `${String(value / 10).replace('.', ',')} с` }, changed))),
        field('Секунд на екрані', duration)),
      section('Частинки й екран',
        grid(field('Частинки', choose(style, 'particles', PARTICLES, changed)), field('Скільки частинок', slider(style, 'particle_count', { min: 5, max: 150 }, changed))),
        shownWhen(field('Свої емоджі (до 40 знаків)', emoji), () => style.particles === 'emoji', updates),
        field('Ефект на весь екран', choose(style, 'screen', SCREENS, changed))),
      section('Коли показувати',
        field('З яких платформ', platforms),
        threshold ? field(THRESHOLDS[kind], threshold, '0 — показувати всі.') : null),
      section('Свій вигляд', ownLook, ownLookPlace),
      section('Варіанти',
        el('p', { class: 'note', text: 'Інше сповіщення для частини подій: з однієї платформи або від якогось числа. Підходить той, у якого число найбільше. Порожні поля беруться з основного.' }),
        variants),
      el('div', { class: 'row' }, el('button', { type: 'button', text: 'Перевірити в OBS', onclick: () => test(kind, null) }))));
  box.refreshPreview = view.refresh;
  return box;
}

// ---------------------------------------------------------------------------------------------
// Where on the scene: three simple places, or any place set in the constructor (В-705, В-709).

/** The card of places; `refresh` redraws the previews after the constructor changed something. */
function placeCard(settings, simple, save, refresh) {
  const places = el('ul', { class: 'stack-tight' });
  const note = el('p', { class: 'note' });
  const back = el('button', { type: 'button', text: 'Повернути прості місця', onclick: () => {
    const before = structuredClone([settings.place, settings.film_place, ...KINDS.map(([id]) => settings.kinds[id].place)]);
    const put = ([shared, film, ...each]) => {
      settings.place = shared;
      settings.film_place = film;
      KINDS.forEach(([id], index) => { settings.kinds[id].place = each[index]; });
      update();
      refresh();
    };
    put(before.map(() => null));
    flash('Повернуто прості місця. Збережіть, щоб це пішло в OBS.', false, () => put(before));
  } });
  function update() {
    const own = KINDS.filter(([id]) => settings.kinds[id].place).map(([id, name]) => [`«${name}»`, settings.kinds[id].place]);
    const list = [...(settings.place ? [['Усі види', settings.place]] : []), ...own, ...(settings.film_place ? [['«Зараз дивимось»', settings.film_place]] : [])];
    places.replaceChildren(...list.map(([name, place]) => el('li', {}, el('b', { text: name }), ` — ${placeInWords(place)}`)));
    places.hidden = list.length === 0;
    back.hidden = list.length === 0;
    simple.hidden = Boolean(settings.place);
    note.textContent = settings.place
      ? 'Місце й розмір задано в конструкторі, тож прості поля сховано.'
      : 'Вистачає простих місць — виберіть їх тут. Потрібно точніше — відкрийте конструктор: сповіщення й картку «Зараз дивимось» можна тягнути по сцені 1920×1080, змінювати їхній розмір і повертати, а кожному виду дати своє місце.';
  }
  const open = el('button', { type: 'button', text: 'Відкрити конструктор', onclick: async () => {
    open.disabled = true;
    try {
      const { openPlaces } = await import('./admin-alert-place.js');
      openPlaces({ settings, kinds: KINDS.map(([id, name]) => [id, name]), save: () => save(true), closed: () => { update(); refresh(); open.focus(); } });
    } catch (error) {
      flash(`Конструктор не відкрився: ${error.message}. Оновіть сторінку й спробуйте ще раз.`, true);
    } finally {
      open.disabled = false;
    }
  } });
  update();
  return card('Місце на екрані', note, simple, places, el('div', { class: 'row wrap' }, open, back));
}

// ---------------------------------------------------------------------------------------------

export async function alertsPanel(owner = true) {
  const settings = await api('/api/v1/alerts/settings');
  const root = el('div', { class: 'stack' });

  async function save(loud = true) {
    const saved = await run(() => api('/api/v1/admin/alerts', { method: 'PUT', body: settings }), loud ? 'Збережено. Відкриті сповіщення в OBS оновилися самі.' : '');
    if (saved && !loud) flash('');
    return saved;
  }
  async function test(kind, variant) {
    if (await save(false)) {
      await sendSample('/api/v1/admin/alerts/test', { kind, variant }, 'alerts', 'Пробне сповіщення надіслано в OBS і відкриті сторінки сповіщень.');
    }
  }

  function draw() {
    const datalist = el('datalist', { id: 'alert-font-list' }, ...GENERIC_FONTS.map(([id, text]) => el('option', { value: id, label: text })));
    const address = copyRow('Адреса для OBS', `${location.origin}/alerts`);
    let sampleKind = 'follow';
    const shared = preview(settings, () => sampleKind);
    const sample = el('select', {}, ...KINDS.map(([id, name]) => el('option', { value: id, text: name })));
    sample.addEventListener('input', () => { sampleKind = sample.value; shared.replay(); });
    const themes = el('div', { class: 'theme-grid' }, ...THEMES.map((theme) => {
      const look = { ...LOOK_DEFAULT, ...theme.look };
      const button = el('button', { type: 'button', class: 'theme-swatch', text: theme.name, onclick: () => {
        if (!confirm(`Застосувати тему «${theme.name}»? Зміняться спільний вигляд, анімації, ефекти й частинки всіх видів. Тексти, картинки, звуки й варіанти лишаться. Збережеться після «Зберегти сповіщення».`)) return;
        applyTheme(settings, theme);
        draw();
        flash(`Тему «${theme.name}» застосовано. Подивіться перегляд і збережіть.`);
      } });
      button.style.setProperty('--swatch-bg', look.card === 'clear' ? '#26303f' : look.card_color || 'var(--panel)');
      button.style.setProperty('--swatch-text', look.text_color || 'var(--text)');
      button.style.setProperty('--swatch-accent', theme.motion.accent || 'var(--accent)');
      if (look.font) button.style.fontFamily = look.font;
      return button;
    }));
    const position = choose(settings, 'position', [['top', 'Згори'], ['center', 'Посередині'], ['bottom', 'Знизу']], shared.refresh);
    const layout = choose(settings, 'layout', [['above', 'Картинка над текстом'], ['side', 'Картинка ліворуч'], ['over', 'Текст поверх картинки']], shared.refresh);
    const gap = input(settings.gap / 10, { type: 'number', min: 0, max: 10, step: 0.5 });
    gap.addEventListener('input', () => { settings.gap = Math.round(Number(gap.value) * 10) || 0; });
    const css = el('textarea', { value: settings.custom_css, rows: 8, spellcheck: false, placeholder: '.alert-title { letter-spacing: .05em; }', 'aria-label': 'Власний CSS сповіщень' });
    css.addEventListener('input', () => { settings.custom_css = css.value; });
    const editors = KINDS.map((kind) => kindEditor(kind, settings, { save, test, datalist }));
    const donatello = check('Донати Donatello показувати нашими сповіщеннями «Підтримка»', settings.donatello === true);
    donatello.box.addEventListener('change', () => { settings.donatello = donatello.box.checked; });

    root.replaceChildren(datalist,
      card('Сповіщення на екрані',
        el('p', { class: 'note', text: 'Нові послідовники, підписки, подарунки, рейди, підтримка й нагороди з Twitch, YouTube і цього сайту — по одному. Усе, що ви тут зміните, OBS підхопить сам, без перезавантаження джерела.' }),
        address.node,
        obsPageLine('alerts', { name: 'Сповіщення', address: address.box.value, sound: true }),
        el('ol', {}, ...['OBS → Джерела → + → Браузер.', 'Вставте адресу, ширина 1920, висота 1080 (або як ваша сцена).',
          'Позначте «Керувати аудіо через OBS», щоб чути звуки й регулювати їх у мікшері.'].map((text) => el('li', { text }))),
        el('p', { class: 'note', text: 'Налаштування сповіщень відкриті: OBS читає їх без входу. Не пишіть у тексти й CSS нічого таємного.' }),
        el('a', { href: '/alerts?demo=1', target: '_blank', rel: 'noopener', text: 'Подивитися всі види на прикладах' }),
        manualPanel({
          did: [['Адреса', address.box.value], ['Розмір джерела', '1920×1080'], ['Вигляд, тексти й місце', 'зберігаються на сервері; OBS бере їх сам після кожного збереження']],
          change: [
            'Одне джерело може показувати лише частину сповіщень, на своєму місці й свого розміру. Для цього допишіть до адреси параметри. Тут — рейди посередині, удвічі більші, 8 секунд, без звуку:',
            codeLine(`${address.box.value}?kinds=raid&position=center&scale=2&duration=8&sound=0`),
            `Види для kinds, через кому: ${KINDS.map(([id]) => id).join(', ')}. Для position: top, center, bottom.`,
            'Кілька джерел на одній сцені: розділіть між ними види, інакше кожне сповіщення покажеться й пролунає в кожному з них.',
            'Чуєте ви, але не глядачі: у мікшері OBS перевірте, що джерело не вимкнене й іде на ту саму доріжку, що й етер. Самі ви чуєте його, коли в «Розширених властивостях аудіо» (Advanced Audio Properties) для нього вибрано «Монітор і вивід» (Monitor and Output).',
          ],
        })),
      card('Готові теми',
        el('p', { class: 'note', text: 'Одне натискання — і всі сповіщення в одному стилі. Потім усе можна підправити під себе.' }),
        themes),
      placeCard(settings, grid(field('Де на екрані', position), field('Розмір усіх сповіщень', slider(settings, 'scale', { min: 50, max: 300, step: 10, unit: ' %' }, shared.refresh))), save, () => {
        shared.refresh();
        for (const editor of editors) editor.refreshPreview();
      }),
      card('Загальне',
        grid(field('Розташування картинки', layout), field('Пауза між сповіщеннями, с', gap)),
        donatello,
        el('p', { class: 'note' }, 'Типово позначку знято: сповіщення про донати налаштовуються в самому Donatello й показує його віджет в OBS, а в чаті рядок «Підтримка» з\'являється однаково. Поставте позначку, лише якщо прибрали віджет Donatello з OBS і хочете наші сповіщення. Ключ Donatello — у розділі ', el('a', { href: '#donatello', text: '«Donatello»' }), '.')),
      card('Спільний вигляд',
        el('p', { class: 'note', text: 'Шрифт, заливка, обведення, тінь, підкладка й накладення для всіх видів. Будь-який вид може мати свій вигляд — у його налаштуваннях нижче.' }),
        field('Показати на прикладі', sample),
        shared.node,
        lookEditor(settings.look, shared.refresh, datalist)),
      el('h2', { class: 'alert-kinds-title', text: 'Види сповіщень' }),
      ...editors,
      el('details', { class: 'card' },
        el('summary', { text: 'Свій CSS для досвідчених' }),
        el('div', { class: 'stack' },
          el('p', { class: 'note', text: 'Діє лише на сторінці /alerts, тобто в OBS; перегляд тут його не показує. Класи: .alert-card, .alert-media, .alert-body, .alert-title, .alert-var, .alert-letter, .alert-comment, .particle, .p-confetti та інші. Зовнішні шрифти й картинки не завантажаться: так налаштовано захист сайту.' }),
          css)),
      el('div', { class: 'row sticky-save' }, el('button', { class: 'primary', type: 'button', text: 'Зберегти сповіщення', onclick: () => save(true) })));
  }
  draw();
  // Reading the chat aloud is the owner's: it installs voices on the server.
  return owner ? [root, ttsCard(), piperCard()] : [root];
}
