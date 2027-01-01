// Home page of the creator's panel: the week at a glance, the last stream, what waits for a decision
// and the newest channel events. Everything comes from /api/v1/admin/summary, counted on this server.
import { api, el, formatTime, icon } from './common.js';
import { card } from './admin-ui.js';
import { backupWarning } from './admin-backups.js';
import { healthWarning } from './admin-health.js';
import { spaceWarning } from './admin-space.js';
import { versionNote } from './admin-version.js';
import { noticeText, NOTICE_ICONS } from './chat.js';

const PLATFORM_NAMES = { syrnykcast: 'Цей сайт', twitch: 'Twitch', youtube: 'YouTube' };
const EVENT_NAMES = {
  follow: 'Нові послідовники й підписки YouTube', subscription: 'Підписки', gift: 'Подаровані підписки', raid: 'Рейди',
  support: 'Підтримка', membership: 'Учасники YouTube', milestone: 'Річниці', other: 'Інше',
};
const number = new Intl.NumberFormat('uk-UA');

function tile(label, value, note, iconName) {
  return el('div', { class: 'stat-tile' },
    el('span', { class: 'stat-tile-label' }, icon(iconName), label),
    el('strong', { class: 'stat-tile-value', text: value }),
    note ? el('span', { class: 'stat-tile-note', text: note }) : null);
}

function duration(ms) {
  const minutes = Math.round(ms / 60000);
  const hours = Math.floor(minutes / 60);
  return hours ? `${hours} год ${minutes % 60} хв` : `${minutes} хв`;
}

/** A link to another section of the panel, for the things that wait for the streamer. */
function todo(count, text, panel) {
  return el('a', { class: count ? 'todo-row has-work' : 'todo-row', href: `#${panel}` },
    el('strong', { text: number.format(count) }), el('span', { text }));
}

/** Accounts that signed in from a banned person's browser (В-703) open their queue in a dialog. */
function evasionTodo(count) {
  const row = todo(count, 'нових акаунтів увійшли з браузера забаненої людини — залишити бан чи розблокувати', 'home');
  row.addEventListener('click', (event) => {
    event.preventDefault();
    import('./ban-evasion.js').then((module) => module.openBanEvasionQueue()).catch(() => {});
  });
  return row;
}

export async function homePanel() {
  const summary = await api('/api/v1/admin/summary');
  const messages = Object.values(summary.messages_week).reduce((sum, value) => sum + value, 0);
  const perPlatform = Object.entries(summary.messages_week).map(([platform, value]) => `${PLATFORM_NAMES[platform] || platform}: ${number.format(value)}`).join(' · ');
  const tiles = el('div', { class: 'stat-tiles' },
    tile('Людей на сайті', number.format(summary.people_total), `+${number.format(summary.people_new_week)} за тиждень`, 'account'),
    tile('Повідомлень за тиждень', number.format(messages), perPlatform || 'чат поки тихий', 'reply-outline'),
    tile('Етерів за 30 днів', number.format(summary.streams_month), `${String(summary.hours_month).replace('.', ',')} год в етері`, 'calendar-clock'),
    tile('Найбільше глядачів', number.format(summary.peak_viewers_month), 'за 30 днів одночасно', 'star-outline'));

  const last = summary.last_stream;
  const lastCard = card('Останній етер', last
    ? el('div', { class: 'stack-tight' },
      el('strong', { text: last.title || 'Без назви' }),
      el('span', { class: 'note', text: [last.game, formatTime(last.started_at), last.ended_at ? duration(last.ended_at - last.started_at) : 'триває зараз'].filter(Boolean).join(' · ') }),
      el('span', { class: 'note', text: `Найбільше глядачів: ${number.format(last.peak_viewers)}` }))
    : el('p', { class: 'note', text: 'Ще не було жодного етеру. Підключіть OBS у розділі «Трансляція».' }));

  const waiting = card('Чекає на вас',
    todo(summary.filter_open, 'повідомлень прибрав фільтр — вирішіть: бан, таймаут чи пробачити', 'caught'),
    evasionTodo(summary.ban_evasion_open),
    todo(summary.redemptions_waiting, 'нагород чекають на виконання', 'rewards'),
    todo(summary.achievements_week, 'досягнень отримали глядачі за тиждень', 'achievements'));

  const eventsWeek = Object.entries(summary.events_week).filter(([, value]) => value > 0);
  const events = card('Події каналу',
    eventsWeek.length
      ? el('div', { class: 'chips' }, ...eventsWeek.map(([kind, value]) => el('span', { class: 'chip', text: `${EVENT_NAMES[kind] || kind}: ${number.format(value)}` })))
      : el('p', { class: 'note', text: 'За тиждень подій ще не було.' }),
    summary.recent_events.length
      ? el('ul', { class: 'event-list' }, ...summary.recent_events.map((event) => {
        const kind = event.notice?.kind || 'other';
        return el('li', {}, icon(NOTICE_ICONS[kind] || NOTICE_ICONS.other),
          el('span', { class: 'grow', text: noticeText({ notice: event.notice, author: event.author }) }),
          el('span', { class: 'note', text: `${PLATFORM_NAMES[event.platform] || event.platform} · ${formatTime(event.at)}` }));
      }))
      : null,
    el('a', { href: '#alerts', text: 'Налаштувати сповіщення на екрані' }));

  // Only a site whose address changed loads the list of what still knows the old one (В-753).
  const moved = summary.address_changed
    ? await import('./admin-address-change.js').then((module) => module.addressChangeCard()).catch(() => null) : null;
  const [space, version, health, backups] = await Promise.all(['space', 'version', 'health', 'backups'].map((name) => api(`/api/v1/admin/${name}`).catch(() => null)));
  return [moved, spaceWarning(space), backupWarning(backups), healthWarning(health), versionNote(version), tiles, el('div', { class: 'dash-columns' }, lastCard, waiting), events].filter(Boolean);
}
