// The first section of the settings page: what to do first, ticked off by the server.
import { api, el, icon } from './common.js';
import { card, flash, run } from './admin-ui.js';

const STEPS = {
  two_factor: ['Увімкнути двофакторний вхід', 'Навіть із вкраденим паролем без коду з телефона в налаштування ніхто не зайде.', 'security'],
  channel: ['Назвати канал', 'Назву глядачі бачать першою: у заголовку сайту й у вкладці браузера.', 'channel'],
  obs: ['Підключити OBS', 'Підключіть RustTheater у «Нагороди» → «Програми»: він сам впише в OBS сервер і ключ. Або скопіюйте їх у розділі «Трансляція». Потім один раз почніть трансляцію.', 'stream'],
  pictures: ['Додати аватарку й банер', 'Сайт працює й без них, але з ними канал легше впізнати.', 'channel'],
  viewer_login: ['Дозволити глядачам входити', 'Вхід потрібен, щоб писати в чат. Steam і вхід за кодом у профілі вже працюють, ключі додають інші способи.', 'login'],
  twitch: ['Підключити Twitch', 'Чат Twitch з\'явиться тут, а бот зможе пересилати повідомлення й модерувати. Потрібні акаунт бота й ваш канал.', 'accounts'],
  youtube: ['Підключити YouTube', 'Те саме для чату YouTube. Потрібен акаунт бота.', 'accounts'],
  emotes: ['Додати емоджі', 'Завантажте свої картинки й розкладіть їх за категоріями.', 'emotes'],
  look: ['Вибрати тему сайту', 'Кольори, шрифт і розташування чату для всіх глядачів.', 'look'],
};

const obsResult = (list) => {
  if (list.live) return ['OBS зараз передає відео.', false];
  if (list.steps.find((step) => step.id === 'obs').done) return ['OBS уже підключався. Зараз етеру немає.', false];
  return ['Сервер ще не бачив OBS. Вставте адресу й ключ та натисніть у ньому «Почати трансляцію».', true];
};

function stepRow(step, reload) {
  const [title, why, section] = STEPS[step.id];
  const progress = !step.done && step.have > 0 ? ` (${step.have} із ${step.need})` : '';
  const check = el('button', { type: 'button', text: 'Перевірити', onclick: async () => {
    const list = await run(() => api('/api/v1/admin/first-steps'), '');
    if (!list) return;
    await reload();
    flash(...obsResult(list));
  } });
  return el('li', { class: step.done ? 'step done' : 'step' },
    step.done ? icon('check-circle-outline') : el('span', { class: 'step-mark', 'aria-hidden': 'true' }),
    el('div', { class: 'stack step-text' }, el('b', { text: `${title}${progress}` }), el('p', { class: 'note', text: why }),
      el('span', { class: 'visually-hidden', text: step.done ? 'Виконано' : 'Ще не виконано' })),
    el('div', { class: 'row step-actions' }, step.id === 'obs' ? check : null,
      el('a', { href: `#${section}`, text: step.done ? 'Змінити' : 'Відкрити' })));
}

const stepList = (steps, reload) => el('ol', { class: 'steps' }, ...steps.map((step) => stepRow(step, reload)));

/** `reload` draws this section again after a check. */
export async function startPanel(reload) {
  const list = await api('/api/v1/admin/first-steps');
  const needed = list.steps.filter((step) => !step.optional);
  const extra = list.steps.filter((step) => step.optional);
  const left = list.required_left;
  return [
    card('Що зробити спершу',
      el('p', { class: left ? 'note' : 'good', text: left ? `Обов'язкових кроків лишилось: ${left}. Галочки ставляться самі, коли все налаштовано.` : 'Усе потрібне для роботи сайту зроблено.' }),
      stepList(needed, reload)),
    card('За бажанням', el('p', { class: 'note', text: 'SyrnykCast розрахований на етер одразу на Twitch, YouTube і цьому сайті. Те, що вам не потрібно, можна не налаштовувати.' }), stepList(extra, reload)),
    card('Коли все готово',
      el('p', {}, 'Вимкніть на телефоні Wi-Fi й відкрийте ', el('a', { href: '/check', text: 'перевірку доступу' }), '. Так видно те саме, що й глядачі з інтернету. Пояснення до кожного кроку є в ', el('a', { href: '/help', text: 'довідці' }), '.')),
  ];
}
