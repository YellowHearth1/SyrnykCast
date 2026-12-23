// A tomato thrown at the stream for the channel's currency (requirement В-581). The viewer presses
// «Кинути помідор», then the spot of the video to aim at; every open page shows the splat there with
// the thrower's name. The spot goes as thousandths of the picture, so it lands on the same place
// in every player, whatever its size.
import { api, el, $ } from './common.js';
import { t, money } from './i18n.js';

/** How long a splat stays on the video, in milliseconds. */
const SPLAT_MS = 2600;

/** Draws one throw on this page's player. */
export function showSplat(throwData) {
  const player = $('#player');
  if (!player) return;
  const splat = el('span', { class: 'tomato-splat', role: 'img', 'aria-label': t('tomatoFrom').replace('{name}', throwData.name) },
    el('span', { class: 'tomato-mark', 'aria-hidden': 'true', text: '\u{1F345}' }),
    el('span', { class: 'tomato-name', text: throwData.name }));
  splat.style.left = `${throwData.x / 10}%`;
  splat.style.top = `${throwData.y / 10}%`;
  player.append(splat);
  setTimeout(() => splat.remove(), SPLAT_MS);
}

/** The button under the stream, and aiming at the video. `viewer` is null for a guest. */
export async function setupTomatoes(viewer, openLogin, known = null) {
  const player = $('#player');
  const anchor = $('#share');
  if (!player || !anchor) return { handle: () => {} };
  const label = el('span', {});
  // The mark is not a span: on a phone the buttons under the stream keep only their picture.
  const button = el('button', { class: 'share-button tomato-button', id: 'tomato', type: 'button', hidden: true },
    el('b', { class: 'tomato-mark', 'aria-hidden': 'true', text: '\u{1F345}' }), label);
  // Why a throw failed shows on the video, where the viewer is looking, and goes away by itself.
  const note = el('p', { class: 'tomato-note', role: 'status', hidden: true });
  anchor.before(button);
  player.append(note);
  let noteTimer = 0;
  let offer = null;
  let aiming = false;
  const say = (text) => {
    note.textContent = text;
    note.hidden = !text;
    clearTimeout(noteTimer);
    if (text) noteTimer = setTimeout(() => { note.hidden = true; }, 5000);
  };
  const stopAiming = () => {
    aiming = false;
    player.classList.remove('tomato-aiming');
    button.setAttribute('aria-pressed', 'false');
    label.textContent = t('tomatoThrow');
    button.setAttribute('aria-label', t('tomatoThrow'));
  };
  // The page already read the offer to decide whether to load this code; that answer starts it.
  const refresh = async (answer = null) => {
    offer = answer || await api('/api/v1/tomatoes').catch(() => null);
    button.hidden = !(offer?.enabled && offer.live);
    button.title = offer?.price ? t('tomatoPrice').replace('{price}', money(offer.price, offer.currency)) : t('tomatoFree');
    if (button.hidden) { stopAiming(); say(''); }
  };
  button.addEventListener('click', () => {
    if (!viewer) { openLogin(); return; }
    if (aiming) { stopAiming(); return; }
    aiming = true;
    player.classList.add('tomato-aiming');
    button.setAttribute('aria-pressed', 'true');
    label.textContent = t('tomatoAim');
    button.setAttribute('aria-label', t('tomatoAim'));
    say('');
  });
  // The aim is the spot of the picture under the pointer or the finger.
  player.addEventListener('pointerdown', async (event) => {
    if (!aiming) return;
    event.preventDefault();
    event.stopPropagation();
    stopAiming();
    const video = $('#video');
    const box = (video && !video.hidden ? video : player).getBoundingClientRect();
    const at = (value, start, size) => Math.round(Math.min(Math.max((value - start) / size, 0), 1) * 1000);
    try {
      await api('/api/v1/tomatoes', { method: 'POST', body: { x: at(event.clientX, box.left, box.width), y: at(event.clientY, box.top, box.height) } });
    } catch (error) {
      say(error.message);
    }
  }, true);
  document.addEventListener('keydown', (event) => { if (aiming && event.key === 'Escape') stopAiming(); });
  stopAiming();
  await refresh(known);
  return {
    handle(event) {
      if (event.t === 'tomato') showSplat(event.throw);
      else if (event.t === 'tomatoes_changed') refresh();
      else if (event.t === 'status' && Boolean(event.status?.live) !== Boolean(offer?.live)) refresh();
    },
  };
}
