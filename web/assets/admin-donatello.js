// What comes with Donatello donations beside the money, in the creator's panel (В-543, В-578): the
// video a donor picked, which joins the queue of requests, and the subscribers of the page.
import { aiReportButton } from './ai-report.js';
import { api, el, formatTime } from './common.js';
import { card, check, field, flash, input, run } from './admin-ui.js';

const DEFAULT_SECONDS = 60;

/** «Відео з донатів»: off until the streamer turns it on; `reload` draws the section again. */
async function videoCard(reload) {
  const { settings, last, requests_open: open, only_live: onlyLive } = await api('/api/v1/admin/donatello/video');
  const enabled = check('Ставити відео з донатів у чергу замовлень', settings.enabled);
  const seconds = input(settings.max_s, { type: 'number', min: 5, max: 600, step: 1 });
  const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: async () => {
    const body = { enabled: enabled.box.checked, max_s: Math.round(Number(seconds.value)) || DEFAULT_SECONDS };
    if (await run(() => api('/api/v1/admin/donatello/video', { method: 'PUT', body }), body.enabled ? 'Збережено. Відео з нових донатів ставатимуть у чергу.' : 'Збережено. Відео з донатів сайт не бере.')) reload();
  } });
  const requests = el('a', { href: '#requests', text: '«Замовлення відео»' });
  let state = null;
  if (last.at) state = el('p', { class: 'note', text: last.queued ? `Останнє відео: ${formatTime(last.at)}, стало в чергу.` : `Останнє відео: ${formatTime(last.at)}, не стало в чергу: ${last.reason}.` });
  return card('Відео з донатів',
    el('p', { class: 'note', text: 'На Donatello глядач може додати до донату відео з YouTube. Сайт ставить його у ту саму чергу, що й замовлення глядачів, з тими самими перевірками, і воно грає у вашому програвачі в OBS. Хвилин це не коштує: глядач уже заплатив. Щоб відео не грало двічі, вимкніть його показ у віджеті самого Donatello.' }),
    enabled,
    field('Найдовше відео, секунд', seconds, 'Від 5 до 600. Donatello не каже, скільки секунд оплачено, тому межу ставите ви. Коротше відео просто закінчиться раніше.'),
    settings.enabled && !open ? el('p', { class: 'err' }, 'Замовлення відео зараз вимкнено, тому відео з донатів не гратимуть. Увімкніть їх у розділі ', requests, '.') : null,
    settings.enabled && open && onlyLive ? el('p', { class: 'note' }, 'Поза етером відео з донатів не беруться: так вибрано в розділі ', requests, '.') : null,
    state,
    el('div', { class: 'row' }, save));
}

/** A report about an answer nobody understood: names of fields, never what is in them. */
function unknownAnswer(fields) {
  const happened = `Donatello відповів на запит про підписників у незнайомому вигляді. Назви полів: ${fields.join(', ') || 'немає'}.`;
  return el('div', { class: 'stack-tight' },
    el('p', { class: 'err', text: `${happened} Самих даних тут немає, лише назви.` }),
    aiReportButton({
      problem: () => ({
        place: 'Панель автора → Підключення → Donatello → Підписники Donatello',
        doing: 'Панель читає список підписників через API Donatello.',
        expected: 'Список підписників з іменем і рівнем.',
        happened,
        checks: [{ level: 'error', title: happened, detail: '' }],
        log: '',
      }),
      send: (body) => api('/api/v1/admin/ai-report', { method: 'POST', body }),
    }));
}

function subscriberRow(person) {
  const names = [person.twitch ? `Twitch: ${person.twitch}` : '', person.discord ? `Discord: ${person.discord}` : ''].filter(Boolean).join(' · ');
  return el('div', { class: 'list-row' }, el('b', { class: 'grow', text: person.name || 'Без імені' }),
    person.tier ? el('span', { class: 'pill', text: person.tier }) : null,
    names ? el('span', { class: 'note', text: names }) : null);
}

/** «Підписники Donatello»: read on a press and kept nowhere. */
function subscribersCard() {
  const list = el('div', { class: 'stack-tight', role: 'status' });
  const show = el('button', { type: 'button', text: 'Показати підписників', onclick: async () => {
    show.disabled = true;
    const answer = await api('/api/v1/admin/donatello/subscribers').catch((error) => { flash(error.message, true); return undefined; });
    show.disabled = false;
    if (answer === undefined) return;
    if (!answer) { list.replaceChildren(el('p', { class: 'note', text: 'Спершу збережіть ключ API Donatello.' })); return; }
    if (answer.unknown.length) { list.replaceChildren(unknownAnswer(answer.unknown)); return; }
    list.replaceChildren(...(answer.people.length ? answer.people.map(subscriberRow) : [el('p', { class: 'note', text: 'На Donatello поки немає підписників.' })]),
      ...(answer.more ? [el('p', { class: 'note', text: 'Це не всі: Donatello віддав лише частину списку. Решту видно на donatello.to.' })] : []));
  } });
  return card('Підписники Donatello',
    el('p', { class: 'note', text: 'Список читається з Donatello, коли ви натискаєте кнопку, і на сайті не зберігається. Імена на Twitch і Discord люди вписали самі, тож сайт їм не довіряє й рівня за них не дає: рівень глядач отримує за кодом SC- або купує з гаманця.' }),
    el('div', { class: 'row' }, show), list);
}

/** Both cards; the subscribers need a saved key. */
export async function donatelloExtras(connected, reload) {
  return [await videoCard(reload), connected ? subscribersCard() : null].filter(Boolean);
}
