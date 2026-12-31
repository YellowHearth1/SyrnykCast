// The constructor of the cards under the stream (В-575, В-709): the cards stand on the page's own grid
// of twelve columns. A card is dragged to another place, its right edge sets the width and its top
// edge the empty room above; the same is done with fields, buttons and keys. What the cards hold is
// not drawn, only their names, so their real heights show on the site.
//
// Loaded with import() when the constructor is opened (В-706).
import { api, el } from './common.js';
import { flash } from './admin-ui.js';
import { loadStyle, stageSheet } from './admin-stage.js';
import { COLUMNS, FIXED, MIN_WIDTH, USUAL_WIDTH, columnsOf, placeInOrder, placeTile } from './about-tiles.js';

const MAX_ABOVE = 600;
/** Pixels of a step of the room above with the keys. */
const ABOVE_STEP = 10;
/** A press that moves less is only a choice of the card. */
const DRAG_FROM = 5;
const MAX_HISTORY = 100;
/** The board's inner margin and the space between the columns, as tiles-editor.css and app.css have them. */
const PADDING = 16;
const GAP = 12;
const MOD = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent) ? '⌘' : 'Ctrl';

const WIDTHS = [[3, 'Чверть'], [4, 'Третина'], [6, 'Половина'], [8, 'Дві третини'], [12, 'Увесь ряд']];
const KEYS = [['← →', 'на одну колонку'], ['↑ ↓', 'перед попередньою чи після наступної'], ['Shift + ← →', 'вужча чи ширша'],
  ['Shift + ↑ ↓', `відступ згори на ${ABOVE_STEP} px`], ['Delete', 'звичайний розмір і місце'], ['Esc', 'скасувати перетягування'], [`${MOD}+Z`, 'скасувати'], [`${MOD}+Shift+Z`, 'повторити']];

const clamp = (value, min, max) => Math.min(max, Math.max(min, value));

/**
 * The cards the page shows now, from the same answers the page draws them from; the rest are switched
 * off or have nothing to show yet.
 */
async function shownCards(settings) {
  const [about, cinema, ratings] = await Promise.all(['/api/v1/about', '/api/v1/cinema', '/api/v1/ratings?period=month'].map((path) => api(path).catch(() => null)));
  const goal = about?.goal || {};
  const shown = {
    [FIXED]: about?.support_banner?.enabled && about.support_banner.links?.length,
    cinema: cinema?.now || cinema?.planned?.length,
    support_board: about?.board?.enabled && (about.board.top?.length || about.board.recent?.length),
    jar: goal.jar || goal.jar_choice,
    envelope: goal.envelope,
    goal_archive: goal.archive?.length,
    intro: settings.tagline || settings.social_links?.length,
    rules: settings.chat_rules,
    ratings: ratings?.enabled && Object.values(ratings).some((list) => Array.isArray(list) && list.length),
    fund_goal: goal.goal,
    channel_goals: about?.channel_goals?.goals?.length,
    subscribers: about?.subscribers?.length,
    own_site: about?.own_site?.url,
    latest: about?.latest?.video || about?.latest?.post || about?.latest?.spotify,
    site_qr: about?.qr?.site,
  };
  return new Set([...Object.keys(shown).filter((id) => shown[id]), ...settings.panels.map((panel) => `panel:${panel.id}`)]);
}

/**
 * Opens the constructor. `names` are the built-in cards' names by id, `settings` the site's settings,
 * `placed` the stored `{ order, tiles }`, and `saved(placed)` gets what the server kept.
 */
export async function openTiles({ names, settings, placed, saved }) {
  loadStyle('layout-editor.css');
  loadStyle('tiles-editor.css');
  const shown = await shownCards(settings);
  const title = (id) => names[id] || settings.panels.find((panel) => `panel:${panel.id}` === id)?.title || 'Панель';
  const wide = (id) => id === 'intro' || Boolean(settings.panels.find((panel) => `panel:${panel.id}` === id)?.wide);

  // Every card has a place of its own here; on the page the unnamed ones stand with their card.
  const everything = [FIXED, 'cinema', 'support_board', 'jar', 'envelope', 'goal_archive', 'intro', 'rules', ...settings.panels.map((panel) => `panel:${panel.id}`),
    'ratings', 'fund_goal', 'channel_goals', 'subscribers', 'own_site', 'latest', 'site_qr'];
  const last = await api('/api/v1/support-banner').then((banner) => banner.position === 'last').catch(() => false);
  const startOrder = (order) => everything.map((id, at) => [placeInOrder(id, order, last), at, id]).sort((a, b) => a[0] - b[0] || a[1] - b[1]).map(([, , id]) => id);

  const state = { order: startOrder(placed.order), tiles: structuredClone(placed.tiles || {}), selected: null, all: false };
  const history = [];
  let at = -1;
  let held = null;

  const columns = el('div', { class: 'tb-columns', 'aria-hidden': 'true' }, ...Array.from({ length: COLUMNS }, () => el('span')));
  const grid = el('div', { class: 'panels is-tiled' });
  const board = el('div', { class: 'tb-board', tabindex: 0, role: 'application', 'aria-label': 'Картки під етером: виберіть картку й переставте її' }, columns, grid);
  const nodes = new Map();
  for (const id of everything) {
    const size = el('p', { class: 'note' });
    const node = el('article', { class: `panel tb-tile${shown.has(id) ? '' : ' tb-off'}`, 'data-tile': id }, el('h3', { text: title(id) }), size,
      el('div', { class: 'tb-size', 'data-edge': 'size', title: 'Ширина' }), el('div', { class: 'tb-room', 'data-edge': 'room', title: 'Відступ згори' }));
    if (wide(id)) node.classList.add('is-wide');
    nodes.set(id, { node, size });
    grid.append(node);
  }

  // ------------------------------------------------------------------------------------------
  // Values.

  const visible = (id) => state.all || shown.has(id);
  const tileOf = (id) => ({ width: 0, start: 0, above: 0, ...state.tiles[id] });
  const usual = (id) => (wide(id) ? COLUMNS : USUAL_WIDTH);
  const put = (id, change) => {
    const tile = { ...tileOf(id), ...change };
    if (tile.width === usual(id)) tile.width = 0;
    if (tile.start) tile.start = Math.min(tile.start, COLUMNS + 1 - columnsOf(tile, wide(id)).width);
    if (tile.width || tile.start || tile.above) state.tiles[id] = tile;
    else delete state.tiles[id];
  };
  /** Moves `id` before `other` in the list, or to the end. */
  const moveBefore = (id, other) => {
    if (id === other || id === FIXED) return;
    const order = state.order.filter((item) => item !== id);
    order.splice(other ? order.indexOf(other) : order.length, 0, id);
    state.order = keepFixed(order);
  };
  const keepFixed = (order) => {
    const rest = order.filter((id) => id !== FIXED);
    return last ? [...rest, FIXED] : [FIXED, ...rest];
  };
  /** The column where the card stands now, from 1. */
  const columnNow = (id) => Math.round((nodes.get(id).node.offsetLeft - grid.offsetLeft - PADDING) / step()) + 1;
  const step = () => (grid.clientWidth - 2 * PADDING + GAP) / COLUMNS;

  const snapshot = () => JSON.stringify([state.order, state.tiles]);
  const commit = () => {
    const now = snapshot();
    if (now === history[at]) return;
    history.splice(at + 1);
    history.push(now);
    if (history.length > MAX_HISTORY) history.shift();
    at = history.length - 1;
    draw();
  };
  const travel = (to) => {
    if (to < 0 || to >= history.length) return;
    at = to;
    [state.order, state.tiles] = JSON.parse(history[at]);
    draw();
  };

  // ------------------------------------------------------------------------------------------
  // Fields and buttons.

  const button = (text, label, onclick) => el('button', { type: 'button', class: 'le-button', text, title: label, 'aria-label': label, onclick });
  const undo = button('↶', 'Скасувати', () => travel(at - 1));
  const redo = button('↷', 'Повторити', () => travel(at + 1));
  const all = el('input', { type: 'checkbox', onchange: () => { state.all = all.checked; if (!visible(state.selected)) state.selected = null; draw(); } });
  const picker = el('select', { class: 'le-picker', onchange: () => { state.selected = picker.value || null; draw(); } });
  const number = (label, min, max, set) => {
    const node = el('input', { type: 'number', class: 'le-number', min, max, step: 1, onchange: () => {
      const value = Math.round(Number(node.value));
      if (state.selected && Number.isFinite(value)) { set(clamp(value, min, max)); commit(); }
      draw();
    } });
    return { node, field: el('label', { class: 'le-field' }, el('span', { text: label }), node) };
  };
  const width = number('Ширина, колонок із 12', MIN_WIDTH, COLUMNS, (value) => put(state.selected, { width: value }));
  const start = number('Перша колонка (0 — за попередньою)', 0, COLUMNS, (value) => put(state.selected, { start: value }));
  const above = number('Відступ згори, px', 0, MAX_ABOVE, (value) => put(state.selected, { above: value }));
  const act = (change) => () => { if (state.selected) { change(state.selected); commit(); } };
  const widths = el('div', { class: 'tb-widths', role: 'group', 'aria-label': 'Ширина' }, ...WIDTHS.map(([value, name]) => el('button', { type: 'button', class: 'le-button', text: name, 'data-width': value, onclick: act((id) => put(id, { width: value })) })));
  const earlier = button('Вище', 'Поставити перед попередньою карткою', act((id) => shift(id, -1)));
  const later = button('Нижче', 'Поставити після наступної картки', act((id) => shift(id, 1)));
  const resetOne = button('Скинути цю картку', 'Звичайний розмір і місце цієї картки', act((id) => { delete state.tiles[id]; }));
  const controls = el('div', { class: 'le-controls' }, el('label', { class: 'le-field le-field-wide' }, el('span', { text: 'Картка' }), picker), width.field, start.field, above.field, widths,
    el('div', { class: 'le-actions' }, earlier, later, resetOne));

  /** One place up or down among the cards on the board. */
  function shift(id, by) {
    const list = state.order.filter((item) => visible(item) && item !== FIXED);
    const to = list.indexOf(id) + by;
    if (to < 0 || to >= list.length) return;
    moveBefore(id, by < 0 ? list[to] : list[to + 1] || null);
  }

  // ------------------------------------------------------------------------------------------
  // Drawing.

  function draw() {
    const ids = state.order.filter(visible);
    if (state.selected && !ids.includes(state.selected)) state.selected = null;
    // The nodes stay in place and only their order changes: a node taken out of the page under a
    // finger would end its dragging.
    for (const [id, { node, size }] of nodes) {
      node.hidden = !visible(id);
      node.style.order = String(ids.indexOf(id));
      const tile = tileOf(id);
      placeTile(node, tile, true);
      const columnsNow = columnsOf(tile, wide(id));
      size.textContent = [`${columnsNow.width} з ${COLUMNS}`, columnsNow.start ? `з колонки ${columnsNow.start}` : '', tile.above ? `відступ ${tile.above} px` : '', shown.has(id) ? '' : 'зараз не показується'].filter(Boolean).join(' · ');
      node.setAttribute('aria-current', String(id === state.selected));
      node.classList.toggle('tb-held', held?.id === id && held.moving);
    }
    const id = state.selected;
    picker.replaceChildren(el('option', { value: '', text: '— виберіть картку —' }), ...ids.map((item) => el('option', { value: item, text: title(item) })));
    picker.value = id || '';
    const tile = id ? tileOf(id) : null;
    const place = id ? columnsOf(tile, wide(id)) : null;
    for (const [field, value] of [[width, place?.width], [start, place?.start], [above, tile?.above]]) {
      field.node.disabled = !id;
      if (document.activeElement !== field.node || !id) field.node.value = value ?? '';
    }
    for (const item of widths.children) { item.disabled = !id; item.setAttribute('aria-pressed', String(place?.width === Number(item.dataset.width))); }
    for (const item of [earlier, later]) item.disabled = !id || id === FIXED;
    resetOne.disabled = !id || !state.tiles[id];
    undo.disabled = at <= 0;
    redo.disabled = at >= history.length - 1;
  }

  // ------------------------------------------------------------------------------------------
  // The mouse and the finger.

  board.addEventListener('pointerdown', (event) => {
    const node = event.target.closest('.tb-tile');
    if (!node || event.button) return;
    const id = node.dataset.tile;
    const box = node.getBoundingClientRect();
    state.selected = id;
    held = { id, edge: event.target.dataset.edge || 'body', x: event.clientX, y: event.clientY, grabX: event.clientX - box.left, grabY: event.clientY - box.top, before: snapshot(), tile: tileOf(id), left: box.left, moving: false, tried: '' };
    board.setPointerCapture(event.pointerId);
    board.focus({ preventScroll: true });
    event.preventDefault();
    draw();
  });
  board.addEventListener('pointermove', (event) => {
    if (!held) return;
    if (!held.moving && Math.hypot(event.clientX - held.x, event.clientY - held.y) < DRAG_FROM) return;
    held.moving = true;
    const { id } = held;
    if (held.edge === 'size') {
      const room = COLUMNS + 1 - (tileOf(id).start || columnNow(id));
      put(id, { width: clamp(Math.round((event.clientX - held.left) / step()), MIN_WIDTH, Math.max(MIN_WIDTH, room)) });
    } else if (held.edge === 'room') {
      put(id, { above: clamp(Math.round(held.tile.above + event.clientY - held.y), 0, MAX_ABOVE) });
    } else {
      drag(event);
    }
    draw();
  });
  /**
   * The card goes to the column under the pointer, and among the others to the place that puts it
   * nearest to the pointer's row. Of equal places the one with the shortest board wins, so two cards of
   * a row change places instead of pushing the third one down; then the one nearest to where it was.
   */
  function drag(event) {
    const { id } = held;
    const { node } = nodes.get(id);
    const frame = grid.getBoundingClientRect();
    const { width: columnsNow } = columnsOf(tileOf(id), wide(id));
    const wanted = clamp(Math.round((event.clientX - held.grabX - frame.left - PADDING) / step()) + 1, 1, COLUMNS + 1 - columnsNow);
    const row = event.clientY - held.grabY - frame.top;
    const tried = `${wanted} ${Math.round(row / 6)}`;
    if (tried === held.tried) return;
    held.tried = tried;
    [state.order] = JSON.parse(held.before);
    put(id, { start: wanted });
    if (id !== FIXED) {
      const was = state.order.filter((other) => visible(other) && other !== FIXED).indexOf(id);
      const others = state.order.filter((other) => other !== id && other !== FIXED && visible(other));
      others.forEach((other, index) => { nodes.get(other).node.style.order = String(index * 2 + 2); });
      nodes.get(FIXED).node.style.order = last ? String(others.length * 2 + 4) : '0';
      placeTile(node, tileOf(id), true);
      let best = null;
      for (let index = 0; index <= others.length; index += 1) {
        node.style.order = String(index * 2 + 1);
        const away = Math.round(Math.abs(node.offsetTop - grid.offsetTop - row) / 6);
        const place = [away, grid.offsetHeight, Math.abs(index - was)];
        const differs = best && place.findIndex((value, at) => value !== best.place[at]);
        if (!best || (differs >= 0 && place[differs] < best.place[differs])) best = { place, index };
      }
      moveBefore(id, others[best.index] || null);
    }
    draw();
    // Where it would stand by itself needs no column: such a card follows the one before it.
    const { offsetLeft, offsetTop } = node;
    put(id, { start: 0 });
    draw();
    if (node.offsetLeft !== offsetLeft || node.offsetTop !== offsetTop) put(id, { start: wanted });
  }
  const drop = (event, cancelled) => {
    if (!held) return;
    const { before } = held;
    held = null;
    if (cancelled) [state.order, state.tiles] = JSON.parse(before);
    commit();
    draw();
  };
  board.addEventListener('pointerup', (event) => drop(event, false));
  board.addEventListener('pointercancel', (event) => drop(event, true));

  // ------------------------------------------------------------------------------------------
  // Keys.

  board.addEventListener('keydown', (event) => {
    const mod = event.ctrlKey || event.metaKey;
    if (mod && event.code === 'KeyZ') { event.preventDefault(); travel(at + (event.shiftKey ? 1 : -1)); return; }
    if (event.key === 'Escape' && held) { event.preventDefault(); drop(event, true); return; }
    const id = state.selected;
    if (!id || mod || event.altKey) return;
    const tile = tileOf(id);
    const place = columnsOf(tile, wide(id));
    const actions = {
      ArrowLeft: () => (event.shiftKey ? put(id, { width: Math.max(MIN_WIDTH, place.width - 1) }) : put(id, { start: Math.max(1, (place.start || columnNow(id)) - 1) })),
      ArrowRight: () => (event.shiftKey ? put(id, { width: Math.min(COLUMNS, place.width + 1) }) : put(id, { start: Math.min(COLUMNS + 1 - place.width, (place.start || columnNow(id)) + 1) })),
      ArrowUp: () => (event.shiftKey ? put(id, { above: clamp(tile.above - ABOVE_STEP, 0, MAX_ABOVE) }) : shift(id, -1)),
      ArrowDown: () => (event.shiftKey ? put(id, { above: clamp(tile.above + ABOVE_STEP, 0, MAX_ABOVE) }) : shift(id, 1)),
      Delete: () => { delete state.tiles[id]; },
    };
    if (!actions[event.key]) return;
    event.preventDefault();
    actions[event.key]();
    commit();
    nodes.get(id).node.scrollIntoView({ block: 'nearest' });
  });

  // ------------------------------------------------------------------------------------------
  // The sheet.

  const status = el('p', { class: 'note', role: 'status' });
  const save = async () => {
    try {
      const kept = await api('/api/v1/admin/about-order', { method: 'PUT', body: { order: withAnchor(state.order), tiles: state.tiles } });
      saved(kept);
      status.className = 'good';
      status.textContent = 'Збережено. Глядачі побачать це, коли оновлять сторінку.';
    } catch (error) {
      status.className = 'err';
      status.textContent = error.message;
    }
  };
  /** The list keeps «channel» as the place of panels added later: after the last of the present ones. */
  const withAnchor = (order) => {
    const list = order.filter((id) => id !== FIXED);
    const mine = list.findLastIndex((id) => id === 'intro' || id === 'rules' || id.startsWith('panel:'));
    list.splice(mine + 1, 0, 'channel');
    return list;
  };
  const sheet = stageSheet({
    name: 'Картки під етером',
    buttons: [
      el('button', { type: 'button', class: 'primary', text: 'Зберегти', onclick: save }),
      el('button', { type: 'button', text: 'Скинути все', title: 'Повернути звичайний порядок і розміри', onclick: () => { state.order = startOrder([]); state.tiles = {}; commit(); status.className = 'note'; status.textContent = 'Повернуто звичайний вигляд. Збережіть, щоб його побачили глядачі.'; } }),
    ],
    closing: () => {},
  });
  const hints = el('aside', { class: 'le-hints' }, el('h3', { text: 'Підказки' }),
    el('p', { text: 'Тягніть картку на нове місце: вона стає в найближчу з дванадцяти колонок. Правий край змінює ширину, верхній — порожнє місце над карткою.' }),
    el('p', { text: 'Тут видно лише назви. Висота картки на сайті залежить від того, що в ній. На вузькій сторінці в ряду стоять дві картки, на телефоні — одна.' }),
    el('dl', { class: 'le-keys' }, ...KEYS.flatMap(([combo, what]) => [el('dt', {}, el('kbd', { text: combo })), el('dd', { text: what })])));
  sheet.show(status, el('div', { class: 'le' },
    el('div', { class: 'le-main' }, el('div', { class: 'le-toolbar', role: 'toolbar', 'aria-label': 'Інструменти' }, undo, redo, el('label', { class: 'check' }, all, el('span', { text: 'Показати й вимкнені картки' }))), board, controls), hints));
  commit();
  draw();
  if (!shown.size) flash('Під етером поки немає жодної картки: додайте панель або ввімкніть картки в їхніх розділах.');
}
