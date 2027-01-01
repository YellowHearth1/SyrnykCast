// A person's card: who they are and everything that can be done with them, platform by platform.
import { api, el, formatTime } from './common.js';
import { t } from './i18n.js';
import { platformMark } from './badges.js';
import { fitCapHeights } from './cap-height.js';
import { personMessages } from './chat-search.js';

const PLATFORM_ORDER = ['twitch', 'youtube', 'syrnykcast'];
const TIMEOUTS = [[60, 'minute'], [600, 'tenMinutes'], [3600, 'hour'], [86400, 'day']];
/** Actions that first ask for a reason. */
const WITH_REASON = new Set(['timeout', 'ban', 'warn']);
const DANGEROUS = new Set(['ban', 'remove_moderator', 'remove_site_moderator']);

const platformName = (platform) => t(`platform_${platform}`);

function dialogFor() {
  let dialog = document.getElementById('user-card');
  if (!dialog) {
    dialog = el('dialog', { id: 'user-card', class: 'wide user-card', 'aria-label': t('userCard') });
    document.body.append(dialog);
  }
  return dialog;
}

function facts(card) {
  const rows = [];
  if (card.handle) rows.push([t('userHandle'), card.handle]);
  rows.push([t('userMessages'), String(card.messages)]);
  if (card.first_seen_ms) rows.push([t('userFirstSeen'), formatTime(card.first_seen_ms)]);
  if (card.last_seen_ms) rows.push([t('userLastSeen'), formatTime(card.last_seen_ms)]);
  if (card.profile) rows.push([t('userProfile'), card.profile.name]);
  return el('dl', { class: 'user-facts' }, ...rows.flatMap(([name, value]) => [el('dt', { text: name }), el('dd', { text: value })]));
}

function marks(card) {
  const list = [];
  if (card.is_owner) list.push(t('ownerBadge'));
  if (card.is_moderator) list.push(t('moderatorBadge'));
  if (card.is_vip) list.push('VIP');
  if (card.sanctioned) list.push(t('userSanctioned'));
  return list.length ? el('div', { class: 'row' }, ...list.map((text) => el('span', { class: 'pill', text }))) : null;
}

function targetOf(card) {
  return card.platform === 'syrnykcast'
    ? { type: 'person', id: card.id }
    : { type: 'account', platform: card.platform, platform_user_id: card.id, display_name: card.name };
}

async function perform(card, tool, form) {
  if (tool.action === 'timeout' || tool.action === 'ban') {
    const answer = await api('/api/v1/mod/sanctions', { method: 'POST', body: {
      target: targetOf(card), kind: tool.action, seconds: tool.action === 'timeout' ? Number(form.seconds.value) : undefined,
      reason: form.reason.value.trim() || t('moderatorDecision'), platforms: [tool.platform],
      delete_all: tool.action === 'ban' ? form.deleteAll.checked : undefined,
    } });
    return answer.results?.find((item) => item.platform === tool.platform) || { ok: true, detail: t('done') };
  }
  const { result } = await api('/api/v1/mod/user/action', { method: 'POST', body: {
    platform: card.platform, id: card.id, on: tool.platform, action: tool.action, reason: form.reason.value,
  } });
  return result;
}

function toolButton(card, tool, form, reload) {
  const label = t(`tool_${tool.action}`);
  const button = el('button', { type: 'button', class: DANGEROUS.has(tool.action) ? 'danger' : '', text: label, disabled: Boolean(tool.blocked) });
  if (tool.blocked) {
    button.title = t(`blocked_${tool.blocked}`);
    return el('div', { class: 'user-tool' }, button, el('small', { class: 'note', text: t(`blocked_${tool.blocked}`) }));
  }
  button.addEventListener('click', async () => {
    if (DANGEROUS.has(tool.action) && !confirm(`${label}: ${card.name}?`)) return;
    if (WITH_REASON.has(tool.action) && document.activeElement !== form.reason && !form.reason.value.trim() && tool.action === 'warn') form.reason.focus();
    form.status.textContent = '…';
    try {
      const result = await perform(card, tool, form);
      await reload(`${platformName(tool.platform)}: ${result.ok ? t('done') : result.detail}`);
    } catch (error) { form.status.textContent = error.message; }
  });
  return el('div', { class: 'user-tool' }, button);
}

/** The person's points and the way to give or take some, for whoever runs the rewards. */
function pointsPart(card, status) {
  const shown = el('b', { text: card.points.toLocaleString() });
  const amount = el('input', { type: 'number', min: 1, max: 1000000, step: 1, inputMode: 'numeric', class: 'points-amount', 'aria-label': t('userPointsAmount'), placeholder: t('userPointsAmount') });
  const change = (sign) => async () => {
    const wanted = Math.trunc(Number(amount.value));
    if (!wanted || wanted < 0) { amount.focus(); return; }
    try {
      const { balance } = await api('/api/v1/admin/points/grant', { method: 'POST', body: { person_id: card.profile.id, amount: sign * wanted } });
      shown.textContent = balance.toLocaleString();
      amount.value = '';
      status.textContent = t('done');
    } catch (error) { status.textContent = error.message; }
  };
  return el('section', { class: 'stack user-points' }, el('h3', {}, `${t('userPoints')}: `, shown),
    el('div', { class: 'row' }, el('div', { class: 'grow' }, amount), el('button', { type: 'button', class: 'give-points', text: t('userPointsGive'), onclick: change(1) }), el('button', { type: 'button', class: 'take-points', text: t('userPointsTake'), onclick: change(-1) })));
}

function render(dialog, card, reload, message = '', personId = null, viewer = null) {
  const reason = el('input', { maxLength: 300, placeholder: t('reasonHint'), 'aria-label': t('reason') });
  const seconds = el('select', { 'aria-label': t('timeoutLength') }, ...TIMEOUTS.map(([value, name]) => el('option', { value, text: t(`for_${name}`), selected: value === 600 })));
  const status = el('p', { class: 'note', role: 'status', text: message });
  const deleteAll = el('input', { type: 'checkbox' });
  const form = { reason, seconds, status, deleteAll };
  const canBan = card.tools.some((tool) => tool.action === 'ban' && !tool.blocked);
  const sections = PLATFORM_ORDER.map((platform) => {
    const tools = card.tools.filter((tool) => tool.platform === platform);
    if (!tools.length) return null;
    return el('section', { class: 'stack user-platform' }, el('h3', { class: 'cap-fit' }, platformMark(platform), platformName(platform)),
      el('div', { class: 'user-tools' }, ...tools.map((tool) => toolButton(card, tool, form, reload))));
  });
  const accounts = card.accounts?.length ? el('p', { class: 'note', text: `${t('userAccounts')}: ${card.accounts.map((item) => `${item.provider} ${item.handle}`).join(', ')}` }) : null;
  dialog.replaceChildren(el('div', { class: 'stack' },
    el('div', { class: 'row' }, el('h2', { class: 'grow', text: card.name }), el('button', { type: 'button', text: t('close'), onclick: () => dialog.close() })),
    el('p', { class: 'note', text: platformName(card.platform) }), marks(card), facts(card), accounts,
    personId ? el('button', { type: 'button', text: t('achievements'), onclick: () => import('./profile-card.js').then((module) => module.openProfile(personId, viewer)) }) : null,
    el('div', { class: 'grid-2' }, el('label', { class: 'field' }, t('reason'), reason), el('label', { class: 'field' }, t('timeoutLength'), seconds)),
    canBan ? el('label', { class: 'check' }, deleteAll, el('span', { text: t('banDeleteAll') })) : null,
    status, ...sections, card.points == null ? null : pointsPart(card, status), card.messages ? personMessages(card.platform, card.id) : null));
}

/** Opens the card of the author of a chat message. */
export async function openUserCard(message, viewer = null) {
  const dialog = dialogFor();
  const id = message.platform === 'syrnykcast' ? (message.person_id || message.author_id) : message.author_id;
  const path = `/api/v1/mod/user?platform=${encodeURIComponent(message.platform)}&id=${encodeURIComponent(id)}`;
  const reload = async (text = '') => render(dialog, await api(path), reload, text, message.person_id, viewer);
  await reload();
  if (!dialog.open) dialog.showModal();
  fitCapHeights(dialog);
}
