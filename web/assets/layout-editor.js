// The editor of the look constructor (В-705, В-709): elements drawn on a stage in reference pixels
// (one stage pixel is one pixel of the OBS source) are moved, resized and turned with a frame and
// its handles, with centre and edge guides that the element snaps to, a pixel grid, an undo
// history, keyboard shortcuts and a panel of hints beside the stage. Everything also works with
// buttons and number fields, so a mouse, a finger or the keyboard alone is enough.
//
// The behaviour: snapping within 7 screen pixels to the edges and centres of other elements and of the
// document, magenta smart guides, a pixel grid from 500 % zoom, arrows moving by 1 px and by 10 px
// with Shift, a run of nudges with pauses under 5 s kept as one history step, proportional corner
// resizing, rotation in 15° steps with Shift, Enter and Esc, Ctrl/Cmd+Z and Ctrl/Cmd+Shift+Z,
// Ctrl/Cmd+= - 0 1 for zoom, Space for the hand, Ctrl/Cmd+; for guides, Ctrl/Cmd+' for the grid and
// Ctrl/Cmd+Shift+; for snapping.
//
// The module is loaded with import() only when the editor is opened, so pages that never open it
// never download it (В-706). Its styles live in layout-editor.css, linked on first use.
import { el } from './common.js';
import { language } from './i18n.js';

/** Snapping works within this many screen pixels, whatever the zoom. */
const SNAP_SCREEN_PX = 7;
/** The pixel grid appears from this zoom on (500 %), when pixels are big enough to see. */
const GRID_FROM_ZOOM = 5;
/** Nudges closer together than this are one step of the history. */
const NUDGE_RUN_MS = 5000;
/** The rotation step with Shift held. */
const ROTATE_STEP = 15;
/** Zoom stops of the buttons and shortcuts. */
const ZOOMS = [0.5, 1, 1.5, 2, 3, 4, 5, 6, 8, 10, 12, 16];
/** The same for a stage wider than the window, such as a whole scene of the stream. */
const SCENE_ZOOMS = [0.1, 0.15, 0.2, 0.25, 0.33, 0.5, 0.67, 1, 1.5, 2, 3, 4, 5, 6, 8, 10, 12, 16];
/** Sizes an element may have unless the caller says otherwise, percent; only the hint names them. */
const SIZES = [50, 200];
/** Steps of the history kept; older ones are forgotten. */
const MAX_HISTORY = 200;
const SIZE_STEP = 5;
const IS_MAC = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
const MOD = IS_MAC ? '⌘' : 'Ctrl';
const DEFAULT_VALUE = Object.freeze({ x: 0, y: 0, scale: 100, rotate: 0 });

const TEXT = {
  uk: {
    toolbar: 'Інструменти редактора', undo: 'Скасувати', redo: 'Повторити', zoomOut: 'Зменшити', zoomIn: 'Збільшити',
    fit: 'Вмістити', actual: '100 %', hand: 'Рука', guides: 'Напрямні', grid: 'Сітка', snap: 'Прилипання',
    stage: 'Сцена: натисніть елемент, щоб вибрати його', item: 'Елемент', none: '— нічого не вибрано —',
    x: 'Вправо, px', y: 'Вниз, px', fromLeft: 'Зліва, px', fromTop: 'Згори, px', size: 'Розмір, %', angle: 'Кут, °', left: 'Ліворуч на 1 px', right: 'Праворуч на 1 px',
    up: 'Вгору на 1 px', down: 'Вниз на 1 px', smaller: `Менше на ${SIZE_STEP} %`, bigger: `Більше на ${SIZE_STEP} %`,
    turnLeft: `Повернути на ${ROTATE_STEP}° проти годинникової стрілки`, turnRight: `Повернути на ${ROTATE_STEP}° за годинниковою стрілкою`,
    resetItem: 'Скинути цей елемент', hints: 'Підказки', allKeys: 'Усі скорочення', empty: 'На сцені немає елементів, які можна переставити.',
    tools: {
      select: ['Вибір', 'Натисніть елемент на сцені або виберіть його в списку «Елемент». Навколо з\'явиться рамка з ручками.', [['Enter', 'готово, зняти вибір']]],
      move: ['Переміщення', 'Тягніть елемент мишею чи пальцем. Біля країв і центру сцени, інших елементів і його рівного місця з\'являються рожеві напрямні, і елемент прилипає до них.',
        [['← ↑ → ↓', 'на 1 px'], ['Shift + стрілка', 'на 10 px'], [`${MOD}+Shift+;`, 'прилипання'], ['Delete', 'скинути елемент'], ['Esc', 'скасувати перетягування']]],
      scale: ['Розмір', 'Тягніть кутову ручку: елемент більшає чи меншає пропорційно, від {min} до {max} %.', [['Esc', 'скасувати перетягування']]],
      rotate: ['Поворот', 'Тягніть круглу ручку над рамкою. Кут змінюється по 1°, із Shift — по 15°.', [['Shift', `крок ${ROTATE_STEP}°`], ['Esc', 'скасувати перетягування']]],
      hand: ['Рука', 'Тягніть сцену, щоб побачити іншу її частину. Утримуйте пробіл або натисніть кнопку «Рука».', [['Пробіл', 'рука, поки утримуєте']]],
    },
    keys: [[`${MOD}+Z`, 'скасувати'], [`${MOD}+Shift+Z`, 'повторити'], [`${MOD}+=  ${MOD}+-`, 'масштаб'], [`${MOD}+0`, 'вмістити сцену'],
      [`${MOD}+1`, 'масштаб 100 %'], [`${MOD}+;`, 'напрямні'], [`${MOD}+'`, 'піксельна сітка (від 500 %)'], [`${MOD}+T`, 'рамка першого елемента']],
  },
  en: {
    toolbar: 'Editor tools', undo: 'Undo', redo: 'Redo', zoomOut: 'Zoom out', zoomIn: 'Zoom in',
    fit: 'Fit', actual: '100 %', hand: 'Hand', guides: 'Guides', grid: 'Grid', snap: 'Snapping',
    stage: 'Stage: click an element to select it', item: 'Element', none: '— nothing selected —',
    x: 'Right, px', y: 'Down, px', fromLeft: 'From the left, px', fromTop: 'From the top, px', size: 'Size, %', angle: 'Angle, °', left: 'Left by 1 px', right: 'Right by 1 px',
    up: 'Up by 1 px', down: 'Down by 1 px', smaller: `Smaller by ${SIZE_STEP} %`, bigger: `Bigger by ${SIZE_STEP} %`,
    turnLeft: `Turn ${ROTATE_STEP}° anticlockwise`, turnRight: `Turn ${ROTATE_STEP}° clockwise`,
    resetItem: 'Reset this element', hints: 'Hints', allKeys: 'All shortcuts', empty: 'The stage has no elements that can be moved.',
    tools: {
      select: ['Select', 'Click an element on the stage or pick it in the Element list. A frame with handles appears around it.', [['Enter', 'done, clear the selection']]],
      move: ['Move', 'Drag the element with the mouse or a finger. Magenta guides appear near the edges and centre of the stage, other elements and its aligned place, and the element snaps to them.',
        [['← ↑ → ↓', 'by 1 px'], ['Shift + arrow', 'by 10 px'], [`${MOD}+Shift+;`, 'snapping'], ['Delete', 'reset the element'], ['Esc', 'cancel dragging']]],
      scale: ['Size', 'Drag a corner handle: the element grows or shrinks proportionally, from {min} to {max} %.', [['Esc', 'cancel dragging']]],
      rotate: ['Rotate', 'Drag the round handle above the frame. The angle changes by 1°, with Shift by 15°.', [['Shift', `${ROTATE_STEP}° steps`], ['Esc', 'cancel dragging']]],
      hand: ['Hand', 'Drag the stage to see another part of it. Hold Space or press the Hand button.', [['Space', 'hand while held']]],
    },
    keys: [[`${MOD}+Z`, 'undo'], [`${MOD}+Shift+Z`, 'redo'], [`${MOD}+=  ${MOD}+-`, 'zoom'], [`${MOD}+0`, 'fit the stage'],
      [`${MOD}+1`, 'zoom 100 %'], [`${MOD}+;`, 'guides'], [`${MOD}+'`, 'pixel grid (from 500 %)'], [`${MOD}+T`, 'frame the first element']],
  },
};
const words = TEXT[language] || TEXT.uk;

/** Links layout-editor.css once; resolves when it applies, since the editor measures the stage. */
function loadStyles() {
  const present = document.querySelector('link[data-layout-editor]');
  if (present) return present.sheet ? Promise.resolve() : new Promise((resolve) => { present.addEventListener('load', resolve, { once: true }); present.addEventListener('error', resolve, { once: true }); });
  const link = el('link', { rel: 'stylesheet', href: '/assets/layout-editor.css', 'data-layout-editor': '' });
  const loaded = new Promise((resolve) => { link.addEventListener('load', resolve, { once: true }); link.addEventListener('error', resolve, { once: true }); });
  document.head.append(link);
  return loaded;
}

const clampTo = (value, [min, max]) => Math.min(max, Math.max(min, value));
const radians = (degrees) => degrees * Math.PI / 180;
/** An angle brought into −180…180. */
const wrapAngle = (degrees) => ((((degrees + 180) % 360) + 360) % 360) - 180;

/** Offsets of `node` summed up its offset parents until `stop`; whether `stop` was met. */
function offsetsTo(node, stop) {
  let left = 0;
  let top = 0;
  let current = node;
  for (; current && current !== stop; current = current.offsetParent) {
    left += current.offsetLeft;
    top += current.offsetTop;
  }
  return { left, top, reached: current === stop };
}

/** The untransformed box of `node` in stage pixels; offsets ignore CSS transforms. */
function naturalBox(node, stage) {
  const own = offsetsTo(node, stage);
  if (!own.reached) {
    // The stage is not an offset parent of the node: measure both from the page.
    const base = offsetsTo(stage, null);
    own.left -= base.left;
    own.top -= base.top;
  }
  return { left: own.left, top: own.top, width: node.offsetWidth, height: node.offsetHeight };
}

/** Centre, size and angle of an element placed at `value`. */
function frameOf(item, value = item.value) {
  const { box } = item;
  const scale = value.scale / 100;
  return { cx: box.left + box.width / 2 + value.x, cy: box.top + box.height / 2 + value.y, w: box.width * scale, h: box.height * scale, angle: value.rotate };
}

/** The upright box around a turned frame: what guides line up with. */
function boundsOf(frame) {
  const cos = Math.abs(Math.cos(radians(frame.angle)));
  const sin = Math.abs(Math.sin(radians(frame.angle)));
  const halfW = (frame.w * cos + frame.h * sin) / 2;
  const halfH = (frame.w * sin + frame.h * cos) / 2;
  return { left: frame.cx - halfW, right: frame.cx + halfW, top: frame.cy - halfH, bottom: frame.cy + halfH, cx: frame.cx, cy: frame.cy };
}

function frameContains(frame, point, pad) {
  const dx = point.x - frame.cx;
  const dy = point.y - frame.cy;
  const turn = radians(-frame.angle);
  const x = dx * Math.cos(turn) - dy * Math.sin(turn);
  const y = dx * Math.sin(turn) + dy * Math.cos(turn);
  return Math.abs(x) <= frame.w / 2 + pad && Math.abs(y) <= frame.h / 2 + pad;
}

/** The closest pair of an edge and a target within `tolerance`, or null. */
function closest(edges, targets, tolerance) {
  let found = null;
  for (const edge of edges) {
    for (const target of targets) {
      const shift = target - edge;
      if (Math.abs(shift) <= tolerance && (!found || Math.abs(shift) < Math.abs(found.shift))) found = { shift, at: target };
    }
  }
  return found;
}

function button(label, onclick, { text = label, pressed } = {}) {
  const node = el('button', { type: 'button', class: 'le-button', title: label, 'aria-label': label, text, onclick });
  if (pressed !== undefined) node.setAttribute('aria-pressed', String(pressed));
  return node;
}

/**
 * Opens the editor inside `host`.
 *
 * `options.width` is the stage width in reference pixels. `options.render(stage)` draws the scene
 * into the stage (it may return a promise). `options.items(stage)` lists what can be placed after
 * each render: `{ id, label, node, value: { x, y, scale, rotate }, limits: { x, y, scale, rotate } }`
 * with `x`/`y` in stage pixels and each limit a `[min, max]` pair. An item with `live: true` is
 * measured again after every change, for elements whose own size depends on their place.
 * `options.onChange(id, value)` receives every change and may return the value as it was stored
 * (rounded, for example). `options.onSelect(id)` hears which element is selected, null for none.
 *
 * `options.scene` is for a stage that stands for the whole picture of the stream: the number fields
 * count from its left and top edges, the zoom goes below 50 % and «Fit» shows all of its width.
 * `options.sizes` names the smallest and the largest size in the hint. `options.home(id)` gives the
 * value of an element's first place when that is not a shift of zero.
 * Returns `{ refresh, resetAll, close, ready, select, put }`; `put(id, value)` moves an element from
 * outside, as one step of the history.
 */
export function openLayoutEditor(host, options) {
  const styled = loadStyles();
  const listeners = new AbortController();
  const state = { zoom: 1, guides: true, grid: true, snap: true, hand: false, spaceHand: false, selected: null, tool: 'select', drag: null, lines: [], history: [], at: 0, lastKind: null, lastAt: 0 };
  const items = new Map();
  const zooms = options.scene ? SCENE_ZOOMS : ZOOMS;
  const [smallest, largest] = options.sizes || SIZES;
  const homeOf = (item) => options.home?.(item.id) || DEFAULT_VALUE;
  let height = 0;

  const stage = el('div', { class: 'le-stage' });
  // Lines wrap at the stage width, so it is set before anything is drawn or measured.
  stage.style.setProperty('width', `${options.width}px`);
  const grid = el('div', { class: 'le-grid', hidden: true });
  const overlay = el('div', { class: 'le-overlay', 'aria-hidden': 'true' });
  const canvas = el('div', { class: 'le-canvas', tabindex: 0, role: 'application', 'aria-label': words.stage }, stage, grid, overlay);
  const viewport = el('div', { class: 'le-viewport' }, canvas);
  const zoomLabel = el('output', { class: 'le-zoom', 'aria-live': 'polite' });
  const toggles = {
    hand: button(words.hand, () => { state.hand = !state.hand; setTool(); draw(); }, { pressed: false }),
    guides: button(words.guides, () => toggle('guides'), { pressed: true }),
    grid: button(words.grid, () => toggle('grid'), { pressed: true }),
    snap: button(words.snap, () => toggle('snap'), { pressed: true }),
  };
  const undoButton = button(words.undo, () => undo(), { text: '↶' });
  const redoButton = button(words.redo, () => redo(), { text: '↷' });
  const toolbar = el('div', { class: 'le-toolbar', role: 'toolbar', 'aria-label': words.toolbar },
    undoButton, redoButton,
    button(words.zoomOut, () => zoomStep(-1), { text: '−' }), zoomLabel, button(words.zoomIn, () => zoomStep(1), { text: '+' }),
    button(words.fit, () => fit()), button(words.actual, () => setZoom(1)),
    toggles.hand, toggles.guides, toggles.grid, toggles.snap);

  const picker = el('select', { class: 'le-picker', onchange: () => select(picker.value || null) });
  const number = (label, key, step) => {
    const input = el('input', { type: 'number', step, inputMode: 'decimal', class: 'le-number' });
    input.addEventListener('change', () => {
      const item = selectedItem();
      const value = Number(input.value.replace(',', '.'));
      if (!item || !Number.isFinite(value)) { syncFields(); return; }
      setValue(item, { ...item.value, [key]: value - fieldStart(item, key) });
      commit('field');
    });
    return { input, node: el('label', { class: 'le-field' }, el('span', { text: label }), input) };
  };
  /** What a field counts from: on a scene its left and top edges, otherwise the element's own place. */
  const fieldStart = (item, key) => {
    if (!options.scene || (key !== 'x' && key !== 'y')) return 0;
    const bounds = boundsOf(frameOf(item));
    return key === 'x' ? bounds.left - item.value.x : bounds.top - item.value.y;
  };
  const step = options.scene ? 1 : 0.1;
  const fields = { x: number(options.scene ? words.fromLeft : words.x, 'x', step), y: number(options.scene ? words.fromTop : words.y, 'y', step), scale: number(words.size, 'scale', 1), rotate: number(words.angle, 'rotate', 1) };
  const actions = el('div', { class: 'le-actions' },
    button(words.left, () => nudge(-1, 0), { text: '←' }), button(words.up, () => nudge(0, -1), { text: '↑' }),
    button(words.down, () => nudge(0, 1), { text: '↓' }), button(words.right, () => nudge(1, 0), { text: '→' }),
    button(words.smaller, () => change('scale', -SIZE_STEP), { text: `−${SIZE_STEP} %` }), button(words.bigger, () => change('scale', SIZE_STEP), { text: `+${SIZE_STEP} %` }),
    button(words.turnLeft, () => change('rotate', -ROTATE_STEP), { text: `⟲ ${ROTATE_STEP}°` }), button(words.turnRight, () => change('rotate', ROTATE_STEP), { text: `⟳ ${ROTATE_STEP}°` }),
    button(words.resetItem, () => resetItem(), { text: words.resetItem }));
  const controls = el('div', { class: 'le-controls' },
    el('label', { class: 'le-field le-field-wide' }, el('span', { text: words.item }), picker),
    ...Object.values(fields).map((field) => field.node), actions);
  const toolHint = el('div', { class: 'le-tool-hint', 'aria-live': 'polite' });
  const keys = el('dl', { class: 'le-keys' }, ...words.keys.flatMap(([combo, what]) => [el('dt', {}, el('kbd', { text: combo })), el('dd', { text: what })]));
  const hints = el('aside', { class: 'le-hints' }, el('h3', { text: words.hints }), toolHint, el('h4', { text: words.allKeys }), keys);
  const empty = el('p', { class: 'note', text: words.empty, hidden: true });
  const root = el('div', { class: 'le' }, el('div', { class: 'le-main' }, toolbar, viewport, empty, controls), hints);
  host.replaceChildren(root);

  const selectedItem = () => (state.selected ? items.get(state.selected) : null);
  const snapshot = () => Object.fromEntries([...items.values()].map((item) => [item.id, { ...item.value }]));

  // ------------------------------------------------------------------------------------------
  // Drawing.

  function draw() {
    canvas.style.setProperty('width', `${options.width * state.zoom}px`);
    canvas.style.setProperty('height', `${height * state.zoom}px`);
    stage.style.setProperty('width', `${options.width}px`);
    stage.style.setProperty('transform', `scale(${state.zoom})`);
    grid.hidden = !(state.grid && state.zoom >= GRID_FROM_ZOOM);
    grid.style.setProperty('--le-cell', `${state.zoom}px`);
    grid.style.setProperty('--le-px', `${1 / (window.devicePixelRatio || 1)}px`);
    canvas.classList.toggle('le-panning', state.hand || state.spaceHand);
    zoomLabel.textContent = `${Math.round(state.zoom * 100)} %`;
    const parts = [];
    for (const item of items.values()) {
      const bounds = boundsOf(frameOf(item));
      const spot = el('div', { class: 'le-spot' });
      place(spot, bounds.left, bounds.top, bounds.right - bounds.left, bounds.bottom - bounds.top);
      parts.push(spot);
    }
    const item = selectedItem();
    if (item) parts.push(frameNode(frameOf(item)));
    if (state.guides) {
      for (const line of state.lines) {
        const guide = el('div', { class: `le-guide le-guide-${line.axis}` });
        guide.style.setProperty(line.axis === 'x' ? 'left' : 'top', `${line.at * state.zoom}px`);
        parts.push(guide);
      }
    }
    overlay.replaceChildren(...parts);
    syncFields();
  }

  function place(node, left, top, width, heightPx) {
    const z = state.zoom;
    node.style.setProperty('left', `${left * z}px`);
    node.style.setProperty('top', `${top * z}px`);
    node.style.setProperty('width', `${width * z}px`);
    node.style.setProperty('height', `${heightPx * z}px`);
  }

  function frameNode(frame) {
    const node = el('div', { class: 'le-frame' },
      ...['nw', 'ne', 'se', 'sw'].map((corner) => el('div', { class: `le-handle le-handle-${corner}`, 'data-handle': 'scale' })),
      el('div', { class: 'le-stem' }), el('div', { class: 'le-rotate', 'data-handle': 'rotate' }));
    place(node, frame.cx - frame.w / 2, frame.cy - frame.h / 2, frame.w, frame.h);
    node.style.setProperty('transform', `rotate(${frame.angle}deg)`);
    return node;
  }

  function syncFields() {
    const item = selectedItem();
    for (const [key, field] of Object.entries(fields)) {
      field.input.disabled = !item;
      if (document.activeElement === field.input) continue;
      const value = item ? item.value[key] + fieldStart(item, key) : '';
      const parts = !options.scene && (key === 'x' || key === 'y') ? 10 : 1;
      field.input.value = item ? String(Math.round(value * parts) / parts) : '';
    }
    for (const node of actions.children) node.disabled = !item;
    picker.value = state.selected || '';
    undoButton.disabled = state.at <= 0;
    redoButton.disabled = state.at >= state.history.length - 1;
  }

  /** The element the caller was last told of. */
  let told = null;
  function setTool(tool) {
    if (state.selected !== told) { told = state.selected; options.onSelect?.(told); }
    state.tool = state.hand || state.spaceHand ? 'hand' : tool || (state.selected ? 'move' : 'select');
    const [name, text, list] = words.tools[state.tool];
    const hint = text.replace('{min}', smallest).replace('{max}', largest);
    toolHint.replaceChildren(el('p', { class: 'le-tool-name', text: name }), el('p', { text: hint }),
      el('dl', { class: 'le-keys' }, ...list.flatMap(([combo, what]) => [el('dt', {}, el('kbd', { text: combo })), el('dd', { text: what })])));
  }

  // ------------------------------------------------------------------------------------------
  // Values and history.

  function setValue(item, value) {
    const next = {
      x: clampTo(value.x, item.limits.x),
      y: clampTo(value.y, item.limits.y),
      scale: Math.round(clampTo(value.scale, item.limits.scale)),
      rotate: Math.round(clampTo(wrapAngle(value.rotate), item.limits.rotate)),
    };
    item.value = { ...(options.onChange?.(item.id, { ...next }) || next) };
    if (item.live) item.box = naturalBox(item.node, stage);
    draw();
  }

  /** Records the current values as a step; a run of the same `kind` within 5 s stays one step. */
  function commit(kind) {
    const now = Date.now();
    const current = snapshot();
    if (JSON.stringify(current) === JSON.stringify(state.history[state.at])) return;
    const merge = kind && kind === state.lastKind && now - state.lastAt < NUDGE_RUN_MS && kind.startsWith('nudge');
    state.lastKind = kind;
    state.lastAt = now;
    if (merge) {
      state.history[state.at] = current;
    } else {
      state.history.splice(state.at + 1);
      state.history.push(current);
      if (state.history.length > MAX_HISTORY) state.history.shift();
      state.at = state.history.length - 1;
    }
    syncFields();
  }

  function restore(index) {
    if (index < 0 || index >= state.history.length) return;
    state.at = index;
    state.lastKind = null;
    const values = state.history[index];
    for (const item of items.values()) if (values[item.id]) setValue(item, values[item.id]);
    draw();
  }
  const undo = () => restore(state.at - 1);
  const redo = () => restore(state.at + 1);

  function nudge(dx, dy, step = 1) {
    const item = selectedItem();
    if (!item) return;
    setValue(item, { ...item.value, x: item.value.x + dx * step, y: item.value.y + dy * step });
    commit(`nudge:${item.id}`);
  }

  function change(key, delta) {
    const item = selectedItem();
    if (!item) return;
    setValue(item, { ...item.value, [key]: item.value[key] + delta });
    commit(key);
  }

  function resetItem() {
    const item = selectedItem();
    if (!item) return;
    setValue(item, homeOf(item));
    commit('reset');
  }

  function select(id) {
    state.selected = id && items.has(id) ? id : null;
    state.lines = [];
    setTool();
    draw();
  }

  function toggle(name) {
    state[name] = !state[name];
    toggles[name].setAttribute('aria-pressed', String(state[name]));
    draw();
  }

  // ------------------------------------------------------------------------------------------
  // Zoom.

  function setZoom(next) {
    const zoom = clampTo(next, [zooms[0], zooms[zooms.length - 1]]);
    const centreX = (viewport.scrollLeft + viewport.clientWidth / 2) / state.zoom;
    const centreY = (viewport.scrollTop + viewport.clientHeight / 2) / state.zoom;
    state.zoom = zoom;
    draw();
    viewport.scrollLeft = centreX * zoom - viewport.clientWidth / 2;
    viewport.scrollTop = centreY * zoom - viewport.clientHeight / 2;
  }

  function zoomStep(direction) {
    const next = direction > 0 ? zooms.find((zoom) => zoom > state.zoom + 1e-6) : [...zooms].reverse().find((zoom) => zoom < state.zoom - 1e-6);
    if (next) setZoom(next);
  }

  function fit() {
    const stops = options.scene ? 1000 : 4;
    setZoom(Math.floor(((viewport.clientWidth - 4) / options.width) * stops) / stops);
  }

  // ------------------------------------------------------------------------------------------
  // Mouse, finger and pen.

  function stagePoint(event) {
    const rect = canvas.getBoundingClientRect();
    return { x: (event.clientX - rect.left) / state.zoom, y: (event.clientY - rect.top) / state.zoom };
  }

  function hit(point, pointerType) {
    const pad = (pointerType === 'mouse' ? 3 : 12) / state.zoom;
    const order = [...items.values()].sort((a, b) => (b.id === state.selected) - (a.id === state.selected));
    return order.find((item) => frameContains(frameOf(item), point, pad)) || null;
  }

  /** Moves the dragged element so that one of its edges or its centre meets a guide. */
  function snapped(item, value) {
    state.lines = [];
    if (!state.snap) return value;
    const tolerance = SNAP_SCREEN_PX / state.zoom;
    const bounds = boundsOf(frameOf(item, value));
    const xs = [0, options.width / 2, options.width, item.box.left + item.box.width / 2];
    const ys = [0, height / 2, height, item.box.top + item.box.height / 2];
    for (const other of items.values()) {
      if (other === item) continue;
      const around = boundsOf(frameOf(other));
      xs.push(around.left, around.cx, around.right);
      ys.push(around.top, around.cy, around.bottom);
    }
    const alongX = closest([bounds.left, bounds.cx, bounds.right], xs, tolerance);
    const alongY = closest([bounds.top, bounds.cy, bounds.bottom], ys, tolerance);
    const next = { ...value };
    if (alongX) { next.x += alongX.shift; state.lines.push({ axis: 'x', at: alongX.at }); }
    if (alongY) { next.y += alongY.shift; state.lines.push({ axis: 'y', at: alongY.at }); }
    return next;
  }

  canvas.addEventListener('pointerdown', (event) => {
    if (event.pointerType === 'mouse' && event.button !== 0) return;
    canvas.focus({ preventScroll: true });
    canvas.setPointerCapture(event.pointerId);
    event.preventDefault();
    if (state.hand || state.spaceHand) {
      state.drag = { mode: 'pan', x: event.clientX, y: event.clientY, left: viewport.scrollLeft, top: viewport.scrollTop };
      return;
    }
    const point = stagePoint(event);
    const handle = event.target.closest('[data-handle]');
    const item = handle ? selectedItem() : hit(point, event.pointerType);
    if (!item) { select(null); return; }
    if (item.id !== state.selected) select(item.id);
    const frame = frameOf(item);
    const mode = handle ? handle.dataset.handle : 'move';
    state.drag = { mode, item, start: point, value: { ...item.value }, distance: Math.hypot(point.x - frame.cx, point.y - frame.cy) || 1, angle: Math.atan2(point.y - frame.cy, point.x - frame.cx) };
    setTool(mode);
  }, { signal: listeners.signal });

  canvas.addEventListener('pointermove', (event) => {
    const { drag } = state;
    if (!drag) {
      const handle = event.target.closest?.('[data-handle]');
      if (state.selected && !state.hand && !state.spaceHand) setTool(handle ? handle.dataset.handle : undefined);
      return;
    }
    if (drag.mode === 'pan') {
      viewport.scrollLeft = drag.left - (event.clientX - drag.x);
      viewport.scrollTop = drag.top - (event.clientY - drag.y);
      return;
    }
    const point = stagePoint(event);
    const frame = frameOf(drag.item, drag.value);
    if (drag.mode === 'move') {
      setValue(drag.item, snapped(drag.item, { ...drag.value, x: drag.value.x + point.x - drag.start.x, y: drag.value.y + point.y - drag.start.y }));
    } else if (drag.mode === 'scale') {
      const distance = Math.hypot(point.x - frame.cx, point.y - frame.cy);
      setValue(drag.item, { ...drag.value, scale: drag.value.scale * (distance / drag.distance) });
    } else if (drag.mode === 'rotate') {
      const turn = (Math.atan2(point.y - frame.cy, point.x - frame.cx) - drag.angle) * 180 / Math.PI;
      let rotate = wrapAngle(drag.value.rotate + turn);
      if (event.shiftKey) rotate = Math.round(rotate / ROTATE_STEP) * ROTATE_STEP;
      setValue(drag.item, { ...drag.value, rotate });
    }
  }, { signal: listeners.signal });

  const finish = () => {
    if (!state.drag) return;
    const { mode } = state.drag;
    state.drag = null;
    state.lines = [];
    if (mode !== 'pan') commit(mode);
    setTool();
    draw();
  };
  canvas.addEventListener('pointerup', finish, { signal: listeners.signal });
  canvas.addEventListener('pointercancel', finish, { signal: listeners.signal });

  // ------------------------------------------------------------------------------------------
  // Keyboard: the shortcuts work while the focus is inside the editor, never on the rest of the page.

  root.addEventListener('keydown', (event) => {
    const typing = /^(INPUT|SELECT|TEXTAREA)$/.test(event.target.tagName);
    const mod = event.ctrlKey || event.metaKey;
    const handled = () => event.preventDefault();
    if (event.key === 'Escape') {
      if (state.drag && state.drag.mode !== 'pan') { setValue(state.drag.item, state.drag.value); state.drag = null; state.lines = []; draw(); } else select(null);
      return handled();
    }
    if (typing) return undefined;
    if (mod && event.code === 'KeyZ') { if (event.shiftKey) redo(); else undo(); return handled(); }
    if (mod && event.code === 'KeyY') { redo(); return handled(); }
    if (mod && (event.key === '=' || event.key === '+' || event.code === 'Equal' || event.code === 'NumpadAdd')) { zoomStep(1); return handled(); }
    if (mod && (event.key === '-' || event.code === 'Minus' || event.code === 'NumpadSubtract')) { zoomStep(-1); return handled(); }
    if (mod && (event.code === 'Digit0' || event.code === 'Numpad0')) { fit(); return handled(); }
    if (mod && (event.code === 'Digit1' || event.code === 'Numpad1')) { setZoom(1); return handled(); }
    if (mod && event.code === 'Semicolon') { toggle(event.shiftKey ? 'snap' : 'guides'); return handled(); }
    if (mod && event.code === 'Quote') { toggle('grid'); return handled(); }
    if (mod && event.code === 'KeyT') { if (!state.selected && items.size) select(items.keys().next().value); return handled(); }
    if (mod) return undefined;
    const arrows = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    if (arrows[event.key] && state.selected) { nudge(...arrows[event.key], event.shiftKey ? 10 : 1); return handled(); }
    if ((event.key === 'Delete' || event.key === 'Backspace') && state.selected) { resetItem(); return handled(); }
    if (event.key === 'Enter' && state.selected) { select(null); return handled(); }
    if (event.code === 'Space') { if (!state.spaceHand) { state.spaceHand = true; setTool(); draw(); } return handled(); }
    return undefined;
  }, { signal: listeners.signal });
  root.addEventListener('keyup', (event) => {
    if (event.code === 'Space' && state.spaceHand) { state.spaceHand = false; setTool(); draw(); }
  }, { signal: listeners.signal });

  // ------------------------------------------------------------------------------------------
  // Scene.

  let rendering = Promise.resolve();
  /** Draws the scene again and reads the elements; the history restarts from what is shown. */
  function refresh() {
    rendering = rendering.then(async () => {
      await styled;
      await options.render(stage);
      height = stage.offsetHeight;
      items.clear();
      for (const item of options.items(stage)) items.set(item.id, { ...item, value: { ...DEFAULT_VALUE, ...item.value }, box: naturalBox(item.node, stage) });
      picker.replaceChildren(el('option', { value: '', text: words.none }), ...[...items.values()].map((item) => el('option', { value: item.id, text: item.label })));
      empty.hidden = items.size > 0;
      if (state.selected && !items.has(state.selected)) state.selected = null;
      state.history = [snapshot()];
      state.at = 0;
      setTool();
      draw();
    });
    return rendering;
  }

  /** Puts every element back in its aligned place, as one step that can be undone. */
  function resetAll() {
    for (const item of items.values()) setValue(item, homeOf(item));
    commit('reset-all');
  }

  /** Puts one element somewhere from outside the stage, as one step that can be undone. */
  function put(id, value) {
    const item = items.get(id);
    if (!item) return;
    state.selected = id;
    setValue(item, { ...item.value, ...value });
    setTool();
    commit('put');
  }

  function close() {
    listeners.abort();
    root.remove();
  }

  const ready = refresh().then(() => fit());
  return { refresh, resetAll, close, ready, select, put };
}
