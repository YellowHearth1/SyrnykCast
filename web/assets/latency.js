// Compares SyrnykCast with another player by reading the time code from the screen.
import { BAND_HEIGHT, BAND_TOP, columnsFromPixels, decodeCells, latencyFrom } from './latency-code.js';
import { serverClockOffset } from './latency-clock.js';
import { $, el } from './common.js';

const params = new URLSearchParams(location.search);
const selfTest = params.get('second') === 'self';
const selfDelayMs = Number(params.get('delay') || 0);
const KEPT_SAMPLES = 600;
const BAND_PIXELS = [480, 24];
const STATS_MS = 500;
const LOCK_LOST_AFTER = 90;

let clockOffset = 0;
const legs = { own: [], ownScreen: [], secondScreen: [] };
const scratch = document.createElement('canvas');
[scratch.width, scratch.height] = BAND_PIXELS;
const scratchContext = scratch.getContext('2d', { willReadFrequently: true });

function record(name, nowMs, source, sx, sy, sw, sh) {
  scratchContext.drawImage(source, sx, sy, sw, sh, 0, 0, BAND_PIXELS[0], BAND_PIXELS[1]);
  const { data } = scratchContext.getImageData(0, 0, BAND_PIXELS[0], BAND_PIXELS[1]);
  const low = decodeCells(columnsFromPixels(data, BAND_PIXELS[0], BAND_PIXELS[1]));
  if (low === null) return false;
  const latency = latencyFrom(nowMs + clockOffset, low);
  if (latency === null) return false;
  legs[name].push(latency);
  if (legs[name].length > KEPT_SAMPLES) legs[name].shift();
  return true;
}

function onEveryFrame(video, callback) {
  const tick = (_, metadata) => { callback(metadata); video.requestVideoFrameCallback(tick); };
  video.requestVideoFrameCallback(tick);
}

async function connect(video, delayMs = 0) {
  const pc = new RTCPeerConnection({ bundlePolicy: 'max-bundle' });
  pc.addTransceiver('video', { direction: 'recvonly' });
  pc.addTransceiver('audio', { direction: 'recvonly' });
  const stream = new MediaStream();
  pc.ontrack = (event) => {
    stream.addTrack(event.track);
    if ('jitterBufferTarget' in event.receiver) event.receiver.jitterBufferTarget = delayMs;
    video.srcObject = stream;
    video.play().catch(() => {});
  };
  await pc.setLocalDescription(await pc.createOffer());
  const response = await fetch('/whep', { method: 'POST', headers: { 'Content-Type': 'application/sdp' }, body: pc.localDescription.sdp });
  if (!response.ok) throw new Error('Сервер не прийняв плеєр. Перевірте, чи запущено трансляцію.');
  await pc.setRemoteDescription({ type: 'answer', sdp: await response.text() });
}

function openSecondPlayer(channel) {
  const frame = $('#second-frame');
  if (selfTest) {
    const video = el('video', { autoplay: true, muted: true, playsInline: true });
    frame.replaceChildren(video);
    $('#second-title').textContent = `Перевірка інструмента, штучна затримка ${selfDelayMs} мс`;
    return connect(video, selfDelayMs);
  }
  const url = new URL('https://player.twitch.tv/');
  url.search = new URLSearchParams({ channel, parent: location.hostname, muted: 'true', autoplay: 'true' }).toString();
  frame.replaceChildren(el('iframe', { src: url.href, title: 'Плеєр Twitch', allow: 'autoplay', referrerPolicy: 'origin' }));
  return Promise.resolve();
}

/** Possible ways the captured picture maps onto this page: a tab, a window or a whole screen. */
function mappings(width) {
  const chrome = Math.max(0, window.outerHeight - window.innerHeight);
  const side = Math.max(0, (window.outerWidth - window.innerWidth) / 2);
  return [
    { scale: width / window.innerWidth, x: 0, y: 0 },
    { scale: width / window.outerWidth, x: side, y: chrome },
    { scale: width / window.screen.width, x: window.screenX + side, y: window.screenY + chrome },
  ];
}

function bandRect(element, mapping) {
  const box = element.getBoundingClientRect();
  return [(box.left + mapping.x) * mapping.scale, (box.top + box.height * BAND_TOP + mapping.y) * mapping.scale,
    box.width * mapping.scale, box.height * BAND_HEIGHT * mapping.scale];
}

async function startCapture() {
  const stream = await navigator.mediaDevices.getDisplayMedia({
    video: { frameRate: { ideal: 60 }, displaySurface: 'browser' }, audio: false,
    preferCurrentTab: true, selfBrowserSurface: 'include', surfaceSwitching: 'exclude',
  });
  const video = el('video', { muted: true, playsInline: true });
  video.srcObject = stream;
  await video.play();
  let locked = null;
  let misses = 0;
  onEveryFrame(video, (metadata) => {
    const now = performance.timeOrigin + (metadata.captureTime ?? metadata.expectedDisplayTime);
    const candidates = locked ? [locked] : mappings(video.videoWidth);
    let found = false;
    for (const mapping of candidates) {
      const own = record('ownScreen', now, video, ...bandRect($('#own-frame'), mapping));
      const second = record('secondScreen', now, video, ...bandRect($('#second-frame'), mapping));
      if (own || second) { locked = mapping; found = true; break; }
    }
    misses = found ? 0 : misses + 1;
    if (misses > LOCK_LOST_AFTER) locked = null;
  });
}

function summary(values) {
  if (!values.length) return null;
  const sorted = [...values].sort((a, b) => a - b);
  return { median: sorted[Math.floor(sorted.length / 2)], high: sorted[Math.floor(sorted.length * 0.9)], count: sorted.length };
}

const seconds = (ms) => `${(ms / 1000).toFixed(2)} с`;

function resultText(own, ownScreen, second) {
  if (!ownScreen || !second || ownScreen.count < 30 || second.count < 30) return '';
  const difference = second.median - ownScreen.median;
  const name = selfTest ? 'другий плеєр' : 'Twitch';
  if (Math.abs(difference) < 100) return `SyrnykCast і ${name} працюють майже однаково.`;
  return difference > 0 ? `SyrnykCast випереджає: ${name} відстає на ${seconds(difference)}.` : `SyrnykCast відстає від ${name} на ${seconds(-difference)}.`;
}

function renderStats() {
  const rows = [['SyrnykCast, напряму', legs.own], ['SyrnykCast на екрані', legs.ownScreen], [selfTest ? 'Другий плеєр на екрані' : 'Twitch на екрані', legs.secondScreen]];
  $('#stats').replaceChildren(...rows.map(([title, values]) => {
    const item = summary(values);
    return el('tr', {}, ...[title, item ? seconds(item.median) : '—', item ? seconds(item.high) : '—', item ? String(item.count) : '0'].map((text) => el('td', { text })));
  }));
  const verdict = resultText(summary(legs.own), summary(legs.ownScreen), summary(legs.secondScreen));
  $('#verdict').textContent = verdict;
  $('#copy').hidden = !verdict;
}

function reportText() {
  const lines = Object.entries(legs).map(([name, values]) => `${name}: ${JSON.stringify(summary(values))}`);
  return [`SyrnykCast latency test, ${new Date().toISOString()}`, navigator.userAgent, $('#verdict').textContent, ...lines].join('\n');
}

function fail(error) { $('#error').textContent = error.message; $('#error').hidden = false; }

async function openPlayers(event) {
  event.preventDefault();
  $('#error').hidden = true;
  const channel = $('#channel').value.trim().toLowerCase();
  if (!selfTest && !/^[a-z0-9_]{3,25}$/.test(channel)) { fail(new Error('Вкажіть назву каналу Twitch.')); return; }
  try {
    localStorage.setItem('latency-channel', channel);
  } catch { /* remembering the channel is only a convenience */ }
  try {
    await connect($('#own'));
    await openSecondPlayer(channel);
    $('#capture').disabled = false;
  } catch (error) { fail(error); }
}

async function main() {
  try { $('#channel').value = localStorage.getItem('latency-channel') || ''; } catch { /* storage may be blocked */ }
  $('#hint').querySelector('code').textContent = `${location.origin}/latency/source`;
  if (selfTest) $('#channel').disabled = true;
  clockOffset = await serverClockOffset().catch(() => 0);
  const own = $('#own');
  onEveryFrame(own, (metadata) => {
    if (own.videoWidth) record('own', performance.timeOrigin + metadata.expectedDisplayTime, own, 0, own.videoHeight * BAND_TOP, own.videoWidth, own.videoHeight * BAND_HEIGHT);
  });
  $('#setup').addEventListener('submit', openPlayers);
  $('#capture').addEventListener('click', () => startCapture().then(() => { $('#capture').disabled = true; }).catch(() => fail(new Error('Браузер не дозволив захоплення. Виберіть цю вкладку або вікно.'))));
  $('#copy').addEventListener('click', () => navigator.clipboard.writeText(reportText()).then(() => { $('#copy').textContent = 'Скопійовано'; }));
  setInterval(renderStats, STATS_MS);
  renderStats();
}

main();
