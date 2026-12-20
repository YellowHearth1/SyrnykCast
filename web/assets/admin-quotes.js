// «Цитати»: memorable lines of the channel. The bot shows them on `!цитата`, and the team saves
// new ones here or with `!додати_цитату` in any chat. Each change is kept at once.
import { api, el } from './common.js';
import { card, field, run } from './admin-ui.js';

/** The panel. */
export async function quotesPanel() {
  const root = el('div', { class: 'stack' });

  async function draw() {
    const { quotes } = await api('/api/v1/admin/quotes');
    const text = el('textarea', { rows: 2, maxLength: 300, placeholder: 'Я не впав, це тактика' });
    const rows = quotes.slice().reverse().map((quote) => el('li', { class: 'row wrap' },
      el('span', { text: `#${quote.number}: «${quote.text}»${quote.game ? ` (${quote.game})` : ''}` }),
      el('span', { class: 'note', text: quote.added_by }),
      el('button', { type: 'button', class: 'danger', text: 'Прибрати', onclick: async () => {
        if (await run(() => api(`/api/v1/admin/quotes/${quote.number}`, { method: 'DELETE' }), `Цитату #${quote.number} прибрано. Її номер більше нікому не дістанеться.`)) draw();
      } })));
    root.replaceChildren(
      card('Цитати',
        el('p', { class: 'note', text: 'Глядачі пишуть «!цитата», щоб побачити випадкову, або «!цитата 12», щоб побачити дванадцяту. Ви й модератори зберігаєте нові тут або командою «!додати_цитату текст» у будь-якому чаті. Разом із цитатою запам\'ятовується гра, що йшла тоді.' }),
        field('Нова цитата', text),
        el('div', { class: 'row wrap' }, el('button', { type: 'button', class: 'primary', text: 'Зберегти цитату', onclick: async () => {
          const saved = await run(() => api('/api/v1/admin/quotes', { method: 'POST', body: { text: text.value } }), 'Цитату збережено.');
          if (saved) draw();
        } }))),
      quotes.length
        ? card(`Збережені цитати (${quotes.length})`, el('ul', { class: 'stack plain-list' }, ...rows))
        : el('p', { class: 'note', text: 'Цитат ще немає.' }));
  }
  await draw();
  return [root];
}
