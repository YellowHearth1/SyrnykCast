// Streamer's tools that act on all platforms at once.
import { api, el, $ } from './common.js';
import { raidGuardForm } from './chat-shield.js';
import { momentForm } from './studio-moment.js';
import { stickerBansForm } from './sticker-bans.js';

const NAMES = { twitch: 'Twitch', youtube: 'YouTube', syrnykcast: 'Сайт' };

const check = (label, checked = true) => {
  const box = el('input', { type: 'checkbox', checked });
  const node = el('label', { class: 'check' }, box, label);
  node.box = box;
  return node;
};

/** One line per platform, so a partial failure is never hidden. */
function showResults(box, results) {
  box.replaceChildren(...results.map((item) => el('div', { class: 'list-row' },
    el('b', { class: 'grow', text: NAMES[item.platform] || item.platform }),
    el('span', { class: `pill ${item.ok ? 'ok' : 'bad'}`, text: item.ok ? 'виконано' : 'не вийшло' }),
    item.ok ? null : el('span', { class: 'note', text: item.detail }))));
}

async function send(box, action) {
  box.replaceChildren(el('p', { class: 'note', text: 'Виконую…' }));
  try {
    showResults(box, (await action()).results);
    return true;
  } catch (error) {
    box.replaceChildren(el('p', { class: 'err', text: error.message }));
    return false;
  }
}

function platformChoice() {
  const boxes = { syrnykcast: check('Сайт'), twitch: check('Twitch'), youtube: check('YouTube') };
  return { node: el('div', { class: 'row' }, ...Object.values(boxes)), chosen: () => Object.keys(boxes).filter((name) => boxes[name].box.checked) };
}

function announcementForm() {
  const text = el('textarea', { rows: 2, maxLength: 500, placeholder: 'Наприклад: за 10 хвилин починаємо нову гру' });
  const places = platformChoice();
  const result = el('div', {});
  return el('div', { class: 'stack' }, el('h3', { text: 'Оголошення' }), el('label', { class: 'field' }, 'Текст', text), places.node,
    el('button', { class: 'primary', type: 'button', text: 'Оголосити', onclick: async () => {
      if (await send(result, () => api('/api/v1/mod/announce', { method: 'POST', body: { text: text.value, platforms: places.chosen() } }))) text.value = '';
    } }), result);
}

function modesForm() {
  const options = { emote_only: check('Лише емоджі', false), followers_only: check('Лише послідовники', false), subscribers_only: check('Лише підписники', false), unique_messages: check('Без повторів', false) };
  const slow = el('input', { type: 'number', min: 0, max: 120, value: 0, inputMode: 'numeric' });
  const result = el('div', {});
  return el('div', { class: 'stack' }, el('h3', { text: 'Режими чату' }),
    el('p', { class: 'note', text: 'Повільний режим діє на сайті й Twitch, решта лише на Twitch. YouTube не дає змінювати режими через API.' }),
    ...Object.values(options), el('label', { class: 'field' }, 'Повільний режим, секунд', slow),
    el('button', { type: 'button', text: 'Застосувати', onclick: () => send(result, () => api('/api/v1/mod/chat-modes', { method: 'PUT', body: {
      ...Object.fromEntries(Object.entries(options).map(([name, node]) => [name, node.box.checked])), slow_seconds: Number(slow.value) || 0,
    } })) }), result);
}

function clearForm() {
  const places = platformChoice();
  const result = el('div', {});
  return el('details', { class: 'stack' }, el('summary', { text: 'Очистити чат' }), places.node,
    el('button', { class: 'danger', type: 'button', text: 'Очистити', onclick: () => confirm('Видалити всі повідомлення у вибраних чатах?') && send(result, () => api('/api/v1/mod/clear-chat', { method: 'POST', body: { platforms: places.chosen() } })) }), result);
}

/**
 * «Режим фільму» (requirement В-586): one button, and RustTheater blurs the picture for Twitch and
 * YouTube while the film plays on the site, as it does by itself for a film ordered in «Кінозал».
 */
function filmModeForm() {
  let on = false;
  const state = el('p', { class: 'note', role: 'status' });
  const button = el('button', { type: 'button', role: 'switch' });
  const draw = () => {
    button.setAttribute('aria-checked', String(on));
    button.className = on ? 'danger' : 'primary';
    button.textContent = on ? 'Вимкнути режим фільму' : 'Увімкнути режим фільму';
    state.textContent = on ? 'Увімкнено: Twitch і YouTube бачать розмиту картинку.' : 'Вимкнено: Twitch і YouTube бачать усе, як на сайті.';
  };
  button.addEventListener('click', async () => {
    button.disabled = true;
    try {
      on = (await api('/api/v1/admin/film-mode', { method: 'POST', body: { on: !on } })).film_mode;
      draw();
    } catch (error) { state.textContent = error.message; } finally { button.disabled = false; }
  });
  draw();
  api('/api/v1/cinema').then((board) => { on = board.film_mode; draw(); }).catch(() => {});
  return el('div', { class: 'stack' }, el('h3', { text: 'Режим фільму' }),
    el('p', { class: 'note', text: 'Фільм бачать лише глядачі сайту: RustTheater розмиває картинку для Twitch і YouTube. Для цього в RustTheater на вкладці «Звук і картинка» має стояти галочка, що вмикає розмиття саме під час фільму на SyrnykCast.' }),
    button, state);
}

export function setupTools(viewer) {
  const can = (permission) => viewer.permissions.includes(permission);
  const owner = viewer.roles?.includes('owner');
  const parts = [owner ? filmModeForm() : null, can('manage_stream') ? announcementForm() : null, can('manage_stream') ? momentForm() : null, can('manage_bot') ? modesForm() : null, can('manage_bot') ? raidGuardForm() : null, can('delete_messages') ? stickerBansForm() : null, can('ban') ? clearForm() : null].filter(Boolean);
  const box = $('#tools');
  box.hidden = !parts.length;
  $('#tools-body').replaceChildren(...parts);
}

/** Tells the streamer what happened to the title on the other platforms. */
export function showSyncResults(results) {
  showResults($('#sync-results'), results);
}
