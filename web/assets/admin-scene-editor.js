// The constructor of the scene for OBS (В-705, В-709): the chat, the goals and the poll are dragged,
// resized and turned on a scene of 1920×1080, drawn by the code of their own pages, so they stand here
// exactly as they will on stream. An alert stands where «Сповіщення» puts it, to be seen, not moved.
//
// «Сцена для OBS» loads this module with import() when the constructor is opened (В-706). It writes into
// the settings the panel holds; nothing reaches the server before «Зберегти».
import { api, el } from './common.js';
import { field, input } from './admin-ui.js';
import { SAMPLES as ALERTS, buildCard, resolveStyle, values } from './alert-render.js';
import { SCENE, drawnAt, placeOf, readyPlace, simplePlace, standAt } from './alert-place.js';
import { backdrop, loadStyle, readyPlaces, settled, stageSheet } from './admin-stage.js';
import { fitCapHeights } from './cap-height.js';
import { SAMPLES, applyOverlay, messageNode, sampleMessage, shows, usesLightNames } from './chat-overlay-render.js';
import { goalNode, readGoals } from './goals-overlay-render.js';
import { openLayoutEditor } from './layout-editor.js';
import { PARTS, partBox, sizePart } from './scene-parts.js';
import { pollPlate } from './votes-overlay-render.js';

/** Sizes an element may have on the scene, percent; the same as `PLACE_SCALE_RANGE` in syrnyk-core. */
const SIZES = [30, 300];
/** The same as `WIDTH_RANGE` and `HEIGHT_RANGE` in syrnyk-core/src/scene.rs. */
const WIDTHS = [160, 1920];
const HEIGHTS = [120, 1080];
/** Shown while the streamer has no goals yet, so the place can still be chosen. */
const SAMPLE_GOALS = [
  { kind: 'followers', title: '', target: 100, current: 64, left: 36, reached: false },
  { kind: 'subscribers', title: '', target: 20, current: 7, left: 13, reached: false },
];
const samplePoll = () => ({ question: 'Куди йдемо далі?', ended: false, ends_at: Date.now() + 95000,
  answers: [{ text: 'У гори', votes: 12, percent: 60 }, { text: 'До моря', votes: 8, percent: 40 }] });
const samePlace = (a, b) => ['x', 'y', 'hold_x', 'hold_y', 'scale', 'rotate'].every((key) => a[key] === b[key]);

/** Draws one part into its element, as its own page would. */
const DRAW = {
  async chat(root, { chat, botName }) {
    await applyOverlay(root, chat);
    root.dataset.entrance = 'none';
    const light = usesLightNames(chat);
    const lines = SAMPLES.map((_, index) => sampleMessage(index, botName)).filter((message) => shows(chat, message)).slice(-chat.max_messages);
    const nodes = lines.map((message) => messageNode(message, chat, new Map(), light));
    root.replaceChildren(...(chat.newest === 'top' ? nodes.reverse() : nodes));
  },
  goals(root, { goals }) { root.replaceChildren(...goals.map(goalNode)); },
  votes(root, { site }) { root.replaceChildren(pollPlate(samplePoll(), site)); },
};

/**
 * Opens the constructor over the whole window. `names` are the parts in the words of the panel,
 * `save()` stores the panel's settings and tells whether it worked, `closed()` runs when it is gone.
 */
export async function openScene({ settings, names, botName, save, closed }) {
  for (const sheet of ['goals-overlay.css', 'scene.css']) loadStyle(sheet);
  const [chat, goals, codes, alerts, first] = await Promise.all([
    api('/api/v1/chat-overlay/settings'), readGoals(), api('/api/v1/qr').catch(() => null), api('/api/v1/alerts/settings'), api('/api/v1/scene/settings?defaults=1'),
  ]);
  const samples = { chat, botName, goals: goals?.length ? goals : SAMPLE_GOALS, site: codes?.site?.label || '' };
  const shown = () => PARTS.filter((name) => settings.widgets[name].on);
  const standing = {};
  let alertStanding = null;
  let editor = null;

  const sizeOf = (name) => ({ width: standing[name].box.offsetWidth, height: standing[name].box.offsetHeight });
  /** The editor's value of a part standing at `place`. */
  function valueAt(name, place) {
    const drawn = drawnAt(place, sizeOf(name));
    return { x: drawn.x, y: drawn.y, scale: drawn.scale * 100, rotate: drawn.rotate };
  }

  /** An alert where «Сповіщення» puts it: only to see what it would cover. */
  async function alertLayer() {
    const sample = ALERTS.follow;
    const card = await buildCard(alerts, resolveStyle(alerts, 'follow', null), { kind: 'follow', platform: sample.platform, count: 0, values: values(sample) });
    card.style.animation = 'none';
    const holder = el('div', { class: 'alert-place placed scene-alert' });
    holder.style.setProperty('--alert-scale', 1);
    alertStanding = standAt(holder, card, alerts.kinds.follow.place || alerts.place || simplePlace(alerts));
    holder.append(alertStanding.box);
    return holder;
  }

  const stopAll = () => {
    for (const name of Object.keys(standing)) { standing[name].stop(); delete standing[name]; }
    alertStanding?.stop();
    alertStanding = null;
  };

  const scene = {
    scene: true,
    width: SCENE.width,
    sizes: SIZES,
    async render(stage) {
      stopAll();
      const layer = el('div', { class: 'scene' });
      const drawn = shown().map((name) => {
        const { box, root } = partBox(name);
        root.removeAttribute('id');
        root.removeAttribute('aria-live');
        sizePart(box, settings.widgets[name]);
        standing[name] = standAt(layer, box, settings.widgets[name].place);
        layer.append(standing[name].box);
        return DRAW[name](root, samples);
      });
      const over = settings.alerts ? [await alertLayer()] : [];
      await Promise.all(drawn);
      stage.classList.add('ap-scene');
      stage.replaceChildren(...behind.nodes(), layer, ...over);
      await settled(stage);
      fitCapHeights(layer);
      for (const each of Object.values(standing)) each.settle();
      alertStanding?.settle();
    },
    items: () => shown().map((name) => ({
      id: name, label: names[name], node: standing[name].box,
      value: valueAt(name, settings.widgets[name].place),
      limits: { x: [-4 * SCENE.width, SCENE.width], y: [-4 * SCENE.height, SCENE.height], scale: SIZES, rotate: [-180, 180] },
    })),
    home: (name) => valueAt(name, first.widgets[name].place),
    onChange(name, wanted) {
      const stand = settings.widgets[name];
      const now = valueAt(name, stand.place);
      const untouched = Math.abs(now.x - wanted.x) < 0.01 && Math.abs(now.y - wanted.y) < 0.01 && Math.round(now.scale) === wanted.scale && now.rotate === wanted.rotate;
      if (untouched) return now;
      // A part too large for the scene is drawn smaller; moving it does not change what was asked.
      const scale = Math.round(now.scale) === wanted.scale ? stand.place.scale : wanted.scale;
      const place = placeOf({ ...wanted, scale }, sizeOf(name));
      if (!samePlace(stand.place, place)) stand.place = place;
      standing[name].move(stand.place);
      return valueAt(name, stand.place);
    },
    onSelect: (name) => { selected = name; sync(); },
  };

  // ------------------------------------------------------------------------------------------
  // What is around it.

  let selected = null;
  const status = el('p', { class: 'note', role: 'status' });
  const behind = backdrop({ game: 'Гра й камера', parts: [['camera', 'Камера']], status, redraw: () => redraw() });
  /** The width or the height of the selected part; the text inside wraps anew. */
  const measure = (key, [min, max]) => {
    const box = input('', { type: 'number', min, max, step: 10 });
    box.addEventListener('change', () => {
      const stand = settings.widgets[selected];
      if (!stand) return;
      stand[key] = Math.min(max, Math.max(min, Math.round(Number(box.value)) || stand[key]));
      redraw();
    });
    return box;
  };
  const width = measure('width', WIDTHS);
  const height = measure('height', HEIGHTS);
  const widthField = field('Ширина, px', width);
  const heightField = field('Висота, px', height);
  function sync() {
    const stand = settings.widgets[selected];
    width.disabled = !stand;
    width.value = stand ? stand.width : '';
    heightField.hidden = !stand?.height;
    height.value = stand?.height || '';
  }
  async function redraw() {
    const kept = selected;
    await editor.refresh();
    editor.select(kept);
    sync();
  }

  const nine = readyPlaces((holdX, holdY) => {
    const name = selected || shown()[0];
    if (name) editor.put(name, valueAt(name, readyPlace(holdX, holdY, settings.widgets[name].place.scale)));
  });
  const reset = el('button', { type: 'button', text: 'Скинути все', title: 'Повернути перші місця й розміри', onclick: () => {
    const before = structuredClone(settings.widgets);
    for (const name of PARTS) Object.assign(settings.widgets[name], structuredClone(first.widgets[name]), { on: before[name].on });
    redraw();
    status.replaceChildren('Усе повернуто на перші місця. Збережіть, щоб це пішло в OBS. ', el('button', { type: 'button', text: 'Повернути, як було', onclick: () => {
      for (const name of PARTS) Object.assign(settings.widgets[name], before[name]);
      redraw();
      status.textContent = '';
    } }));
  } });
  const saving = el('button', { type: 'button', class: 'primary', text: 'Зберегти', onclick: async () => {
    status.textContent = await save() ? 'Збережено. Сцена в OBS оновилася сама.' : 'Не збережено: причина внизу сторінки, її видно після закриття.';
  } });

  const host = el('div', { class: 'le-host' });
  const sheet = stageSheet({ name: 'Конструктор сцени', buttons: [reset, saving], closing() {
    editor?.close();
    stopAll();
    closed();
  } });
  sheet.show(
    el('div', { class: 'ap-choices' }, nine, widthField, heightField, ...behind.controls),
    status, host,
    settings.alerts ? el('p', { class: 'note', text: 'Сповіщення показано там, де їх поставлено в розділі «Сповіщення»: тут видно, чи вони щось закривають.' }) : null);
  sync();
  editor = openLayoutEditor(host, scene);
  editor.ready.then(() => editor.select(shown()[0]));
  return { close: sheet.close };
}
