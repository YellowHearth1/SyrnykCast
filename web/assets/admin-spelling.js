// Spelling and grammar of the channel's public texts through the owner's LanguageTool server
// (owner's decision of 25 December 2026): panels, the next stream's note and the own-site card.
// Never the chat: viewers' spelling stays with their browser or phone.
import { api, el } from './common.js';
import { card, field, input, run } from './admin-ui.js';

let state = null;
/** Whether the owner named a LanguageTool server; asked once per page. */
function spellingOn() {
  state ??= api('/api/v1/admin/spelling').then((data) => Boolean(data.settings.url)).catch(() => false);
  return state;
}

/** The card where the owner names the server. */
export function spellingCard() {
  const url = input('', { type: 'url', inputMode: 'url', placeholder: 'http://localhost:8010', spellcheck: false });
  api('/api/v1/admin/spelling').then((data) => { url.value = data.settings.url; }).catch(() => {});
  return card('Правопис публічних текстів',
    el('p', { class: 'note', text: 'Під панелями каналу, підписом наступного етеру й карткою власного сайту з’явиться кнопка «Перевірити правопис». Перевіряє сервер LanguageTool: найкраще свій, наприклад образ Docker «languagetool» на цьому ж комп’ютері. Чат не перевіряється ніколи, а глядачам допомагає перевірка в їхньому браузері чи телефоні.' }),
    el('p', { class: 'note warn', text: 'Публічний сервер LanguageTool отримує текст, який ви перевіряєте. Порожнє поле вимикає перевірку.' }),
    field('Адреса сервера LanguageTool', url, 'Без /v2/check у кінці.'),
    el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => run(async () => {
      const saved = await api('/api/v1/admin/spelling', { method: 'PUT', body: { url: url.value } });
      url.value = saved.settings.url;
      state = Promise.resolve(Boolean(saved.settings.url));
    }) }));
}

/**
 * A «Перевірити правопис» button for one text field, hidden while the check is off. Each mistake
 * shows with its suggestions; pressing one puts it into the text.
 */
export function spellButton(field) {
  const list = el('ul', { class: 'spelling-list', hidden: true });
  const status = el('p', { class: 'note', role: 'status' });
  const button = el('button', { type: 'button', class: 'ghost', text: 'Перевірити правопис' });
  const box = el('div', { class: 'stack-tight', hidden: true }, button, status, list);
  spellingOn().then((on) => { box.hidden = !on; });
  const show = (text, mistakes) => {
    list.replaceChildren();
    list.hidden = mistakes.length === 0;
    status.textContent = mistakes.length ? `Знайдено: ${mistakes.length}.` : 'Помилок не знайдено.';
    // A fix checks the text again, so the other mistakes' places stay right.
    for (const mistake of mistakes) {
      const word = text.slice(mistake.offset, mistake.offset + mistake.length);
      const fixes = mistake.replacements.map((value) => el('button', { type: 'button', class: 'ghost', text: value, onclick: () => {
        if (field.value.slice(mistake.offset, mistake.offset + mistake.length) !== word) { status.textContent = 'Текст змінився: перевірте ще раз.'; return; }
        field.value = field.value.slice(0, mistake.offset) + value + field.value.slice(mistake.offset + mistake.length);
        field.dispatchEvent(new Event('input', { bubbles: true }));
        check();
      } }));
      list.append(el('li', {}, el('strong', { text: word }), ' — ', mistake.message, fixes.length ? el('div', { class: 'row' }, ...fixes) : null));
    }
  };
  const check = async () => {
    const text = field.value;
    button.disabled = true;
    status.textContent = 'Перевіряю…';
    try {
      const answer = await api('/api/v1/admin/spelling', { method: 'POST', body: { text, language: document.documentElement.lang || 'uk' } });
      show(text, answer.mistakes);
    } catch (error) {
      status.textContent = error.message;
    } finally {
      button.disabled = false;
    }
  };
  button.addEventListener('click', check);
  return box;
}
