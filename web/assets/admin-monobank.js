// «monobank» in the creator's panel (В-626): the owner pastes a personal token from api.monobank.ua,
// picks one of their jars, and each top-up of it shows in chat, tops up wallets by code and counts
// towards the goal. The other way is a file with ready donations, written by a separate program that
// keeps the token away from the site: its path is in the server's settings file, so here the owner
// only sees how it goes.
import { api, el, formatTime } from './common.js';
import { aiReportButton } from './ai-report.js';
import { sendSample } from './admin-obs-pages.js';
import { card, field, flash, input, outsideLink, run } from './admin-ui.js';
import { codeLine, manualPanel } from './manual-setup.js';

/** The line of the settings file, with an example path. */
const FILE_SETTING = 'monobank_file = "/var/lib/jar-reader/public/donations.json"';

/** Shows a made-up «Підтримка» on the pages for OBS, so the owner sees that the way to the screen works. */
function testAlert() {
  return el('button', { type: 'button', text: 'Пробне сповіщення', onclick: () => sendSample('/api/v1/admin/alerts/test', { kind: 'support', variant: null }, 'alerts', 'Пробне сповіщення надіслано в OBS і на відкриті сторінки сповіщень.') });
}

/** How to name the file in the server's settings, the same for both ways. */
function fileSteps() {
  return [
    'Файл пише окрема програма на комп\'ютері сервера: вона зберігає токен monobank у себе й передає сайту лише готові донати. Формат файлу описано в посібнику «Банка monobank».',
    'Допишіть у файл налаштувань сервера (config.toml) такий рядок зі своїм шляхом, перед першим розділом у квадратних дужках, і перезапустіть сервер:',
    codeLine(FILE_SETTING),
    'У Docker замість рядка вкажіть змінну SYRNYKCAST_MONOBANK_FILE і підключіть теку з файлом до контейнера лише для читання.',
    'Сервер отримує право читати всю теку з цим файлом, тому тримайте в ній лише його, а токен зберігайте в іншому місці.',
    'Поки вказано файл, сайт не просить токена, видаляє збережений раніше й не звертається до monobank.',
  ];
}

/** What viewers choose with a code in the comment (В-578); its code loads with the section. */
const choiceCards = (reload) => import('./admin-jar-choice.js').then((module) => module.jarChoiceCards(reload));

/** The section while the donations come from a file. */
async function filePanel(status, reload) {
  const { file } = status;
  const times = [
    ['Остання вдала перевірка файлу', status.checked_at ? formatTime(status.checked_at) : null],
    ['Файл востаннє записано', file.written_at ? formatTime(file.written_at) : null],
    ['Рядків пропущено через помилки', file.skipped || null],
  ];
  const report = status.error ? aiReportButton({
    problem: () => ({
      place: 'Панель автора → Підключення → monobank',
      doing: 'Сервер SyrnykCast раз на 5 секунд перевіряє файл з донатами monobank, який пише окрема програма.',
      expected: 'Нові донати з\'являються в чаті й сповіщеннях.',
      happened: status.error,
      checks: [{ level: 'error', title: status.error, detail: '' }],
      log: '',
    }),
    send: (body) => api('/api/v1/admin/ai-report', { method: 'POST', body }),
  }) : null;
  return [
    card('Банка monobank: донати з файлу',
      el('p', { class: 'note', text: 'Токен monobank зберігає окрема програма на комп\'ютері сервера, а сайт лише читає файл з готовими донатами. Кожен новий донат з\'являється в чаті рядком «Підтримка» від «Аноніма», у сповіщеннях для OBS і в цілі збору.' }),
      el('div', { class: 'list-row monobank-file' }, el('b', { class: 'grow', text: `Файл: ${file.name}` }),
        status.connected ? el('span', { class: 'note', text: 'раз на 5 секунд' }) : null,
        el('span', { class: `pill ${status.connected ? 'ok' : status.error ? 'bad' : ''}`, text: status.connected ? 'працює' : status.error ? 'помилка' : 'перевіряю…' })),
      status.error ? el('p', { class: 'err', text: status.error }) : null,
      report,
      ...times.filter(([, value]) => value).map(([label, value]) => el('p', { class: 'note', text: `${label}: ${value}.` })),
      el('div', { class: 'row' }, testAlert(), el('button', { type: 'button', text: 'Оновити стан', onclick: () => reload() })),
      manualPanel({
        did: [['Файл', file.name], ['Де вказано шлях', 'рядок monobank_file у файлі налаштувань сервера або змінна SYRNYKCAST_MONOBANK_FILE у Docker']],
        services: ['syrnykcast', 'програма, яка пише файл'],
        state: times,
        checks: [status.connected ? { level: 'ok', title: 'Файл читається.', detail: '' } : { level: status.error ? 'error' : 'info', title: status.error || 'Перша перевірка ще не закінчилася.', detail: '' }],
        change: [...fileSteps(), 'Щоб перейти на токен, приберіть цей рядок і перезапустіть сервер.'],
      })),
    ...await choiceCards(reload),
  ];
}

/** Whether viewers see how full the jar is, under the stream and at /goals-overlay?kind=jar. */
function jarShownChoice(shown) {
  const box = el('input', { type: 'checkbox', checked: shown, onchange: () => run(() => api('/api/v1/admin/monobank/shown', { method: 'PUT', body: { shown: box.checked } }), box.checked ? 'Банку видно глядачам.' : 'Банку сховано.') });
  return el('div', { class: 'stack-tight' },
    el('label', { class: 'check' }, box, el('span', { text: 'Показувати банку під етером: скільки зібрано, ціль і кнопку «Поповнити банку»' })),
    el('p', { class: 'note', text: `Для екрана етеру: ${location.origin}/goals-overlay?kind=jar (смуга з'являється, коли в банки є ціль). Сума оновлюється раз на кілька хвилин.` }));
}

/** The monobank section; `reload` draws it again after a change. */
export async function monobankPanel(reload) {
  const status = await api('/api/v1/admin/monobank');
  if (status?.file) return filePanel(status, reload);
  const li = (...parts) => el('li', {}, ...parts);
  const token = input('', { type: 'password', autocomplete: 'off', spellcheck: false, placeholder: status ? 'Збережено. Вставте новий, щоб замінити' : '' });
  const choice = el('div', { class: 'stack-tight' });
  const pick = (jar) => run(() => api('/api/v1/admin/monobank', { method: 'PUT', body: { token: token.value, jar_id: jar.id } }), `Підключено банку «${jar.title}».`).then((done) => { if (done) reload(); });
  const list = el('button', { class: 'primary', type: 'button', text: 'Показати мої банки', onclick: async () => {
    if (!token.value.trim()) { flash('Вставте токен з api.monobank.ua.', true); return; }
    const answer = await api('/api/v1/admin/monobank/jars', { method: 'POST', body: { token: token.value } }).catch((error) => { flash(error.message, true); return null; });
    if (!answer) return;
    choice.replaceChildren(...(answer.jars.length
      ? answer.jars.map((jar) => el('div', { class: 'list-row' },
        el('span', { class: 'grow', text: jar.title || 'Банка без назви' }),
        el('span', { class: 'note', text: jar.goal ? `${jar.balance} з ${jar.goal}` : String(jar.balance) }),
        jar.hryvnias ? null : el('span', { class: 'note', text: 'не в гривнях' }),
        el('button', { type: 'button', text: 'Вибрати', onclick: () => pick(jar) })))
      : [el('p', { class: 'note', text: 'У цьому акаунті немає банок. Створіть банку в застосунку monobank і натисніть ще раз за хвилину.' })]));
  } });
  const remove = status ? el('button', { class: 'danger', type: 'button', text: 'Відключити', onclick: async () => {
    if (!confirm('Відключити monobank? Нові поповнення банки перестануть з\'являтися в чаті.')) return;
    if (await run(() => api('/api/v1/admin/monobank', { method: 'DELETE' }), 'monobank відключено.')) reload();
  } }) : null;
  const state = status
    ? el('div', { class: 'list-row' }, el('b', { class: 'grow', text: `Банка: ${status.jar_title || 'без назви'}` }),
      status.connected ? el('span', { class: 'note', text: status.instant ? 'одразу' : 'раз на хвилину' }) : null,
      el('span', { class: `pill ${status.connected ? 'ok' : status.error ? 'bad' : ''}`, text: status.connected ? 'працює' : status.error ? 'помилка' : 'перевіряю…' }))
    : el('p', { class: 'note', text: 'Ще не підключено.' });
  return [
    card('Банка monobank',
      el('p', { class: 'note', text: 'Кожне поповнення вашої банки з\'являється в чаті рядком «Підтримка» з коментарем донатера, а на Twitch і YouTube іде так само, як донати Donatello. Імені донатера в чаті немає: monobank показує його лише вам. Код гаманця SC-… у коментарі поповнює гаманець глядача, а кожне поповнення в гривнях іде в ціль збору.' }),
      el('p', { class: 'note', text: 'Якщо сайт доступний з інтернету за HTTPS, monobank надсилає кожне поповнення одразу. Інакше сервер читає банку раз на хвилину, частіше monobank не дозволяє. Поки сайт вимкнений, нічого не губиться: після запуску сервер дочитує пропущене за останній місяць, поповнює гаманці й ціль, але старих рядків у чат не пише.' }),
      state, status?.error ? el('p', { class: 'err', text: status.error }) : null,
      status?.checked_at ? el('p', { class: 'note', text: `Остання вдала перевірка: ${formatTime(status.checked_at)}.` }) : null,
      status ? el('div', { class: 'row' }, testAlert()) : null,
      status ? jarShownChoice(status.jar_shown) : null),
    ...(status ? await choiceCards(reload) : []),
    card('Токен і банка',
      el('ol', {},
        li('Відкрийте ', outsideLink('https://api.monobank.ua/', 'api.monobank.ua'), ' і увійдіть через застосунок monobank.'),
        li('Скопіюйте особистий токен. Він дає лише читати: ним не можна нічого переказати.'),
        li('Вставте токен сюди й натисніть «Показати мої банки», потім «Вибрати» біля потрібної банки. Поповнення, зроблені до цього, не з\'являться.')),
      field('Особистий токен monobank', token, 'Сервер зберігає його зашифрованим і більше ніде не показує. Токен бачить усі ваші рахунки й виписки, тож не показуйте його на етері й нікому не надсилайте.'),
      el('div', { class: 'row' }, list, remove), choice),
    card('Файл замість токена',
      el('p', { class: 'note', text: 'Якщо не хочете давати сайту токен, який бачить усі ваші рахунки, донати може передавати файл на комп\'ютері сервера. Працює щось одне: або токен, або файл.' }),
      manualPanel({ change: fileSteps() })),
  ];
}
