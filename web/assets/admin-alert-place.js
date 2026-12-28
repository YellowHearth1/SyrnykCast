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
import { SAMPLES, buildCard, buildFilmCard, filmWords, resolveStyle, values } from './alert-render.js';
import { FILM_HOME, SCENE, drawnAt, placeOf, readyPlace, simplePlace, standAt } from './alert-place.js';
import { openLayoutEditor } from './layout-editor.js';

/** Sizes a card may have on the scene, percent; the same as `PLACE_SCALE_RANGE` in syrnyk-core. */
const SIZES = [30, 300];
const SAMPLE_FILM = { poster: '', title: 'Тіні забутих предків', year: 1965, minutes: 97, person_name: 'Оля' };
const LONG_NAME = 'Мандрівниця з Карпат і Полісся';
const LONG_WORDS = 'Дивлюся вас щовечора після роботи. Дякую за спокійні етери, за жарти й за те, що читаєте чат. Нехай новий рік буде добрим, а мікрофон новим!';
const NINE = [
  ['Згори ліворуч', 'start', 'start'], ['Згори', 'middle', 'start'], ['Згори праворуч', 'end', 'start'],
  ['Ліворуч', 'start', 'middle'], ['Посередині', 'middle', 'middle'], ['Праворуч', 'end', 'middle'],
  ['Знизу ліворуч', 'start', 'end'], ['Знизу', 'middle', 'end'], ['Знизу праворуч', 'end', 'end'],
];
const ACROSS = { start: 'вправо', middle: 'в обидва боки', end: 'вліво' };
const DOWN = { start: 'вниз', middle: 'вгору й униз', end: 'вгору' };
const samePlace = (a, b) => ['x', 'y', 'hold_x', 'hold_y', 'scale', 'rotate'].every((key) => a[key] === b[key]);

/** Links alert-place.css once: only the constructor needs it. */
function loadStyles() {
  if (document.querySelector('link[data-alert-place]')) return;
  document.head.append(el('link', { rel: 'stylesheet', href: '/assets/alert-place.css', 'data-alert-place': '' }));
}

/** The streamer's picture cut to the whole scene, as a canvas: no address of it exists anywhere. */
async function sceneFromFile(file) {
  const picture = await createImageBitmap(file);
  const canvas = el('canvas', { class: 'ap-back', width: SCENE.width, height: SCENE.height });
  const scale = Math.max(SCENE.width / picture.width, SCENE.height / picture.height);
  const width = picture.width * scale;
  const height = picture.height * scale;
  canvas.getContext('2d').drawImage(picture, (SCENE.width - width) / 2, (SCENE.height - height) / 2, width, height);
  picture.close();
  return canvas;
}

/**
 * Opens the constructor over the whole window. `kinds` lists `[id, name]` of the alerts, `save()`
 * stores the panel's settings and tells whether it worked, `closed()` runs when the sheet is gone.
 */
export function openPlaces({ settings, kinds, save, closed }) {
  loadStyles();
  const view = { kind: 'all', long: false, picture: 'game', own: null, entrance: false };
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
      const back = view.picture === 'own' && view.own ? view.own : el('div', { class: `ap-back ap-${view.picture}` });
      const parts = view.picture === 'own' ? [] : [el('div', { class: 'ap-part ap-camera', text: 'Камера' }), el('div', { class: 'ap-part ap-chat', text: 'Чат' })];
      stage.classList.add('ap-scene');
      stage.replaceChildren(back, ...parts, filmHolder, holder);
      // Fonts and pictures of the look change the size of the card, so they are waited for.
      await Promise.all([document.fonts.ready, ...[...stage.querySelectorAll('img')].map((image) => image.decode().catch(() => {}))]);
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
  const picture = el('select', {}, el('option', { value: 'game', text: 'Гра, камера й чат' }), el('option', { value: 'light', text: 'Світле відео' }), el('option', { value: 'own', text: 'Свій знімок сцени…' }));
  const file = el('input', { type: 'file', accept: 'image/png,image/jpeg,image/webp', hidden: true });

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
  picture.addEventListener('change', () => {
    if (picture.value === 'own' && !view.own) { picture.value = view.picture; file.click(); return; }
    view.picture = picture.value;
    redraw();
  });
  file.addEventListener('change', async () => {
    const [chosen] = file.files;
    file.value = '';
    if (!chosen) return;
    try {
      view.own = await sceneFromFile(chosen);
    } catch {
      status.textContent = 'Браузер не зміг прочитати цю картинку. Спробуйте PNG або JPEG.';
      return;
    }
    view.picture = 'own';
    picture.value = 'own';
    status.textContent = 'Знімок лишається у вашому браузері й на сервер не йде.';
    redraw();
  });

  const nine = el('div', { class: 'ap-nine', role: 'group', 'aria-label': 'Швидке місце' }, ...NINE.map(([name, holdX, holdY]) => el('button', {
    type: 'button', title: name, 'aria-label': name,
    onclick: () => editor.put('alert', valueAt('alert', readyPlace(holdX, holdY, placeFor('alert').scale))),
  })));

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
  const close = () => {
    editor?.close();
    for (const each of Object.values(standing)) each.stop();
    sheet.remove();
    document.documentElement.classList.remove('le-locked');
    closed();
  };

  const host = el('div', { class: 'le-host' });
  const sheet = el('section', { class: 'card stack le-full', role: 'dialog', 'aria-modal': 'true', 'aria-label': 'Конструктор сповіщень' },
    el('div', { class: 'row wrap le-sheet-head' }, el('h2', { text: 'Конструктор сповіщень' }), play, reset, saving,
      el('button', { type: 'button', text: 'Закрити конструктор', onclick: close })),
    el('div', { class: 'ap-choices' }, field('Вид сповіщення', kind), own, el('div', { class: 'ap-choice' }, el('span', { text: 'Швидке місце' }), nine), field('Що позаду', picture), file, long),
    // The line about growth changes while a card is dragged, so it stands below: above, a second
    // line of it would push the scene away from under the finger.
    status, host, growth);
  document.body.append(sheet);
  document.documentElement.classList.add('le-locked');
  sync();
  editor = openLayoutEditor(host, scene);
  editor.ready.then(() => { editor.select('alert'); describe(); });
  return { close };
}
