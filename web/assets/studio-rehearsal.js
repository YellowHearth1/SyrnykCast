// «Пробний етер» in the Studio: the streamer sees what the site gets from OBS before anyone else
// does, and then opens the same broadcast to everyone with one press.
import { api, el, $, formatTime } from './common.js';
import { fill, t } from './i18n.js';
import { Player } from './player.js';

/** While a rehearsal is on, the card follows OBS; otherwise it only learns that another person of the team began one. */
const ON_MS = 2000;
const OFF_MS = 30_000;

let view = { on: false, status: { live: false } };
/** Viewers watch now or wait for OBS to come back: nothing to rehearse. */
let onAir = false;
let changed = () => {};
let parts = null;
let player = null;
let timer = null;

/** What OBS sends in the rehearsal, for the studio's own signs; null outside of one. */
export const rehearsalStatus = () => (view.on && view.status.live ? view.status : null);

function hidePicture() {
  player?.setLive(false);
  player = null;
  parts.picture.hidden = true;
  parts.picture.replaceChildren();
}

function showPicture() {
  const video = el('video', { muted: true, autoplay: true, playsInline: true, controls: true });
  video.muted = true;
  const message = el('p', { class: 'note', role: 'status' });
  const quality = el('select', { 'aria-label': t('rehearsalQuality') });
  quality.addEventListener('change', () => player?.chooseQuality(quality.value));
  parts.picture.replaceChildren(video, message, quality);
  parts.picture.hidden = false;
  player = new Player({ video, message });
  // The strongest quality, as it comes from OBS, until the streamer looks at a lighter one.
  player.mode = 'high';
  player.setLive(true);
}

/** The qualities to look at one by one; a single one needs no choice. */
function showQualities() {
  const quality = $('select', parts.picture);
  if (!quality) return;
  const heights = [...new Set((view.status.layers || []).map((layer) => layer.height).filter(Boolean))];
  const key = heights.join();
  quality.hidden = heights.length < 2;
  if (quality.dataset.heights === key) return;
  quality.dataset.heights = key;
  const before = quality.value;
  quality.replaceChildren(el('option', { value: 'high', text: t('rehearsalStrongest') }), ...heights.map((height) => el('option', { value: `h:${height}`, text: `${height}p` })));
  if ([...quality.options].some((option) => option.value === before)) quality.value = before;
}

function show() {
  const live = view.on && view.status.live;
  parts.card.hidden = onAir && !view.on;
  if (!live && player) hidePicture();
  parts.state.textContent = live ? t('rehearsalLive') : view.on ? fill('rehearsalWaits', { time: formatTime(view.off_at_ms) }) : t('rehearsalIntro');
  parts.begin.hidden = view.on;
  parts.end.hidden = !view.on || live;
  parts.look.hidden = !live;
  parts.look.textContent = t(player ? 'rehearsalHide' : 'rehearsalLook');
  parts.open.hidden = !live;
  showQualities();
  changed();
}

async function load() {
  clearTimeout(timer);
  try {
    // Another tab in front: the picture and the numbers can wait.
    if (!document.hidden || view.on) view = await api('/api/v1/admin/rehearsal');
    show();
  } catch { /* The next look tries again. */ }
  clearTimeout(timer);
  timer = setTimeout(load, view.on ? ON_MS : OFF_MS);
}

async function turn(on) {
  const buttons = [parts.begin, parts.end, parts.open];
  buttons.forEach((button) => { button.disabled = true; });
  parts.note.textContent = '';
  try {
    const opened = !on && view.status.live;
    view = await api('/api/v1/admin/rehearsal', { method: 'PUT', body: { on } });
    if (opened) onAir = true;
    show();
    load();
  } catch (error) {
    parts.note.textContent = error.message;
  } finally {
    buttons.forEach((button) => { button.disabled = false; });
  }
}

/** The broadcast everyone sees began or ended. */
export function publicBroadcast(on) {
  if (onAir === on) return;
  onAir = on;
  if (parts) load();
}

/** Builds the card for those who run the stream; `onChange` redraws the studio's signs. */
export function setupRehearsal(viewer, onChange) {
  if (!viewer.permissions.includes('manage_stream')) return;
  changed = onChange;
  const button = (id, key, onclick, className = '') => el('button', { type: 'button', id, class: className, text: t(key), onclick });
  parts = {
    card: $('#rehearsal'),
    state: el('p', { class: 'note', role: 'status' }),
    picture: el('div', { class: 'stack rehearsal-picture', hidden: true }),
    begin: button('rehearsal-begin', 'rehearsalBegin', () => turn(true)),
    look: button('rehearsal-look', 'rehearsalLook', () => { if (player) hidePicture(); else showPicture(); show(); }),
    open: button('rehearsal-open', 'rehearsalOpen', () => confirm(t('rehearsalOpenAsk')) && turn(false), 'primary'),
    end: button('rehearsal-end', 'rehearsalEnd', () => turn(false)),
    note: el('p', { class: 'err', role: 'alert' }),
  };
  parts.card.replaceChildren(el('h2', { text: t('rehearsalTitle') }), parts.state, parts.picture,
    el('div', { class: 'row' }, parts.begin, parts.look, parts.open, parts.end), parts.note);
  load();
}
