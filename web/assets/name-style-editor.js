// The paid subscriber's name style in the profile (В-525): two to four colour
// zones across the name, picked one at a time with the shared colour picker, and an optional
// texture picture over the letters. The server keeps it only for subscribers and the chat shows
// it only while the subscription lasts.
import { api, el } from './common.js';
import { t } from './i18n.js';
import { colorPicker } from './color-picker.js';
import { applyNameStyle } from './chat.js';

const DEFAULT_ZONES = ['#ff5f6d', '#ffc371', '#47cf73', '#4a90e2'];

/** The editor, started from the saved style if there is one. */
export function nameStyleEditor(profile) {
  let zones = [...(profile.name_style?.zones || DEFAULT_ZONES.slice(0, 2))];
  let texture = profile.name_style?.texture || null;
  let active = 0;
  const status = el('p', { class: 'note', role: 'status' });
  const preview = el('strong', { class: 'name-preview', text: profile.display_name || '' });
  const swatches = el('div', { class: 'row zone-swatches' });
  const pickerHolder = el('div');
  const showPreview = () => {
    preview.removeAttribute('style');
    applyNameStyle(preview, { zones, texture });
  };
  const drawPicker = () => {
    pickerHolder.replaceChildren(colorPicker(zones[active], (hex) => {
      zones[active] = hex;
      drawSwatches();
      showPreview();
    }, { square: t('colorSquare'), hue: t('colorHue'), code: t('colorCode') }));
  };
  const drawSwatches = () => {
    swatches.replaceChildren(...zones.map((zone, index) => {
      const button = el('button', { type: 'button', class: `zone-swatch${index === active ? ' active' : ''}`, 'aria-label': t('nameZone').replace('{n}', String(index + 1)), 'aria-pressed': String(index === active), onclick: () => { active = index; drawSwatches(); drawPicker(); } });
      button.style.backgroundColor = zone;
      return button;
    }));
  };
  const count = el('select', { 'aria-label': t('nameZones'), onchange: () => {
    const wanted = Number(count.value);
    zones = zones.slice(0, wanted);
    while (zones.length < wanted) zones.push(DEFAULT_ZONES[zones.length]);
    active = Math.min(active, wanted - 1);
    drawSwatches();
    drawPicker();
    showPreview();
  } }, ...[2, 3, 4].map((n) => el('option', { value: String(n), text: String(n), selected: n === zones.length })));
  const file = el('input', { type: 'file', accept: 'image/png,image/gif,image/webp,image/jpeg', onchange: async () => {
    const chosen = file.files?.[0];
    if (!chosen) return;
    try {
      // The picture goes as it is, not as JSON.
      const response = await fetch('/api/v1/me/name-texture', { method: 'POST', body: chosen, credentials: 'same-origin' });
      const answer = await response.json().catch(() => ({}));
      if (!response.ok) throw new Error(answer.error || t('nameTextureFailed'));
      texture = answer.hash;
      showPreview();
      status.textContent = t('nameTextureReady');
    } catch (error) { status.textContent = error.message; }
    file.value = '';
  } });
  const save = async (style, done) => {
    try {
      await api('/api/v1/me/name-style', { method: 'PUT', body: style });
      status.textContent = done;
    } catch (error) { status.textContent = error.message; }
  };
  drawSwatches();
  drawPicker();
  showPreview();
  // On a free site the style is everybody's, so the hint names no subscription (В-588).
  const hint = el('p', { class: 'note', text: t('nameStyleHint') });
  api('/api/v1/subscriptions').then((offer) => { if (offer.free_site) hint.textContent = t('nameStyleHintFree'); }).catch(() => {});
  return el('section', { class: 'stack' },
    el('h2', { text: t('nameStyleTitle') }),
    hint,
    el('label', { class: 'field' }, t('nameZones'), count),
    swatches, pickerHolder,
    el('label', { class: 'field' }, t('nameTexture'), file),
    el('button', { type: 'button', text: t('nameTextureRemove'), onclick: () => { texture = null; showPreview(); } }),
    preview,
    el('div', { class: 'row' },
      el('button', { type: 'button', class: 'primary', text: t('save'), onclick: () => save({ zones, texture }, t('saved')) }),
      el('button', { type: 'button', text: t('nameStyleRemove'), onclick: () => save({ zones: [] }, t('nameStyleRemoved')) })),
    status);
}

/** The name fonts a subscriber may choose (В-587); `syrnyk_core::name_font::FONTS` has the same ids. */
export const NAME_FONTS = ['caveat', 'pacifico', 'unbounded', 'jura', 'montserrat-alternates'];

/** The name font picker: the person's own name drawn in each font, and «none». */
export function nameFontEditor(profile) {
  const status = el('p', { class: 'note', role: 'status' });
  const preview = el('strong', { class: 'name-preview', text: profile.display_name || '' });
  const choice = el('select', {},
    el('option', { value: '', text: t('nameFontNone'), selected: !profile.name_font }),
    ...NAME_FONTS.map((id) => el('option', { value: id, text: t(`nameFont_${id}`), selected: profile.name_font === id })));
  const show = () => { if (choice.value) preview.dataset.nameFont = choice.value; else delete preview.dataset.nameFont; };
  choice.addEventListener('change', show);
  show();
  const save = async () => {
    try {
      await api('/api/v1/me/name-font', { method: 'PUT', body: { font: choice.value } });
      status.textContent = choice.value ? t('saved') : t('nameFontRemoved');
    } catch (error) { status.textContent = error.message; }
  };
  return el('section', { class: 'stack' },
    el('h2', { text: t('nameFontTitle') }),
    el('p', { class: 'note', text: t('nameFontHint') }),
    el('label', { class: 'field' }, t('nameFontTitle'), choice),
    preview,
    el('button', { type: 'button', class: 'primary', text: t('save'), onclick: save }),
    status);
}
