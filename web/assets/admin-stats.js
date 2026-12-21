// The streamer's statistics (В-537): how often and how long the streams go, who
// writes most on every platform, which rewards are taken, who gives subscriptions, new followers
// and subscriptions — and the switch for the ratings viewers see (В-538).
import { api, el, formatTime } from './common.js';
import { card, check, run } from './admin-ui.js';

const PERIODS = [['week', 'Тиждень'], ['month', '30 днів'], ['all', 'Увесь час']];
const PLATFORMS = { syrnykcast: 'сайт', twitch: 'Twitch', youtube: 'YouTube' };

const hoursText = (minutes) => {
  const hours = Math.floor(minutes / 60);
  return hours ? `${hours} год ${minutes % 60} хв` : `${minutes} хв`;
};

/** A numbered list of people, or a line saying there is nobody yet. */
function ranking(entries, unit, empty = 'Поки нікого.') {
  if (!entries.length) return el('p', { class: 'note', text: empty });
  return el('ol', { class: 'stats-list' }, ...entries.map((entry) => el('li', {},
    el('span', { class: 'grow', text: entry.name }),
    entry.platform !== 'syrnykcast' ? el('span', { class: 'note', text: PLATFORMS[entry.platform] || entry.platform }) : null,
    el('b', { text: unit(entry.value) }))));
}

const figure = (value, label) => el('div', { class: 'stat-figure' }, el('b', { text: String(value) }), el('span', { class: 'note', text: label }));

export async function statsPanel(period = 'month') {
  const stats = await api(`/api/v1/admin/stats?period=${period}`);
  const holder = el('div', { class: 'stack' });
  const choose = el('div', { class: 'row' }, ...PERIODS.map(([value, label]) => el('button', {
    type: 'button',
    class: value === period ? 'primary' : '',
    'aria-pressed': String(value === period),
    text: label,
    onclick: async () => holder.replaceWith(...(await statsPanel(value))),
  })));
  const streams = stats.streams;
  const shown = check('Показувати рейтинги глядачам у «Про канал»', stats.ratings_shown);
  shown.box.addEventListener('change', () => run(() => api('/api/v1/admin/ratings', { method: 'PUT', body: { shown: shown.box.checked } }),
    shown.box.checked ? 'Рейтинги видно глядачам.' : 'Рейтинги сховано.'));
  holder.append(
    choose,
    el('p', { class: 'note' }, 'Етери за цей час одним файлом CSV для таблиці чи власного сайту: ',
      el('a', { href: `/api/v1/admin/stats/streams.csv?period=${period}`, download: 'syrnykcast-streams.csv', text: 'завантажити' }),
      '. Лише числа про канал, без імен глядачів; час — UTC.'),
    card('Етери',
      el('div', { class: 'stat-figures' },
        figure(streams.count, 'етерів'), figure(streams.per_week.toLocaleString('uk-UA'), 'на тиждень у середньому'), figure(hoursText(streams.minutes), 'усього в етері'),
        figure(hoursText(streams.average_minutes), 'середня тривалість'), figure(hoursText(streams.longest_minutes), 'найдовший'), figure(streams.peak_viewers, 'найбільше глядачів разом')),
      streams.recent.length ? el('ul', { class: 'stats-list' }, ...streams.recent.map((row) => el('li', {},
        el('span', { class: 'grow', text: row.title || 'Без назви' }), row.game ? el('span', { class: 'note', text: row.game }) : null,
        el('span', { class: 'note', text: formatTime(row.started_at) }), el('b', { text: hoursText(row.minutes) })))) : el('p', { class: 'note', text: 'За цей час етерів не було.' })),
    card('Чат',
      el('div', { class: 'stat-figures' }, figure(stats.messages, 'повідомлень'),
        ...stats.messages_by_platform.map(([platform, count]) => figure(count, PLATFORMS[platform] || platform))),
      el('h3', { text: 'Найактивніші в чаті' }), ranking(stats.chatters, (n) => `${n}`),
      el('p', { class: 'note', text: 'Усі платформи разом, без ваших повідомлень, бота, сповіщень і видаленого.' })),
    card('Нагороди за бали',
      stats.rewards.length ? el('ol', { class: 'stats-list' }, ...stats.rewards.map((reward) => el('li', {},
        el('span', { class: 'grow', text: reward.title }), el('span', { class: 'note', text: `${reward.points} балів` }), el('b', { text: `${reward.count} раз` })))) : el('p', { class: 'note', text: 'Нагород за цей час не брали.' })),
    card('Підтримка й нові люди',
      el('div', { class: 'stat-figures' }, figure(stats.new_followers, 'нових послідовників'), figure(stats.new_subscriptions, 'підписок')),
      el('h3', { text: 'Подарували найбільше підписок' }), ranking(stats.gifters, (n) => `${n}`),
      el('h3', { text: 'Залишили найбільше кліпів' }), ranking(stats.clippers, (n) => `${n}`)),
    card('Рейтинги для глядачів', shown,
      el('p', { class: 'note', text: 'Глядачі бачать лише людей сайту: хто найбільше писав, дарував підписки, скільки місяців підписаний, скільки годин дивився, найдовші серії переглядів і хто залишив найбільше кліпів. Вас там немає, а кожен глядач може сховатися від рейтингів у вікні «Мій акаунт».' })));
  return [holder];
}
