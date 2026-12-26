// A person's profile with achievements, and the part of the account window where a person picks
// which achievements to show next to their name and the colour of the name. Loads on first use.
import { api, el, icon, formatTime } from './common.js';
import { t } from './i18n.js';
import { colorPicker } from './color-picker.js';
import { nameFontEditor, nameStyleEditor } from './name-style-editor.js';
import { namePlateEditor } from './name-plate-editor.js';
import { achievementCatalog, achievementBadge, achievementTitle, achievementDescription, readableNameColor } from './chat.js';

function dialogFor() {
  let dialog = document.getElementById('profile-card');
  if (!dialog) {
    dialog = el('dialog', { id: 'profile-card', class: 'wide', 'aria-label': t('profileTitle') });
    document.body.append(dialog);
  }
  return dialog;
}

const hours = (minutes) => Math.floor(minutes / 60);

function tile(item, earned, extra) {
  return el('li', { class: 'achievement-tile' }, achievementBadge(item.id),
    el('div', { class: 'stack-tight' }, el('strong', { text: achievementTitle(item) }), el('span', { class: 'note', text: achievementDescription(item) }),
      el('span', { class: 'note', text: `${t('earnedOn')} ${formatTime(earned.earned_at)}` })), extra);
}

/** Opens the profile of a signed-in person. `viewer` decides whether giving achievements is offered. */
export async function openProfile(personId, viewer) {
  const dialog = dialogFor();
  const status = el('p', { class: 'note', role: 'status' });
  const draw = async () => {
    const [profile, catalog] = await Promise.all([api(`/api/v1/people/${encodeURIComponent(personId)}/profile`), achievementCatalog()]);
    const manage = viewer?.permissions?.includes('manage_rewards');
    const earnedIds = new Set(profile.achievements.map((item) => item.id));
    const tiles = profile.achievements.filter((item) => catalog.has(item.id)).map((earned) => {
      const revoke = manage && earned.given ? el('button', { type: 'button', text: t('takeBack'), onclick: async () => {
        try { await api(`/api/v1/admin/achievements/${encodeURIComponent(earned.id)}/revoke`, { method: 'POST', body: { person_id: personId } }); await draw(); } catch (error) { status.textContent = error.message; }
      } }) : null;
      return tile(catalog.get(earned.id), earned, revoke);
    });
    let give = null;
    if (manage) {
      const options = [...catalog.values()].filter((item) => !item.automatic && !earnedIds.has(item.id));
      if (options.length) {
        const select = el('select', { 'aria-label': t('giveAchievement') }, ...options.map((item) => el('option', { value: item.id, text: achievementTitle(item) })));
        give = el('div', { class: 'row' }, select, el('button', { class: 'primary', type: 'button', text: t('giveAchievement'), onclick: async () => {
          try { await api(`/api/v1/admin/achievements/${encodeURIComponent(select.value)}/grant`, { method: 'POST', body: { person_id: personId } }); await draw(); } catch (error) { status.textContent = error.message; }
        } }));
      }
    }
    // A viewer may gift someone else a subscription during a stream (В-433, В-434).
    const gift = viewer && viewer.id !== personId
      ? await import('./subscribe-dialog.js').then((module) => module.giftSection(personId, profile.display_name)).catch(() => null)
      : null;
    const name = el('h2', { class: 'grow', text: profile.display_name });
    if (profile.name_color) name.style.color = readableNameColor(profile.name_color);
    dialog.replaceChildren(el('div', { class: 'stack' },
      el('div', { class: 'row profile-head' }, profile.avatar ? el('img', { class: 'profile-avatar', src: `/avatars/${profile.avatar}`, alt: '', width: 56, height: 56 }) : icon('account'), name,
        el('button', { type: 'button', text: t('close'), onclick: () => dialog.close() })),
      el('p', { class: 'note', text: `${t('joined')} ${formatTime(profile.joined_at)} · ${t('messagesCount')}: ${profile.messages} · ${t('hoursOnStream')}: ${hours(profile.watch_minutes)}` }),
      // Who this was before: each earlier name with the day it was dropped.
      profile.earlier_names?.length ? el('p', { class: 'note', text: `${t('earlierNames')}: ${profile.earlier_names.map((item) => `${item.name} (${t('until')} ${formatTime(item.until)})`).join(', ')}` }) : null,
      el('h3', { text: t('achievements') }),
      tiles.length ? el('ul', { class: 'achievement-grid' }, ...tiles) : el('p', { class: 'note', text: t('noAchievements') }),
      give, gift, status));
  };
  await draw();
  if (!dialog.open) dialog.showModal();
}

/** The «how I look in chat» part of the account window. */
export async function lookSection(viewer) {
  const [profile, catalog, { max_shown: maxShown }] = await Promise.all([
    api(`/api/v1/people/${encodeURIComponent(viewer.id)}/profile`), achievementCatalog(), api('/api/v1/achievements'),
  ]);
  const status = el('p', { class: 'note', role: 'status' });
  const boxes = profile.achievements.filter((item) => catalog.has(item.id)).map((earned) => {
    const box = el('input', { type: 'checkbox', checked: earned.shown, value: earned.id });
    return el('label', { class: 'check achievement-choice' }, box, achievementBadge(earned.id), el('span', { text: achievementTitle(catalog.get(earned.id)) }));
  });
  const limit = () => {
    const chosen = boxes.filter((node) => node.firstChild.checked).length;
    for (const node of boxes) node.firstChild.disabled = !node.firstChild.checked && chosen >= maxShown;
  };
  boxes.forEach((node) => node.firstChild.addEventListener('change', limit));
  limit();
  const useColor = el('input', { type: 'checkbox', checked: Boolean(profile.name_color) });
  // The name as the chat will show it: the chosen colour, made readable on this theme.
  const preview = el('strong', { class: 'name-preview', text: profile.display_name || '' });
  const showPreview = (hex) => { preview.style.color = readableNameColor(hex); };
  const color = colorPicker(profile.name_color || '#e8c24a', (hex) => { useColor.checked = true; showPreview(hex); },
    { square: t('colorSquare'), hue: t('colorHue'), code: t('colorCode') });
  showPreview(profile.name_color || '#e8c24a');
  const save = async () => {
    try {
      await api('/api/v1/me/look', { method: 'PUT', body: {
        shown: boxes.filter((node) => node.firstChild.checked).map((node) => node.firstChild.value),
        name_color: useColor.checked ? color.value() : '',
      } });
      status.textContent = t('saved');
    } catch (error) { status.textContent = error.message; }
  };
  return el('section', { class: 'stack' }, el('h2', { text: t('chatLook') }),
    el('p', { class: 'note', text: t('chatLookHint').replace('{n}', maxShown) }),
    boxes.length ? el('div', { class: 'stack-tight' }, ...boxes) : el('p', { class: 'note', text: t('noAchievements') }),
    el('label', { class: 'check' }, useColor, el('span', { text: t('ownNameColor') })), color, preview,
    el('button', { type: 'button', text: t('save'), onclick: save }), status,
    nameStyleEditor(profile),
    nameFontEditor(profile),
    namePlateEditor(profile));
}
