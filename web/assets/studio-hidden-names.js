// «Приховані ніки» in the studio (В-692): follows the bot thanked without the name, and why.
// The name itself never reaches the page; moderators find the account in the chat, where it
// appears under the stand-in name.
import { api, el, $, formatTime } from './common.js';
import { t } from './i18n.js';

/** How often the list reloads; follows are rare, and the studio reloads its other lists too. */
const REFRESH_MS = 30_000;

/** The reason in words: a category of the fixed list, a rule of the channel or an empty name. */
function reasonText(reason) {
  if (reason.kind === 'channel') return `${t('hiddenNameChannel')}: ${reason.rule}`;
  if (reason.kind !== 'built_in') return t('hiddenNameEmpty');
  const key = `hiddenName_${reason.rule.replaceAll('-', '_')}`;
  const text = t(key);
  return text === key ? reason.rule : text;
}

async function load() {
  let items;
  try { items = await api('/api/v1/mod/hidden-follow-names'); } catch { return; }
  const box = $('#hidden-names-card');
  box.hidden = !items.length;
  if (!items.length) return;
  const rows = items.map((item) => el('div', { class: 'list-row' },
    el('div', { class: 'grow' },
      el('b', { text: `${t(`platform_${item.platform}`)} · ${formatTime(item.at_ms)}` }),
      el('div', { class: 'note', text: `${t('hiddenNameMark')}: ${reasonText(item.reason)}` }))));
  box.replaceChildren(el('h2', { text: t('hiddenNamesTitle') }), el('p', { class: 'note', text: t('hiddenNamesHint') }), ...rows);
}

/** Shows the card while there is something in it and keeps it current. */
export function watchHiddenNames() {
  load();
  setInterval(load, REFRESH_MS);
}
