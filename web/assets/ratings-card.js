// The viewers' ratings in «Про канал» (В-538): who wrote most, gave most
// subscriptions, is subscribed longest, watched most hours, keeps the longest streak and kept most clips. Loaded
// only when the description is opened; hidden while the streamer keeps ratings off or nobody is
// in them yet.
import { api, el } from './common.js';
import { t } from './i18n.js';

const PERIODS = ['week', 'month', 'all'];

function list(title, entries, unit) {
  if (!entries.length) return null;
  return el('div', { class: 'stack-tight' }, el('h4', { text: title }),
    el('ol', { class: 'stats-list' }, ...entries.map((entry) => el('li', {}, el('span', { class: 'grow', text: entry.name }), el('b', { text: unit(entry.value) })))));
}

/** Fills `box` with the ratings for the period, or hides it when there is nothing to show. */
export async function fillRatings(box, period = 'month') {
  let ratings;
  try {
    ratings = await api(`/api/v1/ratings?period=${period}`);
  } catch {
    box.hidden = true;
    return;
  }
  const sections = [
    list(t('ratingChatters'), ratings.chatters, (n) => String(n)),
    list(t('ratingGifters'), ratings.gifters, (n) => String(n)),
    list(t('ratingSubscribers'), ratings.subscribers, (n) => t('ratingMonths').replace('{n}', n)),
    list(t('ratingWatchers'), ratings.watchers, (n) => t('ratingHours').replace('{n}', Math.floor(n / 60))),
    list(t('ratingStreaks'), ratings.streaks, (n) => String(n)),
    list(t('ratingClippers'), ratings.clippers || [], (n) => String(n)),
  ].filter(Boolean);
  if (!ratings.enabled || (!sections.length && period === 'month' && !box.dataset.touched)) {
    box.hidden = true;
    return;
  }
  const choose = el('div', { class: 'row' }, ...PERIODS.map((value) => el('button', {
    type: 'button',
    class: value === period ? 'primary' : '',
    'aria-pressed': String(value === period),
    text: t(`ratingPeriod_${value}`),
    onclick: () => { box.dataset.touched = '1'; fillRatings(box, value); },
  })));
  box.hidden = false;
  box.replaceChildren(el('h3', { text: t('ratingsTitle') }), choose,
    ...(sections.length ? sections : [el('p', { class: 'note', text: t('ratingsEmpty') })]),
    el('p', { class: 'note', text: t('ratingsNote') }));
}
