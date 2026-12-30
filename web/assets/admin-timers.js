// «Таймери бота»: a line the bot writes in the chats every so many minutes while the stream is
// live. Built from the same pieces as «Команди бота»; nothing is stored until «Зберегти».
import { api, el } from './common.js';
import { card, check, field, flash, input, mergeList, run } from './admin-ui.js';
import { platformChecks, platformName, variableChips, whole } from './admin-bot-ui.js';

/** A timer answers nobody, so there is no name, count or text after a command. */
const VARIABLES = ['game', 'title', 'uptime', 'site', 'commands'];

function blank() {
  return { name: '', text: '', enabled: true, interval_minutes: 15, min_messages: 5, platforms: [] };
}

function timerCard(timer, limits, { remove, sendNow }) {
  const name = input(timer.name, { maxLength: limits.name, placeholder: 'Підписка', autocomplete: 'off' });
  name.addEventListener('input', () => { timer.name = name.value; });
  const text = el('textarea', { value: timer.text, rows: 2, maxLength: limits.text, placeholder: 'Сайт каналу: {site}' });
  text.addEventListener('input', () => { timer.text = text.value; });
  const chips = variableChips(text, VARIABLES, (value) => { timer.text = value; });
  const interval = input(timer.interval_minutes, { type: 'number', min: limits.min_interval, max: limits.max_interval, step: 1 });
  interval.addEventListener('input', () => { timer.interval_minutes = whole(interval.value, limits.min_interval, limits.max_interval); });
  const messages = input(timer.min_messages, { type: 'number', min: 0, max: limits.messages, step: 1 });
  messages.addEventListener('input', () => { timer.min_messages = whole(messages.value, 0, limits.messages); });
  const enabled = check('Увімкнений', timer.enabled);
  enabled.box.addEventListener('input', () => { timer.enabled = enabled.box.checked; });
  return el('section', { class: 'card stack command-card' },
    field('Назва для вас', name),
    field('Що пише бот', text, 'Змінні в дужках бот замінить сам. Натисніть змінну, щоб вставити її.'), chips,
    el('div', { class: 'grid-2' }, field('Раз на скільки хвилин', interval), field('Скільки повідомлень глядачів чекати', messages)),
    platformChecks(timer, 'Куди пише:'),
    el('div', { class: 'row wrap' }, enabled,
      el('button', { type: 'button', text: 'Надіслати зараз', onclick: sendNow }),
      el('button', { type: 'button', class: 'danger', text: 'Прибрати', onclick: remove })));
}

/** The panel. */
export async function timersPanel() {
  const answer = await api('/api/v1/admin/timers');
  const { limits } = answer;
  let list = answer.timers;
  let saved = structuredClone(list);
  const root = el('div', { class: 'stack' });

  function draw() {
    const cards = list.map((timer, index) => timerCard(timer, limits, {
      remove: () => {
        const before = structuredClone(list);
        list.splice(index, 1);
        draw();
        flash(`Таймер «${timer.name || '…'}» прибрано. Збережіть, щоб це діяло.`, false, () => { list = before; draw(); });
      },
      sendNow: async () => {
        // Only a stored timer can be sent: the server sends what it keeps.
        if (JSON.stringify(timer) !== JSON.stringify(saved[index])) {
          flash('Спершу збережіть таймери, тоді його можна надіслати.', true);
          return;
        }
        const result = await run(() => api('/api/v1/admin/timers/send', { method: 'POST', body: { name: timer.name } }), '');
        if (result) flash(result.sent.length ? `Надіслано: ${result.sent.map(platformName).join(', ')}.` : 'Жоден чат не прийняв цей текст: перевірте фільтр слів і підключення бота.', !result.sent.length);
      },
    }));
    root.replaceChildren(
      card('Таймери бота',
        el('p', { class: 'note', text: 'Поки йде етер, бот сам пише ці рядки у вибрані чати: раз на вказаний час і лише коли глядачі встигли написати кілька повідомлень, щоб тихий чат не заповнювався ботом. За раз виходить один таймер, той, що чекав найдовше.' }),
        el('p', { class: 'note', text: 'Текст проходить фільтр слів кожного чату. Відлік починається з початку етеру.' })),
      ...cards,
      el('div', { class: 'row wrap sticky-save' },
        el('button', { class: 'primary', type: 'button', text: 'Зберегти таймери', onclick: async () => {
          const result = await run(async () => api('/api/v1/admin/timers', { method: 'PUT', body: mergeList(saved, list, (await api('/api/v1/admin/timers')).timers, (timer) => timer.name) }), 'Таймери збережено.');
          if (result) { list = result.timers; saved = structuredClone(list); draw(); }
        } }),
        el('button', { type: 'button', text: 'Додати таймер', disabled: list.length >= limits.timers, onclick: () => { list.push(blank()); draw(); root.querySelector('.command-card:last-of-type input')?.focus(); } })));
  }
  draw();
  return [root];
}
