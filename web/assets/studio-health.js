// «Що отримують глядачі» in the studio: what the site receives from OBS, quality by quality, and
// the problems a streamer cannot see from OBS itself (no sound, too few frames, a codec that not
// every browser plays). Everything comes from the site's own status, read again with each update.
import { api, el, $ } from './common.js';

/** Sound counts as missing only after this long into the broadcast; it starts a moment later. */
const SOUND_GRACE_MS = 10_000;
/** Fewer frames a second than this looks jerky. */
const FEW_FRAMES = 20;
/** Codecs every browser plays over WebRTC. */
const EVERY_BROWSER = ['h264', 'vp8'];
const CODEC_NAMES = { h264: 'H.264', h265: 'H.265', vp8: 'VP8', vp9: 'VP9', av1: 'AV1' };

const rate = (kbps) => (kbps >= 1000 ? `${(kbps / 1000).toFixed(1).replace('.', ',')} Мбіт/с` : `${kbps} кбіт/с`);

/** The owner also sees what the RTMP door noticed (`admin-rtmp.js`); others never ask for it. */
let ownerDoor = false;
let doorBFrames = false;
let doorTimer = null;

/** Turns on the owner's look at the RTMP door, read again while the broadcast runs. */
export function watchRtmpDoor() {
  ownerDoor = true;
}

async function readDoor() {
  try {
    const { status } = await api('/api/v1/admin/rtmp-ingest');
    doorBFrames = status.phase === 'receiving' && status.b_frames;
  } catch {
    doorBFrames = false;
  }
}

/** The problems to show, in words, for the status as it is now. */
export function healthProblems(status, now = Date.now(), bFrames = doorBFrames) {
  if (!status.live) return [];
  // Nothing comes at all: advice about the sound or the frames would only mislead.
  if (status.returning) return ['Від OBS уже кілька секунд нічого не надходить, картинка в глядачів стоїть. Перевірте інтернет на комп\'ютері з OBS. Коли зв\'язок повернеться, етер продовжиться сам.'];
  const problems = [];
  if (bFrames) problems.push('Етер по RTMP має B-кадри, а браузери їх погано показують. Зупиніть трансляцію, в OBS у «Вивід» поставте B-кадри: 0 і почніть знову.');
  const layers = status.layers || [];
  const started = status.live_since_ms ?? now;
  if (!status.audio_kbps && now - started >= SOUND_GRACE_MS) {
    problems.push('Звук не надходить. Перевірте в OBS, що джерела звуку не вимкнено, а в налаштуваннях виводу вибрано звук.');
  }
  const strongest = layers[0];
  if (strongest?.fps && strongest.fps < FEW_FRAMES) {
    problems.push(`Лише ${strongest.fps} кадрів за секунду: OBS не встигає кодувати або мережа губить пакети.`);
  }
  if (strongest?.keyframe_s) {
    problems.push(`Повний кадр (ключовий) надходить лише раз на ${strongest.keyframe_s} с. Якщо щось загубиться між OBS і сайтом, картинка в глядачів псується аж до наступного. В OBS: Налаштування → Вивід → Режим виводу «Розширений» → «Інтервал ключових кадрів»: 1 с.`);
  }
  const codec = strongest?.codec;
  if (codec && !EVERY_BROWSER.includes(codec)) {
    problems.push(`Кодек ${CODEC_NAMES[codec] || codec} відтворюють не всі браузери. Для всіх глядачів надійніший H.264.`);
  }
  return problems;
}

/** One row a quality: its size, frames, bitrate and codec. */
function layerRow(layer) {
  const size = layer.height ? `${layer.height}p` : 'Розмір невідомий';
  const parts = [layer.fps ? `${layer.fps} к/с` : '', layer.kbps ? rate(layer.kbps) : '', CODEC_NAMES[layer.codec] || layer.codec || ''].filter(Boolean);
  return el('div', { class: 'list-row' }, el('b', { class: 'grow', text: size }), el('span', { class: 'note', text: parts.join(', ') }));
}

let shownProblems = '';
let lastStatus = null;
let timer = null;

export function showHealth(status) {
  lastStatus = status;
  // Missing sound shows up with time, not only with a new status.
  if (!timer) timer = setInterval(() => lastStatus && showHealth(lastStatus), 5000);
  const card = $('#health');
  if (!card) return;
  card.hidden = !status.live;
  if (ownerDoor && status.live && !doorTimer) {
    readDoor();
    doorTimer = setInterval(readDoor, 10_000);
  }
  if (!status.live) {
    clearInterval(doorTimer);
    doorTimer = null;
    doorBFrames = false;
    shownProblems = '';
    return;
  }
  const layers = status.layers || [];
  $('#health-layers').replaceChildren(...(layers.length ? layers.map(layerRow) : [el('p', { class: 'note', text: 'Відео ще не надійшло.' })]),
    el('div', { class: 'list-row' }, el('b', { class: 'grow', text: 'Звук' }), el('span', { class: 'note', text: status.audio_kbps ? rate(status.audio_kbps) : 'немає' })));
  // Problems are redrawn only when they change, so a reader of the screen hears each once.
  const problems = healthProblems(status);
  const key = problems.join('\n');
  if (key !== shownProblems) {
    shownProblems = key;
    $('#health-problems').replaceChildren(...problems.map((text) => el('p', { class: 'err', text })));
  }
}
