// «Донати й збори» in the creator's panel (В-625): every way viewers can give, in one list, with
// whether it is set up and a button to its own section. Each source keeps its own section, where
// its keys are entered and checked; this list only shows where things stand.
import { api, el } from './common.js';
import { card } from './admin-ui.js';

/** The sources in the order the owner chose for them (Donatello, monobank, ПриватБанк), then the
 * foreign platforms. `ready` reads the source's own answer. */
const SOURCES = [
  { section: 'donatello', name: 'Donatello', url: '/api/v1/admin/donatello', ready: (state) => Boolean(state), what: 'Донати й збори з повідомленням і кодом гаманця.' },
  { section: 'monobank', name: 'Банка monobank', url: '/api/v1/admin/monobank', ready: (state) => Boolean(state), what: 'Поповнення вашої банки в чаті, гаманці й поступ збору.' },
  { section: 'privatbank', name: 'ПриватБанк: рахунок ФОП', url: '/api/v1/admin/privatbank', ready: (state) => Boolean(state), what: 'Перекази-донати на рахунок у чаті й гаманцях.' },
  { section: 'privatbank', name: 'Конверт ПриватБанку', url: '/api/v1/admin/privat-envelope', ready: (state) => Boolean(state), what: 'Картка з посиланням і QR-кодом для будь-якої картки.' },
  { section: 'kofi', name: 'Ko-fi', url: '/api/v1/admin/kofi', ready: (state) => Boolean(state?.enabled), what: 'Донати й підписки Ko-fi в чаті.' },
  { section: 'buy_me_a_coffee', name: 'Buy Me a Coffee', url: '/api/v1/admin/buy-me-a-coffee', ready: (state) => Boolean(state?.enabled), what: 'Донати й членство Buy Me a Coffee в чаті.' },
  { section: 'patreon', name: 'Patreon', url: '/api/v1/admin/patreon', ready: (state) => Boolean(state?.enabled), what: 'Нові патрони Patreon у чаті.' },
];

/** `open(section)` shows that source's own section. */
export async function donationsPanel(open) {
  const states = await Promise.all(SOURCES.map((source) => api(source.url).then((state) => ({ ok: true, state })).catch((error) => ({ ok: false, error }))));
  const rows = SOURCES.map((source, index) => {
    const answer = states[index];
    const ready = answer.ok && source.ready(answer.state);
    const status = !answer.ok ? el('span', { class: 'err', text: answer.error.message })
      : el('span', { class: ready ? 'good' : 'note', text: ready ? 'Підключено' : 'Не підключено' });
    return el('div', { class: 'list-row donation-source', 'data-source': source.url },
      el('div', { class: 'grow stack-tight' }, el('b', { text: source.name }), el('small', { class: 'note', text: source.what })),
      status,
      el('button', { type: 'button', class: ready ? '' : 'primary', text: ready ? 'Змінити' : 'Підключити', onclick: () => open(source.section) }));
  });
  const count = states.filter((answer, index) => answer.ok && SOURCES[index].ready(answer.state)).length;
  return [
    card(`Підключено ${count} з ${SOURCES.length}`,
      el('p', { class: 'note', text: 'Усі способи, якими глядачі можуть підтримати канал. Кожен налаштовується у своєму розділі: ключі там зберігаються зашифрованими й одразу перевіряються. Донати з кодом гаманця поповнюють гаманці глядачів, а сповіщення про всі донати показує одна адреса для OBS у розділі «Сповіщення».' }),
      el('div', { class: 'stack-tight' }, ...rows)),
  ];
}
