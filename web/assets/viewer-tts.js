// The chat read aloud on a viewer's own page (В-640, slice 2). The streamer decides in «Озвучення
// чату» whether viewers may have it and whether it starts on; each `speak` event says so. The page
// loads this module only when such an event arrives, then shows a button with its own volume in
// the player. It speaks with this device's voices that work without the network
// (`localService`), as a browser's network voices send the text away, or with the server's voice
// the streamer chose (`voice` in the event), played as a sound file. The viewer's choice stays in
// this browser.
import { el } from './common.js';
import { t } from './i18n.js';

const KEY = 'syrnyk-viewer-tts';
const MAX_QUEUE = 20;
const synth = window.speechSynthesis;

function load() {
  try {
    const saved = JSON.parse(localStorage.getItem(KEY) || '{}');
    return { on: typeof saved.on === 'boolean' ? saved.on : null, volume: Number.isFinite(saved.volume) ? Math.min(100, Math.max(0, saved.volume)) : 80 };
  } catch {
    return { on: null, volume: 80 };
  }
}

/** This device's offline voices, the page's language first. */
function voice() {
  const language = document.documentElement.lang || 'uk';
  const voices = (synth?.getVoices() || []).filter((item) => item.localService);
  return voices.find((item) => item.lang.toLowerCase().startsWith(language)) || voices[0] || null;
}

/** Builds the control and returns the handler for chat events; nothing at all without speech. */
export function setupReading() {
  const speech = Boolean(synth) && typeof SpeechSynthesisUtterance === 'function';
  if (!speech && typeof Audio !== 'function') return null;
  const prefs = load();
  const queue = [];
  let mode = 'off';
  let current = null;
  let waitingForTouch = false;
  /** The server's voice for this message, when the streamer chose one. */
  let serverVoice = '';
  const player = new Audio();
  const cancel = () => {
    if (!current) return;
    if (current.voice) {
      const done = player.onended;
      player.pause();
      done?.();
    } else {
      synth?.cancel();
    }
  };

  const button = el('button', { class: 'control', id: 'tts', type: 'button', 'aria-pressed': 'false', 'aria-label': t('ttsViewer'), title: t('ttsViewer') });
  button.innerHTML = '<svg class="icon" aria-hidden="true"><use href="/assets/icons.svg#message-text-outline"></use></svg>';
  const volume = el('input', { class: 'volume-slider', id: 'tts-volume', type: 'range', min: '0', max: '100', step: '1', value: String(prefs.volume), 'aria-label': t('ttsViewerVolume') });
  const control = el('div', { class: 'volume tts-control', hidden: true }, button, volume);
  const controls = document.querySelector('.player-controls');
  controls?.insertBefore(control, controls.querySelector('.spacer'));

  const on = () => mode !== 'off' && (prefs.on ?? mode === 'on');
  const save = () => localStorage.setItem(KEY, JSON.stringify(prefs));

  function show() {
    control.hidden = mode === 'off';
    button.setAttribute('aria-pressed', String(on()));
    const silent = on() && !serverVoice && !(speech && voice());
    button.title = silent ? t('ttsViewerNoVoice') : t('ttsViewer');
    volume.hidden = !on();
  }

  function stop() {
    queue.length = 0;
    cancel();
  }

  /** Plays the server's reading of the message; the first touch starts sound, as for speech. */
  function play(item) {
    current = item;
    const done = (failure) => {
      player.onended = null;
      player.onerror = null;
      if (failure?.name === 'NotAllowedError') {
        queue.unshift(item);
        waitingForTouch = true;
        addEventListener('pointerdown', () => { waitingForTouch = false; next(); }, { once: true });
      }
      current = null;
      next();
    };
    player.onended = () => done();
    player.onerror = () => done();
    player.volume = prefs.volume / 100;
    player.src = `/api/v1/tts/speech/${encodeURIComponent(item.id)}?voice=${encodeURIComponent(item.voice)}`;
    player.play().catch(done);
  }

  function next() {
    if (!on() || current || !queue.length || waitingForTouch) return;
    if (queue[0].voice) { play(queue.shift()); return; }
    if (!speech) { queue.shift(); next(); return; }
    const chosen = voice();
    if (!chosen) { queue.length = 0; show(); return; }
    current = queue.shift();
    const utterance = new SpeechSynthesisUtterance(`${current.author}: ${current.text}`);
    utterance.voice = chosen;
    utterance.lang = chosen.lang;
    utterance.volume = prefs.volume / 100;
    const done = (event) => {
      // A browser speaks only after the viewer touched the page; the first touch starts it.
      if (event?.error === 'not-allowed') {
        queue.unshift(current);
        waitingForTouch = true;
        addEventListener('pointerdown', () => { waitingForTouch = false; next(); }, { once: true });
      }
      current = null;
      next();
    };
    utterance.onend = () => done();
    utterance.onerror = done;
    synth.speak(utterance);
  }

  button.addEventListener('click', () => {
    prefs.on = !on();
    save();
    if (!prefs.on) stop();
    show();
    next();
  });
  volume.addEventListener('input', () => {
    prefs.volume = Number(volume.value);
    save();
  });
  synth?.addEventListener?.('voiceschanged', show);

  return {
    handle(event) {
      if (event.t === 'speak') {
        mode = ['choice', 'on'].includes(event.viewers) ? event.viewers : 'off';
        serverVoice = typeof event.voice === 'string' ? event.voice : '';
        show();
        if (!on()) { stop(); return; }
        queue.push({ id: event.id, author: event.author, text: event.text, voice: serverVoice });
        while (queue.length > MAX_QUEUE) queue.shift();
        next();
      } else if (event.t === 'speak_skip') {
        cancel();
      } else if (event.t === 'deleted') {
        const index = queue.findIndex((item) => item.id === event.id);
        if (index >= 0) queue.splice(index, 1);
        if (current?.id === event.id) cancel();
      }
    },
  };
}
