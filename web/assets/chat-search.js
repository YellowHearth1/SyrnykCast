// Search in the kept chat for moderators: the card in the Studio and a person's latest messages in
// their card. The server looks through a part of the chat at a time, so a long chat holds nobody up.
import { api, el, $, formatTime } from './common.js';
import { t } from './i18n.js';
import { platformMark } from './badges.js';

/** The list for one search: messages found so far and the button that looks further back. */
function resultList(query, { names = true, onAuthor = null } = {}) {
  const rows = el('div', { class: 'stack-tight found-messages' });
  const status = el('p', { class: 'note', role: 'status' });
  const older = el('button', { type: 'button', hidden: true, text: t('chatSearchOlder'), onclick: () => load() });
  let before = '';

  const row = (message) => {
    const line = el('div', { class: 'list-row' });
    const remove = el('button', { type: 'button', class: 'danger', text: t('delete'), 'aria-label': `${t('delete')}: ${message.author}, ${message.text.slice(0, 60)}`, onclick: async () => {
      remove.disabled = true;
      try { await api(`/api/v1/mod/messages/${encodeURIComponent(message.id)}`, { method: 'DELETE' }); line.remove(); }
      catch (failure) { remove.disabled = false; status.textContent = failure.message; }
    } });
    const about = el('div', { class: 'note' }, platformMark(message.platform), ` ${formatTime(message.sent_at_ms)} `);
    if (names) about.append(onAuthor ? el('button', { type: 'button', class: 'link-button', text: message.author, onclick: () => onAuthor(message) }) : el('b', { text: message.author }));
    if (message.hidden) about.append(' ', el('span', { class: 'pill', text: t('chatSearchHidden') }));
    line.append(el('div', { class: 'grow' }, about, el('div', { class: 'found-text', text: message.text })), remove);
    return line;
  };

  const load = async () => {
    older.disabled = true;
    status.textContent = '…';
    try {
      const page = await api(`/api/v1/mod/messages?${new URLSearchParams({ ...query, ...(before ? { before } : {}) })}`);
      rows.append(...page.messages.map(row));
      before = page.next || '';
      older.hidden = !before;
      status.textContent = before ? t('chatSearchUntil').replace('{time}', formatTime(page.until_ms))
        : rows.childElementCount ? t('chatSearchEnd') : t('chatSearchNothing');
    } catch (failure) { status.textContent = failure.message; }
    older.disabled = false;
  };
  return { node: el('div', { class: 'stack-tight' }, rows, status, older), load };
}

/** The card «Пошук у чаті» in the Studio. */
export function setupChatSearch(openCard) {
  const box = $('#chat-search');
  const words = el('input', { type: 'search', id: 'chat-search-words', maxLength: 100, autocomplete: 'off', placeholder: t('chatSearchHint'), 'aria-label': t('chatSearchTitle') });
  const results = el('div', { id: 'chat-search-results' });
  const form = el('form', { class: 'row', role: 'search', onsubmit: (event) => {
    event.preventDefault();
    if (!words.value.trim()) { results.replaceChildren(); return; }
    const list = resultList({ q: words.value.trim() }, { onAuthor: openCard });
    results.replaceChildren(list.node);
    list.load();
  } }, el('div', { class: 'grow' }, words), el('button', { type: 'submit', text: t('chatSearchButton') }));
  box.replaceChildren(el('h2', { text: t('chatSearchTitle') }), form, results);
  box.hidden = false;
}

/** «Повідомлення» in a person's card: read only when somebody opens it. */
export function personMessages(platform, author) {
  const box = el('details', { class: 'person-messages' }, el('summary', { text: t('chatSearchPerson') }));
  box.addEventListener('toggle', () => {
    if (!box.open || box.querySelector('.found-messages')) return;
    const list = resultList({ platform, author }, { names: false });
    box.append(list.node);
    list.load();
  });
  return box;
}
