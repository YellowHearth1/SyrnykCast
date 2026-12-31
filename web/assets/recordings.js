// The recordings page (requirement В-708): past broadcasts the site keeps, and a player that
// shows each one on a single timeline across its parts.
import { guardRegion } from './region-gate.js';
import { $, api, el } from './common.js';
import { language, t } from './i18n.js';
import { PartPlayer, clock } from './recording-player.js';
import { shareButton } from './share-link.js';
import { fullScreen, playerKeys, press } from './player-keys.js';

guardRegion();

// Strings live in locales/ under keys that start with «rec» (В-744).
const tr = (key) => t(`rec${key[0].toUpperCase()}${key.slice(1)}`);
const locale = language === 'en' ? 'en-GB' : language;

const video = $('#video');
const seek = $('#seek');
const time = $('#time');
const play = $('#play');
const mute = $('#mute');
let dragging = false;
let currentRecording = 0;
/** The chat of the broadcast beside its recording; its code loads only where the owner shows it. */
let chat = null;
/** Marks the chapter on the screen; does nothing in a recording without chapters. */
let markChapter = () => {};

const player = new PartPlayer(video, () => {
  if (!dragging) seek.value = String(Math.floor(player.time));
  time.textContent = `${clock(player.time)} / ${clock(player.duration)}`;
  play.textContent = player.playing ? tr('pause') : tr('play');
  chat?.show(player.time);
  markChapter(player.time);
});

function texts() {
  document.title = document.title.replace(/^[^·]+/, `${tr('title')} `);
  $('h1').textContent = tr('title');
  $('#back').textContent = tr('back');
  seek.setAttribute('aria-label', tr('seek'));
  play.textContent = tr('play');
  mute.textContent = tr('mute');
  $('#full').textContent = tr('full');
  $('#keys-note').textContent = tr('keys');
  $('#upscale').textContent = tr('upscale');
  $('#clip').textContent = tr('clip');
  $('#upscale-note').textContent = tr('upscaleNote');
}

/**
 * Sharper enlargement on the viewer's graphics card (requirement В-734), loaded with the first
 * recording watched; on by default unless the device is weak, and the choice is remembered.
 */
let upscaler = null;
async function setupUpscale() {
  if (upscaler) return;
  const { Upscaler, weakDevice } = await import('./fsr.js');
  upscaler = new Upscaler(video, $('#upscale-canvas'));
  const button = $('#upscale');
  if (!upscaler.supported) return;
  const saved = localStorage.getItem('syrnyk-upscale');
  let wanted = saved ? saved === '1' : !weakDevice();
  const apply = () => {
    button.setAttribute('aria-pressed', String(wanted));
    upscaler.setEnabled(wanted);
    // Offered only when the recording is drawn bigger than it is (480p on a 1080p screen), as on
    // the live page; a phone showing a 720p recording smaller has nothing to enlarge.
    const shown = video.clientHeight * (window.devicePixelRatio || 1);
    const enlarged = video.videoHeight > 0 && video.videoHeight < shown * 0.95;
    button.hidden = !enlarged;
    $('#upscale-note').hidden = !enlarged;
  };
  button.addEventListener('click', () => { wanted = !wanted; localStorage.setItem('syrnyk-upscale', wanted ? '1' : '0'); apply(); });
  video.addEventListener('loadedmetadata', apply);
  window.addEventListener('resize', apply);
  apply();
}

async function openChat(id, shown) {
  $('#chat').hidden = !shown;
  if (!shown) { chat = null; return; }
  const { RecordingChat, chatTitle } = await import('./recording-chat.js');
  $('#chat-title').textContent = chatTitle();
  const opened = new RecordingChat($('#chat-list'));
  await opened.open(id);
  if (id === currentRecording) { chat = opened; chat.show(player.time); }
}

/** The link to a recording, at the moment on the screen once it is past the beginning. */
function recordingLink() {
  const at = Math.floor(player.time);
  return { title: $('#watch-title').textContent, url: `${location.origin}/recordings?id=${currentRecording}${at > 5 ? `&t=${at}` : ''}` };
}

async function watch(recording, at = 0) {
  const error = $('#watch-error');
  error.hidden = true;
  const { parts, duration, chat: withChat, chapters } = await api(`/api/v1/recordings/${recording.id}/parts`);
  $('#watch').hidden = false;
  $('#watch-title').textContent = recording.title || tr('untitled');
  currentRecording = recording.id;
  $('#chapters').hidden = true;
  markChapter = () => {};
  setupUpscale().catch(() => {});
  if (!parts.length) {
    error.textContent = tr('noParts');
    error.hidden = false;
    return;
  }
  seek.max = String(Math.ceil(duration));
  history.replaceState(null, '', `?id=${recording.id}`);
  openChat(recording.id, withChat).catch(() => { $('#chat').hidden = true; });
  if (chapters.length) {
    import('./recording-chapters.js').then(({ showChapters }) => {
      if (currentRecording === recording.id) markChapter = showChapters($('#chapters'), chapters, (to) => player.seek(to));
    }).catch(() => {});
  }
  await player.open(recording.id, parts);
  if (at > 0 && at < duration) await player.seek(at);
  $('#watch').scrollIntoView({ block: 'start' });
}

function item(recording) {
  const when = new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(recording.started_at));
  const length = recording.duration_ms ? clock(recording.duration_ms / 1000) : '';
  // A picture from the recording; without one the row is only words.
  const cover = el('img', { class: 'recording-cover', src: `/api/v1/recordings/${recording.id}/cover`, alt: '', width: 160, height: 90, loading: 'lazy' });
  cover.addEventListener('error', () => cover.remove());
  return el('li', { class: 'recording-item' }, cover,
    el('div', { class: 'grow' },
      el('b', { text: recording.title || tr('untitled') }),
      el('small', { text: [when, length].filter(Boolean).join(' · ') })),
    el('button', { type: 'button', text: tr('watch'), onclick: () => watch(recording) }));
}

async function start() {
  texts();
  seek.addEventListener('input', () => { dragging = true; time.textContent = `${clock(Number(seek.value))} / ${clock(player.duration)}`; });
  seek.addEventListener('change', async () => { await player.seek(Number(seek.value)); dragging = false; });
  play.addEventListener('click', () => player.toggle());
  mute.addEventListener('click', () => { video.muted = !video.muted; mute.textContent = video.muted ? tr('unmute') : tr('mute'); });
  $('#full').addEventListener('click', () => $('.recording-frame').requestFullscreen?.());
  $('#clip').addEventListener('click', () => import('./clip-panel.js').then(({ openClipPanel }) => openClipPanel({
    after: $('.recording-controls'), end: player.time, height: video.videoHeight || 0, source: { recording: currentRecording },
  })));
  video.addEventListener('error', () => { $('#watch-error').textContent = tr('unplayable'); $('#watch-error').hidden = false; });
  $('#clip').after(shareButton(recordingLink));
  const step = (seconds) => () => { if ($('#watch').hidden) return false; player.seek(player.time + seconds); return true; };
  playerKeys('#watch', {
    KeyK: press('#play'), Space: press('#play'), KeyM: press('#mute'), KeyF: fullScreen('#full'),
    ArrowLeft: step(-10), KeyJ: step(-10), ArrowRight: step(10), KeyL: step(10),
  });
  let recordings;
  try {
    ({ recordings } = await api('/api/v1/recordings'));
  } catch {
    $('#list-note').textContent = tr('failed');
    return;
  }
  $('#list-note').textContent = recordings.length ? '' : tr('empty');
  $('#list-note').hidden = recordings.length > 0;
  $('#list').replaceChildren(...recordings.map(item));
  const query = new URLSearchParams(location.search);
  const wanted = Number(query.get('id'));
  const chosen = recordings.find((recording) => recording.id === wanted);
  if (chosen) await watch(chosen, Number(query.get('t')) || 0);
}

start();
