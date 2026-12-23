// Chat read aloud for the streamer (В-640, slice 1). The server sends `speak` with the words to
// read for each message the streamer chose in «Озвучення чату»; this page reads them one after
// another with a voice of this computer that works without the network (`localService`), as a
// browser's network voices send the text away. A deleted message leaves the queue, and a
// moderator's «skip» (`speak_skip`) stops what is being read. Strings are Ukrainian like the
// rest of the streamer's tools.
import { api } from './common.js';

const MAX_QUEUE = 20;
const MAX_RECONNECT_MS = 15000;
const VOICE_KEY = 'syrnyk-tts-voice';
const $ = (id) => document.getElementById(id);
const state = $('tts-state');
const voiceBox = $('tts-voice');
const start = $('tts-start');
const skip = $('tts-skip');
const now = $('tts-now');
const synth = window.speechSynthesis;
const queue = [];
let current = null;
let started = false;
let enabled = false;

/** Voices of this computer only, Ukrainian first. */
function localVoices() {
  const voices = (synth?.getVoices() || []).filter((voice) => voice.localService);
  return voices.sort((a, b) => Number(b.lang.startsWith('uk')) - Number(a.lang.startsWith('uk')));
}

function fillVoices() {
  const voices = localVoices();
  const saved = localStorage.getItem(VOICE_KEY);
  voiceBox.replaceChildren(...voices.map((voice) => Object.assign(document.createElement('option'), {
    value: voice.voiceURI, textContent: `${voice.name} (${voice.lang})`, selected: voice.voiceURI === saved,
  })));
  voiceBox.disabled = !voices.length;
  showState();
}

function chosenVoice() {
  return localVoices().find((voice) => voice.voiceURI === voiceBox.value) || null;
}

function showState() {
  if (!enabled) { state.textContent = 'Озвучення вимкнено. Увімкніть його в панелі: «Сповіщення» → «Озвучення чату».'; return; }
  if (!synth) { state.textContent = 'Цей браузер не вміє читати текст уголос. Відкрийте сторінку в іншому браузері чи в OBS.'; return; }
  const voice = chosenVoice();
  if (!voice) { state.textContent = 'На цьому комп\'ютері немає голосу, що працює без інтернету. Встановіть голос у системі й оновіть сторінку.'; return; }
  const ukrainian = voice.lang.startsWith('uk') ? '' : ' Українського голосу немає, тож читатиме цей.';
  state.textContent = started ? `Читаю повідомлення, у черзі: ${queue.length}.${ukrainian}` : `Натисніть «Почати читати».${ukrainian}`;
}

function next() {
  if (!started || current || !queue.length) { showState(); return; }
  const voice = chosenVoice();
  if (!voice) { showState(); return; }
  current = queue.shift();
  const utterance = new SpeechSynthesisUtterance(`${current.author}: ${current.text}`);
  utterance.voice = voice;
  utterance.lang = voice.lang;
  const done = () => { current = null; now.textContent = ''; skip.disabled = true; next(); };
  utterance.onend = done;
  utterance.onerror = done;
  now.textContent = `${current.author}: ${current.text}`;
  skip.disabled = false;
  synth.speak(utterance);
  showState();
}

function stopCurrent() {
  if (current) synth?.cancel();
}

export function handle(event) {
  if (event.t === 'speak') {
    enabled = true;
    queue.push({ id: event.id, author: event.author, text: event.text });
    while (queue.length > MAX_QUEUE) queue.shift();
    next();
  } else if (event.t === 'speak_skip') {
    stopCurrent();
  } else if (event.t === 'deleted') {
    const index = queue.findIndex((item) => item.id === event.id);
    if (index >= 0) queue.splice(index, 1);
    if (current?.id === event.id) stopCurrent();
    showState();
  }
}

function connect(delay = 1000) {
  const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
  const socket = new WebSocket(`${scheme}://${location.host}/api/v1/ws`);
  let opened = false;
  socket.onopen = () => { opened = true; };
  socket.onmessage = (event) => handle(JSON.parse(event.data));
  socket.onclose = () => setTimeout(() => connect(opened ? 1000 : Math.min(delay * 2, MAX_RECONNECT_MS)), opened ? 1000 : delay);
}

voiceBox.addEventListener('change', () => { localStorage.setItem(VOICE_KEY, voiceBox.value); showState(); });
start.addEventListener('click', () => {
  started = !started;
  start.textContent = started ? 'Зупинити' : 'Почати читати';
  if (!started) { queue.length = 0; stopCurrent(); }
  next();
});
skip.addEventListener('click', stopCurrent);
// OBS reads without a press: its browser lets a page speak at once.
if (/OBS/.test(navigator.userAgent)) { started = true; start.textContent = 'Зупинити'; }
synth?.addEventListener?.('voiceschanged', fillVoices);
enabled = Boolean((await api('/api/v1/tts').catch(() => null))?.enabled);
fillVoices();
document.getElementById('tts').dataset.ready = 'true';
connect();
