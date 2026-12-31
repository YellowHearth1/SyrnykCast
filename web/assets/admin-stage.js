// The scene of the stream in the panel's constructors (В-705, В-709): what lies behind the elements,
// the nine ready places and the sheet over the whole window. Shared by the constructor of alerts
// (admin-alert-place.js) and of the scene for OBS (admin-scene-editor.js), with the words for a place.
import { el } from './common.js';
import { field } from './admin-ui.js';
import { SCENE } from './alert-place.js';

const NINE = [
  ['Згори ліворуч', 'start', 'start'], ['Згори', 'middle', 'start'], ['Згори праворуч', 'end', 'start'],
  ['Ліворуч', 'start', 'middle'], ['Посередині', 'middle', 'middle'], ['Праворуч', 'end', 'middle'],
  ['Знизу ліворуч', 'start', 'end'], ['Знизу', 'middle', 'end'], ['Знизу праворуч', 'end', 'end'],
];

/** The part of the card that stands at the point of a place, by its sides across and down. */
const HELD = {
  start: { start: 'лівий верхній кут', middle: 'середина лівого краю', end: 'лівий нижній кут' },
  middle: { start: 'середина верхнього краю', middle: 'середина картки', end: 'середина нижнього краю' },
  end: { start: 'правий верхній кут', middle: 'середина правого краю', end: 'правий нижній кут' },
};

/** «правий нижній кут: 1888 px зліва, 1048 px згори, розмір 150 %», so a place can be read without the constructor. */
export const placeInWords = (place) => `${HELD[place.hold_x][place.hold_y]}: ${place.x} px зліва, ${place.y} px згори, розмір ${place.scale} %${place.rotate ? `, поворот ${place.rotate}°` : ''}`;

/** When each style sheet linked here has come, or is known not to come. */
const styles = new Map();

/** Links a style sheet of the constructors once: nothing else in the panel needs them. */
export function loadStyle(name) {
  const href = `/assets/${name}`;
  if ([...document.querySelectorAll('link[rel="stylesheet"]')].some((link) => link.getAttribute('href') === href)) return;
  const link = el('link', { rel: 'stylesheet', href });
  styles.set(name, new Promise((resolve) => {
    link.addEventListener('load', resolve, { once: true });
    // One that did not come is asked for again when a constructor is opened next time.
    link.addEventListener('error', () => { link.remove(); resolve(); }, { once: true });
  }));
  document.head.append(link);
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
 * What lies behind the elements: a drawn game with `parts` marked on it, a light video, or the
 * streamer's own picture, which stays in the browser. `controls` go into the row of choices, `nodes()`
 * gives what to put on the stage, and `redraw()` is called after a choice.
 */
export function backdrop({ game, parts, status, redraw }) {
  const chosen = { picture: 'game', own: null };
  const picture = el('select', {}, el('option', { value: 'game', text: game }), el('option', { value: 'light', text: 'Світле відео' }), el('option', { value: 'own', text: 'Свій знімок сцени…' }));
  const file = el('input', { type: 'file', accept: 'image/png,image/jpeg,image/webp', hidden: true });
  picture.addEventListener('change', () => {
    if (picture.value === 'own' && !chosen.own) { picture.value = chosen.picture; file.click(); return; }
    chosen.picture = picture.value;
    redraw();
  });
  file.addEventListener('change', async () => {
    const [first] = file.files;
    file.value = '';
    if (!first) return;
    try {
      chosen.own = await sceneFromFile(first);
    } catch {
      status.textContent = 'Браузер не зміг прочитати цю картинку. Спробуйте PNG або JPEG.';
      return;
    }
    chosen.picture = 'own';
    picture.value = 'own';
    status.textContent = 'Знімок лишається у вашому браузері й на сервер не йде.';
    redraw();
  });
  return {
    controls: [field('Що позаду', picture), file],
    nodes: () => (chosen.picture === 'own' && chosen.own ? [chosen.own]
      : [el('div', { class: `ap-back ap-${chosen.picture}` }), ...parts.map(([name, text]) => el('div', { class: `ap-part ap-${name}`, text }))]),
  };
}

/** The nine ready places as buttons; `pick(hold_x, hold_y)` gets the chosen one. */
export const readyPlaces = (pick) => el('div', { class: 'ap-choice' }, el('span', { text: 'Швидке місце' }),
  el('div', { class: 'ap-nine', role: 'group', 'aria-label': 'Швидке місце' }, ...NINE.map(([name, holdX, holdY]) => el('button', { type: 'button', title: name, 'aria-label': name, onclick: () => pick(holdX, holdY) }))));

/**
 * The sheet of a constructor over the whole window: `buttons` stand beside its name, `closing()` runs
 * when it is gone. It hangs on <body>, as a transformed ancestor would hold a fixed element.
 */
export function stageSheet({ name, buttons, closing }) {
  loadStyle('alert-place.css');
  const close = () => {
    sheet.remove();
    document.documentElement.classList.remove('le-locked');
    closing();
  };
  const sheet = el('section', { class: 'card stack le-full', role: 'dialog', 'aria-modal': 'true', 'aria-label': name },
    el('div', { class: 'row wrap le-sheet-head' }, el('h2', { text: name }), ...buttons,
      el('button', { type: 'button', text: 'Закрити конструктор', onclick: close })));
  return {
    close,
    show(...content) {
      sheet.append(...content);
      document.body.append(sheet);
      document.documentElement.classList.add('le-locked');
    },
  };
}

/** Waits for the styles, the fonts and the pictures on the stage: they change the size of what is placed. */
export async function settled(stage) {
  await Promise.all(styles.values());
  await Promise.all([document.fonts.ready, ...[...stage.querySelectorAll('img')].map((image) => image.decode().catch(() => {}))]);
}
