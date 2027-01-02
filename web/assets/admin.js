// Owner settings. Secrets are never displayed back except the stream key and webhook secret.
import { api, el, $, fillBox, formatTime } from './common.js';
import { insertText, wrapSelection } from './panel-text.js';
import { obsPageLine } from './admin-obs-pages.js';
import { card, check, commandRow, copyRow, field, flash, input, mergeList, outsideLink, run } from './admin-ui.js';
import { startPanel } from './admin-start.js';
import { filterQueueView } from './filter-queue.js';
import { homePanel } from './admin-home.js';
import { restreamCard } from './admin-restream.js';
import { recordingsCard } from './admin-recordings.js';
import { networkStatusCards } from './admin-network.js';
import { followThanksCard } from './admin-follow.js';
import { chatShieldCard } from './admin-chat-shield.js';
import { spellButton, spellingCard } from './admin-spelling.js';
import { aiReportButton } from './ai-report.js';
import { codeLine, manualPanel } from './manual-setup.js';
import { FONT_TYPES, IMAGE_TYPES, choose, colour, fileSlot, hasUkrainianLetters, shownWhen, slider } from './style-controls.js';
import { fontFamily } from './fonts.js';
import { ROLE_GLYPHS, glyph, platformMark, roleBadge } from './badges.js';
import { SUB_STEP_MONTHS, stepPicture } from './sub-steps.js';
import { fitCapHeights, watchCapHeights } from './cap-height.js';
import { NAME_HUES, readableColor, setBadgeTints, toneColor } from './name-colors.js';
import { guardRegion } from './region-gate.js';
import { qrSvg } from './qr-draw.js';
import { rtmpIngestCard } from './admin-rtmp.js';
import { panelsFor } from './admin-rights.js';
import { versionCard } from './admin-version.js';
import { latestCard } from './admin-latest.js';

/**
 * A section's code loads when the section is first opened: the panel has dozens of sections, and
 * the owner opens a few of them at a time.
 */
const lazy = (file, name) => (...args) => import(file).then((module) => module[name](...args));

// Technical words get explanations for newcomers (В-495, В-496). The glossary loads after the
// page's own code, so the page shows first; it marks the words already there and every word added
// later.
import('./glossary.js').then(({ watchTerms }) => watchTerms());

// A browser set to the muscovite language is refused first (В-648).
guardRegion();

let data;
let security;
let me;
/** Only the owner sees every section; a helper sees the ones their roles open. */
let isOwner = true;
/** Opened when the address names no section. */
let firstPanel = 'start';
const PANELS = {
  home: ['Головна', homePanel], stats: ['Статистика', () => lazy('./admin-stats.js', 'statsPanel')()], alerts: ['Сповіщення', () => lazy('./admin-alerts.js', 'alertsPanel')(isOwner)], chat_overlay: ['Чат на екрані', () => lazy('./admin-chat-overlay.js', 'chatOverlayPanel')(data?.settings.bot_name || 'Бот')], scene: ['Сцена для OBS', () => lazy('./admin-scene.js', 'scenePanel')(data?.settings.bot_name || 'Бот')], commands: ['Команди бота', () => lazy('./admin-commands.js', 'commandsPanel')(data?.settings.game_title || '')], friends: ['Друзі каналу', lazy('./admin-friends.js', 'friendsPanel')], timers: ['Таймери бота', lazy('./admin-timers.js', 'timersPanel')], auto_replies: ['Авто-відповіді', lazy('./admin-auto-replies.js', 'autoRepliesPanel')], quotes: ['Цитати', lazy('./admin-quotes.js', 'quotesPanel')],
  start: ['Що зробити спершу', () => startPanel(() => show('start'))], security: ['Безпека', securityPanel], channel: ['Канал', channelPanel], stream: ['Трансляція', streamPanel],
  login: ['Вхід', () => lazy('./admin-login.js', 'loginPanel')(data, refresh)], accounts: ['Бот і платформи', accountsPanel], donations: ['Донати й збори', () => lazy('./admin-donations.js', 'donationsPanel')((section) => show(section))], donatello: ['Donatello', donatelloPanel], monobank: ['monobank', () => lazy('./admin-monobank.js', 'monobankPanel')(() => show('monobank'))], fluxer: ['Спільнота Fluxer', () => lazy('./admin-fluxer.js', 'fluxerPanel')(() => show('fluxer'))], privatbank: ['ПриватБанк', () => lazy('./admin-privatbank.js', 'privatbankPanel')(() => show('privatbank'))], kofi: ['Ko-fi', () => lazy('./admin-kofi.js', 'kofiPanel')(() => show('kofi'))], buy_me_a_coffee: ['Buy Me a Coffee', () => lazy('./admin-buy-me-a-coffee.js', 'buyMeACoffeePanel')(() => show('buy_me_a_coffee'))], patreon: ['Patreon', () => lazy('./admin-patreon.js', 'patreonPanel')(() => show('patreon'))], requests: ['Замовлення відео', requestsPanel], cinema: ['Кінозал', cinemaPanel], votes: ['Голосування й ставки', lazy('./admin-votes.js', 'votesPanel')], health: ['Стан сервера', () => lazy('./admin-health.js', 'healthPanel')()], space: ['Місце на диску', lazy('./admin-space.js', 'spacePanel')], backups: ['Резервні копії', lazy('./admin-backups.js', 'backupsPanel')], moving: ['Перенесення сайту', lazy('./admin-moving.js', 'movingPanel')], subscriptions: ['Підписки', subscriptionsPanel], emotes: ['Емоджі', emotesPanel], look: ['Вигляд', lookPanel], site: ['Сайт', sitePanel],
  words: ['Заборонені слова', wordsPanel], caught: ['Видалено фільтром', caughtPanel], admission: ['Допуск у чат', () => lazy('./admin-admission.js', 'admissionPanel')(data.settings, saveSettings)], people: ['Люди й ролі', peoplePanel], journal: ['Журнал дій', () => lazy('./admin-journal.js', 'journalPanel')(isOwner)], rewards: ['Нагороди', rewardsPanel], achievements: ['Досягнення', achievementsPanel], webhooks: ['Вебхуки', webhooksPanel], messaging: ['Особисті повідомлення', lazy('./admin-messaging.js', 'messagingPanel')], network: ['Домен і мережа', networkPanel],
};
/** An icon for every section, so the menu can be scanned by shape as well as by word. */
const NAV_ICONS = {
  home: 'home-outline', stats: 'monitor-dashboard', start: 'rocket-launch-outline', stream: 'video-outline', alerts: 'bell-outline', chat_overlay: 'chat-outline', scene: 'theater', requests: 'music-note', cinema: 'video-outline', votes: 'forum-outline', health: 'monitor-dashboard', space: 'monitor-dashboard', backups: 'history', moving: 'upload',
  channel: 'card-account-details-outline', look: 'palette-outline', people: 'account-group-outline', journal: 'history', commands: 'robot-outline', timers: 'timer-sand', auto_replies: 'reply-outline', friends: 'heart-outline', quotes: 'message-text-outline',
  rewards: 'star-four-points-outline', achievements: 'trophy-outline', emotes: 'emoticon-happy-outline', words: 'comment-remove-outline',
  caught: 'shield-alert-outline', admission: 'account-plus-outline', accounts: 'robot-outline', donations: 'calendar-heart', donatello: 'heart-outline', monobank: 'heart', fluxer: 'account-group-outline', privatbank: 'bank-outline', kofi: 'coffee-outline', buy_me_a_coffee: 'gift-outline', patreon: 'star-outline', subscriptions: 'diamond-stone', login: 'login', webhooks: 'webhook', messaging: 'send',
  network: 'lan', site: 'cog-outline', security: 'lock-outline',
};
/** The left menu of the creator's panel, grouped as on Twitch. Sections not named here go last. */
const GROUPS = [
  ['', ['home', 'stats']],
  ['Етер', ['stream', 'scene', 'alerts', 'chat_overlay', 'requests', 'cinema', 'votes', 'channel', 'look']],
  ['Спільнота', ['people', 'journal', 'commands', 'timers', 'auto_replies', 'quotes', 'friends', 'subscriptions', 'rewards', 'achievements', 'emotes', 'words', 'caught', 'admission']],
  ['Підключення', ['accounts', 'donations', 'donatello', 'monobank', 'privatbank', 'kofi', 'buy_me_a_coffee', 'patreon', 'fluxer', 'login', 'webhooks', 'network']],
  ['Сайт і безпека', ['site', 'security', 'messaging', 'health', 'space', 'backups', 'moving', 'start']],
];
const ACTIONS = [
  ['allow', 'Дозволити'], ['mask_edges', 'Зірочки: к***п'], ['mask_all', 'Лише зірочки'], ['drop', 'Не показувати'],
  ['delete', 'Видалити'], ['timeout', 'Таймаут'], ['ban', 'Бан'],
];
const LINK_ERRORS = {
  expired: 'Час на підключення минув. Натисніть «Підключити» ще раз.',
  same_account: 'Бот і канал мають бути різними акаунтами Twitch. Увійдіть на Twitch потрібним акаунтом і підключіть ще раз.',
  unavailable: 'Спершу збережіть ключі цього сервісу в розділі «Вхід».',
  failed: 'Сервіс не підтвердив підключення. Перевірте ключі в розділі «Вхід» і спробуйте ще раз.',
};
const ACCOUNT_TITLES = {
  twitch_bot: ['Twitch: акаунт бота', 'Окремий акаунт, який пише в чат і модерує. Зробіть його модератором командою /mod у своєму чаті.'],
  twitch_broadcaster: ['Twitch: ваш канал', 'Потрібен, щоб бот читав канал і бачив бани, зроблені на Twitch.'],
  youtube_bot: ['YouTube: акаунт бота', 'Акаунт із правами модератора в чаті вашого каналу.'],
};

async function saveSettings(change) {
  // The settings are one document: the change goes into what the server has now, not into what this
  // page read when it opened, or a tab left open would undo what was saved elsewhere since.
  const save = async () => {
    const { settings } = await api('/api/v1/admin/overview');
    change(settings);
    return api('/api/v1/admin/settings', { method: 'PUT', body: settings });
  };
  const saved = await run(save);
  if (saved) data = await api('/api/v1/admin/overview');
  return Boolean(saved);
}

/** Numbered steps written for someone who has never run a server (В-400). */
const steps = (...items) => el('ol', { class: 'plain-steps' }, ...items.map((item) => el('li', {}, ...[].concat(item))));
/** A question a newcomer would ask, with the answer folded under it. */
const question = (title, ...body) => el('details', { class: 'plain-question' }, el('summary', { text: title }), el('div', { class: 'stack' }, ...body));
const code = (text) => el('span', { class: 'code', text });
/** The commands that undo a lost password or phone, for Docker and for a plain install. */
const rescue = (command) => el('div', { class: 'stack' },
  el('p', { text: 'Якщо сервер працює в Docker, виконайте в терміналі на комп\'ютері сервера (перше «syrnykcast» — назва контейнера, якщо ви її не змінювали):' }), commandRow(`docker exec -it syrnykcast syrnykcast ${command} --env`),
  el('p', { text: 'Якщо сервер встановлено без Docker:' }), commandRow(`sudo -u syrnykcast syrnykcast ${command} --config /etc/syrnykcast/config.toml`));

/** What protects the panel, in plain words, before any button. */
function securityIntro() {
  return card('Як захищено вхід у панель автора',
    el('p', { text: 'Панель автора може змінити все на сайті, тому вхід у неї закритий трьома замками. Кожен замок нижче має свою картку з кроками.' }),
    steps(
      [el('b', { text: 'Пароль власника. ' }), 'Ваш головний ключ. Ним входите лише ви.'],
      [el('b', { text: 'Двофакторний вхід (2FA). ' }), 'Крім пароля, сайт питає 6 цифр із застосунку на телефоні. Цифри щоразу нові, тож навіть хтось, хто дізнався пароль, без вашого телефона не ввійде. Це той самий код, що й у банку, Google чи GitHub.'],
      [el('b', { text: 'Вхід лише з цього комп\'ютера. ' }), 'Звичайний відвідувач сайту навіть не бачить кнопки входу власника, а сервер не пускає власника ззовні, поки ви самі цього не дозволите.']),
    el('p', { class: 'note', text: 'Жоден із цих кроків не потребує знань програмування. Якщо щось не виходить, під кожною карткою є відповіді на часті запитання.' }));
}

/** Where the owner changes the password and the second factor; never the public address. */
function localOnlyNote() {
  const address = security.local_url ? `${security.local_url}/admin#security` : null;
  return el('p', { class: 'note' }, 'Пароль і двофакторний вхід змінюються лише на комп\'ютері, де працює сервер',
    address ? ': ' : '.', address ? el('span', { class: 'code', text: address }) : null);
}

function passwordCard() {
  if (!security.local) return card('Пароль власника', localOnlyNote());
  const current = input('', { type: 'password', autocomplete: 'current-password' });
  const next = input('', { type: 'password', autocomplete: 'new-password', minLength: 12 });
  const repeat = input('', { type: 'password', autocomplete: 'new-password', minLength: 12 });
  const code = input('', { autocomplete: 'one-time-code', spellcheck: false });
  const submit = async () => {
    if (next.value !== repeat.value) { flash('Новий пароль і повтор не збігаються.', true); return; }
    const body = { current_password: current.value, new_password: next.value, code: code.value };
    if (await run(() => api('/api/v1/admin/security/password', { method: 'POST', body }), 'Пароль змінено. Інші браузери мають увійти знову.')) {
      for (const box of [current, next, repeat, code]) box.value = '';
    }
  };
  return card('Пароль власника',
    el('p', { text: 'Пароль змінюється лише тут, на комп\'ютері сервера. Після зміни всі інші браузери виходять із панелі, тож якщо хтось чужий був у ній, його викине.' }),
    steps('Впишіть пароль, яким входите зараз.', 'Придумайте новий: щонайменше 12 символів. Найпростіше взяти 4–5 випадкових слів, наприклад «сирник ракета зелений чайник».',
      'Повторіть його ще раз, щоб не помилитися в одній літері.', security.enabled ? 'Введіть 6 цифр із застосунку на телефоні (або один із кодів відновлення) і натисніть «Змінити пароль».' : 'Натисніть «Змінити пароль».'),
    field('Поточний пароль', current), field('Новий пароль', next, 'Щонайменше 12 символів.'), field('Новий пароль ще раз', repeat),
    security.enabled ? field('Код із застосунку або код відновлення', code) : null,
    el('button', { class: 'primary', type: 'button', text: 'Змінити пароль', onclick: submit }),
    question('Де зберігати пароль?', el('p', { text: 'У менеджері паролів, наприклад KeePassXC на комп\'ютері чи Bitwarden. Не записуйте його в чат, нотатки телефона чи на стікер біля монітора.' })),
    question('Забули пароль?', el('p', { text: 'Команда нижче замінить пароль новим випадковим і покаже його в терміналі. Потім увійдіть із ним і змініть на свій тут.' }), rescue('reset-password')));
}

function enrollCard() {
  if (!security.local) return card('Двофакторний вхід', el('p', { class: 'err', text: 'Двофакторний вхід ще не ввімкнено.' }), localOnlyNote());
  const box = el('div', { class: 'stack' });
  const begin = el('button', { class: 'primary', type: 'button', text: 'Увімкнути двофакторний вхід', onclick: async () => {
    const started = await run(() => api('/api/v1/admin/security/totp/start', { method: 'POST' }), '');
    if (!started) return;
    begin.hidden = true;
    const code = input('', { inputMode: 'numeric', autocomplete: 'one-time-code', maxLength: 6 });
    box.replaceChildren(steps('Відкрийте застосунок на телефоні й натисніть «+» (додати), а потім «Сканувати QR-код».', 'Наведіть камеру на квадрат нижче. У застосунку з\'явиться рядок із назвою сайту й 6 цифрами.',
      'Впишіть ці 6 цифр у поле «Код із застосунку» й натисніть «Підтвердити». Цифри змінюються кожні 30 секунд: якщо не встигли, візьміть нові.'), qrSvg(started.qr, { title: 'QR-код для застосунку автентифікації' }),
      field('Камера не сканує? Впишіть у застосунку цей ключ уручну', el('div', { class: 'code', text: started.secret })), field('Код із застосунку', code),
      el('button', { class: 'primary', type: 'button', text: 'Підтвердити', onclick: async () => {
        const done = await run(() => api('/api/v1/admin/security/totp/confirm', { method: 'POST', body: { code: code.value } }), '');
        if (!done) return;
        const text = done.recovery_codes.join('\n');
        box.replaceChildren(el('p', { class: 'good', text: 'Двофакторний вхід увімкнено.' }),
          el('p', { text: 'Останній крок: збережіть ці коди відновлення. Вони потрібні, якщо телефон загубиться чи зламається: кожен код можна ввести один раз замість 6 цифр із застосунку. Більше їх ніде не покажуть.' }),
          el('p', { class: 'note', text: 'Найкраще — у менеджері паролів (KeePassXC, Bitwarden) або роздрукувати й покласти до документів. Не на цьому ж комп\'ютері без копії.' }),
          el('pre', { class: 'code', text }),
          el('div', { class: 'row' }, el('button', { type: 'button', text: 'Скопіювати', onclick: () => navigator.clipboard?.writeText(text).then(() => flash('Скопійовано.')) }),
            el('button', { class: 'primary', type: 'button', text: 'Коди збережено', onclick: () => location.reload() })));
      } }));
  } });
  return card('Двофакторний вхід (2FA)',
    el('p', { class: security.must_enroll ? 'err' : '', text: security.must_enroll ? 'На публічному сайті панель відкриється лише після ввімкнення двофакторного входу.' : 'Після ввімкнення для входу потрібні і пароль, і 6 цифр із телефона. Це займає дві хвилини.' }),
    el('h3', { text: 'Що знадобиться' }),
    steps([el('b', { text: 'Застосунок для кодів на телефоні. ' }), 'Підійде будь-який: Aegis (Android, безплатний, з відкритим кодом, є в F-Droid і Google Play), 2FAS (Android і iPhone) або KeePassXC на комп\'ютері.'],
      'Натисніть кнопку нижче — з\'явиться QR-код і короткі кроки.'),
    begin, box,
    question('Що таке «код», «ключ» і «TOTP»?', el('p', { text: 'TOTP — назва способу, яким застосунок рахує 6 цифр із секретного ключа й поточного часу. Ключ передається один раз через QR-код і лишається лише у вашому телефоні й на сервері. Окремого «токена», який треба десь брати, тут немає.' })),
    question('Код не підходить', el('p', { text: 'Найчастіша причина — неправильний час на телефоні. Увімкніть у налаштуваннях телефона «Автоматичний час» і спробуйте нові цифри. Сервер приймає також код за попередні й наступні 30 секунд.' })));
}

function enabledCard() {
  if (!security.local) {
    return card('Двофакторний вхід', el('p', { class: 'good', text: 'Увімкнено.' }), el('p', { class: 'note', text: `Кодів відновлення лишилось: ${security.recovery_left}.` }), localOnlyNote());
  }
  const password = input('', { type: 'password', autocomplete: 'current-password' });
  const code = input('', { autocomplete: 'one-time-code' });
  return card('Двофакторний вхід (2FA)', el('p', { class: 'good', text: 'Увімкнено. Для входу потрібні пароль і 6 цифр із застосунку на телефоні.' }),
    el('p', { class: 'note', text: `Кодів відновлення лишилось: ${security.recovery_left} із 10. Кожен працює один раз.` }),
    question('Новий телефон або хочу вимкнути', el('p', { text: 'Щоб перенести на новий телефон: вимкніть тут, а потім увімкніть знову й відскануйте новий QR-код новим телефоном.' }),
      field('Пароль', password), field('Код із застосунку або код відновлення', code),
      el('button', { class: 'danger', type: 'button', text: 'Вимкнути', onclick: async () => { if (await run(() => api('/api/v1/admin/security/totp/disable', { method: 'POST', body: { password: password.value, code: code.value } }))) location.reload(); } })),
    question('Загубив телефон', el('p', { text: 'Увійдіть із паролем і одним із кодів відновлення замість 6 цифр. Потім вимкніть і знову ввімкніть двофакторний вхід із новим телефоном.' })),
    question('Загубив і телефон, і коди відновлення', el('p', { text: 'Команда вимкне двофакторний вхід. Її може виконати лише той, хто має доступ до комп\'ютера сервера.' }), rescue('reset-2fa')));
}

function reminderText(github) {
  if (!github) return '';
  if (github.level === 'expired') return `Токен GitHub для ${github.login} уже закінчився. Створіть новий.`;
  if (github.level === 'urgent' || github.level === 'warn') return `Токен GitHub для ${github.login} закінчиться через ${github.days_left} дн. Оновіть його завчасно.`;
  return '';
}

function githubCard() {
  const github = security.github;
  const token = input('', { type: 'password', autocomplete: 'off', spellcheck: false, placeholder: 'github_pat_…' });
  const state = !github ? 'Токен ще не перевірявся.' : github.expires_at_ms ? `Акаунт ${github.login}. Чинний до ${formatTime(github.expires_at_ms)}.` : `Акаунт ${github.login}. Строк дії не задано.`;
  return question('Нагадування про токен GitHub (необов\'язково, не стосується двофакторного входу)',
    el('p', { class: 'note', text: 'Лише для тих, хто публікує код на GitHub особистим токеном: сайт нагадає, коли строк токена спливатиме. Стримерам це не потрібно.' }),
    el('p', { class: 'note', text: state }),
    el('p', { class: 'note' }, 'Створіть токен на ', el('a', { href: 'https://github.com/settings/personal-access-tokens/new', text: 'сторінці GitHub', rel: 'noreferrer', target: '_blank' }), '. Програма один раз перевірить його й запам\'ятає лише акаунт і дату закінчення. Сам токен не зберігається.'),
    field('Токен', token), el('div', { class: 'row' },
      el('button', { class: 'primary', type: 'button', text: 'Перевірити й запам\'ятати дату', onclick: async () => { if (await run(() => api('/api/v1/admin/security/github-token', { method: 'POST', body: { token: token.value } }))) refreshSecurity(); } }),
      github ? el('button', { type: 'button', text: 'Прибрати нагадування', onclick: async () => { if (await run(() => api('/api/v1/admin/security/github-token', { method: 'DELETE' }))) refreshSecurity(); } }) : null));
}

function remoteAccessCard() {
  const change = (enabled) => async () => {
    if (await run(() => api('/api/v1/admin/security/remote', { method: 'PUT', body: { enabled } }), enabled ? 'Вхід через інтернет дозволено.' : 'Вхід через інтернет закрито.')) await refreshSecurity();
  };
  const state = security.remote_access
    ? 'Дозволено: власник може ввійти через публічну адресу з паролем і кодом із застосунку.'
    : 'Закрито: вхід власника й адмінка працюють лише на комп\'ютері сервера. Це найбезпечніший варіант.';
  let action = el('p', { class: 'note', text: 'Дозволити вхід можна лише на комп\'ютері сервера.' });
  if (security.remote_access) action = el('button', { class: 'danger', type: 'button', text: 'Закрити вхід через інтернет', onclick: change(false) });
  else if (security.local && security.enabled) action = el('button', { type: 'button', text: 'Дозволити вхід через інтернет', onclick: change(true) });
  else if (security.local) action = el('p', { class: 'note', text: 'Щоб дозволити вхід через інтернет, спершу ввімкніть двофакторний вхід.' });
  return card('Вхід власника через інтернет', el('p', { text: state }),
    el('p', { class: 'note', text: 'Радимо лишити закритим: тоді панель відкривається лише за адресою localhost на комп\'ютері сервера, і її не знайде жоден бот з інтернету. Відкривайте, тільки якщо справді керуєте каналом з іншого місця.' }),
    action);
}

/** Names and places of the secrets in the planned review (Етап 9б). */
const KEY_REVIEW = {
  password: ['Пароль власника', 'Змінюється в картці «Пароль власника» вище, на комп\'ютері сервера.'],
  stream_key: ['Ключ трансляції для OBS', '«Трансляція» → «Створити новий ключ», потім вставте новий ключ в OBS.'],
  restream_twitch: ['Ключ етеру Twitch для пересилання', 'Скиньте ключ на Twitch і візьміть новий у «Трансляція» → пересилання.'],
  restream_youtube: ['Ключ етеру YouTube для пересилання', 'Створіть новий ключ у YouTube Studio й вставте його в «Трансляція» → пересилання.'],
};

/** The planned review of passwords and keys: when each last changed and which are due. */
async function keyReviewCard() {
  const state = await api('/api/v1/admin/security/keys');
  const rows = state.keys.map((key) => {
    const [name, where] = KEY_REVIEW[key.kind] || [key.kind, ''];
    const when = key.changed ? `змінено ${formatTime(key.since)}` : `не змінювався з налаштування сайту ${formatTime(key.since)}`;
    return el('li', {}, el('strong', { text: name }), `: ${when}. `,
      key.due ? el('span', { class: 'err', text: `Минуло ${key.days} дн., радимо замінити. ${where}` })
        : el('span', { class: 'note', text: `Нагадування вгорі панелі з'явиться через ${key.review_days - key.days} дн.` }));
  });
  const due = state.keys.filter((key) => key.due).length;
  return card('Перегляд паролів і ключів',
    el('p', { text: due ? `Час замінити: ${due}. Заміна закриває доступ тому, хто міг підгледіти старий пароль чи ключ.` : 'Усе свіже: нічого міняти не треба.' }),
    el('ul', {}, ...rows),
    el('p', { class: 'note', text: 'Дати сайт бере з журналу змін. Самі паролі й ключі тут не показуються.' }));
}

/** Day-to-day work without the owner's powers (Етап 9б): a second account with a role. */
function dailyAccountCard() {
  return card('Щоденна робота без прав власника',
    el('p', { text: 'Для етерів і чату не обов\'язково входити як власник. Увійдіть на сайт іншим акаунтом, наприклад через Twitch чи Google, і дайте йому роль «Редактор» (етер, ігри, емоджі, нагороди, таймаути) або «Модератор» (чат і бани) у розділі ' },
      el('a', { href: '#people', text: '«Люди й ролі»' }), '.'),
    el('p', { class: 'note', text: 'Якщо такий акаунт украдуть, він не змінить пароль, налаштування сайту, ключі чи ролі: це може лише власник. Пароль власника тоді потрібен рідше, і його легше берегти.' }));
}

/** Addresses the owner may sign in from through the public address (Етап 9б). Changes only on the server itself. */
function networksCard() {
  const networks = security.networks || [];
  const state = networks.length
    ? `Вхід через інтернет дозволено лише з цих адрес: ${networks.join(', ')}.`
    : 'Список порожній: увійти через інтернет можна з будь-якої адреси, якщо вхід дозволено.';
  if (!security.local) {
    return card('Дозволені адреси для входу власника', el('p', { text: state }),
      el('p', { class: 'note', text: 'Змінити список можна лише на комп\'ютері сервера.' }));
  }
  const list = el('textarea', { rows: 3, spellcheck: false, value: networks.join('\n'), placeholder: '203.0.113.7\n198.51.100.0/24' });
  const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти список', onclick: async () => {
    const body = { networks: list.value.split('\n').map((line) => line.trim()).filter(Boolean) };
    if (await run(() => api('/api/v1/admin/security/networks', { method: 'PUT', body }), 'Список адрес збережено.')) await refreshSecurity();
  } });
  return card('Дозволені адреси для входу власника', el('p', { text: state }),
    el('p', { class: 'note', text: 'Необов\'язково. Якщо у вас постійна адреса вдома чи на роботі, впишіть її, і з інших адрес панель через інтернет не відкриється навіть з правильним паролем і кодом. На комп\'ютері сервера список не діє. Якщо адреса провайдера зміниться, виправте список тут, на комп\'ютері сервера.' }),
    field('Адреси чи мережі, по одній у рядку', list, 'Наприклад, 203.0.113.7 або 203.0.113.0/24. Порожньо — будь-яка адреса.'),
    save);
}

/** The owner's open sessions and recent sign-ins (Етап 9б): a stolen session can be ended from here. */
async function sessionsCard() {
  const state = await api('/api/v1/admin/security/sessions');
  const places = { local: 'на комп\'ютері сервера', internet: 'через інтернет' };
  const rows = state.sessions.map((session) => el('div', { class: 'row' },
    el('span', { class: 'grow', text: `Відкрито ${formatTime(session.created_at)}, чинний до ${formatTime(session.expires_at)}` }),
    session.current ? el('span', { class: 'pill', text: 'Цей браузер' })
      : el('button', { class: 'danger', type: 'button', text: 'Завершити', onclick: async () => {
        if (await run(() => api(`/api/v1/admin/security/sessions/${encodeURIComponent(session.id)}`, { method: 'DELETE' }), 'Сеанс завершено: той браузер має ввійти знову.')) show('security');
      } })));
  const logins = state.logins.map((login) => el('li', { text: `${formatTime(login.at)}, ${places[login.place] || login.place}` }));
  return card('Сеанси й входи власника',
    el('p', { text: 'Кожен браузер, де ви ввійшли як власник, має свій сеанс. Не впізнаєте сеанс — завершіть його й змініть пароль на комп\'ютері сервера.' }),
    rows.length ? el('div', { class: 'stack' }, ...rows) : el('p', { class: 'note', text: 'Відкритих сеансів немає.' }),
    el('h3', { text: 'Останні входи з паролем' }),
    logins.length ? el('ul', {}, ...logins) : el('p', { class: 'note', text: 'Входів із паролем ще не було.' }),
    el('p', { class: 'note', text: 'Сайт записує лише час і те, звідки вхід: з комп\'ютера сервера чи через інтернет. IP-адрес він не зберігає.' }));
}

/** Names of refused countries as the card shows them (В-662, В-668). */
const COUNTRY_NAMES = { RU: 'московія', IR: 'Іран' };
const ALLOWLIST_URL = '/api/v1/admin/country-allowlist';
/** A copy older than this has missed a monthly update. */
const OLD_DATABASE_MS = 40 * 24 * 60 * 60 * 1000;

/** How the site's copy of the country database stands, with what to do when it is missing or old (В-659). */
function databaseState(database) {
  if (!database.updated_at) {
    return el('p', { class: 'err', text: database.error
      ? `Базу країн DB-IP не вдалося завантажити (${database.error}), тож відмова за країною зараз не діє. Перевірте, чи має комп'ютер сервера доступ до інтернету; сайт спробує знову за 6 годин або після перезапуску.`
      : 'Базу країн DB-IP ще не завантажено: сайт робить це за хвилину після запуску. Якщо вона не з\'явилася за кілька хвилин, перевірте доступ сервера до інтернету й перезапустіть сайт.' });
  }
  const when = `База країн DB-IP оновлена ${formatTime(database.updated_at)}. Наборів адрес для відмови: ${database.kept}.`;
  if (Date.now() - database.updated_at > OLD_DATABASE_MS) {
    return el('p', { class: 'err', text: `${when} Вона застаріла: сайт оновлює її щомісяця${database.error ? `, але останній раз не вдалося (${database.error})` : ''}. Перевірте доступ сервера до інтернету; сайт спробує знову за 6 годин або після перезапуску.` });
  }
  return el('p', { class: 'good', text: when });
}

/** «Дозволені» for the country refusal (В-664): codes from the refusal page that the owner let in. */
async function allowlistCard() {
  const state = await api(ALLOWLIST_URL);
  const countries = state.blocked.map((code) => COUNTRY_NAMES[code.toUpperCase()] || code).join(', ');
  const code = input('', { placeholder: '7K3M-Q9XA-2PRD', spellcheck: false, autocomplete: 'off' });
  const note = input('', { maxLength: 200 });
  const add = el('button', { type: 'button', text: 'Додати', onclick: async () => {
    if (await run(() => api(ALLOWLIST_URL, { method: 'POST', body: { code: code.value, note: note.value } }), 'Код додано: з цього браузера сайт тепер відкривається.')) show('security');
  } });
  const rows = state.codes.map((entry) => el('div', { class: 'row' },
    el('span', { class: 'code', text: entry.code }),
    el('span', { text: entry.note || '' }),
    el('small', { class: 'note', text: formatTime(entry.added_at) }),
    el('button', { type: 'button', text: 'Прибрати', onclick: async () => {
      if (await run(() => api(`${ALLOWLIST_URL}/${encodeURIComponent(entry.code)}`, { method: 'DELETE' }), 'Код прибрано.')) show('security');
    } })));
  return card('Дозволені: відмова за країною',
    el('p', { text: `Хто зараз у цих країнах, не відкриває сайт: ${countries}. Країну сайт визначає за IP-адресою у власній копії бази DB-IP і нічого про відвідувачів не зберігає.` }),
    databaseState(state.database),
    el('p', { text: 'Унизу сторінки відмови є код. Людина, якій ви довіряєте (наприклад, з окупованих територій), може надіслати його вам будь-яким месенджером. Додайте код сюди, і сайт пускатиме її браузер попри країну. Відмова браузерам із московським інтерфейсом діє й для дозволених.' }),
    el('p', { class: 'note', text: 'Код зберігається в cookie браузера: в іншому браузері чи після очищення cookie у людини буде новий код.' }),
    rows.length ? el('div', { class: 'stack' }, ...rows) : el('p', { class: 'note', text: 'Список порожній.' }),
    field('Код зі сторінки відмови', code, '12 знаків; великі чи малі літери, дефіси й пробіли не мають значення.'),
    field('Примітка', note, 'Необов\'язково: хто це. Бачите лише ви й адміністратори.'),
    add);
}

async function securityPanel() {
  const cards = [securityIntro(), security.enabled ? enabledCard() : enrollCard(), passwordCard(), remoteAccessCard()];
  if (security.remote_access || security.local) cards.push(networksCard());
  if (!security.must_enroll) cards.push(await sessionsCard(), await keyReviewCard(), dailyAccountCard(), card(null, githubCard()), await allowlistCard());
  return cards;
}

function showReminder() {
  const box = $('#reminder');
  const keys = security.keys_due ? `Час замінити паролі чи ключі (${security.keys_due}): див. «Безпека» → «Перегляд паролів і ключів».` : '';
  box.textContent = [reminderText(security.github), keys].filter(Boolean).join(' ');
  box.hidden = !box.textContent;
}

async function refreshSecurity() {
  security = await api('/api/v1/admin/security');
  showReminder();
  await show('security');
}

/** How many qualities the server makes at most (the relay's server layers). */
const MAX_SERVER_QUALITIES = 4;
/** Plain explanations of FFmpeg's usual failures (`FailureCause` in `transcode.rs`). */
const FAILURE_CAUSES = {
  too_many_sessions: 'Відеокарта не дозволяє стільки кодувань одночасно. Кожна якість сервера — окреме кодування; драйвери GeForce дозволяють обмежену кількість на комп\'ютер (драйвер 580 — 8, драйвер 620 — 12, старіші — 3 або 5), і кодування OBS на цьому ж комп\'ютері теж рахуються. Зніміть одну-дві галочки вище або оновіть драйвер NVIDIA.',
  old_driver: 'Драйвер відеокарти застарий для цього FFmpeg. Оновіть драйвер NVIDIA або виберіть кодувальник «Процесор (libx264)».',
  no_device: 'Сервер не бачить відеокарти для цього кодувальника: немає драйвера або доступу до неї. Виберіть «Самостійно (спершу відеокарта)» чи «Процесор (libx264)» або перевірте, що драйвер відеокарти встановлено.',
};

/** Commands that raise the system's limit of network buffers to what the relay asks for. */
const BUFFER_COMMANDS = [
  'printf \'net.core.rmem_max=16777216\\nnet.core.wmem_max=16777216\\n\' | sudo tee /etc/sysctl.d/90-syrnykcast.conf',
  'sudo sysctl --system',
];

/**
 * Whether the system's network buffer takes the broadcast's bitrate (В-493, В-494): a small
 * one drops packets of 4K and 8K keyframes, and viewers see a broken picture.
 */
function networkNote(network) {
  const size = (bytes) => (bytes >= 1048576 ? `${Math.round(bytes / 1048576)} МБ` : `${Math.round(bytes / 1024)} КБ`);
  const mbps = (kbps) => `${Math.round(kbps / 1000)} Мбіт/с`;
  const commands = () => el('div', { class: 'stack' },
    el('p', { class: 'note', text: 'Команди для комп\'ютера, де працює сервер (для Docker — для самого комп\'ютера, не контейнера). Потім перезапустіть SyrnykCast.' }),
    ...BUFFER_COMMANDS.map(commandRow));
  if (network.strongest_kbps && network.needed > network.receive) {
    return el('div', { class: 'stack' },
      el('p', { class: 'err', text: `Мережевий буфер системи (${size(network.receive)}) замалий для етеру ${mbps(network.strongest_kbps)}: потрібно щонайменше ${size(network.needed)}. Пакети губляться, і в глядачів сиплеться картинка. Збільште межу системи до 16 МБ.` }),
      commands());
  }
  const text = `Мережевий буфер системи: ${size(network.receive)}, вистачить для етерів до ${mbps(network.fits_kbps)}.`;
  if (network.receive >= network.wanted) return el('p', { class: 'note', text });
  return el('details', {}, el('summary', { text: `${text} Як збільшити для 4K і 8K` }), commands());
}

/** «Вручну» (В-757): what the server does for the qualities, and how to check or change it by hand. */
function processingManual(view, encoderNames) {
  const { settings } = view;
  const layers = (settings.layers || []).map((layer) => `${layer.height}p${layer.kbps ? ` ${layer.kbps} кбіт/с` : ''}`).join(', ');
  const encoder = settings.encoder || 'auto';
  const probes = { h264_nvenc: 'nvidia-smi', h264_vaapi: 'vainfo', h264_vulkan: 'vulkaninfo --summary' };
  return manualPanel({
    did: [
      ['Хто робить якості', settings.server_layers ? 'сервер SyrnykCast' : 'комп\'ютер з OBS'],
      ['Кодувальник', encoderNames[encoder] || encoder],
      ['Кодувальник зараз', view.encoder ? encoderNames[view.encoder] || view.encoder : null],
      ['Якості', settings.server_layers ? layers || 'дві легші за розміром оригіналу' : null],
      ['FFmpeg', view.ffmpeg],
    ],
    commands: [`${view.ffmpeg} -hide_banner -encoders`, ...(probes[encoder] ? [probes[encoder]] : [])],
    services: settings.server_layers ? ['syrnykcast', 'FFmpeg'] : ['syrnykcast'],
    state: view.network ? [['Мережевий буфер системи', `${Math.round(view.network.receive / 1024)} КБ`]] : [],
    change: [
      'Перша команда показує кодувальники, які знає FFmpeg на сервері: у списку мають бути h264_nvenc, h264_qsv, h264_vaapi, h264_vulkan чи libx264. Друга (якщо є) — чи бачить система відеокарту.',
      'Шлях до FFmpeg задається в файлі налаштувань сервера, розділ [media], рядок ffmpeg. Після зміни перезапустіть SyrnykCast.',
      'Без сервера: виберіть вище «Комп\'ютер з OBS», а в OBS 32.1 або новішому на сторінці «Трансляція» — 3 шари симулкасту. Тоді сервер нічого не кодує.',
      'Мережевий буфер для 4K і 8K збільшують цими командами на комп\'ютері, де працює сервер:',
      ...BUFFER_COMMANDS.map(codeLine),
    ],
  });
}

/** Who makes the qualities viewers choose from: the computer with OBS or the server (В-482). */
function processingCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  const encoderNames = { auto: 'Самостійно (спершу відеокарта)', h264_nvenc: 'NVIDIA NVENC', h264_qsv: 'Intel Quick Sync', h264_vaapi: 'VA-API (AMD, Intel)', h264_vulkan: 'Vulkan Video (AMD, NVIDIA, Intel)', libx264: 'Процесор (libx264)' };
  const heights = (layers) => layers.map((layer) => `${layer.height}p`).join(', ');
  // «Скопіювати опис для ШІ» (В-758): the server removes keys and addresses before showing it.
  const report = (view, happened, cause, log) => aiReportButton({
    problem: () => ({
      place: 'Панель автора → Трансляція → Хто робить якості для глядачів',
      doing: `Сервер SyrnykCast робить легші якості з етеру OBS через FFmpeg, кодувальник ${encoderNames[view.settings.encoder] || view.settings.encoder}.`,
      expected: 'Сервер робить вибрані якості, і глядачі можуть їх вибрати.',
      happened,
      checks: [{ level: 'error', title: happened, detail: cause ? `Причина: ${cause}` : '' }],
      log,
    }),
    send: (body) => api('/api/v1/admin/ai-report', { method: 'POST', body }),
  });
  const LIGHTER = 'Щоб комп\'ютер устигав, зніміть зайві галочки вище, виберіть кодувальник відеокарти або закрийте важкі програми на цьому комп\'ютері.';
  /** Wanted qualities the server does not make for now, and why (В-706). */
  const leftOut = (state) => state.left_out?.length ? el('p', { class: 'note warn', text: state.few_sessions
    ? `Зараз без ${heights(state.left_out)}. ${FAILURE_CAUSES.too_many_sessions}`
    : `Зараз без ${heights(state.left_out)}: комп'ютер не встигав робити всі якості, і картинка в глядачів зупинялася б. Сервер спробує знову за 10 хвилин або пізніше. ${LIGHTER}` }) : null;
  const describe = (view) => {
    const state = view.state;
    if (!view.settings.server_layers) return el('p', { class: 'note', text: 'Зараз якості робить OBS, сервер лише роздає їх глядачам.' });
    switch (state.state) {
      case 'running': return el('div', { class: 'stack' }, el('p', { class: 'good', text: `Сервер робить ${state.layers.map((layer) => `${layer.height}p (${layer.kbps} кбіт/с)`).join(', ')} з оригіналу ${state.width}×${state.height}, кодувальник ${encoderNames[view.encoder] || view.encoder}${state.gpu ? '; декодує й зменшує теж відеокарта' : ''}.${state.behind ? ` Не встигав разів: ${state.behind}.` : ''}` }), leftOut(state));
      case 'too_slow': {
        const happened = `Цей комп'ютер не встигає робити навіть найлегшу якість, тому глядачі отримують лише оригінал ${state.height}p. Сервер спробує знову за 10 хвилин або пізніше.`;
        return el('div', { class: 'stack' },
          el('p', { class: 'err', text: happened }),
          el('p', { class: 'note', text: `${LIGHTER} Якості може робити й сам OBS: виберіть «Комп'ютер з OBS».` }),
          report(view, happened, '', ''));
      }
      case 'too_small': return el('p', { class: 'note', text: `Оригінал ${state.height}p уже легкий, легших якостей сервер не робить.` });
      case 'failed': {
        const happened = `${FAILURE_CAUSES[state.cause] || 'FFmpeg зупинився.'} Сервер спробує знову за 20 секунд.`;
        return el('div', { class: 'stack' },
          el('p', { class: 'err', text: happened }),
          el('p', { class: 'note', text: `Слова FFmpeg: ${state.problem}` }),
          report(view, happened, state.cause, state.problem));
      }
      default: return el('p', { class: 'note', text: 'Чекаю на етер. Сервер почне, щойно OBS надішле відео H.264.' });
    }
  };
  const load = () => api('/api/v1/admin/video-processing').then((view) => {
    const mode = el('select', {},
      el('option', { value: 'obs', text: 'Комп\'ютер з OBS (типово)', selected: !view.settings.server_layers }),
      el('option', { value: 'server', text: 'Сервер SyrnykCast', selected: view.settings.server_layers }));
    const encoder = el('select', {}, ...Object.entries(encoderNames).map(([value, text]) => el('option', { value, text, selected: view.settings.encoder === value })));
    const chosen = new Map((view.settings.layers || []).map((layer) => [layer.height, layer.kbps]));
    // One row per height the server can make: a tick and its own bitrate (В-488, В-490).
    const rows = (view.ladder || []).map(({ height, kbps }) => {
      const tick = check(`${height}p`, chosen.has(height));
      const rate = input(chosen.get(height) || '', { type: 'number', min: 100, max: 50000, step: 50, placeholder: `${kbps}`, 'aria-label': `Бітрейт ${height}p, кбіт/с` });
      return { height, tick, rate, node: el('div', { class: 'quality-row' }, tick, rate, el('small', { text: 'кбіт/с' })) };
    });
    const limit = el('p', { class: 'note' });
    // The server makes at most four qualities: the fifth tick waits until one is cleared.
    const keepLimit = () => {
      const ticked = rows.filter((row) => row.tick.box.checked).length;
      for (const row of rows) row.tick.box.disabled = !row.tick.box.checked && ticked >= MAX_SERVER_QUALITIES;
      limit.textContent = ticked
        ? `Вибрано ${ticked} з ${MAX_SERVER_QUALITIES}. Висоти, не нижчі за оригінал, сервер пропускає.`
        : 'Нічого не вибрано: сервер сам зробить дві легші якості за розміром оригіналу.';
    };
    for (const row of rows) row.tick.box.addEventListener('change', keepLimit);
    keepLimit();
    fillBox(box,
      el('p', { class: 'note', text: 'Глядач вибирає якість: 1080p, 720p, 480p… або лише звук. Кожну якість, крім оригіналу, кодує або комп\'ютер з OBS, або сервер.' }),
      el('ul', {},
        el('li', { text: 'Комп\'ютер з OBS: OBS надсилає до трьох якостей одразу (симулкаст), сервер їх лише роздає й нічого не кодує. Підходить для сервера без відеокарти й зі слабким процесором (наприклад, недорогого VPS).' }),
        el('li', { text: 'Сервер SyrnykCast: OBS надсилає одну якість H.264, сервер робить із неї до чотирьох легших (з 1080p, наприклад, 720p, 480p, 360p і 144p). Підходить, коли комп\'ютер з OBS не встигає кодувати кілька якостей, а сервер має відеокарту або сильний процесор. Легші якості відстають від оригіналу на 0,1–0,15 с.' })),
      field('Хто робить якості', mode), field('Кодувальник на сервері', encoder, 'Відеокарта майже не навантажує процесор; libx264 працює будь-де, але вантажить процесор.'),
      el('fieldset', { class: 'alert-section stack' },
        el('legend', { text: 'Які якості робить сервер' }),
        el('p', { class: 'note', text: 'Порожній бітрейт — сервер бере число з поля (сірим). Менше — легше для слабкого інтернету глядачів; навантаження на відеокарту від бітрейту майже не залежить.' }),
        ...rows.map((row) => row.node), limit),
      describe(view),
      view.network ? networkNote(view.network) : null,
      processingManual(view, encoderNames),
      el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: async () => {
        const layers = rows.filter((row) => row.tick.box.checked).map((row) => ({ height: row.height, kbps: Number(row.rate.value) || 0 }));
        if (await run(() => api('/api/v1/admin/video-processing', { method: 'PUT', body: { server_layers: mode.value === 'server', encoder: encoder.value, layers } }), 'Збережено. Нові якості з\'являться з наступним ключовим кадром.')) setTimeout(load, 1500);
      } }),
      el('p', { class: 'note', text: 'У режимі «Сервер» в OBS на сторінці «Трансляція» виберіть 1 шар (без симулкасту) і кодувальник H.264.' }));
  }).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  load();
  return card('Хто робить якості для глядачів', box);
}

function streamPanel() {
  const url = copyRow('Сервер WHIP', data.whip_url);
  const key = copyRow('Bearer Token (ключ трансляції)', data.stream_key, true);
  const targets = { syrnykcast: check('Цей сайт', true), twitch: check('Twitch', true), youtube: check('YouTube', true) };
  const output = el('div', { class: 'stack' });
  const analyse = el('button', { class: 'primary', type: 'button', text: 'Перевірити комп\'ютер', onclick: async () => {
    analyse.disabled = true;
    output.replaceChildren(el('p', { class: 'note', text: 'Перевіряю відеокарту й пробую кодувальники…' }));
    const body = Object.fromEntries(Object.entries(targets).map(([name, node]) => [name, node.box.checked]));
    const result = await run(() => api('/api/v1/admin/hardware', { method: 'POST', body }), '');
    analyse.disabled = false;
    output.replaceChildren(...(result ? hardwareView(result) : []));
  } });
  return [
    card('Підключення OBS', url.node, key.node,
      el('button', { type: 'button', text: 'Створити новий ключ', onclick: async () => {
        if (!confirm('Старий ключ перестане працювати одразу, і етер, який із ним іде, зупиниться. Новий треба вставити в OBS. Продовжити?')) return;
        const result = await run(() => api('/api/v1/admin/stream-key', { method: 'POST' }));
        if (result) { data.stream_key = result.stream_key; key.box.value = result.stream_key; }
      } }),
      el('p', { class: 'note' }, 'Найпростіше: підключіть RustTheater до сайту (', el('a', { href: '#rewards', text: '«Нагороди» → «Програми»' }), '). Він сам впише в OBS сервіс WHIP, сервер і ключ, тож копіювати нічого не треба. Без RustTheater — уручну:'),
      el('ol', {}, ...['OBS → Налаштування → Трансляція → Сервіс: WHIP.', 'Вставте сервер і Bearer Token зверху.',
        'Вивід → Режим: Розширений. Інтервал ключових кадрів: 1 с, B-кадри: 0, профіль baseline або main.',
        'Для кількох якостей у OBS 32.1 або новішому виберіть 3 шари симулкасту на сторінці «Трансляція».'].map((text) => el('li', { text }))),
      obsManual()),
    rtmpIngestCard(),
    card('Підбір налаштувань', el('div', { class: 'row' }, targets.syrnykcast, targets.twitch, targets.youtube), analyse, output),
    processingCard(),
    restreamCard(),
    recordingsCard(),
    sceneCard(),
    alertsCard(),
    chatOverlayCard(),
    emoteWallCard(),
    card('Кілька платформ через obs-multi-rtmp',
      el('p', { class: 'note' }, 'Інший спосіб, ніж пересилання сервером (картка «Етер на Twitch і YouTube» вище): плагін ', el('a', { href: 'https://github.com/sorayuki/obs-multi-rtmp', text: 'obs-multi-rtmp', rel: 'noreferrer' }), ' додає в OBS окремі виходи, і кожен етер OBS завершує окремо.'),
      el('ol', {}, ...['Основним виходом OBS залиште WHIP цього сайту.', 'На панелі «Multiple output» натисніть Add new target.',
        'Twitch: сервер rtmps://live.twitch.tv/app, ключ із панелі автора Twitch.', 'YouTube: сервер rtmps://a.rtmps.youtube.com/live2, ключ із YouTube Studio.',
        'Для другої RTMP-платформи виберіть спільний кодувальник першої, якщо бітрейти однакові.'].map((text) => el('li', { text })))),
  ];
}

/** «Вручну» (В-757) for «Підключення OBS»: where OBS sends the stream and what to check when it does not connect. */
function obsManual() {
  return manualPanel({
    did: [
      ['Сервіс в OBS', 'WHIP'],
      ['Сервер WHIP', data.whip_url],
      ['Ключ трансляції', data.stream_key ? 'збережено, показаний у полі «Bearer Token» вище' : 'ще не створено'],
    ],
    services: ['OBS 30 або новіший', 'syrnykcast'],
    change: [
      'OBS → Налаштування → Трансляція: сервіс WHIP, у поле «Сервер» — ця адреса, у поле «Bearer Token» — ключ трансляції:',
      codeLine(data.whip_url),
      'Адреса береться з файла налаштувань сервера, рядок base_url. Після зміни домену перезапустіть SyrnykCast і вставте нову адресу в OBS.',
      'Після підключення відео й звук ідуть до сервера через WebRTC на UDP-порт з розділу [media] файла налаштувань (рядки udp_bind і announce). Якщо OBS пише, що не вдалося під\'єднатися, хоча сайт відкривається, перевірте, що цей UDP-порт відкритий у фаєрволі й переадресований на роутері.',
      'Якщо OBS каже, що ключ хибний, вставте ключ зверху ще раз. Після «Створити новий ключ» старий перестає працювати одразу.',
    ],
  });
}

/** A pointer to «Сцена для OBS»: one browser source instead of the separate ones below it. */
function sceneCard() {
  return card('Сцена для OBS',
    el('p', { class: 'note', text: 'Чат, цілі, голосування й сповіщення однією адресою, а місця вибираються в панелі. Хто додає її, тому окремі адреси нижче не потрібні.' }),
    copyRow('Адреса для OBS', `${location.origin}/scene`).node,
    obsPageLine('scene', { name: 'Сцена для OBS', address: `${location.origin}/scene`, sound: true, brief: true }),
    el('a', { href: '#scene', text: 'Налаштувати сцену' }));
}

/** A pointer to «Сповіщення», where every alert is set up. */
function alertsCard() {
  return card('Сповіщення на екрані',
    el('p', { class: 'note', text: 'Нові послідовники, підписки, рейди, підтримка й нагороди з усіх платформ: текст, картинка або GIF, звук, анімація для кожного виду.' }),
    copyRow('Адреса для OBS', `${location.origin}/alerts`).node,
    obsPageLine('alerts', { name: 'Сповіщення', address: `${location.origin}/alerts`, sound: true, brief: true }),
    el('a', { href: '#alerts', text: 'Налаштувати сповіщення' }));
}

/** A pointer to «Чат на екрані», the chat of every platform as an OBS source. */
function chatOverlayCard() {
  return card('Чат на екрані',
    el('p', { class: 'note', text: 'Повідомлення з цього сайту, Twitch і YouTube в одному стовпчику поверх етеру, з логотипами й значками платформ.' }),
    copyRow('Адреса для OBS', `${location.origin}/chat-overlay`).node,
    obsPageLine('chat', { name: 'Чат на екрані', address: `${location.origin}/chat-overlay`, brief: true }),
    el('a', { href: '#chat_overlay', text: 'Налаштувати чат на екрані' }));
}

/** The emote wall for OBS: emoji from every chat fly across the screen. Settings live in the address. */
function emoteWallCard() {
  const style = el('select', {}, ...[['mix', 'Усе впереміш'], ['rise', 'Знизу вгору'], ['fall', 'Згори вниз'], ['bounce', 'Відбиваються від країв'], ['zoom', 'З\'являються й зникають']]
    .map(([value, text]) => el('option', { value, text })));
  const size = input(72, { type: 'number', min: 24, max: 256 });
  const max = input(60, { type: 'number', min: 1, max: 300 });
  const events = check('Вибух емоджі на підписки, рейди, подарунки, нових послідовників і нагороди', true);
  const emoji = check('Звичайні емоджі теж, не лише емоджі сайту', true);
  const address = () => {
    const query = new URLSearchParams({ style: style.value, size: size.value, max: max.value });
    if (!events.box.checked) query.set('events', '0');
    if (!emoji.box.checked) query.set('emoji', '0');
    return `${location.origin}/emotes?${query}`;
  };
  const row = copyRow('Адреса для OBS', address());
  const preview = el('a', { href: `${address()}&demo=1`, target: '_blank', rel: 'noopener', text: 'Подивитися з тестовими емоджі' });
  const update = () => { row.box.value = address(); preview.href = `${address()}&demo=1`; };
  for (const control of [style, size, max, events.box, emoji.box]) control.addEventListener('input', update);
  return card('Стіна емоджі', el('p', { class: 'note', text: 'Емоджі з чатів сайту, Twitch і YouTube літають по екрану трансляції.' }),
    el('div', { class: 'grid-2' }, field('Як рухаються', style), field('Розмір, пікселів', size), field('Найбільше на екрані одночасно', max)), events, emoji, row.node, obsPageLine('emotes', { name: 'Стіна емоджі', address: row.box.value , brief: true }), preview,
    el('ol', {}, ...['OBS → Джерела → + → Браузер.', 'Вставте адресу, ширину й висоту як у сцені, наприклад 1920 × 1080.', 'Фон сторінки прозорий, тож стіну видно поверх гри.'].map((text) => el('li', { text }))));
}

function hardwareView({ report, recommendation: plan }) {
  const gpus = report.gpus.map((gpu) => `${gpu.name || gpu.vendor}${gpu.vram_mib ? `, ${gpu.vram_mib} МіБ` : ''}${gpu.driver ? `, драйвер ${gpu.driver}` : ''}`).join('; ') || 'Відеокарту не визначено';
  const encoders = el('div', {}, ...report.encoders.map((encoder) => el('div', { class: 'list-row' },
    el('code', { class: 'grow', text: encoder.name }),
    el('span', { class: `pill ${encoder.works ? 'ok' : 'bad'}`, text: encoder.works ? 'працює' : 'недоступний' }),
    encoder.problem ? el('span', { class: 'note', text: encoder.problem }) : null)));
  const nodes = [el('p', { text: gpus }), encoders];
  // Requirement В-515: whether the server's qualities through NVENC can stay on the card.
  if (report.encoders.some((encoder) => encoder.works && encoder.name === 'h264_nvenc')) {
    nodes.push(el('p', { class: report.gpu_scaling ? 'good' : 'note', text: report.gpu_scaling
      ? 'Відеокарта NVIDIA ще й декодує й зменшує кадри (scale_cuda): якості сервера через NVENC ідуть повністю на ній, процесор майже вільний.'
      : 'Зменшувати кадри відеокартою NVIDIA (scale_cuda) тут не вдалося, тож для якостей сервера через NVENC кадри декодує й зменшує процесор. З драйвером 580 так завжди, з драйвером 620 це працює.' }));
  }
  if (!plan) { nodes.push(el('p', { class: 'err', text: 'Не знайдено робочого кодувальника H.264. Перевірте встановлення FFmpeg і драйверів.' })); return nodes; }
  const rows = plan.platforms.map((item) => el('tr', {}, ...[item.platform, item.protocol, `${item.video_kbps} кбіт/с`, `${item.audio} ${item.audio_kbps}`, `${item.keyframe_seconds} с`, item.b_frames ? 'так' : 'ні', item.layers].map((text) => el('td', { text: String(text) }))));
  const result = el('p', { class: 'note' });
  nodes.push(
    el('h2', { text: `Рекомендація: ${plan.quality.title}, ${plan.encoder}` }),
    el('p', { class: 'note', text: `Сеансів кодування: ${plan.encoder_sessions}. Орієнтовне навантаження кодувальника: ${plan.estimated_load_percent} %.` }),
    el('div', { class: 'scroll-x' }, el('table', {}, el('thead', {}, el('tr', {}, ...['Куди', 'Протокол', 'Відео', 'Аудіо', 'Ключові кадри', 'B-кадри', 'Шари'].map((text) => el('th', { text })))), el('tbody', {}, ...rows))),
    el('ul', {}, ...plan.notes.map((text) => el('li', { text }))),
    el('button', { type: 'button', text: 'Виміряти навантаження', onclick: async () => {
      result.textContent = 'Вимірюю приблизно 6 секунд…';
      const body = { encoder: plan.encoder, width: plan.quality.width, height: plan.quality.height, fps: plan.quality.fps, sessions: plan.encoder_sessions };
      const answer = await run(() => api('/api/v1/admin/hardware/benchmark', { method: 'POST', body }), '');
      const measured = answer?.result;
      result.textContent = measured ? `Найповільніший сеанс: ${measured.slowest_speed.toFixed(2)}x. ${measured.safe ? 'Запасу вистачає.' : 'Замало запасу, виберіть нижчу якість.'}` : 'Вимірювання не вдалося.';
    } }), result, speedsPart(plan.quality));
  return nodes;
}

/** The speed of every working encoder at the advised size, and the best way to encode H.264 here (В-507). */
function speedsPart(quality) {
  const box = el('div', {});
  const format = (value) => value.toLocaleString('uk', { maximumFractionDigits: 1 });
  const button = el('button', { type: 'button', text: 'Виміряти швидкість кожного кодувальника', onclick: async () => {
    button.disabled = true;
    box.replaceChildren(el('p', { class: 'note', text: `Вимірюю кожен кодувальник по черзі: ${quality.width}×${quality.height}, ${quality.fps} кадрів/с. Це триває до хвилини.` }));
    const body = { width: quality.width, height: quality.height, fps: quality.fps };
    const answer = await run(() => api('/api/v1/admin/hardware/speeds', { method: 'POST', body }), '');
    button.disabled = false;
    if (!answer) { box.replaceChildren(); return; }
    const rows = answer.results.map((item) => {
      const failed = item.speed == null;
      const cells = [item.name, item.codec.toUpperCase(), failed ? 'не вдалося' : format(item.fps), failed ? '—' : `${format(item.speed)}×`,
        failed ? '' : item.speed >= answer.margin ? 'встигає' : 'не встигає'];
      return el('tr', {}, ...cells.map((text) => el('td', { text })));
    });
    box.replaceChildren(
      el('div', { class: 'scroll-x' }, el('table', {}, el('thead', {}, el('tr', {}, ...['Кодувальник', 'Кодек', 'Кадрів/с', 'Запас', 'Етер'].map((text) => el('th', { text })))), el('tbody', {}, ...rows))),
      el('p', { class: answer.best ? 'good' : 'err', text: answer.best ? `Найкраще для H.264 тут: ${answer.best}.` : `Жоден кодувальник H.264 не має запасу ${format(answer.margin)}×. Виберіть нижчу якість.` }),
      el('p', { class: 'note', text: `«Встигає» — запас щонайменше ${format(answer.margin)}×: за секунду кодується стільки секунд відео. Пробну картинку малює процесор, тож дуже швидкі кодувальники впираються в її швидкість.` }));
  } });
  return el('div', {}, button, box);
}

/** Taking part in the shared list of SyrnykCast streamers, which apps read from public relays. */
function directoryCard() {
  const settings = data.settings.directory;
  const enabled = check('Показувати мій канал у загальній стрічці SyrnykCast', settings.enabled);
  const relays = el('textarea', { rows: 3, spellcheck: false, value: settings.relays.join('\n') });
  // В-353: the list's filter and search in the apps. The muscovite language is never offered.
  const languages = [['', 'Не вказувати'], ['uk', 'Українська'], ['en', 'English'], ['crh', 'Qırımtatarca'], ['be', 'Беларуская'], ['pl', 'Polski'], ['de', 'Deutsch']];
  const language = el('select', {}, ...languages.map(([code, name]) => el('option', { value: code, text: name, selected: code === (settings.language || '') })));
  const topics = input((settings.topics || []).join(', '), { maxLength: 150, placeholder: 'ігри, speedrun, українізатори' });
  const state = el('div', { class: 'stack' });
  const show = (status) => {
    const lines = (status.relays || []).map((item) => el('div', { class: 'list-row' }, el('span', { class: 'grow', text: item.relay }),
      el('span', { class: `pill ${item.ok ? 'ok' : 'bad'}`, text: item.ok ? 'прийняв' : 'не прийняв' }), item.ok ? null : el('span', { class: 'note', text: item.detail })));
    state.replaceChildren(...[status.note ? el('p', { class: 'note', text: status.note }) : null,
      status.published_at_ms ? el('p', { class: 'note', text: `Востаннє надіслано: ${formatTime(status.published_at_ms)}` }) : null, ...lines].filter(Boolean));
  };
  api('/api/v1/admin/directory').then((answer) => show(answer.status)).catch(() => {});
  return card('Загальна стрічка SyrnykCast',
    el('p', { class: 'note', text: 'Застосунки SyrnykCast показують усіх стримерів, які користуються програмою, і окремо новачків. Сайт сам надсилає підписаний запис про канал на відкриті ретранслятори Nostr, тримати окремий сервер не треба. У записі лише те, що й так видно на сторінці каналу: назва, етер, гра, картинка, кількість глядачів. Запис публічний: його можуть показувати й інші застосунки Nostr для етерів. Поки галочки немає, сайт нічого не надсилає.' }),
    enabled,
    el('div', { class: 'grid-2' }, field('Мова етерів', language, 'За нею глядачі фільтрують загальну стрічку в застосунку.'),
      field('Теми каналу', topics, 'До 5 слів через кому; за ними шукають у застосунку.')),
    field('Ретранслятори', relays, 'Кожен з нового рядка, адреси wss://'),
    el('div', { class: 'row' },
      el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => saveSettings((next) => { next.directory = { enabled: enabled.box.checked, relays: relays.value.split('\n').map((line) => line.trim()).filter(Boolean), language: language.value, topics: topics.value.split(',').map((topic) => topic.trim()).filter(Boolean) }; }) }),
      el('button', { type: 'button', text: 'Надіслати зараз', onclick: async () => { const status = await run(() => api('/api/v1/admin/directory/publish', { method: 'POST' }), ''); if (status) show(status); } })),
    state);
}

/** Browser notifications for followers when a stream starts (requirement В-422). */
function pushCard() {
  const enabled = check('Глядачі, які стежать за каналом, можуть увімкнути сповіщення про початок етеру', true);
  const apps = check('Застосунки SyrnykCast теж отримують сповіщення через UnifiedPush (ntfy, NextPush тощо), без сервісів Google', true);
  const state = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  const show = (answer) => {
    enabled.box.checked = answer.settings.enabled;
    apps.box.checked = answer.settings.apps;
    const report = answer.report;
    state.replaceChildren(...[
      el('p', { text: `Браузерів, які отримають сповіщення: ${answer.browsers}. Застосунків через UnifiedPush: ${answer.apps}.` }),
      report ? el('p', { class: 'note', text: `Востаннє ${formatTime(report.at_ms)}: доставлено ${report.sent}, не вдалося ${report.failed}, забуто відписаних ${report.removed}.` }) : null,
      report?.problem ? el('p', { class: 'err', text: `Що сталося: ${report.problem}.` }) : null,
    ].filter(Boolean));
  };
  const load = () => api('/api/v1/admin/push').then(show).catch((error) => state.replaceChildren(el('p', { class: 'err', text: error.message })));
  load();
  const save = () => run(() => api('/api/v1/admin/push', { method: 'PUT', body: { enabled: enabled.box.checked, apps: apps.box.checked } }));
  enabled.box.addEventListener('change', save);
  apps.box.addEventListener('change', save);
  const test = el('button', { type: 'button', text: 'Надіслати перевірку собі', onclick: async () => {
    if (await run(() => api('/api/v1/admin/push/test', { method: 'POST' }), 'Надіслано. Сповіщення має з\'явитися за кілька секунд.')) load();
  } });
  return card('Сповіщення про етер',
    el('p', { class: 'note', text: 'Коли ви починаєте етер, браузери глядачів показують сповіщення з назвою етеру, навіть якщо сайт закрито. Глядач вмикає їх дзвоником біля «Стежити». Етер, що почався знову протягом пів години (наприклад, після обриву зв\'язку), сповіщення вдруге не надсилає.' }),
    el('p', { class: 'note', text: 'Сповіщення йде через сервіс браузера (Google, Mozilla, Apple чи Microsoft) зашифрованим: сервіс не бачить тексту. Налаштовувати нічого не треба, ключі сайт створює сам.' }),
    enabled, apps, state,
    el('ol', {}, ...['Відкрийте сторінку свого етеру в цьому браузері й натисніть «Стежити».', 'Натисніть дзвоник «Сповіщати» й дозвольте сповіщення.', 'Поверніться сюди й натисніть «Надіслати перевірку собі».'].map((text) => el('li', { text }))),
    test);
}

/** The site's main language (В-743): it sets defaults such as the minute of silence. */
function siteLanguageCard() {
  const SOURCES = {
    owner: 'Вибрано тут.',
    setup: 'Взято з мови браузера, у якому ви встановлювали сайт.',
    system: 'Взято з мови системи, на якій працює сервер.',
  };
  const select = el('select', {}, el('option', { value: 'uk', text: 'Українська' }), el('option', { value: 'en', text: 'English' }));
  const source = el('p', { class: 'note' });
  const show = (value) => { select.value = value.language; source.textContent = SOURCES[value.source] || ''; };
  api('/api/v1/admin/site-language').then(show).catch((error) => { source.textContent = error.message; });
  select.addEventListener('change', () => run(async () => show(await api('/api/v1/admin/site-language', { method: 'PUT', body: { language: select.value } }))));
  return card('Основна мова сайту',
    el('p', { class: 'note', text: 'Від неї залежать типові налаштування. Наприклад, нагадування про хвилину мовчання типово ввімкнене лише на сайтах з українською мовою. Мову сторінок кожен глядач бачить за своїм браузером.' }),
    field('Мова', select), source);
}

/** «Підтримайте оборону України» under the stream: banners, their order and the card's place (В-420, В-741). */
function supportUkraineCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  Promise.all([api('/api/v1/support-banner'), api('/api/v1/admin/support-banner/funds')]).then(([banner, funds]) => {
    const links = banner.links.map((link) => ({ name: '', url: '', note: '', name_en: '', note_en: '', url_en: '', ...link }));
    const enabled = check('Показувати картку під етером', banner.enabled);
    const position = el('select', {}, el('option', { value: 'first', text: 'Першою карткою під етером' }), el('option', { value: 'last', text: 'Після карток каналу' }));
    position.value = banner.position || 'first';
    const title = input(banner.title, { maxLength: 60, placeholder: 'Підтримайте оборону України' });
    const text = el('textarea', { value: banner.text, rows: 2, maxLength: 300, placeholder: 'Порожньо — вбудований текст мовою глядача' });
    const list = el('div', { class: 'stack support-banners' });
    const adders = el('div', { class: 'row support-banner-adders' });
    // Every change is saved at once, so removing or moving a banner is one click.
    const save = () => run(() => api('/api/v1/admin/support-banner', { method: 'PUT', body: {
      enabled: enabled.box.checked, position: position.value, title: title.value, text: text.value, links,
    } }));
    const render = () => {
      list.replaceChildren(...links.map((link, index) => {
        const edit = (key, props) => {
          const box = input(link[key], props);
          box.addEventListener('change', () => { link[key] = box.value; if (link.url) save(); });
          return box;
        };
        const move = (step) => { links.splice(index + step, 0, ...links.splice(index, 1)); render(); save(); };
        return el('div', { class: 'stack support-banner-row' },
          el('div', { class: 'row' }, el('b', { class: 'grow', text: link.name || 'Новий фонд' }),
            el('button', { type: 'button', text: 'Вище', disabled: index === 0, onclick: () => move(-1) }),
            el('button', { type: 'button', text: 'Нижче', disabled: index === links.length - 1, onclick: () => move(1) }),
            el('button', { type: 'button', text: 'Прибрати', onclick: () => { links.splice(index, 1); render(); save(); } })),
          el('div', { class: 'row' }, el('div', { class: 'grow' }, edit('name', { maxLength: 60, placeholder: 'Назва фонду', 'aria-label': 'Назва фонду' })),
            el('div', { class: 'grow' }, edit('url', { type: 'url', maxLength: 300, placeholder: 'https://…', 'aria-label': 'Адреса фонду' }))),
          edit('note', { maxLength: 120, placeholder: 'Рядок під назвою, наприклад назва збору (необов\'язково)', 'aria-label': 'Рядок під назвою' }),
          el('details', {}, el('summary', { text: 'Для англійського інтерфейсу' }),
            el('div', { class: 'stack' }, edit('name_en', { maxLength: 60, placeholder: 'Name', 'aria-label': 'Назва англійською' }),
              edit('note_en', { maxLength: 120, placeholder: 'Line under the name', 'aria-label': 'Рядок під назвою англійською' }),
              edit('url_en', { type: 'url', maxLength: 300, placeholder: 'https://… (порожньо — та сама адреса)', 'aria-label': 'Адреса для англійського інтерфейсу' }))));
      }));
      const full = links.length >= 6;
      const missing = funds.filter((fund) => !links.some((link) => link.url === fund.url));
      adders.replaceChildren(...(full ? [el('p', { class: 'note', text: 'На картці щонайбільше 6 фондів.' })] : [
        ...missing.map((fund) => el('button', { type: 'button', text: `+ ${fund.name}`, onclick: () => { links.push({ ...fund }); render(); save(); } })),
        el('button', { type: 'button', text: '+ Свій фонд', onclick: () => { links.push({ name: '', url: '', note: '', name_en: '', note_en: '', url_en: '' }); render(); } }),
      ]));
    };
    render();
    for (const control of [enabled.box, position, title, text]) control.addEventListener('change', save);
    box.replaceChildren(enabled, field('Де стоїть картка', position), field('Заголовок', title), field('Текст', text),
      el('p', { class: 'note', text: 'Порожні заголовок і текст — вбудовані слова мовою глядача: «Підтримайте оборону України» українською чи англійською.' }),
      el('b', { text: 'Банери фондів' }), list, el('b', { text: 'Додати зі списку' }), adders,
      el('p', { class: 'note', text: 'Лише посилання https://. Зміни зберігаються одразу.' }));
  }).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  const silence = check('О 9:00 за Києвом бот нагадує в чаті про загальнонаціональну хвилину мовчання (лише під час етеру). Типово ввімкнено для сайтів з українською основною мовою.', false);
  api('/api/v1/admin/minute-of-silence').then((value) => { silence.box.checked = value.enabled; }).catch(() => {});
  silence.box.addEventListener('change', () => run(() => api('/api/v1/admin/minute-of-silence', { method: 'PUT', body: { enabled: silence.box.checked } })));
  return card('Підтримайте оборону України', box, el('hr'), silence);
}

/** The streamer's own site under the stream, with sections from its map (В-421). */
function ownSiteCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  const address = input('', { type: 'url', placeholder: 'https://мій-сайт.example.ua', maxLength: 300 });
  const enabled = check('Показувати під етером', false);
  const title = input('', { maxLength: 60 });
  const about = el('textarea', { rows: 2, maxLength: 300 });
  let picture = '';
  const list = el('div', { class: 'stack' });
  let rows = [];
  const addRow = (item = { label: '', url: '' }) => {
    const label = input(item.label, { maxLength: 60, placeholder: 'Назва' });
    const url = input(item.url, { type: 'url', maxLength: 300 });
    const entry = { label, url };
    const row = el('div', { class: 'row' }, el('div', { class: 'grow' }, label), el('div', { class: 'grow' }, url),
      el('button', { type: 'button', text: 'Прибрати', onclick: () => { rows = rows.filter((other) => other !== entry); row.remove(); } }));
    rows.push(entry);
    list.append(row);
  };
  const fill = (site) => {
    address.value = site.url || '';
    enabled.box.checked = Boolean(site.url) && site.enabled !== false;
    title.value = site.title || '';
    about.value = site.description || '';
    picture = site.picture || '';
    rows = [];
    list.replaceChildren();
    (site.links || []).forEach(addRow);
  };
  const discover = el('button', { type: 'button', text: 'Підтягнути з сайту', onclick: async () => {
    const found = await run(() => api('/api/v1/admin/own-site/discover', { method: 'POST', body: { url: address.value } }), 'Прочитано. Перевірте назви посилань і збережіть.');
    if (found) fill(found);
  } });
  const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => run(() => api('/api/v1/admin/own-site', { method: 'PUT', body: {
    enabled: enabled.box.checked, url: address.value, title: title.value, description: about.value, picture,
    links: rows.map((row) => ({ label: row.label.value, url: row.url.value })),
  } })) });
  api('/api/v1/own-site').then((site) => {
    if (site) fill(site);
    box.replaceChildren(field('Адреса вашого сайту', el('div', { class: 'row' }, el('div', { class: 'grow' }, address), discover)), enabled,
      field('Назва', title), field('Опис', about), spellButton(about), el('b', { text: 'Розділи з мапи сайту' }), list,
      el('div', { class: 'row' }, el('button', { type: 'button', text: 'Додати посилання', onclick: () => addRow() }), save),
      el('p', { class: 'note', text: '«Підтягнути» читає назву, картинку для прев\'ю й мапу сайту (sitemap.xml). Картинка зберігається на вашому сервері. Посилання мають вести на той самий сайт.' }));
  }).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  return card('Ваш сайт під етером', box);
}

function sitePanel() {
  const s = data.settings;
  const bot = input(s.bot_name, { maxLength: 32 });
  const slow = input(s.slow_mode_seconds, { type: 'number', min: 0, max: 3600 });
  // 1000 characters is the recommended longest message (В-710); up to 2000 is allowed.
  const longest = input(s.max_message_chars ?? 1000, { type: 'number', min: 200, max: 2000, step: 1 });
  const longWarning = el('p', { class: 'note warn', text: 'Понад 1000 знаків не рекомендовано: таке повідомлення на телефоні займає весь чат.' });
  const warnLong = () => { longWarning.hidden = !(Number(longest.value) > 1000); };
  longest.addEventListener('input', warnLong);
  warnLong();
  const sync = check('Бани з Twitch і YouTube діють і тут', s.sync_platform_bans);
  const censor = check('Бот прибирає заборонені слова просто на Twitch і YouTube', s.censor_platform_chat);
  const mod = check('Бот має права модератора на Twitch', s.twitch_bot_is_moderator);
  const twitchDelay = input(s.relay.twitch_delay_s ?? 3, { type: 'number', min: 0, max: 30, step: 1 });
  const youtubeDelay = input(s.relay.youtube_delay_s ?? 5, { type: 'number', min: 0, max: 30, step: 1 });
  const relay = { to_twitch: check('Пересилати чат у Twitch', s.relay.to_twitch), to_youtube: check('Пересилати чат у YouTube', s.relay.to_youtube), to_syrnykcast: check('Показувати чат платформ на сайті', s.relay.to_syrnykcast), notices: check('Розповідати іншим платформам про підписки, рейди й підтримку', s.relay.notices) };
  const catalogUrl = input(s.game_catalog_url, { type: 'url', inputMode: 'url', placeholder: 'https://' });
  const catalogName = input(s.game_catalog_name, { maxLength: 60 });
  return [channelCard(), watchersCard(s), reconnectCard(s), linkCard(s), embedCard(s), freeSiteCard(), siteLanguageCard(), spellingCard(), supportUkraineCard(), ownSiteCard(), latestCard(),
    directoryCard(), pushCard(), versionCard(),
    card('Каталог ігор', field('Адреса каталогу', catalogUrl, 'Сторінки ігор і попередження беруться з цього сайту. На ваш сервер каталог не завантажується. Порожнє поле вимикає його.'), field('Назва джерела', catalogName),
      el('button', { type: 'button', text: 'Зберегти каталог', onclick: () => saveSettings((next) => Object.assign(next, { game_catalog_url: catalogUrl.value, game_catalog_name: catalogName.value })) })),
    card('Чат', field('Ім\'я бота', bot), field('Повільний режим, секунд', slow, '0 вимикає режим'), field('Найдовше повідомлення, знаків', longest, 'Від 200 до 2000, рекомендовано й типово 1000. Довшого повідомлення сайт не прийме, а глядач бачить під полем вводу, скільки знаків лишилося. Кожне повідомлення видно в чаті повністю. Важкі символи сайт прибирає за будь-якої межі: понад два діакритичні знаки на літеру й керівні символи напрямку тексту.'), longWarning, sync, censor, mod, relay.to_twitch, relay.to_youtube, relay.to_syrnykcast, relay.notices,
      field('Затримка чату для Twitch, секунд', twitchDelay, 'Глядачі сайту бачать етер майже одразу, а на Twitch він приходить на 2–4 с пізніше. Повідомлення з сайту й YouTube чекають стільки секунд, щоб не випередити картинку на Twitch і не зіпсувати несподіванку. Відповіді бота не чекають. 0 — без затримки, найбільше 30.'),
      field('Затримка чату для YouTube, секунд', youtubeDelay, 'На YouTube етер запізнюється на 2–5 с у режимі наднизької затримки й на 5–15 с у звичайному (YouTube Studio → налаштування трансляції → «Затримка»).'),
      el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => saveSettings((next) => Object.assign(next, {
        bot_name: bot.value, slow_mode_seconds: Number(slow.value) || 0, max_message_chars: Number(longest.value) || 1000,
        sync_platform_bans: sync.box.checked, censor_platform_chat: censor.box.checked, twitch_bot_is_moderator: mod.box.checked,
        relay: { to_twitch: relay.to_twitch.box.checked, to_youtube: relay.to_youtube.box.checked, to_syrnykcast: relay.to_syrnykcast.box.checked, notices: relay.notices.box.checked, twitch_delay_s: Number(twitchDelay.value) || 0, youtube_delay_s: Number(youtubeDelay.value) || 0 },
      })) })),
    chatKeepingCard(s), chatShieldCard(s, saveSettings), followThanksCard(s, saveSettings),
    card('Правила чату', el('p', { class: 'note', text: 'Правила й спосіб, яким глядач потрапляє в чат (правила, кожен пункт правил, анкета чи тест), тепер у розділі «Допуск у чат».' }),
      el('button', { type: 'button', text: 'Відкрити «Допуск у чат»', onclick: () => { location.hash = 'admission'; } }))];
}

/** Whether only signed-in people see the stream here (owner's decision of 25 December 2026). */
function watchersCard(s) {
  const only = check('Етер бачать лише ті, хто ввійшов на сайт', s.members_only_stream);
  return card('Хто бачить етер',
    el('p', { class: 'note', text: 'Сервер не віддасть без входу ні відео, ні запасний шлях, ні перемотування, ні записи, ні кліпи. Сторінка й чат лишаються відкритими, а гість бачить напис, що треба ввійти.' }),
    el('p', { class: 'note warn', text: 'Якщо етер іде ще й на Twitch чи YouTube, там його й далі бачать усі.' }),
    only,
    el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => saveSettings((next) => Object.assign(next, { members_only_stream: only.box.checked })) }));
}

/** How long a broadcast waits for OBS after its connection broke. */
function reconnectCard(s) {
  const wait = input(s.reconnect_minutes ?? 2, { type: 'number', min: 0, max: 15, step: 1 });
  return card('Коли зв\'язок з OBS обривається',
    field('Чекати на повернення OBS, хвилин', wait, 'OBS підключається знову сам. Поки сайт чекає, це той самий етер: Discord не отримує другого сповіщення, статистика не ділиться на кілька етерів, а межі нагород «на етер» не починаються спочатку. Глядачі бачать, що зв\'язок обірвався. Коли ви натискаєте в OBS «Зупинити трансляцію», етер завершується одразу. 0 — не чекати, найбільше 15.'),
    el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => saveSettings((next) => Object.assign(next, { reconnect_minutes: Math.min(15, Math.max(0, Math.round(Number(wait.value) || 0))) })) }));
}

/** The card messengers show under a link to the site. */
function linkCard(s) {
  const frame = check('Під час етеру показувати в ній кадр етеру', s.live_frame !== false);
  frame.box.addEventListener('change', () => saveSettings((next) => { next.live_frame = frame.box.checked; }));
  return card('Картка посилання на сайт',
    el('p', { class: 'note', text: 'Коли хтось надсилає посилання на ваш сайт у Fluxer, Discord чи Telegram, під ним з\'являється картка: назва каналу, а під час етеру його назва й гра. Картинка в ній — банер каналу, а якщо його немає, аватарка.' }),
    frame,
    el('p', { class: 'note', text: 'Кадр оновлюється щонайбільше раз на хвилину й видно його всім. У «Режимі фільму» та коли етер лише для тих, хто ввійшов, кадру немає.' }));
}

/** The player on other sites: the owner names them, and the browser refuses every other one. */
function embedCard(s) {
  const sites = el('textarea', { rows: 3, spellcheck: false, placeholder: 'https://example.ua' });
  const title = s.site_name.replace(/[&"<>]/g, (sign) => `&#${sign.charCodeAt(0)};`);
  const code = copyRow('Код для вставлення в HTML сторінки', `<iframe src="${location.origin}/embed" width="640" height="360" title="${title}" allow="autoplay; fullscreen" allowfullscreen></iframe>`);
  const show = (saved) => { sites.value = saved.join('\n'); code.node.hidden = !saved.length; };
  show(s.embed_sites || []);
  return card('Програвач на інших сайтах',
    el('p', { class: 'note', text: 'Покажіть свій етер на власному сайті, у блозі чи на сторінці спільноти. Там буде лише програвач: картинка, звук і посилання сюди. Чат, вхід і панель у чужих рамках не відкриваються.' }),
    field('Адреси сайтів, кожна з нового рядка', sites, 'Повна адреса з https://, наприклад https://example.ua. Знак * дозволяє всі сайти. Порожнє поле вимикає сторінку програвача.'),
    code.node,
    el('p', { class: 'note', text: 'Якщо етер бачать лише ті, хто ввійшов, у чужій рамці він не гратиме: браузер не передає туди вхід.' }),
    el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: async () => {
      const typed = sites.value.split('\n').map((line) => line.trim()).filter(Boolean);
      const wrong = typed.find((line) => line !== '*' && !/^https:\/\/[^\s/]+/.test(line));
      if (wrong) { flash(`Не схоже на адресу сайту: ${wrong}. Вона має починатися з https://`, true); return; }
      await saveSettings((next) => { next.embed_sites = typed; });
      show(data.settings.embed_sites);
    } }));
}

/** How many days the chat is kept (owner's decision of 25 December 2026). */
function chatKeepingCard(s) {
  const chosen = s.chat_keep_days;
  const periods = [[1, '1 день'], [7, '7 днів'], [30, '30 днів'], [90, '90 днів'], [365, 'Рік'], [0, 'Назавжди']];
  const known = periods.some(([days]) => days === chosen);
  const keep = el('select', {},
    ...(chosen == null ? [el('option', { value: '', text: 'Не вибрано', selected: true, disabled: true })] : []),
    ...(chosen != null && !known ? [el('option', { value: String(chosen), text: `${chosen} дн.`, selected: true })] : []),
    ...periods.map(([days, text]) => el('option', { value: String(days), text, selected: days === chosen })));
  return card('Скільки зберігати чат',
    ...(chosen == null ? [el('p', { class: 'note warn', text: 'Поки ви не виберете строк, сайт зберігає весь чат, як і раніше. Після вибору старіші повідомлення зникнуть назавжди протягом години.' })] : []),
    field('Зберігати повідомлення', keep, 'Новий сайт зберігає чат один день. Старіші повідомлення сервер видаляє щогодини, а для статистики й рейтингів лишає тільки кількість повідомлень кожної людини за день. Фолови, підписки, подарунки й рейди лишаються подіями, але без слів, які людина до них написала.'),
    el('button', { class: 'primary', type: 'button', text: 'Зберегти строк', onclick: () => {
      if (keep.value === '') return;
      saveSettings((next) => Object.assign(next, { chat_keep_days: Number(keep.value) }));
    } }));
}

/** One switch for a site with nothing to pay for (requirement В-588). */
function freeSiteCard() {
  const free = check('Сайт повністю безплатний', data.settings.free_site);
  return card('Платні можливості',
    el('p', { class: 'note', text: 'Безплатний сайт не має підписок, валюти каналу й кнопок оплати. Усе, що давала підписка або що коштувало валюту, стає безплатним для всіх: наліпки й пакунки, стиль і плашка імені, замовлення відео, фільми в «Кінозалі». Кожну з цих можливостей можна вимкнути окремо в її розділі.' }),
    el('p', { class: 'note', text: 'Донати на Donatello лишаються звичайними донатами зі сповіщеннями, але гаманців не поповнюють. Ваші ціни, рівні підписки й гаманці глядачів зберігаються: вимкніть перемикач, і все повернеться, як було.' }),
    free,
    el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => saveSettings((next) => Object.assign(next, { free_site: free.box.checked })) }));
}

function toLocalInput(ms) {
  if (!ms) return '';
  const date = new Date(ms);
  return new Date(ms - date.getTimezoneOffset() * 60000).toISOString().slice(0, 16);
}

function channelCard() {
  const s = data.settings;
  const when = input(toLocalInput(s.next_stream_at_ms), { type: 'datetime-local' });
  const note = input(s.next_stream_note, { maxLength: 280 });
  const links = el('textarea', { rows: 5, spellcheck: false, value: s.social_links.map((link) => `${link.title} | ${link.url}`).join('\n') });
  return card('Анонс і соцмережі', field('Час наступного етеру', when, 'Глядач може додати його в календар. Хто підпишеться на адресу /schedule.ics у календарі телефона, бачитиме й наступні анонси.'), field('Текст анонсу', note), spellButton(note),
    field('Посилання', links, 'Кожне з нового рядка: Назва | https://адреса'),
    el('p', { class: 'note', text: 'Це бачать глядачі на офлайн-сторінці, коли сервер вимкнено.' }),
    el('div', { class: 'row' },
      el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => saveSettings((next) => Object.assign(next, {
        next_stream_at_ms: when.value ? new Date(when.value).getTime() : null, next_stream_note: note.value,
        social_links: links.value.split('\n').map((line) => line.split('|').map((part) => part.trim())).filter(([, url]) => url).map(([title, url]) => ({ title, url })),
      })) }),
      el('a', { href: '/api/v1/admin/offline-export', text: 'Завантажити сторінку для статичного хостингу' })));
}

async function upload(path, file, mode, force = false) {
  const response = await fetch(`${path}?mode=${mode}${force ? '&force=true' : ''}`, { method: 'POST', credentials: 'same-origin', body: file });
  const result = await response.json().catch(() => ({}));
  // The nudity filter refused the picture; only the channel's owner may add it after looking.
  if (!response.ok && result.nudity && !force && confirm(`${result.error}\n\nЯкщо фільтр помилився, власник каналу може все одно додати цю картинку. Додати?`)) return upload(path, file, mode, true);
  if (!response.ok) throw new Error(result.error || 'Не вдалося завантажити файл.');
  return result;
}

const fileInput = () => el('input', { type: 'file', accept: 'image/png,image/jpeg,image/gif,image/webp' });
function modeSelect() {
  return el('select', { 'aria-label': 'Стиснення файлу' }, el('option', { value: 'auto', text: 'Стиснути автоматично (FFmpeg)' }), el('option', { value: 'manual', text: 'Мій файл уже оптимізовано' }));
}

function imageCard(title, kind, hint, current) {
  const file = fileInput();
  const mode = modeSelect();
  const picture = el('img', { class: `channel-picture ${kind}`, alt: '', hidden: !current, src: current ? `/avatars/${current}` : '' });
  return card(title, el('p', { class: 'note', text: hint }), picture, field('Файл', file), field('Обробка', mode),
    el('button', { class: 'primary', type: 'button', text: 'Завантажити', onclick: async () => {
      if (!file.files[0]) { flash('Виберіть файл.', true); return; }
      const result = await run(() => upload(`/api/v1/admin/channel-image/${kind}`, file.files[0], mode.value), 'Зображення оновлено.');
      if (!result) return;
      data = await api('/api/v1/admin/overview');
      picture.src = `/avatars/${result.hash}`;
      picture.hidden = false;
    } }));
}

/**
 * Buttons over a panel's text (В-572): bold and a link for the selected words, a larger or smaller
 * line for the lines the selection touches. The marks are plain characters the page reads back.
 */
function textMarks(text) {
  const address = input('', { type: 'url', placeholder: 'https://', 'aria-label': 'Адреса посилання' });
  const apply = (mark, url = '') => {
    const next = wrapSelection(text.value, text.selectionStart, text.selectionEnd, mark, url);
    if (next.text.length > text.maxLength) { flash('Текст панелі — до 4000 знаків.', true); return; }
    text.value = next.text;
    text.focus();
    text.setSelectionRange(next.start, next.end);
    sync();
  };
  const bold = el('button', { type: 'button', text: 'Жирний', onclick: () => apply('bold') });
  const link = el('button', { type: 'button', text: 'Посилання', onclick: () => { linkRow.hidden = false; address.focus(); } });
  const add = el('button', { type: 'button', text: 'Додати посилання', onclick: () => {
    if (!/^https?:\/\/\S+$/.test(address.value.trim())) { flash('Вставте адресу, що починається з https://', true); return; }
    apply('link', address.value.trim());
    address.value = '';
    linkRow.hidden = true;
  } });
  const linkRow = el('div', { class: 'row', hidden: true }, address, add);
  // The channel's own emoji, put at the cursor by name, as in the chat.
  const emojiRow = el('div', { class: 'row panel-emoji-row', hidden: true });
  const emoji = el('button', { type: 'button', text: 'Емоджі', 'aria-expanded': 'false', onclick: async () => {
    emojiRow.hidden = !emojiRow.hidden;
    emoji.setAttribute('aria-expanded', String(!emojiRow.hidden));
    if (emojiRow.hidden || emojiRow.childElementCount) return;
    const { emotes = [] } = await api('/api/v1/emotes').catch(() => ({}));
    emojiRow.replaceChildren(...(emotes.length ? emotes.map((emote) => el('button', { type: 'button', class: 'icon-button', title: emote.name, 'aria-label': emote.name, onclick: () => {
      const next = insertText(text.value, text.selectionStart, text.selectionEnd, `:${emote.name}: `);
      if (next.text.length > text.maxLength) { flash('Текст панелі — до 4000 знаків.', true); return; }
      text.value = next.text;
      text.focus();
      text.setSelectionRange(next.start, next.end);
    } }, el('img', { src: `/avatars/${emote.hash}`, alt: '', height: 24 }))) : [el('span', { class: 'note', text: 'Емоджі каналу ще немає: додайте їх у розділі «Емоджі».' })]));
  } });
  const bar = el('div', { class: 'row text-marks', role: 'toolbar', 'aria-label': 'Оформлення тексту' }, bold, link, emoji,
    el('button', { type: 'button', text: 'Більший рядок', onclick: () => apply('big') }),
    el('button', { type: 'button', text: 'Менший рядок', onclick: () => apply('small') }));
  // Bold and a link need selected words; the line sizes act on the line with the cursor too.
  const sync = () => {
    const chosen = text.selectionEnd > text.selectionStart;
    bold.disabled = !chosen;
    link.disabled = !chosen;
    if (!chosen && document.activeElement !== address) linkRow.hidden = true;
  };
  for (const name of ['select', 'keyup', 'mouseup', 'input', 'focus']) text.addEventListener(name, sync);
  sync();
  return el('div', { class: 'stack-tight' }, bar, linkRow, emojiRow);
}

function panelEditor(panel, remove, move) {
  const title = input(panel.title, { maxLength: 80 });
  const text = el('textarea', { value: panel.text, maxLength: 4000, rows: 5 });
  const url = input(panel.link_url, { type: 'url', placeholder: 'https://' });
  const caption = input(panel.link_title, { maxLength: 60 });
  // The panel's picture (В-572): uploaded now, kept with the panel when the panels are saved.
  let image = panel.image || null;
  const picture = el('img', { class: 'panel-picture-preview', alt: '', hidden: !image, src: image ? `/avatars/${image}` : '' });
  const pictureFile = fileInput();
  const pictureMode = modeSelect();
  const alt = input(panel.image_alt || '', { maxLength: 160 });
  const dropPicture = el('button', { type: 'button', text: 'Прибрати картинку', hidden: !image, onclick: () => { image = null; picture.hidden = true; dropPicture.hidden = true; } });
  const pictureBox = el('div', { class: 'stack-tight' }, picture,
    el('div', { class: 'grid-2' }, field('Картинка', pictureFile, 'Ширина до 960 пікселів; посилання панелі відкривається й з картинки.'), field('Обробка', pictureMode)),
    field('Що на картинці', alt, 'Для тих, хто слухає сторінку читачем екрана.'),
    el('div', { class: 'row' }, el('button', { type: 'button', text: 'Завантажити картинку', onclick: async () => {
      if (!pictureFile.files[0]) { flash('Виберіть файл.', true); return; }
      const result = await run(() => upload('/api/v1/admin/channel-image/panel', pictureFile.files[0], pictureMode.value), 'Картинку завантажено. Натисніть «Зберегти панелі».');
      if (!result) return;
      image = result.hash;
      picture.src = `/avatars/${image}`;
      picture.hidden = false;
      dropPicture.hidden = false;
    } }), dropPicture));
  // Where the panel stands among the others and how wide it is (В-575).
  const wide = check('На всю ширину', Boolean(panel.wide));
  const order = el('div', { class: 'row' }, wide,
    el('button', { type: 'button', text: 'Вище', 'aria-label': 'Перемістити панель вище', onclick: () => move(-1) }),
    el('button', { type: 'button', text: 'Нижче', 'aria-label': 'Перемістити панель нижче', onclick: () => move(1) }));
  const node = card('', field('Заголовок', title), pictureBox, textMarks(text), field('Текст', text, 'Виділіть слова й натисніть «Жирний» чи «Посилання»; «Більший рядок» і «Менший рядок» змінюють рядок із курсором.'), spellButton(text), el('div', { class: 'grid-2' }, field('Посилання', url), field('Підпис посилання', caption)),
    order, el('button', { class: 'danger', type: 'button', text: 'Прибрати панель', onclick: remove }));
  node.read = () => ({ id: panel.id || '', title: title.value, text: text.value, link_url: url.value, link_title: caption.value, wide: wide.box.checked, image, image_alt: alt.value });
  return node;
}

function channelPanel() {
  let editors = [];
  const box = el('div', {});
  const draw = () => box.replaceChildren(...editors);
  const add = (panel) => {
    const node = panelEditor(panel, () => { editors = editors.filter((item) => item !== node); draw(); }, (step) => {
      const from = editors.indexOf(node);
      const to = from + step;
      if (to < 0 || to >= editors.length) return;
      [editors[from], editors[to]] = [editors[to], editors[from]];
      draw();
    });
    editors.push(node);
  };
  data.settings.panels.forEach(add);
  draw();
  const name = input(data.settings.site_name, { maxLength: 60 });
  const tagline = input(data.settings.tagline, { maxLength: 160 });
  const names = card('Назва каналу', field('Назва', name, 'Її видно у верхньому рядку сайту й на вкладці браузера.'), field('Короткий опис', tagline), spellButton(tagline),
    el('button', { class: 'primary', type: 'button', text: 'Зберегти назву', onclick: () => saveSettings((next) => Object.assign(next, { site_name: name.value, tagline: tagline.value })) }));
  return [names, channelGoalsCard(), imageCard('Аватарка каналу', 'avatar', 'Буде обрізана до квадрата 256×256.', data.settings.channel_avatar), imageCard('Банер і фон каналу', 'banner', 'Показується, коли етеру немає, і над описом. Розмір 1600×400.', data.settings.channel_banner),
    el('h2', { text: 'Панелі під трансляцією' }), box,
    el('div', { class: 'row' }, el('button', { type: 'button', text: 'Додати панель', onclick: () => { add({ id: crypto.getRandomValues(new Uint32Array(1))[0].toString(36), title: '', text: '', link_url: '', link_title: '' }); draw(); } }),
      el('button', { class: 'primary', type: 'button', text: 'Зберегти панелі', onclick: () => saveSettings((next) => { next.panels = editors.map((node) => node.read()); }) })),
    aboutOrderCard()];
}

/** Names of the cards under the stream (В-575), as `about_order::CARDS` lists them. */
const ABOUT_CARDS = {
  cinema: 'Кінозал', support_board: 'Підтримка каналу', channel: 'Опис каналу, правила й ваші панелі', ratings: 'Рейтинги глядачів',
  fund_goal: 'Ціль збору', channel_goals: 'Цілі каналу', subscribers: 'Підписники', own_site: 'Ваш сайт', latest: 'Останнє відео й допис', site_qr: 'QR-код сайту',
  // These stand with «Підтримка каналу» and with the description until the constructor moves them.
  jar: 'Банка', envelope: 'Конверт ПриватБанку', goal_archive: 'Попередні збори', intro: 'Опис каналу й посилання', rules: 'Правила чату',
  support_ukraine: 'Підтримайте оборону України',
};

/** «Порядок карток під етером» (В-575): a plain list, and the constructor with sizes and free places. */
function aboutOrderCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  const show = (placed) => {
    const { order } = placed;
    const list = el('div', {});
    const name = (id) => {
      // After the constructor every panel has a place of its own, and this one is for the panels to come.
      if (id === 'channel' && order.includes('intro')) return 'Панелі, які ви додасте пізніше';
      return ABOUT_CARDS[id] || data.settings.panels.find((panel) => `panel:${panel.id}` === id)?.title || 'Панель';
    };
    const draw = () => list.replaceChildren(...order.map((id, index) => el('div', { class: 'list-row' },
      el('b', { class: 'grow', text: name(id) }),
      el('button', { type: 'button', class: 'ghost', text: 'Вище', 'aria-label': `Вище: ${name(id)}`, disabled: index === 0, onclick: () => { order.splice(index - 1, 0, order.splice(index, 1)[0]); draw(); } }),
      el('button', { type: 'button', class: 'ghost', text: 'Нижче', 'aria-label': `Нижче: ${name(id)}`, disabled: index === order.length - 1, onclick: () => { order.splice(index + 1, 0, order.splice(index, 1)[0]); draw(); } }))));
    draw();
    const open = el('button', { type: 'button', text: 'Відкрити конструктор', onclick: async () => {
      open.disabled = true;
      await import('./admin-tiles.js').then((module) => module.openTiles({ names: ABOUT_CARDS, settings: data.settings, placed, saved: show }))
        .catch((error) => flash(`Конструктор не відкрився: ${error.message}. Оновіть сторінку й спробуйте ще раз.`, true));
      open.disabled = false;
    } });
    box.replaceChildren(
      el('p', { class: 'note', text: 'Так глядачі бачать картки під етером, згори донизу. Картку видно, лише коли вона ввімкнена у своєму розділі. «Підтримайте оборону України» стоїть першою чи останньою за власним вибором у розділі «Сайт».' }),
      el('p', { class: 'note', text: 'У конструкторі картки й ваші панелі переставляються мишею чи пальцем: кожна стає в будь-яку колонку, має свою ширину й відступ згори.' }),
      el('div', { class: 'row wrap' }, open),
      list,
      el('button', { class: 'primary', type: 'button', text: 'Зберегти порядок', onclick: () => run(() => api('/api/v1/admin/about-order', { method: 'PUT', body: { order } })) }));
  };
  api('/api/v1/about-order').then(show).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  return card('Порядок карток під етером', box);
}

/** The goals strip above the chat (В-539), saved at once with the site's settings. */
function chatGoalsChoice() {
  const choice = check('Показувати цілі й ціль збору тонкою смужкою вгорі чату', Boolean(data.settings.chat_goals));
  choice.box.addEventListener('change', () => saveSettings((next) => { next.chat_goals = choice.box.checked; }));
  return choice;
}

/** Channel goals, as on Twitch (В-571): one for followers and one for subscribers, each optional. */
function channelGoalsCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  const kinds = [['followers', 'Послідовники', 'Усі, хто стежить за каналом на цьому сайті.'], ['subscribers', 'Підписники', 'Ті, хто має платну підписку. Пробна підписка не рахується.']];
  const load = () => api('/api/v1/channel-goals').then(({ goals }) => {
    const rows = kinds.map(([kind, label, hint]) => {
      const goal = goals.find((item) => item.kind === kind);
      const on = check(`Ціль: ${label.toLowerCase()}`, Boolean(goal));
      const title = input(goal?.title || '', { maxLength: 60, placeholder: kind === 'followers' ? '100 послідовників до кінця місяця' : '20 підписників' });
      const target = input(goal?.target || (kind === 'followers' ? 100 : 20), { type: 'number', min: 1, max: 1000000, step: 1 });
      const state = goal ? el('p', { class: goal.reached ? 'good' : 'note', text: goal.reached ? `Досягнуто: ${goal.current} з ${goal.target}.` : `Зараз ${goal.current} з ${goal.target}, залишилося ${goal.left}.` }) : null;
      const node = el('div', { class: 'stack-tight' }, on, el('p', { class: 'note', text: hint }), state,
        el('div', { class: 'grid-2' }, field('Назва цілі', title, 'Можна лишити порожньою.'), field('Скільки', target)));
      node.read = () => (on.box.checked ? { kind, title: title.value, target: Number(target.value) } : null);
      return node;
    });
    box.replaceChildren(
      el('p', { class: 'note', text: 'Глядачі бачать цілі в описі каналу зі смужкою поступу й тим, скільки залишилося, як на Twitch. Ціль у грошах — це ціль збору в розділі «Емоджі».' }),
      ...rows,
      el('p', { class: 'note', text: 'Щоб показати цілі на екрані етеру, додайте адресу в OBS як «Браузер» (Browser Source). Фон прозорий, смужка займає ширину джерела й рухається сама, щойно лічильник зміниться. Ціль збору з розділу «Емоджі» показується там само, після цих цілей.' }),
      copyRow('Усі цілі: адреса для OBS', `${location.origin}/goals-overlay`).node,
      ...kinds.filter(([kind]) => goals.some((item) => item.kind === kind)).map(([kind, label]) => copyRow(`Лише «${label}»: адреса для OBS`, `${location.origin}/goals-overlay?kind=${kind}`).node),
      copyRow('Лише ціль збору: адреса для OBS', `${location.origin}/goals-overlay?kind=fund`).node,
      obsPageLine('goals', { name: 'Цілі каналу', address: `${location.origin}/goals-overlay` }),
      chatGoalsChoice(),
      el('button', { class: 'primary', type: 'button', text: 'Зберегти цілі', onclick: () => run(() => api('/api/v1/admin/channel-goals', { method: 'PUT', body: { goals: rows.map((row) => row.read()).filter(Boolean) } })).then((done) => { if (done) load(); }) }));
  }).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  load();
  return card('Цілі каналу', box);
}

/** Categories in the streamer's order, edited as a list and saved together. */
function categoriesCard(categories) {
  const names = [...categories];
  const list = el('div', {});
  const added = input('', { maxLength: 40, placeholder: 'Друзі каналу', 'aria-label': 'Нова категорія' });
  const draw = () => list.replaceChildren(...(names.length ? names.map((name, index) => el('div', { class: 'list-row' },
    el('b', { class: 'grow', text: name }),
    el('button', { type: 'button', class: 'ghost', text: 'Вище', disabled: index === 0, onclick: () => { names.splice(index - 1, 0, names.splice(index, 1)[0]); draw(); } }),
    el('button', { type: 'button', class: 'ghost', text: 'Нижче', disabled: index === names.length - 1, onclick: () => { names.splice(index + 1, 0, names.splice(index, 1)[0]); draw(); } }),
    el('button', { type: 'button', class: 'danger', text: 'Прибрати', onclick: () => { names.splice(index, 1); draw(); } })))
    : [el('p', { class: 'note', text: 'Категорій ще немає. Емоджі показуються однією групою.' })]));
  draw();
  return card('Категорії емоджі',
    el('p', { class: 'note', text: 'У такому порядку категорії йдуть у меню емоджі в чаті. Емоджі прибраної категорії переходять до «Інших».' }), list,
    el('div', { class: 'row' }, el('div', { class: 'grow' }, added),
      el('button', { type: 'button', text: 'Додати', onclick: () => { const name = added.value.trim(); if (name && !names.includes(name)) { names.push(name); added.value = ''; draw(); } } })),
    el('button', { class: 'primary', type: 'button', text: 'Зберегти категорії', onclick: async () => { if (await run(async () => api('/api/v1/admin/emote-categories', { method: 'PUT', body: { categories: mergeList(categories, names, (await api('/api/v1/emotes')).categories || []) } }))) show('emotes'); } }));
}

/** Subscribers' own packs: switch, review, the streamer's limits, waiting pictures. */
function packsCard() {
  // On a free site every signed-in viewer may make packs (В-588): the texts say «глядачі».
  const free = Boolean(data.settings?.free_site);
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  const size = (bytes) => (bytes >= 1024 ** 3
    ? `${(bytes / 1024 ** 3).toLocaleString('uk', { maximumFractionDigits: 1 })} ГБ`
    : `${(bytes / 1024 ** 2).toLocaleString('uk', { maximumFractionDigits: 1 })} МБ`);
  const load = () => api('/api/v1/admin/packs').then((data) => {
    const { limits } = data.settings;
    const enabled = check(free ? 'Глядачі можуть створювати власні пакунки наліпок і емоджі' : 'Передплатники можуть створювати власні пакунки наліпок і емоджі', data.settings.enabled);
    const review = check('Показувати мені кожну нову картинку, перш ніж її побачать інші', data.settings.review);
    const number = (value, min, max) => input(value, { type: 'number', min, max, step: 1 });
    const stickers = number(limits.stickers, 1, 5000);
    const emoji = number(limits.emoji, 1, 5000);
    const megabytes = number(limits.megabytes, 1, 10240);
    const library = number(limits.library, 0, 500);
    const saved = number(limits.saved, 0, 5000);
    // How much disk the limits may take with today's subscribers, against the free space.
    const estimate = el('p', { class: 'note', 'aria-live': 'polite' });
    const showEstimate = () => {
      const perPerson = (Number(megabytes.value) || 0) * 1024 ** 2;
      const people = free ? 1 : Math.max(data.subscribers, 1);
      const most = perPerson * people;
      const disk = data.free_bytes ?? null;
      const short = disk !== null && most > disk;
      estimate.className = short ? 'err' : 'note';
      estimate.textContent = `Одна людина займе щонайбільше ${size(perPerson)}. `
        + (free ? 'Пакунки може створити кожен глядач, що ввійшов' : data.subscribers ? `Передплатників зараз: ${data.subscribers}, тож разом до ${size(most)}` : 'Передплатників поки немає')
        + (disk === null ? '.' : `; на диску сайту вільно ${size(disk)}.`)
        + (short ? ' Цього може не вистачити: зменште місце на людину або звільніть диск.' : '');
    };
    megabytes.addEventListener('input', showEstimate);
    showEstimate();
    const waiting = data.waiting.length
      ? el('ul', { class: 'pack-list' }, ...data.waiting.map((item) => {
        const decide = (show) => run(() => api('/api/v1/admin/packs/decide', { method: 'POST', body: { pack_id: item.pack_id, name: item.name, show } }), show ? 'Картинку показано.' : 'Картинку прибрано.').then((done) => { if (done) load(); });
        return el('li', { class: 'pack-row' },
          el('img', { src: `/avatars/${item.hash}`, alt: '', width: 72, height: 72, loading: 'lazy' }),
          el('div', { class: 'stack-tight grow' }, el('strong', { text: `${item.name} · ${item.pack_name}` }), el('span', { class: 'note', text: `Автор: ${item.author}` }),
            item.note ? el('span', { class: 'err', text: item.note }) : null),
          el('button', { type: 'button', text: 'Показати', onclick: () => decide(true) }),
          el('button', { type: 'button', class: 'danger', text: 'Прибрати', onclick: () => decide(false) }));
      }))
      : el('p', { class: 'note', text: 'Нічого не чекає перевірки.' });
    const save = () => run(() => api('/api/v1/admin/packs', { method: 'PUT', body: {
      enabled: enabled.box.checked, review: review.box.checked,
      limits: { stickers: Number(stickers.value), emoji: Number(emoji.value), megabytes: Number(megabytes.value), library: Number(library.value), saved: Number(saved.value) },
    } }));
    // replaceChildren would print an empty slot as «null», so the optional parts are dropped first.
    box.replaceChildren(...[
      el('p', { text: free ? 'Кожен глядач, що ввійшов, створює власні пакунки наліпок і емоджі й ділиться ними з іншими глядачами. Пакунків може бути скільки завгодно, хоч по одній наліпці в кожному: рахуються лише картинки й місце.' : 'Передплатник рівня з позначкою «Наліпки й GIF» створює власні пакунки наліпок і емоджі й ділиться ними з іншими передплатниками. Пакунків може бути скільки завгодно, хоч по одній наліпці в кожному: рахуються лише картинки й місце.' }),
      data.filter_installed ? null : el('p', { class: 'err', text: 'Фільтр оголеного тіла не встановлено: картинки в пакунках глядачів не перевіряються. Завантажте модель у картці «Фільтр оголеного тіла».' }),
      enabled, review,
      el('p', { class: 'note', text: 'Картинка, у якій фільтр щось запідозрив, завжди чекає вашого рішення й нікому не показується.' }),
      el('h3', { text: free ? 'Обмеження на одного глядача' : 'Обмеження на одного передплатника' }),
      el('p', { class: 'note', text: 'Задайте їх під свій сервер: на домашньому комп\'ютері менше, на VPS чи власному сервері з великим диском — більше. Наліпки й емоджі каналу ці обмеження не зачіпають.' }),
      el('div', { class: 'grid-2' },
        field('Наліпок (і анімованих, до 512×512)', stickers, 'Типово 50.'),
        field('Емоджі (до 112×112)', emoji, 'Типово 150.'),
        field('Місця на всі картинки, МБ', megabytes, 'Типово 25: досить на 150 емоджі й 50 наліпок з кількома анімованими.'),
        field('Чужих пакунків у своєму меню', library, 'Типово 20. 0 вимикає додавання чужих пакунків.'),
        field('Наліпок в «Обраному»', saved, 'Типово 200. Обране не займає місця на диску. 0 вимикає.')),
      estimate,
      el('button', { type: 'button', class: 'primary', text: 'Зберегти', onclick: save }),
      el('p', { class: 'note', text: `Зараз пакунків: ${data.packs}, вони займають ${size(data.bytes)}.` }),
      el('h3', { text: `Чекають перевірки: ${data.waiting.length}` }), waiting].filter(Boolean));
  }).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  load();
  return card(free ? 'Пакунки глядачів' : 'Пакунки передплатників', box);
}

/** The nudity filter of emoji, stickers and alert pictures (В-454). */
function nudityCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  const load = () => api('/api/v1/admin/nudity').then(({ settings, installed }) => {
    const enabled = check('Перевіряти емоджі, наліпки й картинки сповіщень', settings.enabled);
    const strict = check('Також не пускати відкриті жіночі груди й сідниці', settings.strict);
    const threshold = input(settings.threshold_percent, { type: 'number', min: 20, max: 90 });
    const status = installed
      ? el('p', { class: 'good', text: 'Модель NudeNet встановлено, фільтр працює.' })
      : el('p', { class: 'err', text: 'Модель ще не завантажено. Поки її немає, картинки не перевіряються.' });
    const download = el('button', { class: installed ? '' : 'primary', type: 'button', text: installed ? 'Завантажити модель ще раз' : 'Завантажити модель NudeNet (12 МБ)', onclick: async () => {
      download.disabled = true;
      flash('Завантажую модель з GitHub і звіряю контрольну суму…');
      if (await run(() => api('/api/v1/admin/nudity/model', { method: 'POST' }), 'Модель встановлено, фільтр працює.')) load(); else download.disabled = false;
    } });
    box.replaceChildren(
      el('p', { class: 'note', text: 'Фільтр не пускає на сайт картинки з відкритими геніталіями: емоджі, наліпки, GIF і картинки сповіщень. Перевірка йде на вашому сервері, картинки нікуди не надсилаються.' }),
      status, download, enabled, strict,
      field('Поріг певності, %', threshold, 'Нижчий поріг суворіший, але частіше помиляється на звичайних картинках. Типово 40.'),
      el('button', { type: 'button', text: 'Зберегти', onclick: () => run(() => api('/api/v1/admin/nudity', { method: 'PUT', body: { enabled: enabled.box.checked, strict: strict.box.checked, threshold_percent: Number(threshold.value) || 40 } })) }),
      el('p', { class: 'note', text: 'Модель NudeNet (github.com/notAI-tech/NudeNet) має ліцензію AGPL-3.0, тож не входить у SyrnykCast: сервер завантажує її з офіційного випуску й звіряє контрольну суму. Жоден фільтр не безпомилковий. Якщо він відхилив звичайну картинку, ви як власник можете додати її після попередження.' }));
  }).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  load();
  return card('Фільтр оголеного тіла', box);
}

/**
 * Who uses the channel's emoji and stickers (В-745, В-747) and the fundraising goal that opens
 * them to everybody (В-746). A free site has nothing to limit, so the card only says so.
 */
function accessCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  const load = () => api('/api/v1/admin/sticker-access').then((state) => {
    if (state.free_site) {
      box.replaceChildren(el('p', { class: 'note', text: 'Сайт безплатний: емоджі й наліпки каналу доступні всім глядачам. Обмежень і цілі збору на ньому немає.' }));
      return;
    }
    const choice = (value, label, everyone, subscribers) => {
      const node = el('select', { 'aria-label': label },
        el('option', { value: 'everyone', text: everyone, selected: value === 'everyone' }),
        el('option', { value: 'subscribers', text: subscribers, selected: value === 'subscribers' }));
      return node;
    };
    const emoji = choice(state.emoji, 'Хто користується емоджі каналу', 'Усі глядачі (типово)', 'Лише передплатники');
    const stickers = choice(state.stickers, 'Хто надсилає наліпки й GIF каналу', 'Усі глядачі, за ціною з картки «Наліпки» (типово)', 'Лише передплатники рівнів з «Наліпки й GIF»');
    const save = () => run(() => api('/api/v1/admin/sticker-access', { method: 'PUT', body: { emoji: emoji.value, stickers: stickers.value } })).then((done) => { if (done) load(); });
    // Ready rule sets (В-774) fill the switches here and the packs switch below; the whole section
    // is drawn again so each card shows what was filled.
    const preset = (name, label, hint) => el('div', { class: 'stack-tight' },
      el('button', { type: 'button', class: state.preset === name ? 'primary' : '', 'aria-pressed': String(state.preset === name), text: label,
        onclick: () => run(() => api('/api/v1/admin/sticker-access/preset', { method: 'PUT', body: { preset: name } }), `Вибрано «${label}». Кожен перемикач можна змінити вручну.`).then((done) => { if (done) show('emotes'); }) }),
      el('p', { class: 'note', text: hint }));
    const money = (count) => moneyText(count, state.currency);
    const goal = state.goal;
    const title = input(goal?.title || '', { maxLength: 80, placeholder: 'На новий мікрофон' });
    const target = input(goal?.target || 1000, { type: 'number', min: 1, max: 10000000, step: 1 });
    const collection = input(goal?.donatello_goal || '', { maxLength: 80, placeholder: 'Назва збору на Donatello' });
    const start = () => {
      if (goal && !confirm(goal.reached ? 'Почати нову ціль? Наліпки й емоджі знову стануть лише для передплатників, доки не зберете нову суму. Стара ціль піде в архів зборів.' : 'Почати нову ціль? Уже зібране почне рахуватися з нуля, а стара ціль піде в архів зборів.')) return;
      run(() => api('/api/v1/admin/goal', { method: 'POST', body: { title: title.value, target: Number(target.value), donatello_goal: collection.value } }), 'Ціль збору почато.').then((done) => { if (done) load(); });
    };
    const end = () => {
      if (!confirm(goal.reached ? 'Прибрати досягнуту ціль? Наліпки й емоджі знову стануть лише для передплатників. Ціль піде в архів зборів.' : 'Прибрати ціль збору? Вона піде в архів зборів разом зі зібраною сумою.')) return;
      run(() => api('/api/v1/admin/goal', { method: 'DELETE' }), 'Ціль прибрано.').then((done) => { if (done) load(); });
    };
    const amount = input('', { type: 'number', min: -10000000, max: 10000000, step: 1, placeholder: '500' });
    const adjust = () => run(() => api('/api/v1/admin/goal/adjust', { method: 'POST', body: { amount: Number(amount.value) } }), 'Суму враховано.').then((done) => { if (done) load(); });
    const progress = goal ? el('div', { class: 'stack-tight' },
      el('progress', { class: 'goal-bar', max: String(goal.target), value: String(Math.min(goal.raised, goal.target)), 'aria-label': 'Поступ цілі' }),
      el('p', { class: goal.reached ? 'good' : 'note', text: goal.reached
        ? `Ціль досягнуто: зібрано ${money(goal.raised)}. Наліпки й емоджі каналу безплатні для всіх, доки ви не почнете нову ціль чи не приберете цю.`
        : `Зібрано ${money(goal.raised)} з ${money(goal.target)} (${goal.percent} %).` }),
      goal.donatello_goal ? el('p', { class: 'note', text: `Рахуються лише донати на збір «${goal.donatello_goal}» на Donatello.` }) : null) : null;
    const nobodyPays = state.emoji === 'everyone' && state.stickers === 'everyone';
    box.replaceChildren(...[
      el('p', { class: 'note', text: 'Обмеження діє лише в чатах етерів SyrnykCast: на вашому каналі й там, де ваші набори показуються в інших стримерів. У Lystuvalka ваші наліпки й емоджі будь-хто може додати собі безплатно. Ви самі завжди користуєтеся своїми наборами.' }),
      state.subscriptions ? null : el('p', { class: 'err', text: 'Підписки вимкнено. Поки їх не ввімкнути в розділі «Підписки», «Лише передплатники» означає, що набором користуєтеся тільки ви.' }),
      el('h3', { text: 'Готові набори правил' }),
      el('div', { class: 'grid-2' },
        preset('platforms', 'Лише для передплатників', 'Емоджі й наліпки каналу лише для передплатників, власних наборів немає.'),
        preset('freedom', 'Більше свободи', 'Емоджі для всіх, передплатники надсилають наліпки безплатно й створюють власні набори. Це типові значення.')),
      el('div', { class: 'grid-2' }, field('Емоджі каналу', emoji, 'Без підписки глядач бачить у чаті лише текст :назва:.'), field('Наліпки й GIF каналу', stickers, 'Передплатник рівня з позначкою «Наліпки й GIF» надсилає їх безплатно.')),
      el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: save }),
      el('hr'),
      el('h3', { text: 'Ціль збору' }),
      el('p', { class: 'note', text: 'Коли глядачі зберуть цю суму у валюті каналу, ваші наліпки й емоджі стануть безплатними для всіх. У ціль іде кожен донат через Donatello після її початку, з кодом гаманця чи без, перерахований за вашим курсом. Покупки з гаманців глядачів не рахуються: гроші на них уже прийшли донатом.' }),
      nobodyPays ? el('p', { class: 'note', text: 'Зараз емоджі й наліпки доступні всім, тож ціль нічого не відкриє. Виберіть вище «Лише передплатники», щоб ціль мала сенс.' }) : null,
      progress,
      el('div', { class: 'grid-2' }, field('Назва цілі', title, 'Її бачать глядачі над смужкою поступу. Можна лишити порожньою.'), field(`Сума, ${state.currency.name_many}`, target, 'Від 1. Як і всі ціни сайту, у валюті каналу.')),
      field('Лише донати збору Donatello (за бажанням)', collection, 'Якщо ви створили збір на Donatello, впишіть його назву так, як вона там написана: у ціль підуть лише донати на цей збір. Порожнє поле рахує кожен донат.'),
      el('div', { class: 'row' }, el('button', { class: goal ? '' : 'primary', type: 'button', text: goal ? 'Почати нову ціль' : 'Почати ціль', onclick: start }),
        goal ? el('button', { class: 'danger', type: 'button', text: 'Прибрати ціль', onclick: end }) : null),
      goal && !goal.reached ? el('div', { class: 'stack-tight' },
        field('Додати вручну', amount, 'Гроші, що прийшли іншим шляхом (наприклад, переказом на картку), у валюті каналу. Зі знаком мінус — відняти помилкову суму.'),
        el('button', { type: 'button', text: 'Додати до цілі', onclick: adjust })) : null,
      state.archive?.length ? el('h3', { text: 'Архів зборів' }) : null,
      state.archive?.length ? el('p', { class: 'note', text: 'Попередні цілі й скільки кожна зібрала. Глядачі бачать їх під етером. Прибраний звідси збір зникає й для них.' }) : null,
      ...(state.archive || []).map((old) => el('div', { class: 'list-row' },
        el('span', { class: 'grow', text: `${old.title || 'Збір без назви'}: ${money(old.raised)} з ${money(old.target)}${old.reached_at ? ', досягнуто' : ''}` }),
        el('span', { class: 'note', text: new Date(old.ended_at).toLocaleDateString('uk') }),
        el('button', { type: 'button', text: 'Прибрати', onclick: () => {
          if (!confirm('Прибрати цей збір з архіву? Глядачі більше його не побачать.')) return;
          run(() => api(`/api/v1/admin/goal/archive/${old.started_at}`, { method: 'DELETE' }), 'Збір прибрано з архіву.').then((done) => { if (done) load(); });
        } }))),
    ].filter(Boolean));
  }).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  load();
  return card('Хто користується наліпками й емоджі', box);
}

/**
 * The streamer's marks on the channel's emoji and stickers (В-767…В-769). Without «Вільне до
 * завантаження» the pictures are protected from downloading; «Зроблено за допомогою ШІ» is shown
 * to viewers next to the set and in each picture's tooltip. The site never guesses either.
 */
function marksCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  api('/api/v1/admin/sticker-access').then(({ marks }) => {
    const row = (kind, title) => {
      const free = check('Вільне до завантаження', marks[kind].free_download);
      const aiMade = check('Зроблено за допомогою ШІ', marks[kind].ai_made);
      const save = () => run(() => api('/api/v1/admin/set-marks', { method: 'PUT', body: { kind, free_download: free.box.checked, ai_made: aiMade.box.checked } }));
      return el('div', { class: 'stack-tight' }, el('b', { text: title }), el('div', { class: 'row' }, free, aiMade,
        el('button', { type: 'button', text: 'Зберегти', onclick: save })));
    };
    box.replaceChildren(
      el('p', { class: 'note', text: 'Типово ваші картинки захищені: на сторінці немає «Зберегти зображення» і їх не можна перетягнути з чату. Знімок екрана це не зупиняє. «Вільне до завантаження» дає глядачам кнопку «Завантажити» й дозволяє вільно користуватися файлами. Позначку ШІ ставте, якщо картинки згенеровано штучним інтелектом: глядачі побачать її біля набору й у підказці.' }),
      row('emoji', 'Емоджі каналу'), row('stickers', 'Наліпки й GIF каналу'));
  }).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  return card('Позначки ваших наборів', box);
}

/** Stickers in chat: the channel's set, whether viewers may send them, and the price (В-182, В-435). */
function stickersCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  api('/api/v1/admin/stickers').then(({ settings, stickers, limits, max }) => {
    const kib = (bytes) => Math.ceil(bytes / 1024);
    const enabled = check('Глядачі можуть надсилати наліпки в чат', settings.enabled);
    const price = input(settings.price, { type: 'number', min: 0, max: 100000 });
    const file = fileInput();
    const name = input('', { maxLength: 32, placeholder: 'kotyk', spellcheck: false });
    const mode = modeSelect();
    const rows = stickers.map((sticker) => el('div', { class: 'list-row' },
      el('img', { class: 'sticker-preview', src: `/avatars/${sticker.hash}`, alt: '', loading: 'lazy' }),
      el('code', { class: 'grow', text: sticker.name }),
      el('span', { class: 'note', text: `${kib(sticker.bytes)} КіБ${sticker.animated ? ', анімація' : ''}` }),
      el('button', { class: 'danger', type: 'button', text: 'Видалити', onclick: async () => { if (confirm(`Видалити наліпку «${sticker.name}»?`) && await run(() => api(`/api/v1/admin/stickers/${encodeURIComponent(sticker.name)}`, { method: 'DELETE' }))) show('emotes'); } })));
    box.replaceChildren(
      el('p', { class: 'note', text: 'Великі картинки з вашого набору, нерухомі чи анімовані (GIF теж). Глядач надсилає наліпку кнопкою біля емоджі й платить ціну у валюті каналу. Рівні підписки з позначкою «Наліпки й GIF» надсилають їх безплатно, а ціна 0 робить їх безплатними для всіх.' }),
      ...(isOwner ? [enabled, field('Ціна однієї наліпки у валюті каналу', price, '0 — безплатно для всіх'),
        el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => run(() => api('/api/v1/admin/stickers', { method: 'PUT', body: { enabled: enabled.box.checked, price: Number(price.value) || 0 } })) }),
        el('hr')] : []),
      el('b', { text: 'Нова наліпка' }),
      el('p', { class: 'note', text: `Автоматичний режим зменшує картинку до ${limits.width}×${limits.height}, зберігаючи її форму й анімацію. Власний файл: PNG, GIF або WebP, нерухомий до ${kib(limits.static_bytes)} КіБ, анімований до ${kib(limits.animated_bytes)} КіБ.` }),
      field('Назва', name, '2–32 літери, цифри або _'), field('Файл', file), field('Обробка', mode),
      el('button', { type: 'button', text: 'Завантажити наліпку', onclick: async () => {
        if (!file.files[0]) { flash('Виберіть файл.', true); return; }
        flash('Обробляю…');
        if (await run(() => upload(`/api/v1/admin/stickers/${encodeURIComponent(name.value)}`, file.files[0], mode.value))) show('emotes');
      } }),
      el('hr'),
      el('b', { text: `У наборі: ${stickers.length} з ${max}` }),
      ...(stickers.length ? rows : [el('p', { class: 'note', text: 'Наліпок ще немає.' })]));
  }).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  return card('Наліпки', box);
}

/** Tomatoes thrown at the stream for the channel's currency (В-581). */
function tomatoesCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  api('/api/v1/admin/tomatoes').then((settings) => {
    const enabled = check('Глядачі можуть кидати помідори в етер', settings.enabled);
    const price = input(settings.price, { type: 'number', min: 0, max: 10000 });
    const pause = input(settings.pause_seconds, { type: 'number', min: 1, max: 600 });
    box.replaceChildren(
      el('p', { class: 'note', text: 'Під час етеру глядач натискає «Кинути помідор» під відео й торкається місця на картинці. Помідор з іменем глядача бачать на тому самому місці всі, хто дивиться на сайті. Ціна береться з гаманця; на безплатному сайті помідори безплатні.' }),
      enabled, field('Ціна одного помідора у валюті каналу', price, '0 — безплатно'),
      field('Пауза між кидками однієї людини, секунд', pause, 'Від 1 до 600'),
      el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => run(() => api('/api/v1/admin/tomatoes', { method: 'PUT', body: { enabled: enabled.box.checked, price: Number(price.value) || 0, pause_seconds: Number(pause.value) || 10 } })) }));
  }).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  return card('Помідори в етер', box);
}

async function emotesPanel() {
  const { emotes, categories = [], limits } = await api('/api/v1/emotes');
  const kib = (bytes) => Math.ceil(bytes / 1024);
  const file = fileInput();
  const name = input('', { maxLength: 32, placeholder: 'syrnyk_hype', spellcheck: false });
  const mode = modeSelect();
  const options = (current) => [el('option', { value: '', text: 'Без категорії', selected: !current }), ...categories.map((category) => el('option', { value: category, text: category, selected: category === current }))];
  const move = (names, category) => run(() => api('/api/v1/admin/emote-category', { method: 'PUT', body: { names, category } }), names.length === 1 ? 'Збережено.' : `Перенесено: ${names.length}.`);
  const rows = emotes.map((emote) => {
    const select = el('select', { 'aria-label': `Категорія :${emote.name}:`, onchange: () => move([emote.name], select.value) }, ...options(emote.category));
    select.style.width = 'auto';
    const row = el('div', { class: 'list-row' }, el('img', { class: 'emote-preview', src: `/avatars/${emote.hash}`, alt: '', loading: 'lazy' }),
      el('code', { class: 'grow', text: `:${emote.name}:` }), el('span', { class: 'note', text: `${kib(emote.bytes)} КіБ${emote.animated ? ', анімація' : ''}` }), select,
      el('button', { class: 'danger', type: 'button', text: 'Видалити', onclick: async () => { if (confirm(`Видалити емоджі :${emote.name}:?`) && await run(() => api(`/api/v1/admin/emotes/${encodeURIComponent(emote.name)}`, { method: 'DELETE' }))) show('emotes'); } }));
    row.dataset.name = emote.name.toLowerCase();
    return row;
  });
  const filter = input('', { type: 'search', placeholder: 'Наприклад blobcat', spellcheck: false });
  const target = el('select', { 'aria-label': 'Куди перенести' }, ...options(''));
  target.style.width = 'auto';
  const visible = () => rows.filter((row) => !row.hidden).map((row) => row.querySelector('code').textContent.slice(1, -1));
  filter.addEventListener('input', () => { const query = filter.value.trim().toLowerCase(); for (const row of rows) row.hidden = Boolean(query) && !row.dataset.name.includes(query); });
  return [card('Нове емоджі',
    el('p', { class: 'note', text: `Автоматичний режим приймає файл до 64 МіБ, зокрема великі GIF, і зменшує його до ${limits.width}×${limits.height}. Тривалість анімації не обмежена, але дуже довгі стискаються сильніше.` }),
    el('p', { class: 'note', text: `Власний файл: PNG, GIF або WebP, до ${limits.width}×${limits.height}, статичний до ${kib(limits.static_bytes)} КіБ, анімований до ${kib(limits.animated_bytes)} КіБ.` }),
    field('Назва', name, 'У чаті пишеться так: :назва:'), field('Файл', file), field('Обробка', mode),
    el('button', { class: 'primary', type: 'button', text: 'Завантажити', onclick: async () => {
      if (!file.files[0]) { flash('Виберіть файл.', true); return; }
      flash('Обробляю…');
      if (await run(() => upload(`/api/v1/admin/emotes/${encodeURIComponent(name.value)}`, file.files[0], mode.value))) show('emotes');
    } })),
    categoriesCard(categories),
    ...(isOwner ? [accessCard(), marksCard()] : []),
    stickersCard(),
    ...(isOwner ? [tomatoesCard(), nudityCard(), packsCard()] : []),
    card(`Емоджі: ${emotes.length}`,
      el('div', { class: 'row' }, el('div', { class: 'grow' }, field('Знайти за назвою', filter)), target,
        el('button', { type: 'button', text: 'Перенести знайдені', onclick: async () => { const names = visible(); if (names.length && await move(names, target.value)) show('emotes'); } })),
      ...rows)];
}

function languageCard() {
  const current = data.settings.language_filter;
  const selects = { twitch: actionSelect(current.twitch), youtube: actionSelect(current.youtube), syrnykcast: actionSelect(current.syrnykcast) };
  const list = el('div', {});
  const load = async () => {
    const rows = await api('/api/v1/mod/language-allowlist');
    list.replaceChildren(...rows.map((row) => el('div', { class: 'list-row' }, el('span', { class: 'grow', text: `${row.display_name || row.platform_user_id} (${row.platform})` }),
      el('button', { type: 'button', text: 'Прибрати', onclick: async () => { await run(() => api('/api/v1/mod/language-allowlist', { method: 'DELETE', body: { platform: row.platform, platform_user_id: row.platform_user_id } })); load(); } }))));
  };
  load().catch(() => {});
  return card('Мова повідомлень',
    el('p', { class: 'note', text: 'Бот реагує на повідомлення московською. Українська й білоруська не зачіпаються, короткі фрази не перевіряються. Рішення стосується лише тексту повідомлення.' }),
    el('div', { class: 'grid-2' }, field('Twitch', selects.twitch), field('YouTube', selects.youtube), field('Цей сайт', selects.syrnykcast)),
    el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => saveSettings((next) => { next.language_filter = { twitch: selects.twitch.read(), youtube: selects.youtube.read(), syrnykcast: selects.syrnykcast.read() }; }) }),
    el('h2', { text: 'Дозволені' }), el('p', { class: 'note', text: 'Сюди додають людей кнопкою «Дозволити мову» біля прихованого повідомлення в чаті.' }), list);
}

async function networkPanel() {
  return [card('Домен, порти й HTTPS',
    el('p', { text: 'Ці зміни робить окремий майстер на цьому комп\'ютері, тож він працює навіть коли сайт недоступний.' }),
    el('div', { class: 'code', text: 'syrnykcast setup' }),
    el('ul', {}, ...['Змінити домен і налаштувати перенаправлення зі старого.', 'Вибрати інший порт відео одним натисканням.', 'Перевірити DNS, роутер, CGNAT і динамічну адресу.'].map((text) => el('li', { text }))),
    el('div', { class: 'row' }, el('a', { href: '/help', text: 'Довідка й запити для ШІ' }), el('a', { href: '/check', text: 'Перевірка доступу' }), el('a', { href: '/latency', text: 'Тест затримки' }))), ...await networkStatusCards()];
}

const PALETTE_FIELDS = [
  ['bg', 'Фон сторінки'], ['panel', 'Панелі й чат'], ['raised', 'Кнопки'], ['line', 'Рамки й розділювачі'], ['text', 'Текст'],
  ['muted', 'Другорядний текст'], ['accent', 'Акцент: посилання, головні кнопки, плашка гри'], ['danger', 'Помилки й небезпечні дії'], ['ok', 'Успіх'], ['live', 'Позначка «наживо»'],
];
const FONT_NAMES = { ubuntu: 'Ubuntu Sans від Canonical, основний', fixel: 'Fixel, український шрифт від MacPaw', system: 'Системний', classic: 'Класичний', rounded: 'Заокруглений', serif: 'Із засічками', mono: 'Моноширинний', readable: 'Для легкого читання' };
const DENSITY_NAMES = { compact: 'Щільно', normal: 'Звично', roomy: 'Просторо' };
const CONTRAST_NAMES = { text: 'текст', muted: 'другорядний текст', accent: 'акцент', danger: 'помилки', ok: 'успіх', 'on-accent': 'текст на акценті', bg: 'фон', panel: 'панелі', raised: 'кнопки' };

/** A small copy of the viewer page drawn with the colours being edited. */
function lookPreview() {
  // Names take hues from the chat's own set; paintPreviewNames fits them to the edited colours.
  const msg = (platform, name, hue, text, badge) => {
    const author = el('span', { class: 'author', text: name });
    author.dataset.hue = String(hue);
    return el('div', { class: 'msg' }, el('time', { class: 'msg-time', text: '21:07' }), platformMark(platform), badge || null, author, `: ${text}`);
  };
  const messages = el('div', { class: 'messages' },
    msg('twitch', 'Оксана', NAME_HUES[0], 'Привіт із Twitch!'),
    msg('youtube', 'Taras', NAME_HUES[6], 'А я з YouTube 👋'),
    msg('syrnykcast', 'Сирник', NAME_HUES[1], 'Слава Україні!', roleBadge('owner')),
    msg('syrnykcast', 'Модерка', NAME_HUES[8], 'Не забувайте про правила чату.', roleBadge('moderator')));
  return el('div', { class: 'look-preview', 'aria-label': 'Попередній перегляд' },
    el('div', { class: 'topbar' }, el('b', { class: 'brand', text: data.settings.site_name }), el('span', { class: 'live on', text: 'НАЖИВО' }), el('span', { class: 'count', text: '42 глядачі' })),
    el('div', { class: 'preview-body' },
      el('div', {}, el('div', { class: 'preview-video' }, el('span', {}, 'Відео', el('small', { text: 'тут буде трансляція' }))),
        el('div', { class: 'game-strip' }, el('small', { text: 'Гра' }), el('span', { text: 'No Man\'s Sky' }), el('b', { text: '›' }))),
      el('div', { class: 'chat' }, messages, el('div', { class: 'composer' }, el('form', {}, el('input', { placeholder: 'Повідомлення в чат', tabIndex: -1, 'aria-label': 'Поле чату на зразку' }), el('button', { type: 'button', text: '➤', tabIndex: -1 }))))),
    el('div', { class: 'preview-controls' }, el('button', { class: 'primary', type: 'button', text: 'Головна кнопка', tabIndex: -1 }), el('button', { type: 'button', text: 'Звичайна', tabIndex: -1 }),
      el('button', { class: 'danger', type: 'button', text: 'Небезпечна', tabIndex: -1 }), el('a', { href: '#look', text: 'Посилання', tabIndex: -1 }),
      el('span', { class: 'note', text: 'Другорядний текст' }), el('span', { class: 'good', text: 'Збережено' }), el('span', { class: 'err', text: 'Помилка' })));
}

/** Names and badges of the preview in the colours the chat would give them with this palette. */
function paintPreviewNames(preview, palette) {
  const surfaces = [palette.panel, palette.raised];
  setBadgeTints(preview, palette.light, surfaces);
  for (const author of preview.querySelectorAll('.author[data-hue]')) author.style.color = readableColor(toneColor(Number(author.dataset.hue), palette.light), surfaces);
}

const CHAT_FILLS = [['theme', 'Як панелі теми'], ['color', 'Свій колір'], ['gradient', 'Градієнт'], ['image', 'Своя картинка або GIF']];

/** Shows the streamer's own fonts and chat background in the preview, as theme.css will. */
async function showOwnLook(preview, own, font) {
  const stack = window.syrnykLook.FONT_STACKS[font] || 'var(--font)';
  const site = own.font_file ? `${await fontFamily({ font_file: own.font_file })}, ${stack}` : stack;
  preview.style.setProperty('--font', site);
  const chat = own.chat_font_file ? `${await fontFamily({ font_file: own.chat_font_file })}, ${site}` : own.chat_font ? window.syrnykLook.FONT_STACKS[own.chat_font] : '';
  if (chat) preview.style.setProperty('--chat-font', chat); else preview.style.removeProperty('--chat-font');
  watchCapHeights();
  fitCapHeights(preview);
  const background = { color: own.chat_color, gradient: `linear-gradient(${own.chat_angle}deg, ${own.chat_color}, ${own.chat_color_to})`,
    image: own.chat_image ? `url("/avatars/${own.chat_image}") center / cover no-repeat` : '' }[own.chat_fill];
  if (background) { preview.style.setProperty('--chat-bg', background); preview.style.setProperty('--chat-bg-opacity', String(own.chat_opacity / 100)); }
  else { preview.style.removeProperty('--chat-bg'); preview.style.removeProperty('--chat-bg-opacity'); }
}

/** «Свій шрифт і фон чату»: a font file every viewer gets at once, a chat font, a chat background. */
function ownLookCard(own, refresh) {
  const updates = [];
  const changed = () => { for (const update of updates) update(); refresh(); };
  const coverage = (key) => {
    const note = el('small', { class: 'err', hidden: true, text: 'У цьому шрифті немає літер Ґ, Є, І чи Ї: браузер підставить інші, і слова виглядатимуть зшитими з різних шрифтів.' });
    const verify = async () => { note.hidden = !own[key] || hasUkrainianLetters(await fontFamily({ font_file: own[key] })); };
    updates.push(verify);
    verify();
    return note;
  };
  const fontSlot = (key, empty) => fileSlot(own, key, { path: '/api/v1/admin/alerts/font', accept: FONT_TYPES, empty, picture: false }, changed);
  const chatFonts = Object.entries(FONT_NAMES).map(([id, text]) => [id, text]);
  return card('Свій шрифт і фон чату',
    el('p', { class: 'note', text: 'Файл шрифту лежить на вашому сервері, тож кожен глядач одразу бачить саме його, навіть якщо такого шрифту немає на пристрої. Глядач може вимкнути ваші шрифти й фон чату у вікні «Вигляд», якщо йому так незручно.' }),
    field('Шрифт усього сайту (WOFF2, WOFF, TTF, OTF до 4 МіБ)', fontSlot('font_file', 'Не вибрано: діє шрифт зі списку вище.')), coverage('font_file'),
    field('Шрифт чату', choose(own, 'chat_font', chatFonts, changed, 'Як у всього сайту')),
    field('Або свій файл шрифту для чату', fontSlot('chat_font_file', 'Не вибрано.')), coverage('chat_font_file'),
    field('Фон під повідомленнями чату', choose(own, 'chat_fill', CHAT_FILLS, changed)),
    shownWhen(el('div', { class: 'grid-2' }, field('Колір', colour(own, 'chat_color', changed)), field('Другий колір градієнта', colour(own, 'chat_color_to', changed))), () => ['color', 'gradient'].includes(own.chat_fill), updates),
    shownWhen(field('Напрямок градієнта', slider(own, 'chat_angle', { min: 0, max: 359, unit: '°' }, changed)), () => own.chat_fill === 'gradient', updates),
    shownWhen(field('Картинка або GIF', fileSlot(own, 'chat_image', { path: '/api/v1/admin/alerts/image', accept: IMAGE_TYPES, empty: 'Фото, візерунок або анімований GIF.' }, changed)), () => own.chat_fill === 'image', updates),
    shownWhen(field('Наскільки видно фон', slider(own, 'chat_opacity', { min: 0, max: 100, unit: ' %' }, changed)), () => own.chat_fill !== 'theme', updates),
    el('p', { class: 'note', text: 'Текст чату лишається непрозорим. Перевірте в перегляді, чи легко читати повідомлення на вашому фоні.' }));
}

const toViewerLayout = (layout) => ({ font: layout.font, textScale: layout.text_scale, chatScale: layout.chat_scale, radius: layout.radius, density: layout.density, chatSide: layout.chat_side, chatWidth: layout.chat_width });

async function lookPanel() {
  const look = window.syrnykLook;
  const [catalogue, { chatMarksCard, placeSiteMarks }] = await Promise.all([api('/api/v1/look'), import('./admin-chat-marks.js')]);
  const s = data.settings;
  const state = { theme: s.theme, palette: s.palette ? { ...s.palette } : null, layout: { ...s.layout }, own: structuredClone(s.own_look) };
  const presetPalette = () => (catalogue.presets.find((preset) => preset.id === state.theme) || catalogue.presets[0]).palette;
  const colours = () => state.palette || presetPalette();
  const preview = lookPreview();
  const problems = el('div');
  const colourBox = el('div', { class: 'stack' });
  const gallery = el('div', { class: 'swatches' });

  /** The colours, letters and sizes being edited, on a sample of the chat. */
  const dress = (sample) => {
    look.setPalette(sample, colours());
    paintPreviewNames(sample, colours());
    look.setLayout(sample, toViewerLayout(state.layout));
    return showOwnLook(sample, state.own, state.layout.font);
  };
  const updates = [];
  const refresh = () => {
    dress(preview);
    placeSiteMarks(preview, state.own.marks);
    for (const update of updates) update();
    const found = look.problems(colours());
    problems.replaceChildren(...(found.length ? [el('p', { class: 'err', text: 'Деякі кольори важко читати. Глядачі зможуть змінити тему для себе, але краще виправити:' }),
      el('ul', { class: 'problems' }, ...found.map(([front, back, ratio]) => el('li', { text: `${CONTRAST_NAMES[front] || front} на «${CONTRAST_NAMES[back] || back}»: ${ratio}:1, потрібно щонайменше 4,5:1` })))]
      : [el('p', { class: 'good', text: 'Усі кольори читаються добре.' })]));
  };

  const drawGallery = () => gallery.replaceChildren(...catalogue.presets.map((preset) => {
    const tile = el('button', { type: 'button', class: 'swatch', 'aria-pressed': String(!state.palette && preset.id === state.theme), onclick: () => {
      state.theme = preset.id;
      state.palette = null;
      custom.box.checked = false;
      drawColours(); drawGallery(); refresh();
    } });
    const strip = el('span', { class: 'swatch-colors', 'aria-hidden': 'true' });
    for (const key of ['bg', 'panel', 'text', 'accent']) { const part = el('span'); part.style.background = preset.palette[key]; strip.append(part); }
    tile.append(strip, el('span', { text: preset.name_uk }));
    return tile;
  }));

  const custom = check('Власні кольори замість вибраної теми', Boolean(state.palette));
  custom.box.addEventListener('change', () => {
    state.palette = custom.box.checked ? { ...presetPalette() } : null;
    drawColours(); drawGallery(); refresh();
  });

  function drawColours() {
    if (!state.palette) { colourBox.replaceChildren(); return; }
    const inputs = PALETTE_FIELDS.map(([key, label]) => {
      const box = el('input', { type: 'color', value: state.palette[key], oninput: () => { state.palette[key] = box.value; refresh(); } });
      return el('label', { class: 'colour-field' }, box, label);
    });
    const light = check('Світла тема (світлі смуги прокрутки й поля)', state.palette.light);
    light.box.addEventListener('change', () => { state.palette.light = light.box.checked; refresh(); });
    colourBox.replaceChildren(el('div', { class: 'colour-grid' }, ...inputs), light,
      el('button', { type: 'button', text: 'Підібрати решту з фону, панелей, тексту й акценту', onclick: () => {
        state.palette = { ...state.palette, ...look.derivePalette(state.palette) };
        drawColours(); refresh();
      } }));
  }

  const number = (key, label, [min, max, step], unit, hint) => {
    const output = el('output', { text: `${state.layout[key]}${unit}` });
    const slider = el('input', { type: 'range', min, max, step, value: state.layout[key], 'aria-label': label, oninput: () => { state.layout[key] = Number(slider.value); output.textContent = `${slider.value}${unit}`; refresh(); } });
    return el('label', { class: 'field range-field' }, el('span', { class: 'row' }, el('span', { class: 'grow', text: label }), output), hint ? el('small', { text: hint }) : null, slider);
  };
  const select = (key, label, names) => {
    const box = el('select', { onchange: () => { state.layout[key] = box.value; refresh(); } },
      ...Object.entries(names).map(([value, text]) => el('option', { value, text, selected: value === state.layout[key] })));
    return field(label, box);
  };

  const exportBox = el('textarea', { spellcheck: false, placeholder: 'Сюди можна вставити опис теми, скопійований з іншого сайту SyrnykCast.', 'aria-label': 'Опис теми' });
  const css = el('textarea', { value: s.custom_css, spellcheck: false });
  const header = el('textarea', { value: s.custom_header_html, spellcheck: false });
  const footer = el('textarea', { value: s.custom_footer_html, spellcheck: false });
  const designs = (s.design_gallery || []).map((entry) => ({ ...entry }));
  const designList = el('div', { class: 'stack' });
  const drawDesigns = () => designList.replaceChildren(...designs.map((entry, index) => el('div', { class: 'row' },
    el('input', { class: 'grow', value: entry.name, maxLength: 60, placeholder: 'Назва, наприклад «Нічний»', 'aria-label': 'Назва дизайну', oninput: (event) => { entry.name = event.target.value; } }),
    el('input', { class: 'grow', value: entry.code, spellcheck: false, placeholder: 'Посилання з #design= або код', 'aria-label': 'Посилання на дизайн', oninput: (event) => { entry.code = event.target.value; } }),
    el('button', { type: 'button', text: 'Прибрати', onclick: () => { designs.splice(index, 1); drawDesigns(); } }))));
  const addDesign = el('button', { type: 'button', text: 'Додати дизайн', onclick: () => { designs.push({ name: '', code: '' }); drawDesigns(); } });
  // Designs viewers offered (В-173): nothing reaches the gallery before a choice here.
  const offered = el('div', { class: 'stack' });
  const loadOffered = async () => {
    const state = await api('/api/v1/admin/design-suggestions');
    const decide = (entry, add) => async () => {
      const result = await run(() => api(`/api/v1/admin/design-suggestions/${entry.id}`, { method: 'POST', body: { add } }), add ? 'Дизайн додано в галерею.' : 'Пропозицію відхилено.');
      if (!result) return;
      designs.splice(0, designs.length, ...result.gallery.map((design) => ({ ...design })));
      data.settings.design_gallery = result.gallery;
      drawDesigns();
      loadOffered();
    };
    offered.replaceChildren(el('h3', { text: 'Пропозиції глядачів' }),
      ...(state.waiting.length ? state.waiting.map((entry) => el('div', { class: 'row' },
        el('span', { class: 'grow', text: `«${entry.name}» від ${entry.from}, ${formatTime(entry.created_at)}` }),
        el('a', { href: `/#design=${entry.code}`, target: '_blank', rel: 'noopener', text: 'Подивитися' }),
        el('button', { type: 'button', text: 'Додати', disabled: state.gallery_full, onclick: decide(entry, true) }),
        el('button', { type: 'button', text: 'Відхилити', onclick: decide(entry, false) })))
        : [el('p', { class: 'note', text: 'Поки що ніхто нічого не запропонував. Глядачі надсилають свої дизайни кнопкою «Запропонувати стримеру» у вікні «Aa».' })]));
  };
  loadOffered().catch((error) => offered.replaceChildren(el('p', { class: 'err', text: error.message })));
  const save = () => saveSettings((next) => Object.assign(next, {
    theme: state.theme, palette: state.palette, layout: state.layout, own_look: state.own,
    custom_css: css.value, custom_header_html: header.value, custom_footer_html: footer.value,
    design_gallery: designs.filter((entry) => entry.name.trim() && entry.code.trim()),
  }));

  drawGallery(); drawColours(); refresh(); drawDesigns();
  return [
    card('Тема сайту',
      el('p', { class: 'note', text: 'Так сайт бачать усі, хто не змінив вигляд для себе. Кожен глядач може вибрати іншу тему, розмір тексту чи шрифт кнопкою «Aa» вгорі сторінки або вимкнути ваше оформлення.' }),
      gallery, custom, colourBox, problems),
    card('Попередній перегляд', preview, el('p', { class: 'note', text: 'Розмір інтерфейсу видно після збереження на самих сторінках.' })),
    card('Дизайни для глядачів',
      el('p', { class: 'note', text: 'Глядачі бачать ці дизайни у вікні «Aa» і застосовують одним натисканням. Щоб додати свій, налаштуйте вигляд на сторінці каналу, у вікні «Aa» натисніть «Скопіювати посилання» й вставте його сюди. Дизайн із власним CSS глядач бачить із позначкою.' }),
      designList, addDesign,
      el('p', { class: 'note', text: 'До 24 дизайнів. Зміни діють після «Зберегти вигляд» унизу.' }), offered),
    card('Шрифт і розміри',
      select('font', 'Шрифт', FONT_NAMES), el('p', { class: 'note', text: 'Ubuntu Sans і Fixel вбудовано в сайт. Інші шрифти беруться з пристрою глядача: сайт нічого не завантажує зі сторонніх серверів.' }),
      number('text_scale', 'Розмір інтерфейсу', [80, 160, 5], ' %'), number('chat_scale', 'Розмір тексту чату', [80, 220, 5], ' %'),
      number('radius', 'Заокруглення кутів', [0, 16, 1], ' px', '0 — гострі кути.'), select('density', 'Відстань між повідомленнями', DENSITY_NAMES)),
    ownLookCard(state.own, refresh),
    chatMarksCard({ own: state.own, dress, save, updates, botName: s.bot_name,
      changed: () => placeSiteMarks(preview, state.own.marks) }),
    card('Розташування', select('chat_side', 'Чат на широкому екрані', { right: 'Праворуч від відео, як на всіх платформах', below: 'Під відео, з вкладками', overlay: 'Поверх відео, напівпрозорий', left: 'Ліворуч від відео' }),
      el('p', { class: 'note', text: 'Глядачі можуть вибрати інше місце для себе. На телефоні у вертикальному положенні чат завжди під відео.' }),
      number('chat_width', 'Ширина чату', [260, 520, 10], ' px')),
    card('Поділитися темою',
      el('p', { class: 'note', text: 'Опис теми містить лише кольори, шрифт і розміри. Власні CSS і HTML туди не входять.' }), exportBox,
      el('div', { class: 'row' },
        el('button', { type: 'button', text: 'Показати опис поточної теми', onclick: () => { exportBox.value = JSON.stringify({ syrnykcast_look: 1, theme: state.theme, palette: state.palette, layout: state.layout }, null, 2); exportBox.select(); } }),
        el('button', { type: 'button', text: 'Застосувати вставлений опис', onclick: () => {
          try {
            const parsed = JSON.parse(exportBox.value);
            if (parsed?.syrnykcast_look !== 1) throw new Error('not a theme');
            if (catalogue.presets.some((preset) => preset.id === parsed.theme)) state.theme = parsed.theme;
            state.palette = parsed.palette && PALETTE_FIELDS.every(([key]) => look.parse(parsed.palette[key])) ? { light: Boolean(parsed.palette.light), ...Object.fromEntries(PALETTE_FIELDS.map(([key]) => [key, parsed.palette[key].toLowerCase()])) } : null;
            state.layout = { ...state.layout, ...(parsed.layout || {}) };
            custom.box.checked = Boolean(state.palette);
            drawGallery(); drawColours(); refresh();
            flash('Опис застосовано. Перегляньте результат і натисніть «Зберегти вигляд».');
          } catch { flash('Це не схоже на опис теми SyrnykCast.', true); }
        } }))),
    card('Власні стилі й блоки', field('Власний CSS', css, 'Діє на сторінках для глядачів, але не в адмінці: так зламаний стиль не закриє вам налаштування. Зовнішні файли браузер не завантажить.'),
      field('HTML над плеєром', header, 'Скрипти й небезпечні атрибути видаляються.'), field('HTML під плеєром', footer),
      el('p', { class: 'note', text: 'Глядачі можуть вимкнути ваш CSS і HTML для себе у вікні «Вигляд».' })),
    el('button', { class: 'primary', type: 'button', text: 'Зберегти вигляд', onclick: save }),
  ];
}

/** How often the panel asks whether the code was typed on Twitch. */
const CODE_CHECK_MS = 3000;

/**
 * Links a Twitch account with a code on twitch.tv/activate, through the shared public SyrnykCast
 * application: no keys of the site's own are needed (В-394).
 */
function codeLink(kind, box) {
  const who = kind === 'twitch_bot' ? 'акаунтом бота' : 'своїм основним акаунтом (каналом)';
  const path = `/api/v1/admin/accounts/${kind}/device`;
  let timer = null;
  const stop = () => { clearInterval(timer); timer = null; };
  const show = (state) => {
    if (!box.isConnected || !state) { stop(); return; }
    if (state.state === 'waiting') {
      const minutes = Math.max(1, Math.round((state.expires_at - Date.now()) / 60000));
      box.replaceChildren(el('div', { class: 'code-link stack' },
        el('p', {}, '1. Увійдіть на Twitch ', el('b', { text: who }), '.'),
        el('p', {}, '2. Відкрийте ', outsideLink(state.verification_uri, 'twitch.tv/activate'), ' і перевірте, що там цей код:'),
        el('span', { class: 'pair-code', text: state.user_code }),
        el('p', { class: 'note', text: `3. Натисніть «Activate», а потім «Authorize». Код діє ще ${minutes} хв. Сторінка оновиться сама.` }),
        el('div', { class: 'row' }, el('button', { type: 'button', text: 'Скасувати', onclick: async () => {
          stop();
          await api(path, { method: 'DELETE' }).catch(() => {});
          box.replaceChildren();
        } }))));
      return;
    }
    stop();
    if (state.state === 'linked') { flash(`Підключено: ${state.login}`); refresh(); return; }
    box.replaceChildren(el('p', { class: 'err', text: state.reason }));
  };
  return async () => {
    const state = await run(() => api(path, { method: 'POST' }), '');
    if (!state) return;
    stop();
    show(state);
    timer = setInterval(async () => show(await api(path).catch(() => null)), CODE_CHECK_MS);
  };
}

function accountsPanel() {
  const state = new Map(data.connections.map((item) => [item.platform, item]));
  const accounts = data.accounts.map((account) => {
    const [title, note] = ACCOUNT_TITLES[account.kind];
    const withCode = data.twitch_code && account.kind.startsWith('twitch_');
    const codeBox = el('div', { class: 'code-box' });
    const login = account.login ? `${account.login}${account.with_code ? ' · кодом' : ''}` : 'не підключено';
    return el('div', { class: 'stack' }, el('div', { class: 'list-row' }, el('div', { class: 'grow' }, el('b', { text: title }), el('div', { class: 'note', text: note })),
      el('span', { class: `pill ${account.login ? 'ok' : ''}`, text: login }),
      el('a', { href: `/auth/link/${account.kind}`, text: account.login ? 'Замінити' : 'Підключити' }),
      withCode ? el('button', { type: 'button', text: 'Кодом', title: 'Без власних ключів Twitch: код на twitch.tv/activate', onclick: codeLink(account.kind, codeBox) }) : null,
      account.login ? el('button', { class: 'danger', type: 'button', text: 'Відключити', onclick: async () => { if (confirm(`Відключити акаунт ${account.login}? Щоб повернути його, доведеться ввійти на платформі ще раз.`) && await run(() => api(`/api/v1/admin/accounts/${account.kind}`, { method: 'DELETE' }))) refresh(); } }) : null),
      codeBox);
  });
  const status = [...state.values()].map((item) => el('div', { class: 'list-row' }, el('b', { class: 'grow', text: item.platform }), el('span', { class: `pill ${item.connected ? 'ok' : 'bad'}`, text: item.detail })));
  const wrongAddress = security.local && security.local_url && location.origin !== security.local_url;
  const keysNote = data.twitch_code
    ? el('p', { class: 'note' }, '«Підключити» працює з ключами з розділу ', el('a', { href: '#login', text: '«Вхід»' }),
      '. Twitch можна підключити й без них — кнопкою «Кодом», через спільний застосунок SyrnykCast. Бот і канал мають бути підключені однаково.')
    : el('p', { class: 'note' }, 'Спершу збережіть ключі Twitch і YouTube у розділі ', el('a', { href: '#login', text: '«Вхід»' }), '.');
  return [card('Акаунти', keysNote,
    wrongAddress ? el('p', { class: 'err' }, 'Підключайте акаунти зі сторінки ', el('a', { href: `${security.local_url}/admin#accounts`, text: security.local_url }), ': сервіси повертають лише на адресу, записану в застосунку.') : null, ...accounts),
    card('Найпростіше: скриптом', el('p', { class: 'note', text: 'Скрипт проведе крок за кроком: перевірить ключі входу, відкриє потрібні сторінки, дочекається входу й перевірить, що бот — окремий акаунт, а не ваш канал. Запускайте в терміналі на комп\'ютері сервера, у теці SyrnykCast.' }),
      el('b', { text: 'Twitch' }), commandRow('scripts/bot/twitch.sh'), el('b', { text: 'YouTube' }), commandRow('scripts/bot/youtube.sh'),
      el('p', { class: 'note' }, 'Що вміє бот і як він модерує обидва чати — у ', el('a', { href: '/help#bots', text: 'довідці' }), '.')),
    card('Стан зв\'язку', ...(status.length ? status : [el('p', { class: 'note', text: 'Зв\'язок ще не встановлено.' })])),
    card('Як бот захищає акаунт', el('ul', {}, ...['Пересилає не більше 80 % дозволеного темпу Twitch.', 'Прибирає посилання, згадки й заборонені слова з кожного пересланого рядка.',
      'Один глядач не може надіслати через бота більше 3 рядків за 30 секунд.', 'Квоту YouTube розподіляє на день, частину залишає для банів.'].map((text) => el('li', { text }))),
      el('p', { class: 'note', text: 'Це зменшує ризик, але платформи самі вирішують, що порушує їхні правила.' }))];
}

/** «Кінозал»: settings and the films viewers ordered. */
async function cinemaPanel() {
  const settings = await api('/api/v1/admin/cinema');
  const enabled = check('Глядачі можуть замовляти фільми', settings.enabled);
  const anime = check('І повнометражне аніме (Kitsu)', settings.anime);
  const price = input(settings.film_price, { type: 'number', min: 0, max: 1000000 });
  const perPerson = input(settings.max_per_person, { type: 'number', min: 1, max: 10 });
  const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => run(() => api('/api/v1/admin/cinema', { method: 'PUT', body: {
    enabled: enabled.box.checked, anime: anime.box.checked, film_price: Number(price.value) || 0, max_per_person: Number(perPerson.value) || 1,
  } })) });
  const list = el('div', { class: 'stack' });
  const act = (id, body, done) => run(() => api(`/api/v1/admin/cinema/${encodeURIComponent(id)}`, { method: 'POST', body }), done).then((ok) => { if (ok) load(); });
  const row = (order) => {
    const when = el('input', { type: 'datetime-local', 'aria-label': 'Коли' });
    if (order.planned_for) when.value = new Date(order.planned_for - new Date().getTimezoneOffset() * 60000).toISOString().slice(0, 16);
    const planned = order.planned_for ? new Intl.DateTimeFormat('uk', { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(order.planned_for)) : 'на наступному етері';
    return el('div', { class: 'list-row' },
      el('div', { class: 'grow' }, el('b', { text: `${order.title}${order.year ? ` (${order.year})` : ''}` }),
        el('div', { class: 'note', text: `${order.person_name} · ${order.kind === 'anime' ? 'аніме' : 'фільм'}${order.minutes ? ` · ${order.minutes} хв` : ''} · ${order.state === 'watching' ? 'зараз дивимось' : planned}` })),
      el('div', { class: 'row' },
        order.state !== 'watching' ? el('button', { type: 'button', text: 'Зараз дивимось', onclick: () => act(order.id, { action: 'watching' }, 'Бот написав у чаті, що ви дивитеся.') }) : null,
        el('button', { type: 'button', text: 'Переглянуто', onclick: () => act(order.id, { action: 'watched' }, 'Позначено переглянутим.') }),
        when, el('button', { type: 'button', text: 'Запланувати', onclick: () => act(order.id, { action: 'plan', at: when.value ? new Date(when.value).getTime() : 0 }, 'Заплановано.') }),
        el('button', { class: 'danger', type: 'button', text: 'Прибрати', onclick: () => { if (confirm(`Прибрати «${order.title}»? Глядачеві повернеться оплата.`)) act(order.id, { action: 'remove' }, 'Прибрано, оплату повернуто.'); } })));
  };
  async function load() {
    const board = await api('/api/v1/cinema');
    const orders = [board.now, ...board.planned].filter(Boolean);
    fillBox(list, ...(orders.length ? orders.map(row) : [el('p', { class: 'note', text: 'Замовлень поки немає.' })]),
      board.watched.length ? el('p', { class: 'note', text: `Нещодавно переглянуто: ${board.watched.map((order) => order.title).join(', ')}.` }) : null);
  }
  load();
  return [
    card('Кінозал',
      el('p', { class: 'note', text: 'Глядачі шукають фільм у Wikidata чи повнометражне аніме в Kitsu (відкриті бази без ключів) і замовляють його на етер: фільмом місяця з третього рівня підписки або за валюту каналу. Ви плануєте, натискаєте «Зараз дивимось» — бот пише це в чат, а під етером з\'являється картка з постером.' }),
      enabled, anime,
      el('div', { class: 'grid-2' }, field('Ціна фільму у валюті каналу', price, 'Наприклад: 300.'), field('Скільки фільмів одна людина може чекати', perPerson)),
      el('div', { class: 'row' }, save)),
    card('Замовлені фільми', list, el('div', { class: 'row' }, el('button', { type: 'button', text: 'Оновити', onclick: load }))),
    card('Перегляд на інших платформах',
      el('p', { class: 'note', text: 'Фільм повністю показуйте лише на своєму сайті: на Twitch і YouTube за фільми швидко б\'ють за авторські права. Закривати картинку й звук окремо для кожної платформи вмітиме плагін RustTheater (у роботі).' })),
  ];
}

/** Video and music requests from YouTube: settings, the OBS player and the queue. */
async function requestsPanel() {
  const { settings, player_url: playerUrl, player_online: playerOnline, points_enabled: pointsEnabled } = await api('/api/v1/admin/requests');
  const enabled = check('Приймати замовлення відео й музики з YouTube', settings.enabled);
  const onlyLive = check('Лише під час етеру', settings.only_live);
  const announce = check('Бот пише в чаті «Зараз грає»', settings.announce);
  const num = (value, min, max) => input(value, { type: 'number', min, max });
  const maxQueue = num(settings.max_queue, 1, 100);
  const perPerson = num(settings.max_per_person, 1, 100);
  const blockMinutes = num(settings.block_minutes, 1, 60);
  const blockPrice = num(settings.block_price, 0, 1000000);
  const instantPrice = num(settings.instant_price ?? 0, 0, 1000000);
  const instantMax = num(settings.instant_max_s ?? 60, 5, 600);
  const player = copyRow('Адреса програвача для OBS', playerUrl, true);
  // Both cards save the same settings, so each button sends all of them.
  const saveAll = () => run(() => api('/api/v1/admin/requests', { method: 'PUT', body: {
    enabled: enabled.box.checked, only_live: onlyLive.box.checked, announce: announce.box.checked, max_queue: Number(maxQueue.value) || 20,
    max_per_person: Number(perPerson.value) || 3, block_minutes: Number(blockMinutes.value) || 10, block_price: Number(blockPrice.value) || 0,
    instant_price: Number(instantPrice.value) || 0, instant_max_s: Number(instantMax.value) || 60,
  } }));
  const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: saveAll });
  const saveInstant = el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: saveAll });
  const rotate = el('button', { type: 'button', text: 'Нова адреса', onclick: async () => {
    if (!confirm('Створити нову адресу? Стара в OBS перестане працювати, її треба буде замінити.')) return;
    const fresh = await run(() => api('/api/v1/admin/requests/player-key', { method: 'POST' }), 'Нову адресу створено. Вставте її в OBS.');
    if (fresh) player.box.value = fresh.player_url;
  } });
  const queueBox = el('div', { class: 'stack' });
  const loadQueue = async () => {
    const { queue } = await api('/api/v1/requests');
    queueBox.replaceChildren(...(queue.length ? queue.map((item) => el('div', { class: 'list-row' },
      el('div', { class: 'grow' }, el('b', { text: item.title || item.video_id }),
        el('div', { class: 'note', text: `${item.person_name} · ${Math.floor((item.end_s - item.start_s) / 60)}:${String((item.end_s - item.start_s) % 60).padStart(2, '0')}${item.instant ? ' · миттєво' : ''}${item.state === 'playing' ? ' · грає' : ''}` })),
      el('button', { type: 'button', text: item.state === 'playing' ? 'Пропустити' : 'Прибрати', onclick: async () => {
        const action = item.state === 'playing' ? 'skip' : 'remove';
        if (await run(() => api(`/api/v1/mod/requests/${encodeURIComponent(item.id)}/${action}`, { method: 'POST' }), `Готово. Невикористані ${item.instant ? 'бали' : 'хвилини'} повернулися глядачеві.`)) loadQueue();
      } })))
      : [el('p', { class: 'note', text: 'Черга порожня.' })]));
  };
  loadQueue();
  return [
    card('Замовлення відео й музики',
      el('p', { class: 'note', text: 'Глядачі замовляють шматок відео чи пісні з YouTube — від потрібного моменту до потрібного, — і він грає на етері через програвач в OBS. Хвилини беруться з підписки (розділ «Підписки»), а понад те — докуплені за валюту каналу. Що не дограло, повертається глядачеві.' }),
      enabled, onlyLive, announce,
      el('div', { class: 'grid-2' }, field('Найбільше в черзі', maxQueue), field('Найбільше від однієї людини', perPerson),
        field('Хвилин в одному блоці', blockMinutes), field('Ціна блоку у валюті каналу', blockPrice, 'Наприклад: 10 хвилин за 20.')),
      el('div', { class: 'row' }, save)),
    card('Миттєве відтворення за бали',
      el('p', { class: 'note', text: 'Глядач платить балами каналу, і відео чи звук з YouTube грає одразу, без черги. Звичайне замовлення, що грало, ставиться на паузу й потім грає далі з того самого місця. Одночасно грає лише одне миттєве відтворення. Працює через той самий програвач в OBS: якщо програвач не відповідає, сайт відмовляє й балів не списує. За недограну частину бали повертаються.' }),
      el('div', { class: 'grid-2' },
        field('Ціна хвилини, балів', instantPrice, '0 — вимкнено. Ціна рахується посекундно: 30 секунд за ціною 100 коштують 50.'),
        field('Найдовше відтворення, секунд', instantMax, 'Від 5 до 600. Типово 60.')),
      el('p', { class: 'note', text: 'Підказка до ціни: за годину етеру глядач заробляє бали за налаштуваннями в розділі «Нагороди» (типово 120, а з повідомленнями в чаті — 180).' }),
      pointsEnabled ? null : el('p', { class: 'err', text: 'Бали вимкнено (розділ «Нагороди» → «Бали»), тож миттєве відтворення глядачам не показується.' }),
      el('p', { class: playerOnline ? 'good' : 'err', text: playerOnline ? 'Програвач в OBS на зв\'язку.'
        : 'Програвач в OBS зараз не відповідає. Поки його немає, сайт відмовляє в миттєвому відтворенні й балів не списує. Додайте програвач у OBS за адресою з картки «Програвач в OBS» і тримайте OBS відкритим.' }),
      el('div', { class: 'row' }, saveInstant)),
    card('Програвач в OBS',
      el('ol', {}, ...['OBS → Джерела → + → Браузер.', 'Вставте адресу нижче, ширина 1920, висота 1080 (або як ваша сцена).',
        'Позначте «Керувати аудіо через OBS», щоб регулювати гучність у мікшері.', 'Поки нічого не грає, джерело прозоре.'].map((text) => el('li', { text }))),
      player.node,
      el('p', { class: 'note', text: 'У цій адресі є секретний ключ: з ним програвач позначає, що дограло. Нікому її не показуйте. Якщо вона потрапила в чужі руки, натисніть «Нова адреса».' }),
      el('p', { class: 'note', text: 'Відео грає у вбудованому програвачі YouTube без кукі (youtube-nocookie.com): нічого не завантажується на ваш сервер, і YouTube сам перевіряє, чи можна показувати відео на інших сайтах. Музика з YouTube на Twitch і YouTube може порушувати авторські права — це ваша відповідальність.' }),
      el('div', { class: 'row' }, rotate)),
    card('Черга', queueBox, el('div', { class: 'row' }, el('button', { type: 'button', text: 'Оновити', onclick: loadQueue }))),
  ];
}

/** Donations from Donatello: the owner's key, the state, and what is set where (В-395…В-397). */
/**
 * The board of supporters under the stream: on or off, and the people the
 * streamer hides — for example someone who left the community but still tops the list.
 */
async function supportBoardCard() {
  const settings = await api('/api/v1/admin/donatello/board');
  let hidden = [...settings.hidden];
  const shown = check('Показувати під етером картку «Підтримали канал»: найщедріші, останні донати й кнопку Donatello', settings.shown);
  const list = el('div', { class: 'stack' });
  const save = () => run(() => api('/api/v1/admin/donatello/board', { method: 'PUT', body: { shown: shown.box.checked, hidden } }), 'Збережено. Глядачі побачать зміни одразу.');
  const key = (name) => name.trim().toLowerCase();
  const draw = () => {
    const isHidden = (name) => hidden.some((item) => key(item) === key(name));
    const donors = settings.donors.length ? settings.donors : [];
    const rows = donors.map((donor, index) => el('div', { class: `list-row donor-row${isHidden(donor.name) ? ' is-hidden' : ''}` },
      el('span', { class: 'donor-rank', text: String(index + 1) }), el('span', { class: 'grow', text: donor.name }), el('span', { class: 'note', text: donor.amount }),
      el('button', { type: 'button', text: isHidden(donor.name) ? 'Повернути' : 'Приховати', onclick: async () => {
        hidden = isHidden(donor.name) ? hidden.filter((item) => key(item) !== key(donor.name)) : [...hidden, donor.name];
        if (await save()) draw();
      } })));
    const listed = (name) => donors.some((donor) => key(donor.name) === key(name));
    const gone = hidden.filter((name) => !listed(name));
    const recent = (settings.others || []).filter((name) => !isHidden(name));
    list.replaceChildren(...(rows.length ? rows : [el('p', { class: 'note', text: 'Donatello ще не віддав список донатерів. Він оновлюється раз на хвилину.' })]),
      ...recent.map((name) => el('div', { class: 'list-row donor-row' }, el('span', { class: 'grow', text: name }), el('span', { class: 'note', text: 'з останніх донатів' }),
        el('button', { type: 'button', text: 'Приховати', onclick: async () => { hidden = [...hidden, name]; if (await save()) draw(); } }))),
      ...gone.map((name) => el('div', { class: 'list-row donor-row is-hidden' }, el('span', { class: 'grow', text: name }), el('span', { class: 'note', text: 'приховано' }),
        el('button', { type: 'button', text: 'Повернути', onclick: async () => { hidden = hidden.filter((item) => key(item) !== key(name)); if (await save()) draw(); } }))));
  };
  const byName = input('', { maxLength: 40, placeholder: 'Ім\'я, як у Donatello' });
  const hideByName = el('button', { type: 'button', text: 'Приховати', onclick: async () => {
    const name = byName.value.trim();
    if (!name) { flash('Впишіть ім\'я донатера.', true); return; }
    if (!hidden.some((item) => key(item) === key(name))) hidden = [...hidden, name];
    if (await save()) { byName.value = ''; draw(); }
  } });
  draw();
  shown.box.addEventListener('change', save);
  return card('Дошка донатерів під етером',
    el('p', { text: 'Картка показує суму всіх донатів, десятку найщедріших і п\'ять останніх публічних донатів. Дані йдуть з Donatello раз на хвилину. Більше ніж десятьох найщедріших Donatello сайтові не називає, тож якщо когось із них приховати, у картці буде менше людей.' }),
    shown,
    el('h3', { text: 'Кого не показувати' }),
    el('p', { class: 'note', text: 'Натисніть «Приховати» біля людини, і вона зникне з обох списків на сайті. На самому Donatello нічого не змінюється. Тут видно лише десятьох найщедріших і тих, хто донатив останнім часом: решту можна приховати за іменем.' }),
    list,
    field('Приховати за іменем', byName), el('div', { class: 'row' }, hideByName),
    question('Хочу зробити свою гру чи віджет на цих даних', el('p', {}, 'Сторінка ', code('/api/v1/donatello/board'), ' вашого сайту віддає ці самі дані у форматі JSON (без прихованих людей): ',
      code('total'), ', ', code('count'), ', ', code('top'), ' (ім\'я й сума), ', code('recent'), ' і ', code('page_url'), '. Її можна читати зі своєї сторінки чи гри без ключа.')));
}

/**
 * What a subscriber of `step` shows (В-694): the step's own picture, the nearest lower step's
 * (dimmed, marked as borrowed), or the one default badge.
 */
function stepLook(images, step, size) {
  const image = stepPicture(images, step);
  if (!image) return el('span', { class: 'sub-badge subscriber' }, glyph(ROLE_GLYPHS.subscriber));
  const picture = el('img', { src: `/avatars/${image}`, alt: '', width: size, height: size });
  if (image !== images[step]) {
    picture.className = 'sub-borrowed';
    picture.title = 'Своєї картинки немає: показано картинку нижчого ступеня';
  }
  return picture;
}

/** «1 сирник», «3 сирники», «50 сирників» with the streamer's names for the channel's currency. */
function moneyText(amount, currency) {
  const form = new Intl.PluralRules('uk').select(amount);
  return `${amount} ${form === 'one' ? currency.name_one : form === 'few' ? currency.name_few : currency.name_many}`;
}

/** The channel's currency: its names, the rate and the icon. */
function currencyCard(currency) {
  const names = [currency.name_one, currency.name_few, currency.name_many].map((name) => input(name, { maxLength: 30 }));
  const english = [currency.name_en_one, currency.name_en_other].map((name) => input(name, { maxLength: 30 }));
  const rate = input(currency.per_hryvnia, { type: 'number', min: 1, max: 1000, step: 1 });
  const transfer = input(currency.transfer_details || '', { maxLength: 200, placeholder: 'Картка чи IBAN, отримувач' });
  let chosenIcon = currency.icon;
  const iconButtons = POINTS_ICONS.map((name) => {
    const button = el('button', { type: 'button', class: 'icon-choice', title: name, 'aria-pressed': String(name === chosenIcon) }, svgIcon(name));
    button.addEventListener('click', () => { chosenIcon = name; iconButtons.forEach((other) => other.setAttribute('aria-pressed', String(other === button))); });
    return button;
  });
  // Fields this card does not show keep their saved values.
  const read = () => ({ ...currency, transfer_details: transfer.value, name_one: names[0].value, name_few: names[1].value, name_many: names[2].value, name_en_one: english[0].value, name_en_other: english[1].value, per_hryvnia: Number(rate.value), icon: chosenIcon });
  const preview = el('p', { class: 'note' });
  const showPreview = () => { const now = read(); preview.textContent = `Так це виглядатиме: ${[1, 3, 50].map((amount) => moneyText(amount, now)).join(' · ')}. Донат 100 грн дасть ${moneyText(100 * (now.per_hryvnia || 1), now)}.`; };
  for (const control of [...names, rate]) control.addEventListener('input', showPreview);
  showPreview();
  return card('Валюта каналу',
    el('p', { text: 'Глядачі не бачать на сайті цін у гривнях: донат обмінюється на вашу валюту, а рівні підписки коштують у ній. Назвіть її як завгодно, наприклад «сирник», «сирники», «сирників».' }),
    el('div', { class: 'grid-2' }, field('Після 1, 21, 31', names[0]), field('Після 2, 3, 4', names[1]), field('Після 5…20 і 0', names[2]),
      field('Скільки дає одна гривня донату', rate, 'Найпростіше — 1: тоді 50 грн дають 50 одиниць.')),
    el('div', { class: 'grid-2' }, field('Англійською після 1', english[0]), field('Англійською після інших чисел', english[1])),
    el('div', {}, el('span', { class: 'note', text: 'Значок валюти на кнопці «Підписатися» й у гаманці:' }), el('div', { class: 'icon-choices' }, ...iconButtons)),
    preview,
    field('Переказ на картку чи IBAN (за бажанням)', transfer, 'Глядачі побачать це у вікні «Підписатися» разом зі своїм кодом для призначення платежу. Банк сайту нічого не повідомляє, тож такі гроші ви зараховуєте вручну в розділі людини. Перекази на рахунок ФОП у ПриватБанку сайт зараховує сам, якщо підключити його в розділі «ПриватБанк». Порожнє поле нічого не показує.'),
    el('p', { class: 'note' }, 'Назву балів каналу (наприклад, «нано-сирник», «нано-сирники», «нано-сирників») змінюють у розділі ', el('a', { href: '#rewards', text: '«Нагороди»' }), '.'),
    el('button', { class: 'primary', type: 'button', text: 'Зберегти валюту', onclick: () => run(() => api('/api/v1/admin/currency', { method: 'PUT', body: read() }), 'Валюту збережено.') }));
}

/** One line of the subscription journal in words. */
function journalLine(entry, tiers) {
  const [tier, second] = entry.detail.split(':');
  const name = tiers[Number(tier) - 1]?.name || `рівень ${tier}`;
  if (entry.action === 'granted') return Number(second) > 0 ? `Видано «${name}» на ${second} міс.` : `Рівень змінено на «${name}»`;
  if (entry.action === 'trial') return `Пробна «${name}» до ${new Intl.DateTimeFormat('uk', { dateStyle: 'long' }).format(new Date(Number(second)))}`;
  if (entry.action === 'revoked') return 'Підписку забрано';
  return `Примітка: ${entry.detail}`;
}

/** One person's wallet and subscription with the streamer's tools. */
async function personTools(person, tiers, currency, target) {
  const data = await api(`/api/v1/admin/subscriptions/people/${encodeURIComponent(person.id)}`);
  const refresh = () => personTools(person, tiers, currency, target);
  const status = data.status;
  const until = status ? new Intl.DateTimeFormat('uk', { dateStyle: 'long' }).format(new Date(status.expires_at)) : '';
  const tierSelect = el('select', { 'aria-label': 'Рівень' }, ...tiers.map((tier, index) => el('option', { value: String(index + 1), text: `${tier.name} (${moneyText(tier.price, currency)} на місяць)`, selected: status?.tier === index + 1 })));
  const months = input(status ? 0 : 1, { type: 'number', min: 0, max: 12, step: 1 });
  // Why the streamer gave it, for their own journal below (В-690).
  const grantNote = input('', { maxLength: 200, placeholder: 'Наприклад: переможець конкурсу 20.12' });
  const give = el('button', { class: 'primary', type: 'button', text: 'Видати', onclick: async () => {
    if (await run(() => api('/api/v1/admin/subscriptions/grant', { method: 'POST', body: { person_id: person.id, tier: Number(tierSelect.value), months: Number(months.value), note: grantNote.value } }), 'Готово.')) refresh();
  } });
  const revoke = status ? el('button', { class: 'danger', type: 'button', text: 'Забрати підписку', onclick: async () => {
    if (!confirm(`Забрати підписку в ${person.display_name}? Вона закінчиться зараз, валюта в гаманець не повернеться.`)) return;
    if (await run(() => api('/api/v1/admin/subscriptions/revoke', { method: 'POST', body: { person_id: person.id } }), 'Підписку забрано.')) refresh();
  } }) : null;
  // A trial ends by itself at the end of the chosen day, in the streamer's own time (requirement В-585).
  const dayAhead = (days) => {
    const day = new Date();
    day.setDate(day.getDate() + days);
    return `${day.getFullYear()}-${String(day.getMonth() + 1).padStart(2, '0')}-${String(day.getDate()).padStart(2, '0')}`;
  };
  const trialTier = el('select', { 'aria-label': 'Рівень пробної підписки' }, ...tiers.map((tier, index) => el('option', { value: String(index + 1), text: tier.name })));
  const trialEnd = input(dayAhead(7), { type: 'date', min: dayAhead(1), max: dayAhead(31) });
  const trial = status ? null : el('button', { type: 'button', text: 'Дати пробну', onclick: async () => {
    const [year, month, day] = trialEnd.value.split('-').map(Number);
    if (!year) { flash('Виберіть день, коли пробна підписка закінчиться.', true); return; }
    const until = new Date(year, month - 1, day, 23, 59, 59, 999).getTime();
    if (await run(() => api('/api/v1/admin/subscriptions/trial', { method: 'POST', body: { person_id: person.id, tier: Number(trialTier.value), until, note: grantNote.value } }), 'Пробну підписку видано.')) refresh();
  } });
  // A donation that went through on Donatello but never reached the wallet (requirement В-585).
  const paid = input('', { type: 'number', min: 1, step: 1, placeholder: '25' });
  const reason = input('', { maxLength: 120, placeholder: 'Наприклад: донат 25 грн 28.11 о 21:40, код з помилкою' });
  const willGet = el('p', { class: 'note' });
  const drawWillGet = () => {
    const hryvnias = Math.floor(Number(paid.value));
    willGet.textContent = hryvnias > 0 ? `До гаманця прийде ${moneyText(hryvnias * Math.max(1, currency.per_hryvnia), currency)}, як за звичайний донат.` : '';
  };
  paid.addEventListener('input', drawWillGet);
  const missed = el('button', { type: 'button', text: 'Зарахувати донат', onclick: async () => {
    if (await run(() => api('/api/v1/admin/wallet/missed-donation', { method: 'POST', body: { person_id: person.id, hryvnias: Math.floor(Number(paid.value)) || 0, reason: reason.value } }), 'Донат зараховано, причину записано в журнал.')) refresh();
  } });
  const amount = input('', { type: 'number', step: 1, placeholder: '100 або -50' });
  const note = input('', { maxLength: 120, placeholder: 'Наприклад: донат без коду 20.11' });
  const adjust = el('button', { type: 'button', text: 'Зарахувати чи списати', onclick: async () => {
    if (await run(() => api('/api/v1/admin/wallet/adjust', { method: 'POST', body: { person_id: person.id, amount: Number(amount.value), note: note.value } }), 'Гаманець змінено.')) refresh();
  } });
  const kinds = { donation: 'донат', subscription: 'підписка', owner: 'від стримера', gift: 'подарунок' };
  target.replaceChildren(el('div', { class: 'stack person-tools' },
    el('div', { class: 'list-row' }, el('strong', { class: 'grow', text: person.display_name }), el('span', { class: 'pill', text: `У гаманці: ${moneyText(data.balance, currency)}` })),
    el('p', { class: status ? 'good' : 'note', text: !status ? 'Підписки зараз немає.' : status.trial
      ? `Пробна підписка «${status.tier_name}» до ${until}: закінчиться сама. Хвилин замовлень лишилося: ${Math.floor(status.request_seconds / 60)}, фільмів: ${status.films}.`
      : `${status.tier_name} до ${until}, місяців разом: ${status.months}. Цього місяця лишилося хвилин замовлень: ${Math.floor(status.request_seconds / 60)}, фільмів: ${status.films}.` }),
    el('h3', { text: 'Видати підписку чи змінити рівень' }),
    el('p', { class: 'note', text: 'Безплатно для глядача. Щоб лише змінити рівень чинної підписки (вище чи нижче), поставте 0 місяців: кінець лишиться той самий, а вже використані хвилини цього місяця — використаними.' }),
    el('div', { class: 'grid-2' }, field('Рівень', tierSelect), field('Місяців', months, 'Від 0 до 12.')),
    field('Примітка для себе', grantNote, 'За бажанням. Її видно лише вам, у списку «Що змінювали» нижче; діє й для пробної підписки.'),
    el('div', { class: 'row' }, give, revoke),
    trial ? el('h3', { text: 'Пробна підписка' }) : null,
    trial ? el('p', { class: 'note', text: 'Безплатно для глядача, до вибраного дня включно, потім закінчується сама. Місяці підписки вона не додає. Якщо глядач потім купить підписку, вона продовжить пробну.' }) : null,
    trial ? el('div', { class: 'grid-2' }, field('Рівень', trialTier), field('Останній день', trialEnd, 'Від завтра до 31 дня наперед.')) : null,
    trial,
    el('h3', { text: 'Донат не дійшов до гаманця' }),
    el('p', { class: 'note', text: 'Глядач заплатив на Donatello, а гаманець не поповнився: наприклад, код у повідомленні з помилкою. Впишіть суму в гривнях, як її показує Donatello, і що сталося. Валюта прийде за вашим курсом, а причина з\'явиться в історії гаманця й у журналі дій.' }),
    el('div', { class: 'grid-2' }, field('Скільки заплатив, грн', paid), field('Причина', reason)),
    willGet, missed,
    el('h3', { text: 'Гаманець' }),
    el('p', { class: 'note', text: 'Ручна зміна з іншої причини: подарунок, повернення, виправлення помилки. Мінус списує. Примітку видно в історії гаманця й у журналі дій.' }),
    el('div', { class: 'grid-2' }, field(`Скільки (${currency.name_many})`, amount), field('Примітка', note)),
    adjust,
    data.journal?.length ? el('details', { class: 'plain-question' }, el('summary', { text: 'Що змінювали в підписці' }), el('ul', { class: 'wallet-history' }, ...data.journal.map((entry) =>
      el('li', { class: 'wallet-entry' }, el('span', { class: 'grow', text: `${journalLine(entry, tiers)} · ${entry.actor} · ${formatTime(entry.at)}` }))))) : null,
    data.history.length ? el('details', { class: 'plain-question' }, el('summary', { text: 'Історія гаманця' }), el('ul', { class: 'wallet-history' }, ...data.history.map((entry) =>
      el('li', { class: 'wallet-entry' }, el('span', { class: 'grow', text: `${kinds[entry.kind] || entry.kind}${entry.detail?.manual ? ' (зараховано вручну)' : ''}${entry.detail?.note ? `: ${entry.detail.note}` : ''}${entry.detail?.to ? `, отримувач: ${entry.detail.to}` : ''} · ${formatTime(entry.at)}` }),
        el('strong', { text: `${entry.amount > 0 ? '+' : '−'}${moneyText(Math.abs(entry.amount), currency)}` }))))) : null));
}

/** Search by name, then the person's tools. */
function peopleTools(tiers, currency) {
  const search = input('', { type: 'search', placeholder: 'Ім\'я глядача чи код SC-…', 'aria-label': 'Пошук глядача' });
  const found = el('div', { class: 'stack-tight' });
  const chosen = el('div', {});
  const open = (person) => { found.replaceChildren(); personTools(person, tiers, currency, chosen).catch((error) => flash(error.message, true)); };
  const lookUp = async () => {
    if (!search.value.trim()) { found.replaceChildren(); return; }
    const people = await api(`/api/v1/admin/people?q=${encodeURIComponent(search.value)}`);
    found.replaceChildren(...(people.length ? people.slice(0, 8).map((person) => el('div', { class: 'list-row' }, el('span', { class: 'grow', text: person.display_name }),
      el('button', { type: 'button', text: 'Відкрити', onclick: () => open(person) }))) : [el('p', { class: 'note', text: 'Нікого не знайдено.' })]));
  };
  search.addEventListener('input', () => { clearTimeout(search.timer); search.timer = setTimeout(() => lookUp().catch(() => {}), 250); });
  const node = card('Глядач: гаманець і підписка', field('Знайти людину', search), found, chosen);
  node.find = (name) => { search.value = name; lookUp().then(() => node.scrollIntoView({ behavior: 'smooth', block: 'start' })).catch(() => {}); };
  return node;
}

/** The wallet and subscriptions: how it works, currency, tiers, tools, badges, subscribers. */
async function subscriptionsPanel() {
  const { settings, currency, donatello_connected: connected, subscribers, free_site: freeSite } = await api('/api/v1/admin/subscriptions');
  const enabled = check('Увімкнути підписки: показувати глядачам кнопку «Підписатися» з гаманцем і рівнями', settings.enabled);
  const rows = settings.tiers.map((tier) => {
    const name = input(tier.name, { maxLength: 32 });
    const price = input(tier.price, { type: 'number', min: 1, step: 1 });
    const minutes = input(tier.request_minutes, { type: 'number', min: 0, max: 600, step: 1 });
    // The multiplier is typed as on Twitch, «1,2», and stored in percent.
    const percent = input(tier.points_percent / 100, { type: 'number', min: 1, max: 3, step: 0.05 });
    const film = check('Один фільм на місяць замість хвилин', tier.film);
    const stickers = check('Наліпки й GIF', tier.stickers);
    const node = el('section', { class: 'tier-edit' }, el('div', { class: 'grid-2' }, field('Назва', name), field(`Ціна на місяць (${currency.name_many})`, price, 'Кожен наступний рівень дорожчий за попередній.'),
      field('Хвилин замовлень відео й музики на місяць', minutes), field('Множник балів за перегляд', percent, '1 — як без підписки. Як на Twitch: рівень 1 — 1,2, рівень 2 — 1,4, рівень 3 — 2.')), el('div', { class: 'row' }, stickers, film));
    node.read = () => ({ name: name.value, price: Number(price.value), request_minutes: Number(minutes.value), points_percent: Math.round(Number(percent.value) * 100), film: film.box.checked, stickers: stickers.box.checked });
    return node;
  });
  const images = [...(settings.badge_images || [])];
  const badges = el('div', { class: 'sub-steps' });
  const drawBadges = () => badges.replaceChildren(...SUB_STEP_MONTHS.map((months, step) => {
    const file = fileInput();
    file.addEventListener('change', async () => {
      if (!file.files[0]) return;
      const result = await run(() => upload('/api/v1/admin/achievements/image', file.files[0], 'auto'), 'Картинку завантажено. Натисніть «Зберегти».');
      if (result?.hash) { images[step] = result.hash; drawBadges(); }
    });
    return el('div', { class: 'sub-step' }, stepLook(images, step, 28), el('span', { text: `${months} міс.` }),
      el('label', { class: 'button-like', title: 'Своя картинка для цього ступеня' }, 'Замінити', file),
      images[step] ? el('button', { type: 'button', class: 'ghost', text: 'Повернути', onclick: () => { images[step] = null; drawBadges(); } }) : null);
  }));
  drawBadges();
  const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => run(() => api('/api/v1/admin/subscriptions', { method: 'PUT', body: {
    enabled: enabled.box.checked, tiers: rows.map((row) => row.read()), badge_images: images,
  } }), 'Збережено.') });
  const tools = peopleTools(settings.tiers, currency);
  return [
    freeSite ? card('Сайт безплатний', el('p', { class: 'err' }, 'Поки в розділі ', el('a', { href: '#site', text: '«Сайт»' }),
      ' увімкнено «Сайт повністю безплатний», глядачі не бачать ні підписок, ні гаманця. Тут можна спокійно готувати рівні: вони запрацюють, щойно ви вимкнете перемикач.')) : null,
    card('Як це працює',
      connected ? null : el('p', { class: 'err' }, 'Спершу підключіть Donatello в розділі ', el('a', { href: '#donatello', text: '«Donatello»' }), ', банку в розділі ', el('a', { href: '#monobank', text: '«monobank»' }), ' чи рахунок ФОП у розділі ', el('a', { href: '#privatbank', text: '«ПриватБанк»' }), ' з реквізитами нижче: через них глядачі поповнюють гаманці.'),
      steps('Глядач входить на сайт і натискає «Підписатися» під етером. Там видно його гаманець, особистий код (наприклад, SC-7F3K9Q) і ваші рівні.',
        'Щоб поповнити гаманець, глядач вписує код у повідомлення до донату на вашій сторінці Donatello й надсилає будь-яку суму. Сервер перевіряє донати кожні 10 секунд, навіть коли етеру немає, і зараховує валюту каналу за курсом із картки «Валюта каналу». Ім\'я в Donatello значення не має: людину знаходить саме код.',
        'З гаманця глядач сам купує будь-який рівень на 1–12 місяців, продовжує підписку чи покращує її до вищого рівня. Покращення коштує різницю в ціні за вже оплачений час.',
        'Хвилини замовлень і фільм даються на кожен оплачений місяць окремо: рік наперед не дасть 12 фільмів одразу. Після покращення вже використані хвилини лишаються використаними.',
        'Якщо сервер був вимкнений, після запуску він дочитає пропущені донати (до двохсот) і зарахує коди з них, не засмічуючи чат старими донатами.'),
      question('Що, як глядач забув вписати код?', el('p', { text: 'Тоді донат лишається звичайним донатом. Знайдіть людину в картці «Глядач: гаманець і підписка» й зарахуйте суму за курсом. Там само можна видати підписку, змінити рівень чи забрати її.' }))),
    currencyCard(currency),
    card('Рівні', enabled, ...rows, save),
    tools,
    card('Значки підписників', el('p', { text: 'За замовчуванням у всіх підписників один значок. Для будь-якого ступеня можна поставити свою картинку — лише власну або вільну від авторських обмежень. Ступінь без своєї картинки показує картинку найближчого нижчого ступеня.' }), badges),
    card('Підписники зараз', subscribers.length ? el('div', { class: 'stack' }, ...subscribers.map((person) => el('div', { class: 'list-row' },
      stepLook(images, person.badge, 16), el('span', { class: 'grow', text: person.name }),
      el('span', { class: 'note', text: `${person.tier_name}, місяців: ${person.months}` }),
      el('button', { type: 'button', text: 'Керувати', onclick: () => tools.find(person.name) })))) : el('p', { class: 'note', text: 'Поки нікого.' })),
  ];
}

async function donatelloPanel() {
  const status = await api('/api/v1/admin/donatello');
  const li = (...parts) => el('li', {}, ...parts);
  const key = input('', { type: 'password', autocomplete: 'off', spellcheck: false, placeholder: status ? 'Збережено. Вставте новий, щоб замінити' : '' });
  const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти й перевірити', onclick: async () => {
    if (!key.value.trim()) { flash('Вставте ключ API з панелі Donatello.', true); return; }
    if (await run(() => api('/api/v1/admin/donatello', { method: 'PUT', body: { token: key.value } }), 'Ключ перевірено й збережено.')) show('donatello');
  } });
  const remove = status ? el('button', { class: 'danger', type: 'button', text: 'Відключити', onclick: async () => {
    if (!confirm('Відключити Donatello? Нові донати перестануть з\'являтися в чаті й сповіщеннях.')) return;
    if (await run(() => api('/api/v1/admin/donatello', { method: 'DELETE' }), 'Donatello відключено.')) show('donatello');
  } }) : null;
  const state = status
    ? el('div', { class: 'list-row' }, el('b', { class: 'grow', text: status.nickname ? `Акаунт Donatello: ${status.nickname}` : 'Ключ збережено' }),
      el('span', { class: `pill ${status.connected ? 'ok' : status.error ? 'bad' : ''}`, text: status.connected ? 'працює' : status.error ? 'помилка' : 'перевіряю…' }))
    : el('p', { class: 'note', text: 'Ще не підключено.' });
  return [
    card('Донати з Donatello',
      el('p', { class: 'note', text: 'Кожен новий донат з\'являється в чаті рядком «Підтримка», а на Twitch і YouTube іде так само, як інші сповіщення каналу. Сповіщення на екрані етеру показує віджет самого Donatello, налаштований на donatello.to; наші сповіщення можна ввімкнути в розділі «Сповіщення», якщо прибрати віджет Donatello з OBS.' }),
      state, status?.error ? el('p', { class: 'err', text: status.error }) : null,
      status?.error ? donatelloAiReport(status.error) : null,
      status?.page ? el('p', {}, 'Сторінка для донатів: ', outsideLink(`https://donatello.to/${status.page}`, `donatello.to/${status.page}`)) : null,
      donatelloManual(status)),
    card('Ключ API',
      el('ol', {}, li('Увійдіть на donatello.to.'), li('Відкрийте ', outsideLink('https://donatello.to/panel/doc-api', 'панель → API'), ' і скопіюйте токен.'),
        li('Вставте його сюди й натисніть «Зберегти й перевірити». Донати, зроблені до цього, не з\'являться.')),
      field('Ключ API Donatello', key, 'Сервер зберігає його зашифрованим і більше ніде не показує. Не надсилайте ключ у чат чи листом. Або скриптом: scripts/donatello.sh'),
      el('div', { class: 'row' }, save, remove)),
    await donatelloCallbackCard(),
    ...await lazy('./admin-donatello.js', 'donatelloExtras')(Boolean(status), () => show('donatello')),
    status ? await supportBoardCard() : null,
    await qrCodesCard(),
    card('Що налаштовується де',
      el('ul', {},
        li('Тут, у SyrnykCast: рядок у чаті, дошка «Підтримали канал» під етером і, за бажанням, наші сповіщення «Підтримка» — розділ ', el('a', { href: '#alerts', text: '«Сповіщення»' }), ', позначка «Донати Donatello показувати нашими сповіщеннями».'),
        li('На donatello.to: сторінка донатів, їхні віджети й цілі. API Donatello читає дані й надсилає донати колбеком, а налаштувань самого Donatello звідси змінити не можна.'),
        li('Якщо лишаєте в OBS віджет Donatello, зніміть ту позначку: донат не з\'явиться на екрані двічі, а в чаті рядок лишиться.'))),
  ];
}

/** QR codes for the stream screen (В-580): the site and the Donatello page, each as its own OBS page. */
async function qrCodesCard() {
  const codes = await api('/api/v1/qr');
  const shown = [['site', 'Сайт'], ['donatello', 'Donatello'], ['envelope', 'Конверт ПриватБанку']].filter(([key]) => codes[key]);
  return card('QR-коди для екрана етеру',
    el('p', { class: 'note', text: 'Глядач наводить камеру телефона на код і відкриває ваш сайт чи сторінку донатів. Додайте адресу в OBS як «Браузер» (Browser Source): код заповнює висоту джерела, тож розмір задається самим джерелом. Фон прозорий, код на білій картці з адресою під ним.' }),
    el('div', { class: 'qr-previews' }, ...shown.map(([key, name]) => qrSvg(codes[key], { label: codes[key].label, title: `${name}: ${codes[key].url}` }))),
    ...shown.map(([key, name]) => copyRow(`${name}: адреса для OBS`, `${location.origin}/qr${key === 'site' ? '' : `?for=${key}`}`).node),
    codes.donatello ? null : el('p', { class: 'note', text: 'Код сторінки донатів з\'явиться, коли Donatello буде підключено й він назве вашу сторінку.' }));
}

/** «Скопіювати опис для ШІ» (В-758) when the last Donatello check failed. */
function donatelloAiReport(error) {
  return aiReportButton({
    problem: () => ({
      place: 'Панель автора → Підключення → Donatello',
      doing: 'Сервер SyrnykCast перевіряє нові донати через API Donatello ключем автора.',
      expected: 'Нові донати з\'являються в чаті й сповіщеннях.',
      happened: error,
      checks: [{ level: 'error', title: error, detail: '' }],
      log: '',
    }),
    send: (body) => api('/api/v1/admin/ai-report', { method: 'POST', body }),
  });
}

/** «Вручну» (В-757) for Donatello: what the key connected and how to change it without the form. */
function donatelloManual(status) {
  const result = status
    ? { level: status.connected ? 'ok' : status.error ? 'error' : 'info', title: status.connected ? 'Ключ працює, донати перевіряються.' : status.error || 'Перша перевірка ще не закінчилася.', detail: '' }
    : { level: 'info', title: 'Ключ API ще не збережено.', detail: '' };
  return manualPanel({
    did: [
      ['Акаунт Donatello', status?.nickname],
      ['Сторінка для донатів', status?.page ? `donatello.to/${status.page}` : null],
      ['Як сервер дізнається про донати', status ? 'перевіряє API Donatello раз на 10 секунд; з миттєвими донатами Donatello ще й надсилає кожен донат сам' : null],
      ['Де ключ', status ? 'у базі сервера, зашифрований; ніде не показується' : null],
    ],
    commands: ['scripts/donatello.sh', 'scripts/donatello.sh --off'],
    services: ['syrnykcast', 'donatello.to'],
    state: [['Остання вдала перевірка', status?.checked_at ? formatTime(status.checked_at) : null], ['Помилка', status?.error || null]],
    checks: [result],
    change: [
      'Перша команда питає ключ API і зберігає його так само, як форма «Ключ API» нижче: ключ не з\'являється на екрані, в історії терміналу чи в списку процесів. Друга відключає Donatello.',
      'Скрипт запускають у теці SyrnykCast на комп\'ютері, де працює сервер.',
      'Якщо пише, що ключ не підходить, створіть новий токен на donatello.to (панель → API) і збережіть ще раз: старий після цього не працює.',
      'Сторінка, віджети й цілі змінюються лише на donatello.to: звідси їх не змінити.',
    ],
  });
}

/** Instant donations (В-543): Donatello sends each donation the moment it is made. */
async function donatelloCallbackCard() {
  const setup = await api('/api/v1/admin/donatello/callback');
  const li = (...parts) => el('li', {}, ...parts);
  const on = el('button', { class: setup.enabled ? '' : 'primary', type: 'button', text: setup.enabled ? 'Створити новий ключ' : 'Увімкнути миттєві донати', onclick: async () => {
    if (setup.enabled && !confirm('Новий ключ замінить старий, і його треба буде вставити в Donatello ще раз. Продовжити?')) return;
    if (await run(() => api('/api/v1/admin/donatello/callback', { method: 'POST' }), 'Готово. Вставте адресу й ключ у Donatello.')) show('donatello');
  } });
  const off = setup.enabled ? el('button', { class: 'danger', type: 'button', text: 'Вимкнути', onclick: async () => {
    if (!confirm('Вимкнути миттєві донати? Донати й далі приходитимуть перевіркою раз на 10 секунд, якщо збережено ключ API.')) return;
    if (await run(() => api('/api/v1/admin/donatello/callback', { method: 'DELETE' }), 'Миттєві донати вимкнено.')) show('donatello');
  } }) : null;
  return card('Миттєві донати (колбеки)',
    el('p', { class: 'note', text: 'Donatello сам надсилає кожен донат на ваш сайт у ту ж секунду, без чекання до наступної перевірки. Потрібно, щоб сайт був доступний з інтернету за вашим доменом (HTTPS): до сайту лише в домашній мережі Donatello не достукається. Перевірка раз на 10 секунд лишається запасним шляхом і підхоплює донати, що прийшли, поки сайт був вимкнений; один донат ніколи не показується двічі.' }),
    el('ol', {},
      li('Натисніть «Увімкнути миттєві донати» нижче.'),
      li('На donatello.to відкрийте ', outsideLink('https://donatello.to/panel/doc-api', 'панель → API'), ', вкладка «Колбеки».'),
      li('Увімкніть перемикач і залиште метод POST.'),
      li('Скопіюйте ключ звідси в поле «API Key», а адресу — у поле з адресою.'),
      li('Натисніть «Тестове повідомлення»: у чаті має з\'явитися пробний донат.')),
    setup.enabled ? copyRow('Адреса (поле з адресою в Donatello)', setup.url).node : null,
    setup.enabled ? copyRow('Ключ (поле «API Key» в Donatello)', setup.key || '', true).node : null,
    setup.enabled ? el('p', { class: 'note', text: 'Сервер зберігає ключ зашифрованим. Не показуйте його на етері: хто знає ключ, той може надсилати на сайт несправжні донати. Тоді створіть новий.' }) : null,
    setup.enabled ? el('p', { class: 'note', text: setup.last_at ? `Останній донат через колбек: ${formatTime(setup.last_at)}.` : 'Від Donatello ще нічого не надходило.' }) : null,
    el('div', { class: 'row' }, on, off));
}

function actionSelect(current) {
  const kind = current?.kind || 'allow';
  const select = el('select', {}, ...ACTIONS.map(([value, label]) => el('option', { value, text: label, selected: value === kind })));
  const seconds = input(current?.seconds || 600, { type: 'number', min: 1, 'aria-label': 'Секунд' });
  const sync = () => { seconds.hidden = select.value !== 'timeout'; };
  select.addEventListener('change', sync);
  sync();
  const box = el('div', { class: 'stack' }, select, seconds);
  box.read = () => (select.value === 'timeout' ? { kind: 'timeout', seconds: Number(seconds.value) || 600 } : { kind: select.value });
  return box;
}

function ruleCard(rule, remove) {
  const patterns = el('textarea', { value: rule.patterns.join('\n'), rows: 3, spellcheck: false });
  const exceptions = el('textarea', { value: (rule.exceptions || []).join('\n'), rows: 2, spellcheck: false });
  const selects = { twitch: actionSelect(rule.twitch), youtube: actionSelect(rule.youtube), syrnykcast: actionSelect(rule.syrnykcast) };
  const lines = (node) => node.value.split('\n').map((line) => line.trim()).filter(Boolean);
  const node = card(rule.id, field('Слова, кожне з нового рядка', patterns, 'Зірочка в кінці означає будь-яке закінчення: кацап*'), field('Винятки', exceptions, 'Точне написання, наприклад прізвища й назви міст'),
    el('div', { class: 'grid-2' }, field('Twitch', selects.twitch), field('YouTube', selects.youtube), field('Цей сайт', selects.syrnykcast)),
    el('button', { class: 'danger', type: 'button', text: 'Видалити правило', onclick: remove }));
  node.read = () => ({ id: rule.id, patterns: lines(patterns), exceptions: lines(exceptions), twitch: selects.twitch.read(), youtube: selects.youtube.read(), syrnykcast: selects.syrnykcast.read() });
  return node;
}

async function wordsPanel() {
  let cards = [];
  const box = el('div', {});
  const draw = () => box.replaceChildren(...cards);
  const add = (rule) => { const node = ruleCard(rule, () => { cards = cards.filter((item) => item !== node); draw(); }); cards.push(node); };
  (await api('/api/v1/admin/rules')).forEach(add);
  draw();
  const read = () => cards.map((node) => node.read()).filter((rule) => rule.patterns.length);
  const base = read();
  const save = async () => {
    const merged = async () => mergeList(base, read(), await api('/api/v1/admin/rules'), (rule) => rule.id);
    if (await run(async () => api('/api/v1/admin/rules', { method: 'PUT', body: await merged() }))) show('words');
  };
  return [isOwner ? languageCard() : null, el('p', { class: 'note', text: 'Користувачам можна дозволити обхід фільтра в розділі «Люди й ролі».' }), box,
    el('div', { class: 'row' }, el('button', { type: 'button', text: 'Додати правило', onclick: () => { add({ id: `rule-${Date.now()}`, patterns: [], exceptions: [] }); draw(); } }),
      el('button', { class: 'primary', type: 'button', text: 'Зберегти всі', onclick: save }))];
}

/** Messages the filters removed, with ban, timeout, immunity and dismiss for each. */
function caughtPanel() {
  const { node, reload } = filterQueueView(me.viewer.permissions);
  const immune = el('div', {});
  const loadImmune = async () => {
    const rows = await api('/api/v1/mod/filter-immunity');
    immune.replaceChildren(...(rows.length ? rows.map((row) => el('div', { class: 'list-row' },
      el('span', { class: 'grow', text: `${row.display_name || row.account_id} (${row.platform}) · ${row.added_by}, ${formatTime(row.added_at)}` }),
      el('button', { type: 'button', text: 'Забрати імунітет', onclick: async () => {
        await run(() => api('/api/v1/mod/filter-immunity', { method: 'DELETE', body: { platform: row.platform, account_id: row.account_id } }));
        loadImmune();
        reload();
      } }))) : [el('p', { class: 'note', text: 'Поки нікого.' })]));
  };
  loadImmune().catch(() => {});
  return [card('Видалено фільтром', node,
      el('p', { class: 'note', text: 'Записи зникають самі через 30 днів. Бан і таймаут діють там, де написано повідомлення, і на цьому сайті.' })),
    card('Імунітет від заборонених слів', el('p', { class: 'note', text: 'Акаунти Twitch і YouTube, яких фільтр слів більше не чіпає. Повідомлення від них на інші платформи все одно проходять фільтр тієї платформи. Людей цього сайту видно в розділі «Люди й ролі» (позначка «Може обходити фільтр слів»), а дозволи мови — у розділі «Заборонені слова».' }), immune)];
}

const svgIcon = (name) => { const node = document.createElementNS('http://www.w3.org/2000/svg', 'svg'); node.setAttribute('class', 'icon'); node.setAttribute('aria-hidden', 'true'); const use = document.createElementNS('http://www.w3.org/2000/svg', 'use'); use.setAttribute('href', `/assets/icons.svg#${name}`); node.append(use); return node; };
const achievementLook = (item) => (item.image ? el('img', { class: 'achievement-picture', src: `/avatars/${item.image}`, alt: '', width: 32, height: 32 }) : svgIcon(item.icon));

/** The form for the streamer's own achievement: a title, a few words, and an icon or a picture. */
function achievementForm(icons, item, onSaved, onCancel) {
  const title = input(item?.title, { maxLength: 48, placeholder: 'Встановити Linux' });
  const description = input(item?.description, { maxLength: 200, placeholder: 'За перехід на вільну систему' });
  let chosenIcon = item?.icon || icons[0];
  let image = item?.image || null;
  const preview = el('div', { class: 'achievement-preview' });
  const showPreview = () => preview.replaceChildren(achievementLook({ icon: chosenIcon, image }), el('strong', { text: title.value || 'Назва' }));
  const iconButtons = icons.map((name) => {
    const button = el('button', { type: 'button', class: 'icon-choice', title: name, 'aria-pressed': String(name === chosenIcon && !image) }, svgIcon(name));
    button.addEventListener('click', () => { chosenIcon = name; image = null; iconButtons.forEach((other) => other.setAttribute('aria-pressed', String(other === button))); showPreview(); });
    return button;
  });
  const file = fileInput();
  const mode = modeSelect();
  file.addEventListener('change', async () => {
    if (!file.files[0]) return;
    const result = await run(() => upload('/api/v1/admin/achievements/image', file.files[0], mode.value), 'Картинку завантажено.');
    if (result?.hash) { image = result.hash; iconButtons.forEach((button) => button.setAttribute('aria-pressed', 'false')); showPreview(); }
  });
  title.addEventListener('input', showPreview);
  showPreview();
  const save = async () => {
    const body = { title: title.value, description: description.value, icon: image ? '' : chosenIcon, image };
    const path = item ? `/api/v1/admin/achievements/${encodeURIComponent(item.id)}` : '/api/v1/admin/achievements';
    if (await run(() => api(path, { method: item ? 'PUT' : 'POST', body }))) onSaved();
  };
  return el('div', { class: 'stack' }, preview, field('Назва', title), field('За що', description),
    field('Значок', el('div', { class: 'icon-choices' }, ...iconButtons)),
    field('Або своя картинка', el('div', { class: 'row' }, file, mode), 'PNG, GIF або WebP, як для емоджі. Лише власні або стокові з ліцензією, без згенерованих.'),
    el('div', { class: 'row' }, el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: save }), onCancel ? el('button', { type: 'button', text: 'Скасувати', onclick: onCancel }) : null));
}

/** Who holds an own achievement, and giving it to somebody found by name. */
function holdersBox(item) {
  const list = el('div', {});
  const load = async () => {
    const holders = await api(`/api/v1/admin/achievements/${encodeURIComponent(item.id)}/holders`);
    list.replaceChildren(...(holders.length ? holders.map((holder) => el('div', { class: 'list-row' }, el('span', { class: 'grow', text: `${holder.display_name} · ${formatTime(holder.earned_at)}` }),
      el('button', { type: 'button', text: 'Забрати', onclick: async () => { await run(() => api(`/api/v1/admin/achievements/${encodeURIComponent(item.id)}/revoke`, { method: 'POST', body: { person_id: holder.id } })); load(); } }))) : [el('p', { class: 'note', text: 'Ще ні в кого.' })]));
  };
  const search = input('', { type: 'search', placeholder: 'Ім\'я людини', 'aria-label': 'Пошук людини' });
  const found = el('div', {});
  search.addEventListener('input', () => {
    clearTimeout(search.timer);
    search.timer = setTimeout(async () => {
      if (!search.value.trim()) { found.replaceChildren(); return; }
      const asked = search.value;
      const people = await api(`/api/v1/admin/people?q=${encodeURIComponent(asked)}`);
      if (asked !== search.value) return;
      found.replaceChildren(...people.slice(0, 8).map((person) => el('div', { class: 'list-row' }, el('span', { class: 'grow', text: person.display_name }),
        el('button', { class: 'primary', type: 'button', text: 'Дати', onclick: async () => { await run(() => api(`/api/v1/admin/achievements/${encodeURIComponent(item.id)}/grant`, { method: 'POST', body: { person_id: person.id } }), `Досягнення «${item.title}» видано: ${person.display_name}.`); load(); } }))));
    }, 250);
  });
  load().catch(() => {});
  return el('div', { class: 'stack' }, el('h3', { text: 'У кого є' }), list,
    // The search needs the right to see people; a helper without it gives achievements from the chat.
    ...(me.viewer.permissions.includes('manage_roles') ? [field('Дати людині', search), found] : [el('p', { class: 'note', text: 'Дати досягнення можна з картки людини в чаті.' })]));
}

async function achievementsPanel() {
  const { achievements, icons } = await api('/api/v1/achievements');
  const builtIn = achievements.filter((item) => item.automatic);
  const own = achievements.filter((item) => !item.automatic);
  const reload = () => show('achievements');
  const ownCards = own.map((item) => {
    const body = el('div', { class: 'stack' });
    const view = () => body.replaceChildren(el('div', { class: 'achievement-preview' }, achievementLook(item), el('div', { class: 'stack-tight' }, el('strong', { text: item.title }), el('span', { class: 'note', text: item.description }))),
      el('div', { class: 'row' }, el('button', { type: 'button', text: 'Змінити', onclick: () => body.replaceChildren(achievementForm(icons, item, reload, view)) }),
        el('button', { class: 'danger', type: 'button', text: 'Видалити', onclick: async () => { if (confirm(`Видалити «${item.title}» в усіх людей?`) && await run(() => api(`/api/v1/admin/achievements/${encodeURIComponent(item.id)}`, { method: 'DELETE' }))) reload(); } })),
      holdersBox(item));
    view();
    return card(null, body);
  });
  return [card('Нове досягнення', el('p', { class: 'note', text: 'Власні досягнення ви даєте людям самі: тут або з профілю людини в чаті. Люди показують до трьох досягнень біля імені.' }), achievementForm(icons, null, reload)),
    ...ownCards,
    card('Вбудовані', el('p', { class: 'note', text: 'Ці досягнення люди отримують самі: за повідомлення, час на етерах і час на сайті. Ідея — як у Sharkey.' }),
      el('ul', { class: 'achievement-grid' }, ...builtIn.map((item) => el('li', { class: 'achievement-tile' }, achievementLook(item), el('div', { class: 'stack-tight' }, el('strong', { text: item.title }), el('span', { class: 'note', text: item.description }))))))];
}

async function peoplePanel() {
  const roles = await api('/api/v1/admin/roles');
  const roleTitles = new Map(roles.map((role) => [role.id, role.title]));
  const results = el('div', {});
  const search = input('', { type: 'search', placeholder: 'Ім\'я', 'aria-label': 'Пошук людини' });
  const load = async () => {
    const asked = search.value;
    const people = await api(`/api/v1/admin/people?q=${encodeURIComponent(asked)}`);
    // An answer to a shorter name may come after the answer to the whole one.
    if (asked !== search.value) return;
    results.replaceChildren(...people.map((person) => {
      if (!isOwner && person.roles.includes('owner')) return card(person.display_name, el('p', { class: 'note', text: `${roleTitles.get('owner')}. Змінити може лише власник.` }));
      const boxes = roles.filter((role) => isOwner || role.id !== 'owner').map((role) => { const node = check(role.title, person.roles.includes(role.id)); node.roleId = role.id; return node; });
      const exempt = check('Може обходити фільтр слів', person.filter_exempt);
      return card(person.display_name, el('p', { class: 'note', text: person.identities.join(', ') || 'без зовнішніх акаунтів' }), el('div', { class: 'row' }, ...boxes), exempt,
        el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => run(() => api(`/api/v1/admin/people/${person.id}`, { method: 'PUT', body: { roles: boxes.filter((node) => node.box.checked).map((node) => node.roleId), filter_exempt: exempt.box.checked } })) }),
        !isOwner || person.roles.includes('owner') ? null : el('button', { type: 'button', class: 'end-sign-ins', text: 'Завершити всі входи', 'aria-label': `Завершити всі входи: ${person.display_name}`, onclick: async () => {
          if (!confirm(`Завершити всі входи «${person.display_name}»? Так роблять, коли акаунт людини вкрали. Роль, бали й повідомлення лишаються, а на сайт треба ввійти знову.`)) return;
          const done = await run(() => api(`/api/v1/admin/people/${person.id}/sessions`, { method: 'DELETE' }), '');
          if (done) flash(done.ended ? `Завершено входів: ${done.ended}.` : 'Ця людина зараз ніде не ввійшла.');
        } }),
        !isOwner || person.roles.includes('owner') ? null : el('button', { class: 'danger', type: 'button', text: 'Видалити обліковий запис', 'aria-label': `Видалити обліковий запис: ${person.display_name}`, onclick: async () => {
          if (!confirm(`Видалити обліковий запис «${person.display_name}» назавжди? Зникнуть повідомлення, кліпи, бали, гаманець і підписка. Якщо людину заблоковано, вона зможе ввійти знову як нова.`)) return;
          if (await run(() => api(`/api/v1/admin/people/${person.id}/account`, { method: 'DELETE' }), 'Обліковий запис видалено.')) load();
        } }));
    }));
  };
  search.addEventListener('input', () => { clearTimeout(search.timer); search.timer = setTimeout(load, 250); });
  await load();
  return [card('Знайти людину', search), results, ...(isOwner ? await lazy('./admin-roles.js', 'roleCards')(roles, refresh) : [])];
}

async function webhooksPanel() {
  const { webhooks, events } = await api('/api/v1/admin/webhooks');
  const titles = { stream_started: 'Початок етеру', stream_ended: 'Кінець етеру', chat_message: 'Повідомлення чату', moderation: 'Модерація', security_reminder: 'Нагадування безпеки', owner_access: 'Вхід власника через інтернет', test: 'Перевірка' };
  const name = input('', { placeholder: 'Канал анонсів у Fluxer' });
  const url = input('', { type: 'url', placeholder: 'https://fluxer.com/api/v1/webhooks/…', autocomplete: 'off' });
  const format = el('select', {}, ...[['fluxer', 'Fluxer'], ['discord', 'Сумісний із Discord'], ['slack', 'Сумісний зі Slack'], ['generic', 'JSON з підписом']].map(([value, text]) => el('option', { value, text })));
  const boxes = events.filter((event) => event !== 'test').map((event) => { const node = check(titles[event], event === 'stream_started'); node.event = event; return node; });
  const local = check('Адреса в локальній мережі', false);
  const rows = webhooks.map((hook) => {
    const log = el('div', {});
    return card(hook.name, el('p', { class: 'note', text: `${hook.host} · ${hook.events.map((event) => titles[event]).join(', ')}` }),
      hook.format === 'generic' ? copyRow('Секрет підпису HMAC', hook.signing_secret, true).node : null,
      el('div', { class: 'row' },
        el('button', { type: 'button', text: 'Надіслати перевірку', onclick: async () => {
          const result = await run(() => api(`/api/v1/admin/webhooks/${hook.id}/test`, { method: 'POST' }), '');
          if (result) flash(result.ok ? `Доставлено, код ${result.status}.` : `Не доставлено: ${result.detail}${result.status ? `, код ${result.status}` : ''}.`, !result.ok);
        } }),
        el('button', { type: 'button', text: 'Журнал', onclick: async () => {
          const items = await api(`/api/v1/admin/webhooks/${hook.id}/deliveries`);
          log.replaceChildren(...(items.length ? items : []).map((item) => el('div', { class: 'list-row' }, el('span', { class: `pill ${item.ok ? 'ok' : 'bad'}`, text: item.status ?? 'немає' }), el('span', { class: 'grow', text: `${titles[item.event] || item.event}, спроба ${item.attempt}: ${item.detail}` }), el('span', { class: 'note', text: formatTime(item.at) }))));
        } }),
        el('button', { class: 'danger', type: 'button', text: 'Видалити', onclick: async () => { if (confirm(`Видалити вебхук «${hook.name}»?`) && await run(() => api(`/api/v1/admin/webhooks/${hook.id}`, { method: 'DELETE' }))) refresh(); } })), log);
  });
  return [...rows, card('Новий вебхук', field('Назва', name), field('Адреса', url, 'Адреса зберігається зашифрованою, бо містить секрет.'), field('Формат', format), el('div', { class: 'row' }, ...boxes), local,
    el('button', { class: 'primary', type: 'button', text: 'Додати', onclick: async () => {
      const body = { name: name.value, url: url.value, format: format.value, allow_private: local.box.checked, events: boxes.filter((node) => node.box.checked).map((node) => node.event) };
      if (await run(() => api('/api/v1/admin/webhooks', { method: 'POST', body }))) refresh();
    } }))];
}

/** Number field where an empty value means «no limit». */
const optionalNumber = (value, placeholder) => input(value ?? '', { type: 'number', min: 1, step: 1, inputMode: 'numeric', placeholder });
const readOptional = (node) => (node.value.trim() === '' ? null : Number(node.value));

/** Points for one hour on a live stream, as the server counts them. */
const pointsPerHour = (points, chatting) => (points.enabled ? Math.floor((points.per_interval + (chatting ? points.chat_bonus : 0)) * 60 / Math.max(1, points.interval_minutes)) : 0);

/** «≈ 1 год 20 хв перегляду» for a price, so the streamer sees what it asks of viewers. */
function costHint(points, cost) {
  const hour = pointsPerHour(points, false);
  if (!hour || !cost) return 'Бали зараз не нараховуються.';
  const minutes = Math.round(cost / hour * 60);
  const time = minutes < 60 ? `${minutes} хв` : `${Math.floor(minutes / 60)} год${minutes % 60 ? ` ${minutes % 60} хв` : ''}`;
  const chatting = pointsPerHour(points, true);
  const withChat = Math.round(cost / chatting * 60);
  return `≈ ${time} перегляду, або ≈ ${withChat < 60 ? `${withChat} хв` : `${Math.floor(withChat / 60)} год${withChat % 60 ? ` ${withChat % 60} хв` : ''}`}, якщо глядач пише в чаті.`;
}

function rewardForm(reward, onSave, onCancel, points = null) {
  const title = input(reward.title, { maxLength: 45, placeholder: 'Заморозити стрімера' });
  const prompt = el('textarea', { rows: 2, maxLength: 200, value: reward.prompt || '', placeholder: 'Що станеться в етері' });
  const cost = input(reward.cost, { type: 'number', min: 1, step: 1, inputMode: 'numeric' });
  const hint = el('small', { class: 'note' });
  const showHint = () => { hint.textContent = points ? costHint(points, Number(cost.value)) : ''; };
  cost.addEventListener('input', showHint);
  showHint();
  const color = input(reward.color, { type: 'color' });
  const enabled = check('Показувати глядачам', reward.enabled);
  const paused = check('Призупинити (видно, але не можна отримати)', reward.paused);
  const needsText = check('Глядач пише текст (наприклад, назву пісні)', reward.input_required);
  const autoDone = check('Одразу позначати виконаною, без черги', reward.auto_fulfill);
  const perStream = optionalNumber(reward.max_per_stream, 'без обмеження');
  const perViewer = optionalNumber(reward.max_per_user_per_stream, 'без обмеження');
  const cooldown = optionalNumber(reward.cooldown_seconds, 'без паузи');
  const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => onSave({
    title: title.value, prompt: prompt.value, cost: Number(cost.value), color: color.value, enabled: enabled.box.checked, paused: paused.box.checked,
    input_required: needsText.box.checked, auto_fulfill: autoDone.box.checked, max_per_stream: readOptional(perStream),
    max_per_user_per_stream: readOptional(perViewer), cooldown_seconds: readOptional(cooldown), source_ref: reward.source_ref || '',
  }) });
  return el('div', { class: 'stack' }, field('Назва', title, 'До 45 символів — так само, як на Twitch.'), field('Опис', prompt), el('div', { class: 'row' }, field('Ціна', cost), field('Колір', color)), hint,
    enabled, paused, needsText, autoDone,
    el('div', { class: 'row' }, field('Разів за трансляцію', perStream), field('Разів на глядача за трансляцію', perViewer), field('Пауза, секунд', cooldown, 'До 7 днів.')),
    el('div', { class: 'row' }, save, onCancel ? el('button', { type: 'button', text: 'Скасувати', onclick: onCancel }) : null));
}

function redemptionRow(item) {
  const act = (status, label) => el('button', { type: 'button', class: status === 'canceled' ? 'danger' : '', text: label, onclick: async () => {
    if (await run(() => api(`/api/v1/admin/redemptions/${item.id}`, { method: 'PUT', body: { status } }), status === 'canceled' ? 'Скасовано, бали повернуто.' : 'Позначено виконаним.')) refresh();
  } });
  return el('div', { class: 'list-row' }, el('span', { class: 'grow', text: `${item.display_name}: «${item.reward_title}»${item.input ? ` — ${item.input}` : ''}` }),
    el('span', { class: 'note', text: `${item.cost} · ${formatTime(item.created_at)}` }), act('fulfilled', 'Виконано'), act('canceled', 'Скасувати й повернути бали'));
}

const POINTS_ICONS = ['star-four-points-outline', 'star-outline', 'heart-outline', 'fire', 'trophy-outline', 'medal-outline', 'crown', 'coffee-outline', 'cake-variant-outline', 'paw', 'music-note', 'gamepad-variant-outline'];

function pointsCard(points) {
  const enabled = check('Нараховувати бали глядачам, які дивляться етер', points.enabled);
  const names = [points.name_one, points.name_few, points.name_many].map((name) => input(name, { maxLength: 30 }));
  const perInterval = input(points.per_interval, { type: 'number', min: 0, step: 1 });
  const minutes = input(points.interval_minutes, { type: 'number', min: 1, max: 1440, step: 1 });
  const bonus = input(points.chat_bonus, { type: 'number', min: 0, step: 1 });
  const followBonus = input(points.follow_bonus ?? 300, { type: 'number', min: 0, max: 100000, step: 1 });
  let chosenIcon = points.icon || POINTS_ICONS[0];
  let image = points.image || null;
  const iconButtons = POINTS_ICONS.map((name) => {
    const button = el('button', { type: 'button', class: 'icon-choice', title: name, 'aria-pressed': String(name === chosenIcon && !image) }, svgIcon(name));
    button.addEventListener('click', () => { chosenIcon = name; image = null; iconButtons.forEach((other) => other.setAttribute('aria-pressed', String(other === button))); });
    return button;
  });
  const file = fileInput();
  const mode = modeSelect();
  file.addEventListener('change', async () => {
    if (!file.files[0]) return;
    const result = await run(() => upload('/api/v1/admin/achievements/image', file.files[0], mode.value), 'Картинку завантажено. Натисніть «Зберегти».');
    if (result?.hash) { image = result.hash; iconButtons.forEach((button) => button.setAttribute('aria-pressed', 'false')); }
  });
  const current = () => ({ enabled: enabled.box.checked, per_interval: Number(perInterval.value), interval_minutes: Number(minutes.value), chat_bonus: Number(bonus.value), follow_bonus: Number(followBonus.value) });
  const hints = el('div', { class: 'note' });
  const showHints = () => {
    const now = current();
    const hour = pointsPerHour(now, false);
    const chat = pointsPerHour(now, true);
    fillBox(hints, el('p', { text: hour ? `За годину етеру глядач заробляє ≈ ${hour} ${names[2].value}, а якщо пише в чаті — ≈ ${chat}.` : 'Бали вимкнено або нараховується нуль.' }),
      hour ? el('ul', {}, ...[['Дрібниця: привітати, вибрати емоджі', 0.25], ['Помітна дія: пісня, питання стримерові', 1], ['Подія на етері: челендж, гра з глядачем', 4], ['Велика рідкісна нагорода', 12]]
        .map(([label, hours]) => el('li', { text: `${label} — ≈ ${Math.max(1, Math.round(hour * hours / 10) * 10)}` }))) : null);
  };
  for (const control of [enabled.box, perInterval, minutes, bonus, names[2]]) control.addEventListener('input', showHints);
  showHints();
  return card('Бали', el('p', { class: 'note', text: 'Бали отримують лише ті, хто увійшов і тримає сторінку відкритою під час етеру. За повідомлення в чаті — додатковий бонус.' }),
    enabled, el('div', { class: 'row' }, field('Назва після 1', names[0], '1 сирничок'), field('Після 2–4', names[1], '3 сирнички'), field('Після 5–20', names[2], '7 сирничків')),
    field('Значок балів', el('div', { class: 'icon-choices' }, ...iconButtons)),
    field('Або своя картинка', el('div', { class: 'row' }, file, mode), 'Як для емоджі: власна або стокова з ліцензією, без згенерованих.'),
    el('div', { class: 'row' }, field('Балів за інтервал', perInterval), field('Інтервал, хвилин', minutes), field('Бонус за чат', bonus)),
    field('Бонус за «Стежити»', followBonus, 'Один раз на людину, за першу підписку на канал на сайті. На Twitch — 300. 0 вимикає.'),
    el('h3', { text: 'Підказка цін' }), hints,
    el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => run(() => api('/api/v1/admin/points', { method: 'PUT', body: {
      ...current(), name_one: names[0].value, name_few: names[1].value, name_many: names[2].value, icon: image ? POINTS_ICONS[0] : chosenIcon, image,
    } })) }));
}

/** Rewards for a watch streak, written out for the streamer: «2-й — 300, 3-й — 350, …». */
function streakLadder(settings) {
  const steps = [];
  for (let streak = 2; streak <= 6; streak += 1) {
    const base = Math.min(settings.first_reward + settings.step * (streak - 2), settings.max_reward);
    const bonus = settings.milestone_every > 0 && streak % settings.milestone_every === 0 ? settings.milestone_bonus : 0;
    steps.push(`${streak}-й поспіль — ${base + bonus}${bonus ? ' (віха)' : ''}`);
  }
  return `${steps.join(', ')}, далі — ${settings.max_reward}${settings.milestone_every > 0 ? `, а кожен ${settings.milestone_every}-й ще +${settings.milestone_bonus}` : ''}.`;
}

/** Watch streaks after Twitch (В-501, В-502): rewards, milestones and the conditions. */
function streakCard(settings, points) {
  const enabled = check('Нараховувати бали за серію переглядів', settings.enabled);
  const num = (value, min, max) => input(value, { type: 'number', min, max, step: 1, inputMode: 'numeric' });
  const fields = {
    first_reward: num(settings.first_reward, 0, 100000), step: num(settings.step, 0, 100000), max_reward: num(settings.max_reward, 0, 100000),
    milestone_every: num(settings.milestone_every, 0, 100), milestone_bonus: num(settings.milestone_bonus, 0, 100000),
    watch_minutes: num(settings.watch_minutes, 1, 240), min_stream_minutes: num(settings.min_stream_minutes, 1, 600), gap_minutes: num(settings.gap_minutes, 0, 1440),
  };
  const current = () => ({ enabled: enabled.box.checked, ...Object.fromEntries(Object.entries(fields).map(([name, node]) => [name, Number(node.value) || 0])) });
  const ladder = el('p', { class: 'note' });
  const showLadder = () => { ladder.textContent = `Так виходить: ${streakLadder(current())}`; };
  for (const node of Object.values(fields)) node.addEventListener('input', showLadder);
  showLadder();
  return card('Серія переглядів',
    el('p', { class: 'note', text: 'Глядач, який дивиться етери один за одним, отримує бали за кожен наступний етер поспіль, а на віхах — більшу нагороду. Пропущений етер обнуляє серію. Глядач бачить серію в меню балів і отримує сповіщення «Друга серія поспіль», «Третя серія поспіль»… Серії рахуються лише для тих, хто ввійшов, і лише коли бали ввімкнено.' }),
    points.enabled ? null : el('p', { class: 'err', text: 'Бали вимкнено (картка «Бали» вище), тож серії зараз не рахуються й не показуються глядачам.' }),
    enabled,
    el('h3', { text: 'Нагороди' }),
    el('div', { class: 'grid-2' },
      field('За 2-й етер поспіль', fields.first_reward, 'На Twitch — 300.'),
      field('Додається за кожен наступний', fields.step, 'На Twitch — 50 (3-й — 350, 4-й — 400).'),
      field('Найбільша нагорода за етер', fields.max_reward, 'На Twitch — 450, з 5-го етеру.'),
      field('Віха: кожен N-й етер поспіль', fields.milestone_every, 'Типово 5. 0 вимикає віхи. На Twitch окремих віх немає.'),
      field('Бонус за віху', fields.milestone_bonus, 'Типово 500. Додається до нагороди за етер.')),
    ladder,
    el('h3', { text: 'Умови' }),
    el('div', { class: 'grid-2' },
      field('Скільки хвилин дивитися, щоб етер зарахувався', fields.watch_minutes, 'Типово 5. Хвилини рахуються, поки сторінка з етером відкрита.'),
      field('Найкоротший етер, що враховується, хвилин', fields.min_stream_minutes, 'На Twitch — 10. Коротший етер не продовжує й не обриває серій.'),
      field('Перерва між етерами, хвилин', fields.gap_minutes, 'На Twitch — 30. Етер, що почався раніше, ніж минула перерва після попереднього, вважається тим самим етером: перезапуск OBS не обриває серію.')),
    el('div', { class: 'row' }, el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => run(() => api('/api/v1/admin/streaks', { method: 'PUT', body: current() })) })));
}

/**
 * Connecting a program (RustTheater) by this site's address. Only the owner can do it, in three steps:
 * open the window for requests (ten minutes), press «Підключити» in the program, type here the code the
 * program shows. Codes are never shown here, so a stranger's request cannot be approved by a click.
 */
function pairRequests() {
  const code = input('', { maxLength: 9, placeholder: 'ABCD-EFGH', autocomplete: 'off', spellcheck: false, class: 'pair-code-input' });
  const status = el('p', { class: 'note' });
  const list = el('div', { class: 'stack' });
  const openButton = el('button', { type: 'button', class: 'primary', text: 'Чекати на підключення (10 хвилин)' });
  const closeButton = el('button', { type: 'button', text: 'Більше не чекати', hidden: true });
  const approve = el('button', { type: 'button', class: 'primary', text: 'Підключити' });
  const form = el('div', { class: 'row', hidden: true }, field('Код, який показує RustTheater', code), approve);
  const block = el('div', { class: 'stack pair-requests' },
    el('h3', { text: 'Підключити програму за адресою сайту' }),
    el('ol', { class: 'note' },
      el('li', { text: 'Натисніть «Чекати на підключення»: лише в ці 10 хвилин сайт прийматиме запити, у решту часу він відмовляє всім.' }),
      el('li', { text: 'У RustTheater: «Акаунти» → «Сайт SyrnykCast» → впишіть адресу цього сайту й натисніть «Підключити». RustTheater покаже код.' }),
      el('li', { text: 'Впишіть цей код тут і натисніть «Підключити». Код ніде тут не показується, тож випадково підключити чужу програму не вийде.' })),
    el('div', { class: 'row' }, openButton, closeButton), status, form, list);
  let until = 0;
  const tick = () => {
    const left = Math.max(0, Math.round((until - Date.now()) / 1000));
    if (left > 0) status.textContent = `Чекаю на запити ще ${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}.`;
    else status.textContent = 'Зараз сайт не приймає запитів на підключення.';
    openButton.hidden = left > 0;
    closeButton.hidden = left === 0;
  };
  const draw = async () => {
    const answer = await api('/api/v1/admin/app-pairs').catch(() => null);
    if (!answer) return;
    until = answer.open_until || 0;
    form.hidden = !answer.requests.length && !until;
    list.replaceChildren(...answer.requests.map((request) => el('div', { class: 'list-row' },
      el('span', { class: 'grow', text: `Запит: ${request.name} · ${request.from_this_computer ? 'з цього комп\'ютера' : 'з іншого комп\'ютера'} · ${formatTime(request.created_at)}` }),
      request.wants_stream ? el('span', { class: 'note', text: 'Також налаштує трансляцію в OBS: отримає адресу сервера й ключ трансляції.' }) : '')));
    tick();
  };
  openButton.addEventListener('click', async () => { if (await run(() => api('/api/v1/admin/app-pairs/open', { method: 'POST' }), 'Сайт чекає на запит 10 хвилин. Тепер натисніть «Підключити» в RustTheater.')) draw(); });
  closeButton.addEventListener('click', async () => { if (await run(() => api('/api/v1/admin/app-pairs/close', { method: 'POST' }), 'Сайт більше не приймає запитів.')) draw(); });
  const submit = async () => {
    const typed = code.value.trim();
    if (!typed) return;
    if (await run(() => api(`/api/v1/admin/app-pairs/${encodeURIComponent(typed)}/approve`, { method: 'POST' }), 'Програму підключено. За кілька секунд RustTheater отримає доступ сам.')) {
      code.value = '';
      refresh();
    }
  };
  approve.addEventListener('click', submit);
  code.addEventListener('keydown', (event) => { if (event.key === 'Enter') submit(); });
  draw();
  // Refresh while on screen: the countdown every second, the requests every three.
  let beats = 0;
  const timer = setInterval(() => {
    if (!block.isConnected) { clearInterval(timer); return; }
    beats += 1;
    if (beats % 3 === 0) draw(); else tick();
  }, 1000);
  return block;
}

function tokensCard(tokens) {
  const name = input('RustTheater у OBS', { maxLength: 60 });
  const shown = el('div', { class: 'stack' });
  const rows = tokens.map((token) => el('div', { class: 'list-row' }, el('span', { class: 'grow', text: token.name }),
    token.scopes.includes('stream') ? el('span', { class: 'note', text: 'налаштовує трансляцію в OBS' }) : '',
    el('span', { class: 'note', text: token.last_used_at ? `востаннє ${formatTime(token.last_used_at)}` : 'ще не використовувався' }),
    el('button', { class: 'danger', type: 'button', text: 'Відкликати', onclick: async () => { if (confirm(`Відкликати токен «${token.name}»? Програма з ним одразу перестане працювати.`) && await run(() => api(`/api/v1/admin/app-tokens/${token.id}`, { method: 'DELETE' }), 'Токен відкликано.')) refresh(); } })));
  return card('Програми: RustTheater та інші',
    el('p', { class: 'note', text: 'Програма отримує доступ лише до нагород, черги й подій каналу (донати, підписки, рейди, Super Chat), щоб грати на них відео в OBS, — не до вашого акаунта. RustTheater, підключений за адресою сайту (запит нижче), просить ще й дозволу налаштувати трансляцію: він сам впише в OBS сервер і ключ. Токен, створений уручну, такого дозволу не має.' }),
    pairRequests(),
    el('h3', { text: 'Підключені програми й токени' }),
    ...rows, field('Назва нового токена', name),
    el('button', { class: 'primary', type: 'button', text: 'Створити токен', onclick: async () => {
      const made = await run(() => api('/api/v1/admin/app-tokens', { method: 'POST', body: { name: name.value } }), 'Токен створено. Скопіюйте його зараз — потім його не буде видно.');
      if (!made) return;
      shown.replaceChildren(copyRow('Адреса сайту для RustTheater', location.origin).node, copyRow('Токен (показано один раз)', made.secret, true).node);
    } }), shown);
}

async function rewardsPanel() {
  const [rewards, queue, points, tokens, streaks] = await Promise.all([
    api('/api/v1/admin/rewards'), api('/api/v1/admin/redemptions?status=unfulfilled'), api('/api/v1/admin/points'),
    ...(isOwner ? [api('/api/v1/admin/app-tokens'), api('/api/v1/admin/streaks')] : []),
  ]);
  const queueCard = card('Черга', queue.length ? null : el('p', { class: 'note', text: 'Черга порожня. Тут з\'являються нагороди, які ще не виконано.' }), ...queue.map(redemptionRow));
  const list = rewards.map((reward) => {
    const holder = el('div', {});
    const summary = () => holder.replaceChildren(el('div', { class: 'list-row' },
      el('span', { class: 'grow', text: `${reward.title} — ${reward.cost}${reward.enabled ? '' : ' (приховано)'}${reward.paused ? ' (призупинено)' : ''}` }),
      reward.source_ref ? el('span', { class: 'note', text: reward.source_ref.startsWith('twitch:') ? 'як на Twitch' : reward.source_ref }) : null,
      el('button', { type: 'button', text: 'Змінити', onclick: () => holder.replaceChildren(rewardForm(reward, async (body) => {
        if (await run(() => api(`/api/v1/admin/rewards/${reward.id}`, { method: 'PUT', body }))) refresh();
      }, summary, points)) }),
      el('button', { class: 'danger', type: 'button', text: 'Видалити', onclick: async () => {
        if (confirm(`Видалити нагороду «${reward.title}»? Ті, що чекають у черзі, буде скасовано з поверненням балів.`) && await run(() => api(`/api/v1/admin/rewards/${reward.id}`, { method: 'DELETE' }), 'Видалено.')) refresh();
      } })));
    summary();
    return holder;
  });
  const empty = { title: '', prompt: '', cost: 100, color: '#f5c518', enabled: true, paused: false, input_required: false, auto_fulfill: false };
  return [queueCard, card('Нагороди', rewards.length ? null : el('p', { class: 'note', text: 'Нагород ще немає. Додайте першу нижче або перенесіть нагороди з Twitch через RustTheater.' }), ...list),
    card('Нова нагорода', rewardForm(empty, async (body) => { if (await run(() => api('/api/v1/admin/rewards', { method: 'POST', body }), 'Нагороду додано.')) refresh(); }, null, points)),
    pointsCard(points), ...(isOwner ? [streakCard(streaks, points), tokensCard(tokens)] : [])];
}

async function refresh() {
  if (isOwner) data = await api('/api/v1/admin/overview');
  await show(location.hash.slice(1));
}

/** Counts the sections asked for: a slow one must not come up over the one opened after it. */
let opened = 0;

async function show(name) {
  opened += 1;
  const turn = opened;
  const key = security.must_enroll ? 'security' : PANELS[name] ? name : firstPanel;
  for (const button of $('#tabs').querySelectorAll('button[data-panel]')) button.setAttribute('aria-selected', String(button.dataset.panel === key));
  const title = $('#panel-title');
  if (title) title.textContent = PANELS[key][0];
  try {
    const nodes = await PANELS[key][1]();
    if (turn === opened) $('#panel').replaceChildren(...nodes.filter(Boolean));
  } catch (error) { if (turn === opened) flash(error.message, true); }
}

async function main() {
  me = await api('/api/v1/me');
  if (me.setup_needed) { location.href = '/setup'; return; }
  isOwner = Boolean(me.viewer?.roles.includes('owner'));
  if (isOwner) {
    try {
      security = await api('/api/v1/admin/security');
    } catch (failure) {
      if (!failure.data?.local_only) throw failure;
      $('#panel').replaceChildren(el('p', { class: 'err', text: failure.message }));
      return;
    }
    showReminder();
  } else {
    const allowed = panelsFor(me.viewer?.permissions || []);
    if (!allowed.length) { location.href = '/'; return; }
    for (const id of Object.keys(PANELS)) if (!allowed.includes(id)) delete PANELS[id];
    security = {};
    [firstPanel] = allowed;
  }
  if (isOwner && !security.must_enroll) {
    data = await api('/api/v1/admin/overview');
    const { required_left: left } = await api('/api/v1/admin/first-steps');
    firstPanel = left ? 'start' : 'home';
  }
  const button = (id) => {
    const node = el('button', { type: 'button', onclick: () => { location.hash = id; } }, svgIcon(NAV_ICONS[id] || 'cog-outline'), el('span', { text: PANELS[id][0] }));
    node.dataset.panel = id;
    return node;
  };
  if (security.must_enroll) {
    $('#tabs').append(button('security'));
  } else {
    const named = new Set(GROUPS.flatMap(([, ids]) => ids));
    const rest = Object.keys(PANELS).filter((id) => !named.has(id));
    // Until the first steps are done, they lead the menu, as they are what opens first.
    const top = !isOwner ? [] : firstPanel === 'start' ? ['start', 'home'] : ['home'];
    for (const [heading, ids] of GROUPS) {
      const own = heading ? ids.filter((id) => !top.includes(id)) : [...top, ...ids.filter((id) => !top.includes(id))];
      const all = heading === 'Сайт і безпека' ? [...own, ...rest] : own;
      const shown = all.filter((id) => PANELS[id]);
      if (shown.length) $('#tabs').append(el('div', { class: 'sidebar-group' }, heading ? el('span', { class: 'sidebar-heading', text: heading }) : null, ...shown.map(button)));
    }
  }
  window.addEventListener('hashchange', () => { flash(''); show(location.hash.slice(1)); });
  await show(location.hash.slice(1));
  const linkError = new URLSearchParams(location.search).get('link_error');
  if (linkError) {
    flash(LINK_ERRORS[linkError] || LINK_ERRORS.failed, true);
    history.replaceState(null, '', `${location.pathname}${location.hash}`);
  }
}

main();
