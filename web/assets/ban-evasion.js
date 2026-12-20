// «Схоже на обхід бана» (requirement В-703): a new account signed in from the browser a banned
// person used before. A normal account was banned at once; the owner and the moderators are only
// reported. Staff keep the ban or say «Це інша людина — розблокувати», after which the site never
// bans that pair again (one computer for a family, for example). Used in a dialog next to the chat
// and from the settings home page; the code loads only when somebody opens it.
import { api, el, formatTime } from './common.js';
import { t } from './i18n.js';

const fill = (key, values) => Object.entries(values).reduce((text, [name, value]) => text.replace(`{${name}}`, value), t(key));

function state(item) {
  if (item.decision === 'release') return ['ok', t('banEvasionReleased')];
  if (item.decision === 'keep') return ['bad', t('banEvasionKept')];
  return ['', t('banEvasionOpen')];
}

function header(item) {
  const [tone, label] = state(item);
  return el('div', { class: 'caught-head' }, el('strong', { text: item.person_name }), el('span', { class: 'note', text: formatTime(item.created_at) }),
    el('span', { class: `pill ${tone}`, text: label }));
}

/** Who it is, whom it resembles, why, and what the site already did. */
function body(item) {
  const done = !item.auto_banned ? t('banEvasionStaff') : item.ban_active ? t('banEvasionBanned') : t('banEvasionLifted');
  return [el('p', { text: fill('banEvasionWhy', { person: item.person_name, banned: item.banned_name }) }), el('p', { class: 'note', text: done })];
}

/** Buttons for an open notice: staff accounts were not banned, so they only get «Зрозуміло». */
function actions(item, decide) {
  if (item.decision) return null;
  const row = el('div', { class: 'row caught-actions' });
  if (item.auto_banned) {
    row.append(el('button', { type: 'button', class: 'primary', text: t('banEvasionKeep'), onclick: () => decide('keep') }),
      el('button', { type: 'button', text: t('banEvasionRelease'), title: t('banEvasionReleaseHint'), onclick: () => decide('release') }));
  } else {
    row.append(el('button', { type: 'button', class: 'primary', text: t('banEvasionAck'), onclick: () => decide('release') }));
  }
  return row;
}

function entry(item, reload) {
  const status = el('p', { class: 'note', role: 'status' });
  const decide = async (decision) => {
    status.textContent = '';
    try {
      await api(`/api/v1/mod/ban-evasion/${encodeURIComponent(item.id)}/${decision}`, { method: 'POST', body: {} });
      reload();
    } catch (error) {
      status.textContent = error.message;
      status.className = 'err';
    }
  };
  const decided = item.decided_by ? el('p', { class: 'note', text: `· ${item.decided_by}` }) : null;
  return el('article', { class: 'caught' }, header(item), ...body(item), decided, actions(item, decide), status);
}

/** The list with its controls. Returns the node and a `reload` function for live updates. */
export function banEvasionView() {
  const list = el('div', { class: 'caught-list' });
  const decidedBox = el('input', { type: 'checkbox' });
  const reload = async () => {
    try {
      const { items } = await api(`/api/v1/mod/ban-evasion${decidedBox.checked ? '?all=true' : ''}`);
      list.replaceChildren(...(items.length ? items.map((item) => entry(item, reload)) : [el('p', { class: 'note', text: t('banEvasionEmpty') })]));
    } catch (error) {
      list.replaceChildren(el('p', { class: 'err', text: error.message }));
    }
  };
  decidedBox.addEventListener('change', reload);
  const node = el('div', { class: 'stack' }, el('p', { class: 'note', text: t('banEvasionHint') }),
    el('label', { class: 'check' }, decidedBox, el('span', { text: t('admissionShowDecided') })), list);
  reload();
  return { node, reload };
}

let open = null;

/** Opens the list in a dialog. */
export function openBanEvasionQueue() {
  let dialog = document.getElementById('ban-evasion');
  if (!dialog) {
    dialog = el('dialog', { id: 'ban-evasion', class: 'wide', 'aria-label': t('banEvasionQueue') });
    dialog.addEventListener('close', () => { open = null; });
    document.body.append(dialog);
  }
  open = banEvasionView();
  dialog.replaceChildren(el('h2', { text: t('banEvasionQueue') }), open.node,
    el('button', { type: 'button', text: t('close'), onclick: () => dialog.close() }));
  if (!dialog.open) dialog.showModal();
}

/** Called when the server says the queue changed; refreshes the dialog if it is open. */
export function refreshBanEvasionQueue() {
  open?.reload();
}
