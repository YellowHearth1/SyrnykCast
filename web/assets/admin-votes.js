// «Голосування й ставки» in the creator's panel (В-473 and В-474): start a poll
// or a prediction, watch it fill, end it, lock bets, pick the winner or cancel.
import { api, el } from './common.js';
import { obsPageLine } from './admin-obs-pages.js';
import { card, check, copyRow, field, input, run } from './admin-ui.js';

const DURATIONS = [[30, '30 секунд'], [60, '1 хвилина'], [120, '2 хвилини'], [300, '5 хвилин'], [600, '10 хвилин'], [1800, '30 хвилин']];

/** Where the viewer's page shows the running choice (В-636); the bar for OBS has its own card. */
function placeCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  api('/api/v1/admin/votes-place').then((place) => {
    const aboveChat = check('Над чатом на сайті й у студії', place.above_chat);
    const overVideo = check('Поверх відео, коли чат приховано чи відео на весь екран', place.over_video);
    box.replaceChildren(aboveChat, overVideo,
      el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => run(() => api('/api/v1/admin/votes-place', { method: 'PUT', body: { above_chat: aboveChat.box.checked, over_video: overVideo.box.checked } })) }));
  }).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  return card('Де видно на сайті', box);
}

/** Two to five answer fields with «Додати варіант». */
function choicesEditor(placeholders) {
  const list = el('div', { class: 'stack-tight' });
  const fields = [];
  const add = (value = '') => {
    if (fields.length >= 5) return;
    const box = input(value, { maxLength: 50, placeholder: placeholders[fields.length] || `Варіант ${fields.length + 1}`, 'aria-label': `Варіант ${fields.length + 1}` });
    fields.push(box);
    list.append(box);
    more.hidden = fields.length >= 5;
  };
  const more = el('button', { type: 'button', text: 'Додати варіант', onclick: () => add() });
  add();
  add();
  return { node: el('div', { class: 'stack-tight' }, list, more), values: () => fields.map((box) => box.value).filter((value) => value.trim()) };
}

function durationSelect(selected) {
  return el('select', {}, ...DURATIONS.map(([seconds, label]) => el('option', { value: String(seconds), text: label, selected: seconds === selected })));
}

function resultLines(items, numbers) {
  return el('ul', { class: 'plain-list' }, ...items.map((item, index) => el('li', { text: `${item.text} — ${numbers(item, index)}` })));
}

/** The panel: what runs now with its buttons, and the forms to start new ones. */
export async function votesPanel() {
  const current = el('div', { class: 'stack' });
  const refresh = async () => {
    const { poll, prediction } = await api('/api/v1/votes');
    const parts = [];
    if (poll) {
      const running = !poll.ended && Date.now() < poll.ends_at;
      parts.push(card(running ? 'Голосування триває' : 'Голосування завершено',
        el('p', { class: 'votes-question', text: poll.question }),
        resultLines(poll.answers, (answer) => `${answer.votes} гол., ${answer.percent} %`),
        running ? el('button', { type: 'button', class: 'primary', text: 'Завершити зараз', onclick: async () => { if (await run(() => api('/api/v1/votes/poll/end', { method: 'POST' }), 'Голосування завершено, результат — у чаті.')) refresh(); } }) : null));
    }
    if (prediction) {
      const active = prediction.state === 'open' || prediction.state === 'locked';
      const titles = { open: 'Ставки приймаються', locked: 'Ставки прийнято — оберіть результат', resolved: 'Результат оголошено', canceled: 'Ставки скасовано' };
      const buttons = active ? el('div', { class: 'row' },
        prediction.state === 'open' ? el('button', { type: 'button', text: 'Зупинити ставки', onclick: async () => { if (await run(() => api('/api/v1/votes/prediction/lock', { method: 'POST' }), 'Ставки зупинено.')) refresh(); } }) : null,
        ...prediction.outcomes.map((outcome, index) => el('button', { type: 'button', class: 'primary', text: `Переміг «${outcome.text}»`, onclick: async () => {
          if (!confirm(`Оголосити, що переміг «${outcome.text}»? Бали одразу розподіляться, скасувати це не можна.`)) return;
          if (await run(() => api('/api/v1/votes/prediction/resolve', { method: 'POST', body: { winner: index } }), 'Результат оголошено, бали розподілено.')) refresh();
        } })),
        el('button', { type: 'button', class: 'danger', text: 'Скасувати й повернути бали', onclick: async () => {
          if (!confirm('Скасувати ставки? Усі отримають свої бали назад.')) return;
          if (await run(() => api('/api/v1/votes/prediction/cancel', { method: 'POST' }), 'Скасовано, бали повернуто.')) refresh();
        } })) : null;
      parts.push(card(titles[prediction.state] || 'Ставки',
        el('p', { class: 'votes-question', text: prediction.title }),
        resultLines(prediction.outcomes, (outcome, index) => `${outcome.points} балів від ${outcome.people} людей${prediction.winner === index ? ' — переміг' : ''}`),
        buttons));
    }
    current.replaceChildren(...(parts.length ? parts : [el('p', { class: 'note', text: 'Зараз нічого не триває.' })]));
  };

  const question = input('', { maxLength: 120, placeholder: 'Наприклад: яку гру пройти наступною?' });
  const answers = choicesEditor(['Перший варіант', 'Другий варіант']);
  const duration = durationSelect(120);
  const cost = input(0, { type: 'number', min: 0, step: 1 });
  const startPoll = el('button', { type: 'button', class: 'primary', text: 'Почати голосування', onclick: async () => {
    if (await run(() => api('/api/v1/votes/poll', { method: 'POST', body: { question: question.value, options: answers.values(), duration_seconds: Number(duration.value), extra_vote_cost: Number(cost.value) || 0 } }), 'Голосування почалося, бот оголосив його в чаті.')) refresh();
  } });

  const title = input('', { maxLength: 120, placeholder: 'Наприклад: чи пройду я гру за етер?' });
  const outcomes = choicesEditor(['Так', 'Ні']);
  const betWindow = durationSelect(300);
  const startPrediction = el('button', { type: 'button', class: 'primary', text: 'Відкрити ставки', onclick: async () => {
    if (await run(() => api('/api/v1/votes/prediction', { method: 'POST', body: { title: title.value, outcomes: outcomes.values(), window_seconds: Number(betWindow.value) } }), 'Ставки відкрито, бот оголосив їх у чаті.')) refresh();
  } });

  await refresh();
  const timer = setInterval(() => { if (!current.isConnected) clearInterval(timer); else refresh().catch(() => {}); }, 3000);
  return [
    card('Як це працює',
      el('p', { text: 'Глядачі бачать голосування й ставки над чатом на сайті й натискають на варіант. Бот оголошує початок і результат у чаті, тож про них дізнаються й на Twitch та YouTube, хоча голосують лише на сайті.' }),
      el('p', { class: 'note', text: 'Ставки: глядачі ставлять бали каналу на один із варіантів. Коли ви оберете результат, переможці отримають свої бали назад і порівну поділять бали тих, хто програв; частка кожного округлюється вгору до цілого бала. Якщо ніхто не вгадав або ви скасуєте ставки, бали повернуться всім.' })),
    current,
    placeCard(),
    card('На екрані етеру',
      el('p', { class: 'note', text: 'Щоб глядачі на Twitch і YouTube теж бачили голосування й ставки, додайте адресу в OBS як «Браузер» (Browser Source). Поки нічого не триває, сторінка порожня й прозора; під питанням написано, на якому сайті голосувати, і скільки часу лишилося.' }),
      copyRow('Адреса для OBS', `${location.origin}/votes-overlay`).node,
      obsPageLine('votes', { name: 'Голосування', address: `${location.origin}/votes-overlay` })),
    card('Нове голосування',
      field('Питання', question), field('Варіанти (від 2 до 5)', answers.node), field('Скільки триває', duration),
      field('Ціна додаткового голосу в балах', cost, '0 — у кожного лише один безплатний голос. Інакше після безплатного голосу можна докупити ще.'),
      startPoll),
    card('Нові ставки',
      field('На що ставлять', title), field('Варіанти (від 2 до 5)', outcomes.node), field('Скільки приймати ставки', betWindow),
      startPrediction),
  ];
}
