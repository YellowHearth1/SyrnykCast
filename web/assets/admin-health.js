// «Стан сервера» in the creator's panel: the processor, memory and network of the server's computer
// over the last hour, what is wrong in plain words, and the latest troubles from the log, so that
// nobody needs a terminal for it.
import { api, el, formatTime, icon } from './common.js';
import { card, commandRow, flash } from './admin-ui.js';

const SVG = 'http://www.w3.org/2000/svg';
const REFRESH_MS = 10_000;
const HOUR_MS = 3_600_000;
/** The network's scale never ends below this, or a quiet hour would look like a storm. */
const MIN_TOP_BITS = 1_000_000;
const number = (value, digits = 0) => value.toLocaleString('uk', { maximumFractionDigits: digits });
const gigabytes = (bytes) => (bytes >= 1e9 ? `${number(bytes / 1e9, 1)} ГБ` : `${number(bytes / 1e6)} МБ`);
/** Networks are measured in bits, as providers and OBS name them. */
const speed = (bytes) => (bytes * 8 >= 1e6 ? `${number((bytes * 8) / 1e6, 1)} Мбіт/с` : `${number((bytes * 8) / 1e3)} кбіт/с`);
const clock = new Intl.DateTimeFormat('uk', { hour: '2-digit', minute: '2-digit' });

const TROUBLES = {
  processor: ['Процесор зайнятий повністю вже дві хвилини.', 'Глядачі можуть бачити ривки. Зменште кількість якостей або роздільність у «Трансляція» чи закрийте інші програми на цьому комп\'ютері.', 'stream'],
  memory: ['Майже вся пам\'ять комп\'ютера зайнята.', 'Коли вона скінчиться, система може закрити сервер посеред етеру. Закрийте важкі програми на цьому комп\'ютері.', null],
  late: ['Сервер не встигає виконувати свою роботу вчасно.', 'Чат і відео теж запізнюються. Найчастіше винен зайнятий процесор або дуже повільний диск.', 'space'],
};

/** Two clocks further apart than this are not both right; a slow answer takes less. */
const CLOCKS_APART_S = 60;

/** `2 год 5 хв` from seconds, whatever their sign. */
function length(seconds) {
  const minutes = Math.floor(Math.abs(seconds) / 60);
  if (minutes < 1) return `${Math.abs(Math.round(seconds))} с`;
  if (minutes < 60) return `${minutes} хв`;
  return minutes < 2880 ? `${Math.floor(minutes / 60)} год ${minutes % 60} хв` : `${number(Math.floor(minutes / 1440))} дн.`;
}

/**
 * What is wrong with the server's clock: what it is, what to do. The server compares it with the
 * time in GitHub's answers; before the first one the clock of this browser has to do.
 */
export function clockTrouble(state, here = Date.now()) {
  const advice = 'Через це не підходять коди двофакторного входу, а розклад, тайм-аути й дати в чаті збиваються. Увімкніть на комп\'ютері сервера час з інтернету: у налаштуваннях дати й часу або командою:';
  if (state.troubles?.includes('clock')) {
    const off = state.clock?.off_s;
    return [off == null ? 'Годинник комп\'ютера сервера показує зовсім не той час.' : `Годинник комп'ютера сервера ${off < 0 ? 'відстає' : 'поспішає'} на ${length(off)}.`, advice];
  }
  const apart = state.now == null || state.clock ? 0 : (state.now - here) / 1000;
  if (Math.abs(apart) < CLOCKS_APART_S) return null;
  return [`Годинники комп'ютера сервера й цього пристрою розходяться на ${length(apart)}.`, `Перевірте, який із них показує не той час. Якщо сервера: ${advice.charAt(0).toLowerCase()}${advice.slice(1)}`];
}

/** Everything wrong right now: the words, the advice, the panel section that helps, a command. */
function found(state) {
  const clockWords = clockTrouble(state);
  return [...(state.troubles ?? []).filter((kind) => TROUBLES[kind]).map((kind) => TROUBLES[kind]),
    ...(clockWords ? [[...clockWords, null, 'sudo timedatectl set-ntp true']] : [])];
}

/** The warning on the home page; nothing while the computer copes. */
export function healthWarning(state) {
  const wrong = state ? found(state) : [];
  if (!wrong.length) return null;
  const copes = wrong.every(([, , , command]) => command);
  return card(copes ? 'Годинник сервера' : 'Комп\'ютер сервера не справляється', ...wrong.map(([what]) => el('p', { class: 'err', role: 'alert', text: what })),
    el('a', { class: 'button primary', href: '#health', text: 'Подивитися, що зробити' }));
}

function uptime(ms) {
  const minutes = Math.floor(ms / 60000);
  if (minutes < 60) return `${Math.max(0, minutes)} хв`;
  const hours = Math.floor(minutes / 60);
  return hours < 48 ? `${hours} год ${minutes % 60} хв` : `${Math.floor(hours / 24)} дн. ${hours % 24} год`;
}

/** The top of a scale: 1, 2 or 5 with zeros, so the line does not touch the edge and is easy to read. */
export function niceTop(value) {
  if (!(value > 0)) return 1;
  const power = 10 ** Math.floor(Math.log10(value));
  return [1, 2, 5, 10].map((step) => step * power).find((top) => top >= value);
}

/** Pieces of the line without a gap: the server was off or the system said nothing there. */
export function pieces(points, gapMs) {
  const found = [];
  for (const point of points) {
    const last = found.at(-1)?.at(-1);
    if (point.value == null) { if (found.at(-1)?.length) found.push([]); continue; }
    if (!last || point.at - last.at > gapMs) found.push([point]); else found.at(-1).push(point);
  }
  return found.filter((piece) => piece.length);
}

/** One measure over the last hour. The words under it name the moment under the pointer. */
function chart(title, points, top, words, everyS) {
  const now = points.at(-1)?.at ?? Date.now();
  const x = (at) => ((at - (now - HOUR_MS)) / HOUR_MS) * 100;
  const y = (value) => 100 - (Math.min(value, top) / top) * 100;
  const known = points.filter((point) => point.value != null);
  const highest = known.reduce((best, point) => (best && best.value >= point.value ? best : point), null);
  const rest = highest ? `Найбільше за годину: ${words(highest.value)} о ${clock.format(new Date(highest.at))}` : 'Ще немає даних.';
  const note = el('p', { class: 'note health-note', text: rest });
  const svg = document.createElementNS(SVG, 'svg');
  svg.setAttribute('viewBox', '0 0 100 100');
  svg.setAttribute('preserveAspectRatio', 'none');
  svg.setAttribute('role', 'img');
  svg.setAttribute('aria-label', `${title} за останню годину. ${rest}.`);
  const draw = (name, attributes) => {
    const node = document.createElementNS(SVG, name);
    for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, value);
    svg.append(node);
    return node;
  };
  draw('line', { class: 'health-grid', x1: 0, x2: 100, y1: 50, y2: 50 });
  for (const piece of pieces(points, everyS * 3000)) {
    const line = piece.map((point) => `${x(point.at).toFixed(2)},${y(point.value).toFixed(2)}`).join(' ');
    // One look alone is a short dash, or nobody would see it.
    draw('polyline', { class: 'health-line', points: piece.length > 1 ? line : `${line} ${(x(piece[0].at) + 0.4).toFixed(2)},${y(piece[0].value).toFixed(2)}` });
  }
  const cursor = draw('line', { class: 'health-cursor', x1: 0, x2: 0, y1: 0, y2: 100, visibility: 'hidden' });
  const plot = el('div', { class: 'health-plot' }, svg);
  plot.addEventListener('pointermove', (event) => {
    if (!known.length) return;
    const box = plot.getBoundingClientRect();
    const at = now - HOUR_MS + ((event.clientX - box.left) / box.width) * HOUR_MS;
    const nearest = known.reduce((best, point) => (Math.abs(point.at - at) < Math.abs(best.at - at) ? point : best));
    cursor.setAttribute('x1', x(nearest.at));
    cursor.setAttribute('x2', x(nearest.at));
    cursor.setAttribute('visibility', 'visible');
    note.textContent = `О ${clock.format(new Date(nearest.at))}: ${words(nearest.value)}`;
  });
  plot.addEventListener('pointerleave', () => { cursor.setAttribute('visibility', 'hidden'); note.textContent = rest; });
  return el('figure', { class: 'health-chart' },
    el('figcaption', {}, el('strong', { text: title }), el('span', { class: 'note', text: `верх шкали: ${words(top)}` })),
    plot, el('div', { class: 'health-ends note' }, el('span', { text: 'годину тому' }), el('span', { text: 'зараз' })), note);
}

function tile(label, value, note, iconName) {
  return el('div', { class: 'stat-tile' }, el('span', { class: 'stat-tile-label' }, icon(iconName), label),
    el('strong', { class: 'stat-tile-value', text: value }), note ? el('span', { class: 'stat-tile-note', text: note }) : null);
}

function tiles(state) {
  const last = state.looks.at(-1);
  const percent = last?.memory != null && state.memory_total ? Math.round((last.memory / state.memory_total) * 100) : null;
  return el('div', { class: 'stat-tiles' },
    tile('Процесор', last?.cpu == null ? '—' : `${number(last.cpu)} %`, `усіх ядер разом, їх ${state.cores}`, 'monitor-dashboard'),
    tile('Пам\'ять', percent == null ? '—' : `${percent} %`, [state.memory_total ? `з ${gigabytes(state.memory_total)}` : '', state.own_memory ? `сам сервер: ${gigabytes(state.own_memory)}` : ''].filter(Boolean).join(', '), 'cog-outline'),
    tile('Віддає в мережу', last?.sent == null ? '—' : speed(last.sent), last?.received == null ? '' : `отримує ${speed(last.received)}`, 'lan'),
    tile('Працює без перерви', uptime(Date.now() - state.started_at), `глядачів: ${number(state.viewers)}, чатів відкрито: ${number(state.chats)}`, 'timer-sand'));
}

function troubles(state) {
  const wrong = found(state);
  if (!wrong.length && !state.looks.length) return el('p', { class: 'note', role: 'status', text: 'Сервер щойно запустився. Перші цифри будуть за десять секунд.' });
  if (!wrong.length) return el('p', { class: 'good', role: 'status', text: 'Комп\'ютер справляється.' });
  return el('div', { class: 'stack-tight', role: 'alert' }, ...wrong.map(([what, advice, panel, command]) =>
    el('div', {}, el('p', { class: 'err', text: what }), el('p', { class: 'note' }, advice, panel ? ' ' : null, panel ? el('a', { href: `#${panel}`, text: 'Відкрити' }) : null),
      command ? commandRow(command) : null)));
}

const logLine = (entry) => `${new Date(entry.at).toISOString()} ${entry.error ? 'ERROR' : 'WARN'} ${entry.text}${entry.times > 1 ? ` (×${entry.times})` : ''}`;

function journal(entries) {
  if (!entries.length) return card('Останні збої', el('p', { class: 'good', text: 'Від запуску сервера збоїв не було.' }));
  return card('Останні збої',
    el('p', { class: 'note', text: 'Це попередження й помилки з журналу сервера від його запуску. Одне чи два не шкодять: наприклад, інший сайт не відповів. Якщо щось не працює, скопіюйте їх тому, хто вам допомагає, і спершу перегляньте: там можуть бути назви файлів і сервісів.' }),
    el('ul', { class: 'plain-list health-log' }, ...entries.map((entry) => el('li', {},
      el('span', { class: entry.error ? 'err' : 'note', text: `${entry.error ? 'Помилка' : 'Попередження'} · ${formatTime(entry.at)}${entry.times > 1 ? ` · ${number(entry.times)} разів` : ''}` }),
      el('code', { text: entry.text })))),
    el('button', { type: 'button', text: 'Скопіювати все', onclick: () => navigator.clipboard?.writeText(entries.map(logLine).join('\n')).then(() => flash('Скопійовано.')) }));
}

export function healthPanel() {
  const now = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Дивлюся…' }));
  const charts = el('div', { class: 'health-charts' });
  const log = el('div', {});
  let shownLog = '';
  const show = (state) => {
    now.replaceChildren(troubles(state), tiles(state));
    // A chart somebody is reading does not jump away from under the pointer.
    if (!charts.matches(':hover')) {
      const points = (pick) => state.looks.map((look) => ({ at: look.at, value: pick(look) }));
      const sent = points((look) => look.sent);
      charts.replaceChildren(
        chart('Процесор', points((look) => look.cpu), 100, (value) => `${number(value)} %`, state.every_s),
        ...(state.memory_total ? [chart('Пам\'ять', points((look) => (look.memory == null ? null : (look.memory / state.memory_total) * 100)), 100, (value) => `${number(value)} %`, state.every_s)] : []),
        chart('Віддає в мережу', sent, niceTop(Math.max(MIN_TOP_BITS, ...sent.map((point) => (point.value || 0) * 8))) / 8, speed, state.every_s));
    }
    const text = JSON.stringify(state.journal);
    if (text !== shownLog) { shownLog = text; log.replaceChildren(journal(state.journal)); }
  };
  const load = async () => {
    try { show(await api('/api/v1/admin/health')); } catch (error) { now.replaceChildren(el('p', { class: 'err', text: error.message })); }
  };
  load();
  const timer = setInterval(() => {
    if (!now.isConnected) { clearInterval(timer); return; }
    if (!document.hidden) load();
  }, REFRESH_MS);
  return [card('Стан сервера', now), card('Остання година', charts,
    el('p', { class: 'note', text: 'Це цифри всього комп\'ютера, на якому працює сервер, разом з іншими програмами. Вони лежать лише в пам\'яті сервера, нікуди не надсилаються й зникають після перезапуску.' })), log];
}
