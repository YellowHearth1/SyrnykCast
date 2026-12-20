// «Видалено фільтром»: messages the filters removed. The streamer or a moderator reads each one
// and decides: ban, timeout, immunity from that filter, or nothing. Used in the studio and in a
// dialog next to the chat; the code loads only when somebody opens it.
import { api, el, formatTime } from './common.js';
import { language, t } from './i18n.js';
import { concernCodeText, linkText } from './link-safety.js';

const TIMEOUTS = [[60, 'minute'], [600, 'tenMinutes'], [3600, 'hour'], [86400, 'day']];

function header(item) {
  const reason = item.reason === 'language' ? t('filterReasonLanguage')
    : item.reason === 'link' ? `${linkText().queueReason}: ${item.rules.map(concernCodeText).join('; ')}`
      : item.reason === 'complaint' ? `${t('filterReasonComplaint')} (${item.rules.length}): ${item.rules.join(', ')}`
      : `${t('filterReasonWords')}: ${item.rules.join(', ')}`;
  const marks = [el('span', { class: `pill platform-pill ${item.platform}`, text: t(`platform_${item.platform}`) }), el('span', { class: 'pill bad', text: reason })];
  if (item.immune) marks.push(el('span', { class: 'pill ok', text: t('filterImmune') }));
  return el('div', { class: 'caught-head' }, el('strong', { text: item.author_name }), el('span', { class: 'note', text: formatTime(item.caught_at) }), ...marks);
}

/** Buttons for an open entry. A ban asks once more before it happens. */
function actions(item, decide, can, domains) {
  const row = el('div', { class: 'row caught-actions' });
  if (can('ban')) {
    const ban = el('button', { class: 'danger', type: 'button', text: t('tool_ban') });
    ban.addEventListener('click', () => {
      if (ban.dataset.armed) decide({ kind: 'ban' });
      else { ban.dataset.armed = '1'; ban.textContent = t('filterBanConfirm'); }
    });
    row.append(ban);
  }
  if (can('timeout')) {
    const length = el('select', { 'aria-label': t('timeoutLength') }, ...TIMEOUTS.map(([seconds, key]) => el('option', { value: seconds, text: t(`for_${key}`), selected: seconds === 600 })));
    row.append(el('div', { class: 'caught-timeout' }, el('button', { type: 'button', text: t('tool_timeout'), onclick: () => decide({ kind: 'timeout', seconds: Number(length.value) }) }), length));
  }
  // Immunity from the word filter lets slurs through, so only whoever runs the bot may give it.
  // A suspicious link gets no immunity: the owner allows or blocks its domain instead (В-712).
  if (item.reason === 'link' && domains.lists) {
    for (const domain of linkDomains(item)) {
      row.append(el('button', { type: 'button', text: linkText().allowDomain(domain), onclick: () => domains.add('allowed', domain, () => decide({ kind: 'dismiss' })) }));
      row.append(el('button', { class: 'danger', type: 'button', text: linkText().blockDomain(domain), onclick: () => domains.add('blocked', domain, () => decide({ kind: 'dismiss' })) }));
    }
  }
  // A complaint names no filter to be immune from.
  if (!item.immune && item.reason !== 'link' && item.reason !== 'complaint' && (item.reason === 'language' || can('manage_bot'))) {
    row.append(el('button', { type: 'button', text: t('filterImmunity'), title: t('filterImmunityHint'), onclick: () => decide({ kind: 'immunity' }) }));
  }
  row.append(el('button', { type: 'button', text: t('filterDismiss'), onclick: () => decide({ kind: 'dismiss' }) }));
  return row;
}

function entry(item, reload, can, domains) {
  const status = el('p', { class: 'note', role: 'status' });
  const decide = async (decision) => {
    status.textContent = '';
    try {
      const answer = await api(`/api/v1/mod/filter-queue/${encodeURIComponent(item.id)}`, { method: 'POST', body: decision });
      const failed = (answer.sanction?.results || []).filter((result) => !result.ok);
      if (failed.length) {
        status.textContent = failed.map((result) => `${t(`platform_${result.platform}`)}: ${result.detail}`).join('; ');
        status.className = 'err';
        setTimeout(reload, 4000);
      } else reload();
    } catch (error) {
      status.textContent = error.message;
      status.className = 'err';
    }
  };
  const decided = item.decision
    ? el('p', { class: 'note', text: `${t('filterDecided')}: ${t(`decision_${item.decision}`)} · ${item.decided_by || ''}` })
    : actions(item, decide, can, domains);
  return el('article', { class: 'caught' }, header(item), el('blockquote', { class: 'caught-text', text: item.text }), decided, status);
}

/**
 * The list with its controls. `permissions` are the viewer's permission names.
 * Returns the node and a `reload` function for live updates.
 */
/** Domains of a link entry: its rules hold each real domain followed by why it looks suspicious. */
function linkDomains(item) {
  return [...new Set(item.rules.filter((rule) => !rule.includes(':') && /^[\p{L}\p{N}.-]+\.[\p{L}\p{N}-]+$/u.test(rule)))].slice(0, 2);
}

/**
 * The owner's «Дозволені» and «Заблоковані» domains (В-712). Staff who are not the owner never
 * see them: the server answers only the owner, and then the section stays away.
 */
function domainLists(onChange) {
  const state = { lists: null };
  const text = linkText();
  const status = el('p', { class: 'note', role: 'status' });
  const allowed = el('textarea', { rows: 4, spellcheck: false, autocapitalize: 'off', 'aria-label': text.allowed });
  const blocked = el('textarea', { rows: 4, spellcheck: false, autocapitalize: 'off', 'aria-label': text.blockedList });
  const builtIn = el('p', { class: 'note' });
  // The program's own list of blocked sites (В-736): shown as it is, never edited here.
  const project = el('div', { class: 'stack project-blocked-sites' });
  const showProject = (sites) => {
    const name = (site) => site.domain || text.projectKey(site.key);
    project.replaceChildren(
      el('h4', { text: text.projectTitle(sites.length) }),
      el('p', { class: 'note', text: text.projectHint }),
      sites.length
        ? el('ul', {}, ...sites.map((site) => el('li', {}, el('b', { text: name(site) }), ` · ${text.projectDate(site.added)} · ${language === 'en' ? site.reason_en : site.reason_uk}`)))
        : el('p', { class: 'note', text: text.projectEmpty }));
  };
  const lines = (area) => area.value.split(/\s+/).map((line) => line.trim()).filter(Boolean);
  const show = (lists) => {
    state.lists = lists;
    allowed.value = lists.allowed.join('\n');
    blocked.value = lists.blocked.join('\n');
  };
  const save = async (lists) => {
    status.className = 'note';
    try {
      show(await api('/api/v1/admin/link-domains', { method: 'PUT', body: lists }));
      status.textContent = text.domainAdded;
      return true;
    } catch (error) {
      status.textContent = error.message;
      status.className = 'err';
      return false;
    }
  };
  const node = el('details', { class: 'link-domains', hidden: true },
    el('summary', { text: text.listsTitle }),
    el('div', { class: 'stack' },
      el('p', { class: 'note', text: text.listsHint }), builtIn,
      el('label', { class: 'stack' }, el('span', { text: text.allowed }), allowed),
      el('label', { class: 'stack' }, el('span', { text: text.blockedList }), blocked),
      el('button', { type: 'button', text: text.save, onclick: () => save({ allowed: lines(allowed), blocked: lines(blocked) }) }),
      status, project));
  api('/api/v1/admin/link-domains').then((lists) => {
    show(lists);
    builtIn.textContent = text.builtIn(lists.known, lists.shorteners);
    showProject(lists.project || []);
    node.hidden = false;
    onChange();
  }).catch(() => {});
  return {
    node,
    get lists() { return state.lists; },
    /** Moves a domain into one list and out of the other, then runs `done`. */
    async add(list, domain, done) {
      const other = list === 'allowed' ? 'blocked' : 'allowed';
      const next = { ...state.lists, [list]: [...new Set([...state.lists[list], domain])], [other]: state.lists[other].filter((item) => item !== domain) };
      if (await save({ allowed: next.allowed, blocked: next.blocked })) done();
    },
  };
}

export function filterQueueView(permissions = []) {
  const can = (name) => permissions.includes(name);
  const list = el('div', { class: 'caught-list' });
  const decidedBox = el('input', { type: 'checkbox' });
  const reload = async () => {
    try {
      const { items } = await api(`/api/v1/mod/filter-queue${decidedBox.checked ? '?all=true' : ''}`);
      list.replaceChildren(...(items.length ? items.map((item) => entry(item, reload, can, domains)) : [el('p', { class: 'note', text: t('filterQueueEmpty') })]));
    } catch (error) {
      list.replaceChildren(el('p', { class: 'err', text: error.message }));
    }
  };
  decidedBox.addEventListener('change', reload);
  // Entries get their domain buttons once the owner's lists have loaded.
  const domains = domainLists(() => reload());
  const node = el('div', { class: 'stack' }, el('p', { class: 'note', text: t('filterQueueHint') }),
    el('label', { class: 'check' }, decidedBox, el('span', { text: t('filterQueueShowDecided') })), list, domains.node);
  reload();
  return { node, reload };
}

let open = null;

/** Opens the list in a dialog beside the chat. */
export function openFilterQueue(permissions) {
  let dialog = document.getElementById('filter-queue');
  if (!dialog) {
    dialog = el('dialog', { id: 'filter-queue', class: 'wide', 'aria-label': t('filterQueue') });
    dialog.addEventListener('close', () => { open = null; });
    document.body.append(dialog);
  }
  open = filterQueueView(permissions);
  dialog.replaceChildren(el('h2', { text: t('filterQueue') }), open.node,
    el('button', { type: 'button', text: t('close'), onclick: () => dialog.close() }));
  if (!dialog.open) dialog.showModal();
}

/** Called when the server says the queue changed; refreshes the dialog if it is open. */
export function refreshFilterQueue() {
  open?.reload();
}
