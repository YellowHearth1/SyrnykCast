// The constructor of places for alerts (В-705, В-709): the alert and the «Зараз дивимось» card are
// dragged, resized and turned on a scene of 1920×1080, drawn by the same code as the page for OBS
// (alert-render.js, alert-place.js), so they stand here exactly as they will on stream.
//
// «Сповіщення» loads this module with import() when the constructor is opened (В-706). It writes into
// the settings the panel holds; nothing reaches the server before «Зберегти». A picture of the
// streamer's own scene is drawn on a canvas in the browser and goes nowhere.
import { el } from './common.js';
import { t } from './i18n.js';
import { check, field } from './admin-ui.js';
import { backdrop, readyPlaces, settled, stageSheet } from './admin-stage.js';
import { SAMPLES, buildCard, buildFilmCard, filmWords, resolveStyle, values } from './alert-render.js';
import { FILM_HOME, SCENE, drawnAt, placeOf, readyPlace, simplePlace, standAt } from './alert-place.js';
import { openLayoutEditor } from './layout-editor.js';

/** Sizes a card may have on the scene, percent; the same as `PLACE_SCALE_RANGE` in syrnyk-core. */
const SIZES = [30, 300];
const SAMPLE_FILM = { poster: '', title: 'Тіні забутих предків', year: 1965, minutes: 97, person_name: 'Оля' };
const LONG_NAME = 'Мандрівниця з Карпат і Полісся';
const LONG_WORDS = 'Дивлюся вас щовечора після роботи. Дякую за спокійні етери, за жарти й за те, що читаєте чат. Нехай новий рік буде добрим, а мікрофон новим!';
const ACROSS = { start: 'вправо', middle: 'в обидва боки', end: 'вліво' };
const DOWN = { start: 'вниз', middle: 'вгору й униз', end: 'вгору' };
const samePlace = (a, b) => ['x', 'y', 'hold_x', 'hold_y', 'scale', 'rotate'].every((key) => a[key] === b[key]);

/**
 * Opens the constructor over the whole window. `kinds` lists `[id, name]` of the alerts, `save()`
 * stores the panel's settings and tells whether it worked, `closed()` runs when the sheet is gone.
 */
export function openPlaces({ settings, kinds, save, closed }) {
  const view = { kind: 'all', long: false, entrance: false };
  const standing = {};
  let editor = null;

  const names = Object.fromEntries(kinds);
  const ownOf = () => (view.kind === 'all' ? null : settings.kinds[view.kind].place);
  /** The place the element stands at now, and where it stands while nobody has moved it. */
  const placeFor = (id) => (id === 'film' ? settings.film_place || FILM_HOME : ownOf() || settings.place || simplePlace(settings));
  const homeFor = (id) => (id === 'film' ? FILM_HOME : simplePlace(settings));
  /** Stores a place; a card back where it stood at first is simply not moved, so nothing is stored. */
  const keep = (id, place) => {
    if (id === 'alert' && ownOf()) { settings.kinds[view.kind].place = place; return; }
    settings[id === 'film' ? 'film_place' : 'place'] = samePlace(place, homeFor(id)) ? null : place;
  };

  // ------------------------------------------------------------------------------------------
  // The scene.

  const sizeOf = (id) => ({ width: standing[id].box.offsetWidth, height: standing[id].box.offsetHeight });
  const isBanner = (id) => id === 'alert' && Boolean(standing.alert.box.querySelector('.card-banner'));
  /** The editor's value of an element standing at `place`. */
  function valueAt(id, place) {
    if (isBanner(id)) {
      // A stripe is laid out for its size, so it has to stand before it is measured.
      standing[id].move(place);
      const size = sizeOf(id);
      const drawn = drawnAt({ ...place, x: SCENE.width / 2, hold_x: 'middle', rotate: 0 }, size);
      return { x: drawn.x, y: drawn.y, scale: drawn.scale * 100, rotate: 0 };
    }
    const drawn = drawnAt(place, sizeOf(id));
    return { x: drawn.x, y: drawn.y, scale: drawn.scale * 100, rotate: drawn.rotate };
  }

  async function sampleCard() {
    const kind = view.kind === 'all' ? 'follow' : view.kind;
    const sample = SAMPLES[kind];
    const words = view.long ? { ...sample, name: LONG_NAME, message: sample.message ? LONG_WORDS : '' } : sample;
    return buildCard(settings, resolveStyle(settings, kind, null), { kind, platform: sample.platform, count: sample.count || 0, values: values(words) });
  }

  const scene = {
    scene: true,
    width: SCENE.width,
    sizes: SIZES,
    async render(stage) {
      const card = await sampleCard();
      const film = buildFilmCard(SAMPLE_FILM, filmWords(t));
      // The entrance is played on request only: while dragging, the card just stands there.
      if (!view.entrance) card.style.animation = 'none';
      view.entrance = false;
      film.style.animation = 'none';
      for (const each of Object.values(standing)) each.stop();
      const holder = el('div', { class: 'alert-place placed' });
      const filmHolder = el('div', { class: 'film-place' });
      holder.style.setProperty('--alert-scale', 1);
      standing.alert = standAt(holder, card, placeFor('alert'));
      standing.film = standAt(filmHolder, film, placeFor('film'));
      holder.append(standing.alert.box);
      filmHolder.append(standing.film.box);
      stage.classList.add('ap-scene');
      stage.replaceChildren(...behind.nodes(), filmHolder, holder);
      // Fonts and pictures of the look change the size of the card, so they are waited for.
      await settled(stage);
      standing.alert.settle();
      standing.film.settle();
    },
    items: () => [
      { id: 'alert', label: view.kind === 'all' ? 'Сповіщення' : `Сповіщення «${names[view.kind]}»` },
      { id: 'film', label: '«Зараз дивимось»' },
    ].map((item) => ({
      ...item,
      node: standing[item.id].box,
      live: isBanner(item.id),
      value: valueAt(item.id, placeFor(item.id)),
      limits: { x: [-4 * SCENE.width, SCENE.width], y: [-4 * SCENE.height, SCENE.height], scale: SIZES, rotate: isBanner(item.id) ? [0, 0] : [-180, 180] },
    })),
    home: (id) => valueAt(id, homeFor(id)),
    onChange(id, wanted) {
      const before = placeFor(id);
      const now = valueAt(id, before);
      const untouched = Math.abs(now.x - wanted.x) < 0.01 && Math.abs(now.y - wanted.y) < 0.01 && Math.round(now.scale) === wanted.scale && now.rotate === wanted.rotate;
      if (untouched) return now;
      // A long text may be drawn smaller than its place asks for; moving it does not change what was asked.
      const scale = Math.round(now.scale) === wanted.scale ? before.scale : wanted.scale;
      const place = placeOf({ ...wanted, scale }, sizeOf(id));
      if (!samePlace(before, place)) keep(id, place);
      standing[id].move(placeFor(id));
      describe();
      return valueAt(id, placeFor(id));
    },
  };

  // ------------------------------------------------------------------------------------------
  // What is around it.

  const status = el('p', { class: 'note', role: 'status' });
  const growth = el('p', { class: 'note', 'aria-live': 'polite' });
  function describe() {
    const place = placeFor('alert');
    growth.textContent = isBanner('alert')
      ? 'Смуга завжди на всю ширину екрана: тут вибирається її висота на екрані й розмір літер.'
      : `Довший текст росте ${ACROSS[place.hold_x]} і ${DOWN[place.hold_y]}, за край екрана не виходить.`;
  }

  const kind = el('select', {}, el('option', { value: 'all', text: 'Усі види: спільне місце' }), ...kinds.map(([id, name]) => el('option', { value: id, text: name })));
  const own = check('Своє місце для цього виду', false);
  const long = check('Довге ім\'я й повідомлення', false);
  const behind = backdrop({ game: 'Гра, камера й чат', parts: [['camera', 'Камера'], ['chat', 'Чат']], status, redraw: () => redraw() });

  function sync() {
    own.hidden = view.kind === 'all';
    own.box.checked = Boolean(ownOf());
  }
  async function redraw() {
    sync();
    await editor.refresh();
    editor.select('alert');
    describe();
  }

  kind.addEventListener('change', () => { view.kind = kind.value; redraw(); });
  own.box.addEventListener('change', () => {
    settings.kinds[view.kind].place = own.box.checked ? { ...(settings.place || simplePlace(settings)) } : null;
    redraw();
  });
  long.box.addEventListener('change', () => { view.long = long.box.checked; redraw(); });
  const nine = readyPlaces((holdX, holdY) => editor.put('alert', valueAt('alert', readyPlace(holdX, holdY, placeFor('alert').scale))));

  const play = el('button', { type: 'button', text: 'Програти появу', onclick: async () => { view.entrance = true; await redraw(); } });
  const reset = el('button', { type: 'button', text: 'Скинути все', title: 'Повернути прості місця для всіх видів і картки фільму', onclick: () => {
    const before = structuredClone([settings.place, settings.film_place, ...kinds.map(([id]) => settings.kinds[id].place)]);
    const put = ([shared, film, ...each]) => {
      settings.place = shared;
      settings.film_place = film;
      kinds.forEach(([id], index) => { settings.kinds[id].place = each[index]; });
      redraw();
    };
    put(before.map(() => null));
    status.replaceChildren('Усе повернуто на прості місця. Збережіть, щоб це пішло в OBS. ', el('button', { type: 'button', text: 'Повернути, як було', onclick: () => { put(before); status.textContent = 'Повернуто, як було.'; } }));
  } });
  const saving = el('button', { type: 'button', class: 'primary', text: 'Зберегти', onclick: async () => {
    status.textContent = await save() ? 'Збережено. Сповіщення в OBS оновилися самі.' : 'Не збережено: причина внизу сторінки, її видно після закриття.';
  } });

  const host = el('div', { class: 'le-host' });
  const sheet = stageSheet({ name: 'Конструктор сповіщень', buttons: [play, reset, saving], closing() {
    editor?.close();
    for (const each of Object.values(standing)) each.stop();
    closed();
  } });
  sheet.show(
    el('div', { class: 'ap-choices' }, field('Вид сповіщення', kind), own, nine, ...behind.controls, long),
    // The line about growth changes while a card is dragged, so it stands below: above, a second
    // line of it would push the scene away from under the finger.
    status, host, growth);
  sync();
  editor = openLayoutEditor(host, scene);
  editor.ready.then(() => { editor.select('alert'); describe(); });
  return { close: sheet.close };
}
