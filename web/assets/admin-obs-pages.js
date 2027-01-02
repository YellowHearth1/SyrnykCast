// «Де відкрито» under the address of each page for OBS (В-757): whether OBS has the page open now, and
// what to do when it does not. The pages tell the server themselves (`obs_pages.rs`). Nothing is asked on a
// timer: the panel asks when a card opens, when the person comes back to it from OBS, and after a sample.
import { api, el } from './common.js';
import { aiReportButton } from './ai-report.js';
import { copyRow, flash, run } from './admin-ui.js';

const LOCAL_HOSTS = ['localhost', '127.0.0.1', '[::1]'];
/** «у 2 джерелах», «у 21 джерелі». */
const sources = (count) => `${count} ${count % 10 === 1 && count % 100 !== 11 ? 'джерелі' : 'джерелах'}`;

/**
 * Where a page is open, in words. `place` is what the server counted (nothing when it is open nowhere),
 * `sound` marks a page that is heard, `browser` one that works outside OBS too.
 */
export function whereOpen(place, { sound = false, browser = false } = {}) {
  const { obs = 0, obs_elsewhere: elsewhere = 0, browser: tabs = 0 } = place || {};
  if (obs > 1) {
    return { good: true, mark: 'В OBS', text: `Сторінку відкрито в OBS у ${sources(obs)}.${sound ? ' Якщо чуєте звук двічі, лишіть одне.' : ''}` };
  }
  if (obs) return { good: true, mark: 'В OBS', text: 'Сторінку відкрито в OBS.' };
  if (browser && tabs) return { good: true, mark: 'Відкрито', text: 'Сторінку відкрито в браузері.' };
  if (elsewhere) {
    return { good: true, mark: 'В OBS', text: 'Сторінку відкрито в OBS з іншої мережі, ніж ця панель. Коли сайт на VPS, так і має бути; коли сервер у вас удома, це може бути не ваш OBS.' };
  }
  if (tabs) return { good: false, mark: 'Лише в браузері', text: 'Сторінку відкрито у звичайному браузері, а в OBS її немає, тож на етері її не видно.' };
  return { good: false, mark: 'Не відкрито', text: 'Зараз сторінку ніде не відкрито, тож на етері її немає.' };
}

const isLocal = (address) => LOCAL_HOSTS.includes(new URL(address).hostname);

/** The same page at the address of the site, when the card's own address works on one computer only. */
export function fromElsewhere(address, site) {
  if (!isLocal(address) || !site || isLocal(site)) return null;
  const { pathname, search } = new URL(address);
  return `${site}${pathname}${search}`;
}

/** What to check in OBS, one step after another. */
const STEPS = [
  'Джерела ще немає: в OBS натисніть «Джерела» → «+» → «Браузер» і вставте адресу, що вище.',
  'Джерело є: двічі натисніть на нього, звірте адресу й натисніть внизу «Оновити кеш поточної сторінки» (Refresh cache of current page).',
  'У властивостях джерела позначено «Вимикати джерело, коли його не видно» (Shutdown source when not visible): тоді сторінка відкрита, лише поки видно сцену з нею. Виберіть цю сцену й натисніть «Перевірити знову».',
  'OBS на іншому комп\'ютері, ніж сервер: адреса з localhost там не відкриється. Вставте ту, що починається з адреси сайту.',
];

const lines = new Set();

/** Draws every line of the panel from one answer of the server; `site` is the site's own address. */
function show(open, site) {
  for (const line of lines) {
    if (line.node.isConnected) line.shown = true;
    else if (line.shown) { lines.delete(line); continue; }
    line.draw(open, site);
  }
}

async function refresh() {
  const answer = await api('/api/v1/admin/obs-pages').catch(() => null);
  show(answer?.open, answer?.site);
}

/** A person who added the page in OBS comes back to the panel. */
const cameBack = () => { if (lines.size) refresh(); };

/**
 * The line for one page; `address` is the one the card gives, `name` what the page shows. A `brief` line
 * only says where it is open. Not open is no fault by itself: nobody has to use every page.
 */
export function obsPageLine(page, { name, address, brief = false, ...kind }) {
  const mark = el('span', { class: 'pill' });
  const text = el('span', { class: 'grow' });
  const state = el('p', { class: 'row wrap obs-page-state', role: 'status' }, mark, text);
  let found = null;
  const help = el('details', { hidden: true }, el('summary', { text: 'Що перевірити в OBS' }),
    el('div', { class: 'stack' },
      el('ol', {}, ...STEPS.map((step) => el('li', { text: step }))),
      aiReportButton({
        problem: () => ({
          place: `Панель автора → ${name}`,
          doing: `Додаю сторінку ${new URL(address).pathname} в OBS як джерело «Браузер».`,
          expected: 'Панель пише, що сторінку відкрито в OBS.',
          happened: `${found.mark}. ${found.text}`,
          checks: [{ level: 'error', title: found.mark, detail: found.text }],
          log: '',
        }),
        send: (body) => api('/api/v1/admin/ai-report', { method: 'POST', body }),
      })));
  const again = el('button', { type: 'button', class: 'link-button', text: 'Перевірити знову', onclick: refresh });
  if (!brief) state.append(again);
  const far = el('div');
  const node = el('div', { class: 'stack-tight', hidden: true }, far, state, help);
  lines.add({
    node,
    shown: false,
    draw(open, site) {
      node.hidden = !open;
      if (!open) return;
      const other = brief ? null : fromElsewhere(address, site);
      if (other && !far.firstChild) far.append(copyRow('Для OBS на іншому комп\'ютері, ніж сервер', other).node);
      found = whereOpen(open[page], kind);
      mark.textContent = found.mark;
      mark.className = found.good ? 'pill ok' : 'pill';
      text.textContent = found.text;
      help.hidden = brief || found.good;
    },
  });
  window.addEventListener('focus', cameBack);
  refresh();
  return node;
}

/** Sends a sample to a page for OBS and says whether anybody can see it there. */
export async function sendSample(path, body, page, sent) {
  const answer = await run(() => api(path, { method: 'POST', body }), '');
  if (!answer) return;
  const { obs = 0, obs_elsewhere: elsewhere = 0, browser = 0 } = answer.open[page] || {};
  if (obs || elsewhere) flash(sent);
  else if (browser) flash('Зразок показано лише у звичайному браузері: в OBS цю сторінку не відкрито.');
  else flash('Зразка ніхто не побачив: цю сторінку ніде не відкрито. Що перевірити, написано під адресою для OBS.', true);
  show(answer.open);
}
