// The plate under the name in the profile (В-531…В-534): ready-made
// looks in three sets that are known to read well, or one's own plate of one to four colours.
// The preview shows the name on a light and a dark page at once, and the verdict under it is the
// server's own rule (`name-plate.js`): a plate the name vanishes into cannot be saved, a weak
// contrast gets an outline.
import { api, el } from './common.js';
import { t } from './i18n.js';
import { colorPicker } from './color-picker.js';
import { outlineFor, paintPlate, paintedColours, shownPlate } from './name-plate.js';

const CATEGORIES = [['light', 'platePresetsLight'], ['dark', 'platePresetsDark'], ['multi', 'platePresetsMulti'], ['custom', 'plateCustom']];
const DEFAULT_CUSTOM = ['#dbeafe', '#c7d2fe', '#fbcfe8', '#fde68a'];

/** The editor, started from the saved plate if there is one. */
export function namePlateEditor(profile) {
  const name = profile.display_name || '';
  let own = { color: profile.name_color, style: profile.name_style?.zones?.length >= 2 ? profile.name_style : null };
  let presets = [];
  // On a free site every plate is everybody's: no «for subscribers» mark (В-588).
  let freeSite = false;
  let category = profile.name_plate ? 'custom' : 'light';
  let chosen = null;
  let shape = profile.name_plate?.shape || 'square';
  let custom = [...(profile.name_plate?.colours || DEFAULT_CUSTOM.slice(0, 1))];
  let active = 0;

  const status = el('p', { class: 'note', role: 'status' });
  const verdict = el('p', { class: 'note', role: 'status' });
  const tabs = el('div', { class: 'row', role: 'group', 'aria-label': t('namePlateTitle') });
  const body = el('div', { class: 'stack-tight' });
  const light = el('div');
  const dark = el('div');
  light.style.background = '#ffffff';
  light.style.color = '#3f3f46';
  dark.style.background = '#18181b';
  dark.style.color = '#d4d4d8';

  /** The look being edited: the plate and the name's colours on it. */
  const current = () => (chosen
    ? { plate: { shape, colours: [...chosen.plate] }, look: chosen.name.length > 1 ? { style: { zones: chosen.name } } : { color: chosen.name[0] } }
    : { plate: { shape, colours: custom }, look: own });

  // A refused pair is shown as it would look, name vanishing and all, so the reason is plain to
  // see; the chat itself would paint such a name black or white.
  const sample = (plate, look) => {
    const node = el('span', { class: 'author' });
    const colours = paintedColours(look.color, look.style);
    const shown = outlineFor(plate.colours, colours) === 'refused' ? { shape: plate.shape, colours: plate.colours } : shownPlate(plate, colours);
    if (shown) paintPlate(node, name, shown, look);
    return node;
  };

  const saveButton = el('button', { type: 'button', class: 'primary', text: t('save'), onclick: () => save() });

  const showPreview = () => {
    const { plate, look } = current();
    light.replaceChildren(el('div', { class: 'note', text: t('platePreviewLight') }), sample(plate, look));
    dark.replaceChildren(el('div', { class: 'note', text: t('platePreviewDark') }), sample(plate, look));
    const colours = paintedColours(look.color, look.style);
    const shown = shownPlate(plate, colours);
    const outline = colours.length ? outlineFor(plate.colours, colours) : shown?.outline || null;
    const refused = outline === 'refused' || outline === undefined;
    verdict.textContent = refused ? t('plateRefused') : outline ? t('plateOutline') : t('plateClear');
    verdict.className = refused ? 'err' : 'note';
    saveButton.disabled = refused;
  };

  const shapes = el('div', { class: 'row' }, ...[['square', 'plateSquare'], ['round', 'plateRound']].map(([value, label]) => el('label', { class: 'check' },
    el('input', { type: 'radio', name: 'plate-shape', value, checked: value === shape, onchange: () => { shape = value; showPreview(); } }),
    el('span', { text: t(label) }))));
  const syncShapes = () => { for (const input of shapes.querySelectorAll('input')) input.checked = input.value === shape; };

  const presetGrid = () => el('div', { class: 'plate-presets' }, ...presets.filter((preset) => preset.category === category).map((preset) => el('button', {
    type: 'button',
    class: `plate-preset${chosen?.id === preset.id ? ' chosen' : ''}`,
    'aria-pressed': String(chosen?.id === preset.id),
    onclick: () => { chosen = preset; shape = preset.shape; syncShapes(); drawBody(); showPreview(); },
  }, sample({ shape: preset.shape, colours: preset.plate }, preset.name.length > 1 ? { style: { zones: preset.name } } : { color: preset.name[0] }),
  preset.subscribers && !freeSite ? el('span', { class: 'note', text: `★ ${t('plateForSubscribers')}` }) : null)));

  const customControls = () => {
    const swatches = el('div', { class: 'row zone-swatches' });
    const holder = el('div');
    const drawPicker = () => holder.replaceChildren(colorPicker(custom[active], (hex) => { custom[active] = hex; drawSwatches(); showPreview(); },
      { square: t('colorSquare'), hue: t('colorHue'), code: t('colorCode') }));
    const drawSwatches = () => swatches.replaceChildren(...custom.map((colour, index) => {
      const button = el('button', { type: 'button', class: `zone-swatch${index === active ? ' active' : ''}`, 'aria-label': t('plateColour').replace('{n}', String(index + 1)), 'aria-pressed': String(index === active), onclick: () => { active = index; drawSwatches(); drawPicker(); } });
      button.style.backgroundColor = colour;
      return button;
    }));
    const count = el('select', { 'aria-label': t('plateColours'), onchange: () => {
      const wanted = Number(count.value);
      custom = custom.slice(0, wanted);
      while (custom.length < wanted) custom.push(DEFAULT_CUSTOM[custom.length]);
      active = Math.min(active, wanted - 1);
      drawSwatches();
      drawPicker();
      showPreview();
    } }, ...[1, 2, 3, 4].map((n) => el('option', { value: String(n), text: n > 1 ? `${n} ★` : String(n), selected: n === custom.length })));
    drawSwatches();
    drawPicker();
    return el('div', { class: 'stack-tight' }, el('label', { class: 'field' }, t('plateColours'), count), swatches, holder);
  };

  const drawBody = () => body.replaceChildren(category === 'custom' ? customControls()
    : el('div', { class: 'stack-tight' }, presets.length ? presetGrid() : null, el('p', { class: 'note', text: t('platePresetNote') })));

  const drawTabs = () => tabs.replaceChildren(...CATEGORIES.map(([value, label]) => el('button', {
    type: 'button',
    class: value === category ? 'primary' : '',
    'aria-pressed': String(value === category),
    text: t(label),
    onclick: () => { category = value; if (value === 'custom') chosen = null; drawTabs(); drawBody(); showPreview(); },
  })));

  const save = async () => {
    const { plate } = current();
    const request = { shape: plate.shape, colours: plate.colours };
    if (chosen) request.name = chosen.name.length > 1 ? { color: '', zones: chosen.name } : { color: chosen.name[0], zones: [] };
    try {
      await api('/api/v1/me/name-plate', { method: 'PUT', body: request });
      if (chosen) own = chosen.name.length > 1 ? { color: null, style: { zones: chosen.name } } : { color: chosen.name[0], style: null };
      status.textContent = t('saved');
    } catch (error) { status.textContent = error.message; }
  };
  const remove = async () => {
    try {
      await api('/api/v1/me/name-plate', { method: 'PUT', body: { colours: [] } });
      status.textContent = t('plateRemoved');
    } catch (error) { status.textContent = error.message; }
  };

  drawTabs();
  drawBody();
  showPreview();
  Promise.all([api('/api/v1/name-plates'), api('/api/v1/subscriptions').catch(() => ({}))]).then(([answer, offer]) => { presets = answer.presets || []; freeSite = Boolean(offer.free_site); drawBody(); }).catch((error) => { status.textContent = error.message; });

  return el('section', { class: 'stack' },
    el('h2', { text: t('namePlateTitle') }),
    el('p', { class: 'note', text: t('namePlateHint') }),
    tabs, body,
    el('div', { class: 'field' }, el('span', { text: t('plateShape') }), shapes),
    el('div', { class: 'plate-previews' }, light, dark),
    verdict,
    el('div', { class: 'row' }, saveButton, el('button', { type: 'button', text: t('plateRemove'), onclick: remove })),
    status);
}
