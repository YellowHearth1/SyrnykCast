// Controls of the creator's panel bound to a field of an object: every change is written at once
// and `changed` redraws the preview. Shared by «Сповіщення» and «Чат на екрані».
import { el } from './common.js';
import { check, flash, input, run } from './admin-ui.js';

export const GENERIC_FONTS = [['system-ui', 'системний'], ['sans-serif', 'без засічок'], ['serif', 'із засічками'], ['monospace', 'моноширинний'], ['cursive', 'рукописний'], ['fantasy', 'декоративний'], ['ui-rounded', 'заокруглений']];
export const WEIGHTS = [[100, 'Найтонший'], [200, 'Дуже тонкий'], [300, 'Тонкий'], [400, 'Звичайний'], [500, 'Середній'], [600, 'Напівжирний'], [700, 'Жирний'], [800, 'Дуже жирний'], [900, 'Найжирніший']];
export const FITS = [['cover', 'Заповнити'], ['contain', 'Вмістити цілком'], ['tile', 'Плиткою'], ['stretch', 'Розтягнути']];
export const IMAGE_TYPES = 'image/png,image/jpeg,image/gif,image/webp';
export const FONT_TYPES = '.woff2,.woff,.ttf,.otf,font/woff2,font/woff,font/ttf,font/otf';

export const options = (list, value) => list.map(([id, text]) => el('option', { value: id, text, selected: String(id) === String(value ?? '') }));

/** A choice; with `same`, an empty first option stores null («as the kind has it»). */
export function choose(obj, key, list, changed, same) {
  const node = el('select', {}, ...options(same ? [['', same], ...list] : list, obj[key]));
  node.addEventListener('input', () => {
    const number = typeof list[0][0] === 'number';
    obj[key] = node.value === '' && same ? null : number ? Number(node.value) : node.value;
    changed();
  });
  return node;
}

export function slider(obj, key, { min, max, step = 1, unit = '', format = (value) => `${value}${unit}` }, changed) {
  const range = el('input', { type: 'range', min, max, step, value: obj[key] });
  const label = el('span', { class: 'note slider-value', text: format(obj[key]) });
  range.addEventListener('input', () => { obj[key] = Number(range.value); label.textContent = format(obj[key]); changed(); });
  return el('div', { class: 'row slider' }, range, label);
}

export function toggle(obj, key, label, changed) {
  const node = check(label, Boolean(obj[key]));
  node.box.addEventListener('input', () => { obj[key] = node.box.checked; changed(); });
  return node;
}

/** A colour; `optional` adds a «own colour» box, and none stores null (the theme's colour). */
export function colour(obj, key, changed, { optional = null, fallback = '#ffc23d' } = {}) {
  let own = null;
  const picker = input(obj[key] || fallback, { type: 'color' });
  picker.addEventListener('input', () => {
    obj[key] = picker.value;
    if (own) own.box.checked = true;
    changed();
  });
  if (!optional) return picker;
  // The box beside names the picker too, for a screen reader that reaches it on its own.
  if (!picker.getAttribute('aria-label')) picker.setAttribute('aria-label', optional);
  own = check(optional, Boolean(obj[key]));
  own.box.addEventListener('input', () => { obj[key] = own.box.checked ? picker.value : null; changed(); });
  return el('div', { class: 'row' }, own, picker);
}

export async function upload(path, file, force = false) {
  const address = force ? `${path}${path.includes('?') ? '&' : '?'}force=true` : path;
  const response = await fetch(address, { method: 'POST', body: file, credentials: 'same-origin', headers: { 'Content-Type': 'application/octet-stream' } });
  const data = await response.json().catch(() => ({}));
  // The nudity filter refused the picture; only the channel's owner may add it after looking.
  if (!response.ok && data.nudity && !force && confirm(`${data.error}\n\nЯкщо фільтр помилився, власник каналу може все одно додати цю картинку. Додати?`)) return upload(path, file, true);
  if (!response.ok) throw new Error(data.error || 'Не вдалося завантажити файл.');
  return data;
}

/** An uploaded file kept by its hash: a picture shows itself, other files a note. */
export function fileSlot(obj, key, { path, accept, empty, picture = true }, changed) {
  const slot = el('div', { class: 'alert-picture' });
  const chooser = el('input', { type: 'file', accept, 'aria-label': empty });
  const draw = () => slot.replaceChildren(...[
    obj[key]
      ? picture ? el('img', { src: `/avatars/${obj[key]}`, alt: '', height: 72 }) : el('span', { class: 'pill ok', text: 'Файл на сервері' })
      : el('span', { class: 'note', text: empty }),
    obj[key] ? el('button', { type: 'button', text: 'Прибрати', onclick: () => { obj[key] = null; draw(); changed(); } }) : null,
  ].filter(Boolean));
  chooser.addEventListener('change', async () => {
    const [file] = chooser.files;
    if (!file) return;
    const result = await run(() => upload(path, file), 'Файл завантажено. Не забудьте зберегти.');
    if (result) { obj[key] = result.hash; draw(); changed(); }
    chooser.value = '';
  });
  draw();
  return el('div', { class: 'stack-tight' }, chooser, slot);
}

export const section = (title, ...children) => el('fieldset', { class: 'alert-section' }, el('legend', { text: title }), ...children);
export const grid = (...children) => el('div', { class: 'grid-2' }, ...children);

/** Shows `node` only while `when()` holds; `updates` re-checks after every change. */
export function shownWhen(node, when, updates) {
  const update = () => { node.hidden = !when(); };
  updates.push(update);
  update();
  return node;
}

export async function listLocalFonts(datalist, note) {
  try {
    const fonts = await window.queryLocalFonts();
    const families = [...new Set(fonts.map((font) => font.family))].sort((a, b) => a.localeCompare(b, 'uk'));
    datalist.replaceChildren(...GENERIC_FONTS.map(([id, text]) => el('option', { value: id, label: text })), ...families.map((family) => el('option', { value: family })));
    // Chromium answers with an empty list when the visitor has not allowed access to fonts.
    note.textContent = families.length
      ? `Знайдено шрифтів: ${families.length}. Почніть вписувати назву або виберіть зі списку.`
      : 'Браузер не показав жодного шрифту: мабуть, доступ до шрифтів не дозволено. Дозвольте «Шрифти» в налаштуваннях сайту (значок ліворуч від адреси) або впишіть назву вручну: усі назви показує команда fc-list : family.';
  } catch {
    flash('Браузер не дав переглянути шрифти. Дозвольте доступ до шрифтів для цього сайту або впишіть назву вручну.', true);
  }
}

/**
 * Whether a font has the Ukrainian letters. Without them the browser quietly takes those letters
 * from another font and the word looks patched together: the sample is measured in the font with
 * two different fallbacks; equal widths with both fallbacks mean the letters came from them.
 */
export function hasUkrainianLetters(family) {
  const g = document.createElement('canvas').getContext('2d');
  const sample = "ҐЄІЇґєії'";
  const width = (font) => { g.font = `72px ${font}`; return g.measureText(sample).width; };
  return ['monospace', 'serif'].some((fallback) => Math.abs(width(`${family}, ${fallback}`) - width(fallback)) > 0.5);
}
