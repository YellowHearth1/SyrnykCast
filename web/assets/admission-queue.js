// «Заявки в чат»: people who want to write in the chat. A moderator reads the
// form or the rule points the person did not agree to, and lets them in, declines (they may send
// again) or keeps them out. Used in the studio and in a dialog next to the chat; the code loads
// only when somebody opens it.
import { api, el, formatTime } from './common.js';
import { t } from './i18n.js';

const fill = (key, values) => Object.entries(values).reduce((text, [name, value]) => text.replace(`{${name}}`, value), t(key));

function header(item) {
  const status = item.status === 'pending' ? '' : item.status === 'admitted' ? 'ok' : 'bad';
  return el('div', { class: 'caught-head' }, el('strong', { text: item.display_name }), el('span', { class: 'note', text: formatTime(item.submitted_at) }),
    el('span', { class: 'pill', text: t(`admission_mode_${item.mode}`) }),
    el('span', { class: `pill ${status}`, text: t(`admission_status_${item.status}`) }));
}

/** What the person wrote or did not agree to. */
function body(item) {
  const parts = [];
  if (item.answers.length) {
    parts.push(el('dl', { class: 'admission-answers' }, ...item.answers.flatMap((answer) => [
      el('dt', { text: answer.question }), el('dd', { text: answer.answer || '—' })])));
  }
  if (item.declined.length) {
    parts.push(el('p', { class: 'note', text: `${t('admissionDeclinedPoints')}:` }),
      el('ul', { class: 'admission-declined' }, ...item.declined.map((point) => el('li', { class: 'caught-text', text: point }))));
  }
  if (item.mode === 'quiz') parts.push(el('p', { class: 'note', text: fill('admissionMistakes', { count: item.mistakes }) }));
  return parts;
}

/** Buttons for a request. Keeping out asks once more before it happens. */
function actions(item, decide) {
  const row = el('div', { class: 'row caught-actions' });
  if (item.status !== 'admitted') row.append(el('button', { type: 'button', class: 'primary', text: t('admissionAdmit'), onclick: () => decide('admit') }));
  if (item.status === 'pending') row.append(el('button', { type: 'button', text: t('admissionReject'), title: t('admissionRejectHint'), onclick: () => decide('reject') }));
  if (item.status === 'failed' || item.status === 'refused') row.append(el('button', { type: 'button', text: t('admissionRetry'), onclick: () => decide('reject') }));
  if (item.status !== 'refused') {
    const refuse = el('button', { type: 'button', class: 'danger', text: t('admissionRefuse') });
    refuse.addEventListener('click', () => {
      if (refuse.dataset.armed) decide('refuse');
      else { refuse.dataset.armed = '1'; refuse.textContent = t('admissionRefuseConfirm'); }
    });
    row.append(refuse);
  }
  return row;
}

function entry(item, reload) {
  const status = el('p', { class: 'note', role: 'status' });
  const decide = async (decision) => {
    status.textContent = '';
    try {
      await api(`/api/v1/mod/admission/${encodeURIComponent(item.person_id)}`, { method: 'POST', body: { decision } });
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
export function admissionQueueView() {
  const list = el('div', { class: 'caught-list' });
  const decidedBox = el('input', { type: 'checkbox' });
  const reload = async () => {
    try {
      const { items } = await api(`/api/v1/mod/admission${decidedBox.checked ? '?all=true' : ''}`);
      list.replaceChildren(...(items.length ? items.map((item) => entry(item, reload)) : [el('p', { class: 'note', text: t('admissionQueueEmpty') })]));
    } catch (error) {
      list.replaceChildren(el('p', { class: 'err', text: error.message }));
    }
  };
  decidedBox.addEventListener('change', reload);
  const node = el('div', { class: 'stack' }, el('p', { class: 'note', text: t('admissionQueueHint') }),
    el('label', { class: 'check' }, decidedBox, el('span', { text: t('admissionShowDecided') })), list);
  reload();
  return { node, reload };
}

let open = null;

/** Opens the list in a dialog beside the chat. */
export function openAdmissionQueue() {
  let dialog = document.getElementById('admission-queue');
  if (!dialog) {
    dialog = el('dialog', { id: 'admission-queue', class: 'wide', 'aria-label': t('admissionQueue') });
    dialog.addEventListener('close', () => { open = null; });
    document.body.append(dialog);
  }
  open = admissionQueueView();
  dialog.replaceChildren(el('h2', { text: t('admissionQueue') }), open.node,
    el('button', { type: 'button', text: t('close'), onclick: () => dialog.close() }));
  if (!dialog.open) dialog.showModal();
}

/** Called when the server says the queue changed; refreshes the dialog if it is open. */
export function refreshAdmissionQueue() {
  open?.reload();
}
