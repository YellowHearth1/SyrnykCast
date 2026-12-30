// The app's own window. Everything that touches the network or the disk happens in Rust.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

// Ukrainian and English; a muscovite or Belarusian system gets Ukrainian.
const STRINGS = {
  uk: {
    following: 'Відстежується', discover: 'Огляд', manage: 'Канали', home: 'Головна',
    address: 'Сайт SyrnykCast, Twitch або YouTube', add: 'Додати', adding: 'Додаю…',
    sidebar: 'Відстежувані канали', liveNow: 'Зараз в етері', offlineNow: 'Не в етері', offline: 'Офлайн', unknown: 'Немає зв\'язку',
    nothingLive: 'Зараз ніхто з ваших каналів не в етері.', firstTime: 'Додайте канал угорі або знайдіть стримерів в «Огляді».',
    discoverTitle: 'Стримери SyrnykCast', refresh: 'Оновити', loading: 'Шукаю стримерів…',
    discoverNote: 'Усі, хто веде етери на SyrnykCast. Список зібрано з відкритих ретрансляторів, кожен канал підтвердив його сайт.',
    newcomers: 'Нові стримери', everyone: 'Усі стримери', nobody: 'Поки що нікого не знайдено. Спробуйте оновити пізніше.',
    search: 'Пошук: назва, гра чи тема', anyLanguage: 'Усі мови', noMatch: 'Нікого не знайдено за цим пошуком.',
    follow: 'Стежити', followed: 'Ви стежите', chat: 'Чат окремо', mini: 'Міні-вікно', studio: 'Студія', notify: 'Сповіщати', remove: 'Прибрати',
    removed: 'Канал прибрано.', undo: 'Повернути', badge: 'НАЖИВО', newBadge: 'НОВИЙ', openOn: 'Відкрити на', viewers: ['глядач', 'глядачі', 'глядачів'],
    footnote: 'Застосунок раз на хвилину питає сайти каналів, чи йде етер. Канали Twitch і YouTube відкриваються як їхні звичайні сторінки.',
    agentTitle: 'Як застосунок представляється сайтам', agentOwn: 'Як є (вбудований рушій)', agentCustom: 'Свій рядок', agentSave: 'Застосувати',
    agentNote: 'Сайти бачать назву браузера (User-Agent) і за нею вирішують, яку сторінку показати. Якщо сайт поводиться дивно, поверніть «Як є».',
    agentNow: 'Відкриті сторінки перезавантажаться з новим рядком.', agentLater: 'Діє для нових вікон і після перезапуску застосунку.', agentSaved: 'Збережено.',
    hide: 'Приховати', hideChannel: 'Канал', hideGame: 'Гру', hiddenNow: 'Приховано', hiddenList: 'Приховане', show: 'Показати',
    hiddenNote: 'Цих каналів, ігор і тем «Огляд» не показує. Список лишається лише на цьому пристрої.',
    allHidden: 'Усіх стримерів, яких знайдено, приховано. Список прихованого вище.',
  },
  en: {
    following: 'Following', discover: 'Discover', manage: 'Channels', home: 'Home',
    address: 'A SyrnykCast site, Twitch or YouTube', add: 'Add', adding: 'Adding…',
    sidebar: 'Followed channels', liveNow: 'Live now', offlineNow: 'Offline', offline: 'Offline', unknown: 'No connection',
    nothingLive: 'None of your channels is live right now.', firstTime: 'Add a channel above or find streamers in Discover.',
    discoverTitle: 'SyrnykCast streamers', refresh: 'Refresh', loading: 'Looking for streamers…',
    discoverNote: 'Everyone who streams with SyrnykCast. The list comes from open relays, and each channel is confirmed by its own site.',
    newcomers: 'New streamers', everyone: 'All streamers', nobody: 'Nobody found yet. Try refreshing later.',
    search: 'Search: name, game or topic', anyLanguage: 'All languages', noMatch: 'Nobody matches this search.',
    follow: 'Follow', followed: 'Following', chat: 'Pop out chat', mini: 'Mini window', studio: 'Studio', notify: 'Notify', remove: 'Remove',
    removed: 'Channel removed.', undo: 'Undo', badge: 'LIVE', newBadge: 'NEW', openOn: 'Open on', viewers: ['viewer', 'viewers', 'viewers'],
    footnote: 'Once a minute the app asks each channel\'s site whether it is live. Twitch and YouTube channels open as their usual pages.',
    agentTitle: 'How the app introduces itself to sites', agentOwn: 'As it is (built-in engine)', agentCustom: 'My own string', agentSave: 'Apply',
    agentNote: 'Sites see the browser name (User-Agent) and choose which page to serve by it. If a site misbehaves, switch back to «As it is».',
    agentNow: 'Open pages reload with the new string.', agentLater: 'Applies to new windows and after the app restarts.', agentSaved: 'Saved.',
    hide: 'Hide', hideChannel: 'Channel', hideGame: 'Game', hiddenNow: 'Hidden', hiddenList: 'Hidden', show: 'Show',
    hiddenNote: 'Discover never shows these channels, games and topics. The list stays on this device only.',
    allHidden: 'Every streamer found is hidden. The hidden list is above.',
  },
};
// WebKitGTK tells every page «en-US», whatever the system speaks, so on Linux the app asks the
// system itself; Android's webview already knows.
const systemLocale = await invoke('system_locale').catch(() => '');
const languages = systemLocale ? [systemLocale] : (navigator.languages || [navigator.language || 'en']);
const language = languages.map((tag) => tag.toLowerCase().split(/[-_]/)[0])
  .map((code) => (['uk', 'be'].includes(code) ? 'uk' : code)).find((code) => STRINGS[code]) || 'en';
const t = (key) => STRINGS[language][key];
document.documentElement.lang = language;
const phone = /android/i.test(navigator.userAgent);
const plurals = new Intl.PluralRules(language === 'uk' ? 'uk' : 'en');
const number = new Intl.NumberFormat(language);
const countViewers = (count) => `${number.format(count)} ${t('viewers')[{ one: 0, few: 1 }[plurals.select(count)] ?? 2]}`;
const PLATFORM_NAMES = { twitch: 'Twitch', youtube: 'YouTube' };
/** How long the Undo button stays after removing a channel. */
const UNDO_MS = 8000;

const $ = (selector) => document.querySelector(selector);
function el(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (key === 'class') node.className = value;
    else if (key === 'text') node.textContent = value;
    else if (key.startsWith('on')) node.addEventListener(key.slice(2), value);
    // aria-* and other dashed names are attributes only: as properties they silently do nothing.
    else if (key.includes('-')) node.setAttribute(key, String(value));
    else node[key] = value;
  }
  node.append(...children.filter(Boolean));
  return node;
}

let channels = [];
let streamers = null;
/** What Discover never shows (В-320), as the app keeps it: channels, games, topics. */
let hidden = { channels: [], games: [], topics: [] };
let tab = 'following';
let toastTimer = null;

function showError(message) {
  $('#error').textContent = message || '';
  $('#error').hidden = !message;
}

async function act(action) {
  showError('');
  try {
    const result = await action();
    if (Array.isArray(result)) { channels = result; render(); }
    return true;
  } catch (error) { showError(String(error)); return false; }
}

const isLive = (channel) => Boolean(channel.state?.live);
const byLiveness = (a, b) => Number(isLive(b)) - Number(isLive(a)) || (b.state?.viewers || 0) - (a.state?.viewers || 0) || a.name.localeCompare(b.name);
const shortAddress = (base) => base.replace(/^https?:\/\/(www\.)?/, '');

function picture(source, name, live, size = 'small') {
  const className = `avatar ${size}${live ? ' on-air' : ''}`;
  return source ? el('img', { class: className, src: source, alt: '' }) : el('span', { class: className, 'aria-hidden': true, text: name.slice(0, 1).toUpperCase() });
}

function statusText(channel) {
  if (channel.source !== 'syrnykcast') return `${t('openOn')} ${PLATFORM_NAMES[channel.source]}`;
  if (isLive(channel)) return channel.state.game || channel.state.title;
  return channel.state ? t('offline') : t('unknown');
}

function uptime(since) {
  if (!since) return '';
  const minutes = Math.max(0, Math.floor((Date.now() - since) / 60000));
  return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, '0')}`;
}

function openChannel(channel, page = 'watch') {
  act(() => invoke('show_page', { base: channel.base, page }));
}

function sideItem(channel) {
  const right = isLive(channel)
    ? el('span', { class: 'count' }, el('i', { class: 'dot' }), number.format(channel.state.viewers))
    : el('span', { class: `count muted${channel.source !== 'syrnykcast' ? ` platform ${channel.source}` : ''}`, text: channel.source !== 'syrnykcast' ? PLATFORM_NAMES[channel.source] : (channel.state ? t('offline') : t('unknown')) });
  return el('li', {}, el('button', { type: 'button', class: 'side-item', title: channel.name, onclick: () => openChannel(channel) },
    picture(channel.avatar, channel.name, isLive(channel)), el('span', { class: 'side-text' }, el('b', { text: channel.name }), el('small', { text: isLive(channel) ? statusText(channel) : '' })), right));
}

/** One card: picture with badges, then name, title and game. Used for followed and discovered channels. */
function card({ name, image, avatar, live, viewers, starts, title, game, address, platform, isNew, onOpen, extra }) {
  const thumb = el('div', { class: 'thumb' }, image ? el('img', { src: image, alt: '' }) : el('span', { class: 'thumb-letter', text: name.slice(0, 1).toUpperCase() }),
    live ? el('span', { class: 'badge', text: t('badge') }) : null,
    !live && platform ? el('span', { class: `badge platform ${platform}`, text: PLATFORM_NAMES[platform] }) : null,
    isNew ? el('span', { class: 'badge new', text: t('newBadge') }) : null,
    live ? el('span', { class: 'overlay', text: [countViewers(viewers), uptime(starts)].filter(Boolean).join(' · ') }) : null);
  return el('div', { class: live ? 'card live' : 'card' },
    el('button', { type: 'button', class: 'card-open', onclick: onOpen }, thumb,
      el('div', { class: 'card-body' }, picture(avatar, name, live),
        el('div', { class: 'card-text' },
          el('b', { class: 'card-title', text: live && title ? title : name }),
          el('span', { text: live ? name : address }),
          live && game ? el('span', { class: 'game', text: game }) : null))),
    extra || null);
}

function followedCard(channel) {
  return card({
    name: channel.name, image: channel.banner, avatar: channel.avatar, live: isLive(channel), viewers: channel.state?.viewers || 0,
    starts: channel.state?.live_since_ms, title: channel.state?.title, game: channel.state?.game, address: shortAddress(channel.base),
    platform: channel.source !== 'syrnykcast' ? channel.source : null, onOpen: () => openChannel(channel),
  });
}

function streamerCard(streamer) {
  const follow = streamer.followed
    ? el('span', { class: 'note', text: t('followed') })
    : el('button', { type: 'button', class: 'primary', text: `+ ${t('follow')}`, onclick: async () => {
      if (await act(() => invoke('add_channel', { address: streamer.site }))) { streamer.followed = true; renderDiscover(); }
    } });
  return card({
    name: streamer.name, image: streamer.image, live: streamer.live, viewers: streamer.viewers, starts: streamer.starts ? streamer.starts * 1000 : null,
    title: streamer.title, game: streamer.game, address: shortAddress(streamer.site), isNew: streamer.new,
    onOpen: async () => { if (!streamer.followed) await act(() => invoke('add_channel', { address: streamer.site })); openChannel({ base: streamer.site }); },
    extra: el('div', { class: 'card-actions' }, follow, hideMenu(streamer)),
  });
}

/** Hides a channel, game or topic, or shows it again; the list is read again with the new rules. */
async function setHidden(kind, value, hide) {
  showError('');
  try {
    ({ hidden } = await invoke('set_hidden', { kind, value, hide }));
    streamers = await invoke('directory', { refresh: false });
  } catch (error) { showError(String(error)); return false; }
  renderDiscover();
  return true;
}

/** «Hide» under a card, as unwanted-twitch offers on Twitch: the channel, its game or a topic. */
function hideMenu(streamer) {
  const choices = [['channel', streamer.site, `${t('hideChannel')} ${streamer.name}`],
    streamer.game ? ['game', streamer.game, `${t('hideGame')} ${streamer.game}`] : null,
    ...(streamer.topics || []).map((topic) => ['topic', topic, `#${topic}`])].filter(Boolean);
  return el('details', { class: 'hide-menu' }, el('summary', { text: t('hide') }),
    el('div', { class: 'hide-choices' }, ...choices.map(([kind, value, label]) => el('button', { type: 'button', class: 'quiet', text: label, onclick: async () => {
      if (await setHidden(kind, value, true)) showToast(`${t('hiddenNow')}: ${label}`, t('undo'), () => setHidden(kind, value, false));
    } }))));
}

/** The hidden entries, each with «Show». */
function hiddenList() {
  const entries = [...hidden.channels.map((value) => ['channel', value, shortAddress(value)]), ...hidden.games.map((value) => ['game', value, value]),
    ...hidden.topics.map((value) => ['topic', value, `#${value}`])];
  if (!entries.length) return null;
  return el('details', { class: 'hidden-list' }, el('summary', { text: `${t('hiddenList')} (${number.format(entries.length)})` }),
    el('p', { class: 'note', text: t('hiddenNote') }),
    el('ul', {}, ...entries.map(([kind, value, label]) => el('li', {}, el('span', { text: label }),
      el('button', { type: 'button', class: 'quiet', text: t('show'), onclick: () => setHidden(kind, value, false) })))));
}

function section(title, items) {
  return items.length ? [el('h2', { class: 'section-title', text: title }), el('div', { class: 'cards' }, ...items)] : [];
}

/** The list's search and language (В-353): what the streamers say about themselves in their notes. */
const discoverFilter = { query: '', language: '' };
const languageName = (code) => { try { return new Intl.DisplayNames([language], { type: 'language' }).of(code) || code; } catch { return code; } };

function matches(streamer) {
  if (discoverFilter.language && streamer.language !== discoverFilter.language) return false;
  const query = discoverFilter.query.trim().toLowerCase().replace(/^#/, '');
  if (!query) return true;
  return [streamer.name, streamer.title, streamer.game, ...(streamer.topics || [])].some((text) => (text || '').toLowerCase().includes(query));
}

function discoverControls() {
  const search = el('input', { type: 'search', id: 'discover-search', value: discoverFilter.query, placeholder: t('search'), 'aria-label': t('search') });
  search.addEventListener('input', () => { discoverFilter.query = search.value; renderDiscoverCards(); });
  const codes = [...new Set(streamers.map((item) => item.language).filter(Boolean))].sort();
  const choice = el('select', { id: 'discover-language', 'aria-label': t('anyLanguage') },
    el('option', { value: '', text: t('anyLanguage') }), ...codes.map((code) => el('option', { value: code, text: languageName(code) })));
  choice.value = codes.includes(discoverFilter.language) ? discoverFilter.language : '';
  choice.addEventListener('change', () => { discoverFilter.language = choice.value; renderDiscoverCards(); });
  return el('div', { class: 'discover-filter' }, search, codes.length ? choice : null, hiddenList());
}

function renderDiscoverCards() {
  const shown = streamers.filter((streamer) => !streamer.hidden && matches(streamer));
  const live = shown.filter((item) => item.live);
  const fresh = shown.filter((item) => item.new && !item.live);
  const rest = shown.filter((item) => !item.live && !item.new);
  const cards = shown.length
    ? [...section(t('liveNow'), live.map(streamerCard)), ...section(t('newcomers'), fresh.map(streamerCard)), ...section(t('everyone'), rest.map(streamerCard))]
    : [el('p', { class: 'empty', text: streamers.some(matches) ? t('allHidden') : t('noMatch') })];
  $('#discover-cards').replaceChildren(...cards);
}

function renderDiscover() {
  const body = $('#discover-body');
  if (streamers === null) { body.replaceChildren(el('p', { class: 'note', text: t('loading') })); return; }
  if (!streamers.length) { body.replaceChildren(el('p', { class: 'empty', text: t('nobody') })); return; }
  body.replaceChildren(discoverControls(), el('div', { id: 'discover-cards' }));
  renderDiscoverCards();
}

async function loadDiscover(refresh = false) {
  if (streamers === null || refresh) { streamers = null; renderDiscover(); }
  try { ({ hidden } = await invoke('app_settings')); streamers = await invoke('directory', { refresh }); } catch (error) { streamers = []; showError(String(error)); }
  renderDiscover();
}

function showToast(text, actionLabel, action) {
  clearTimeout(toastTimer);
  const toast = $('#toast');
  toast.replaceChildren(el('span', { text }), ...(actionLabel ? [el('button', { type: 'button', text: actionLabel, onclick: () => { toast.hidden = true; action(); } })] : []));
  toast.hidden = false;
  toastTimer = setTimeout(() => { toast.hidden = true; }, UNDO_MS);
}

async function removeChannel(channel) {
  if (!await act(() => invoke('remove_channel', { base: channel.base }))) return;
  // Undo beats an «Are you sure?» dialog: people click through those without reading.
  showToast(`${t('removed')} ${channel.name}`, t('undo'), () => act(() => invoke('add_channel', { address: channel.base })));
}

function manageItem(channel) {
  const notify = el('input', { type: 'checkbox', checked: channel.notify, disabled: channel.source !== 'syrnykcast', onchange: () => act(() => invoke('set_notify', { base: channel.base, notify: notify.checked })) });
  const own = channel.source === 'syrnykcast';
  return el('li', { class: 'manage-item' }, picture(channel.avatar, channel.name, isLive(channel)),
    el('span', { class: 'side-text' }, el('b', { text: channel.name }), el('small', { text: shortAddress(channel.base) })),
    own ? el('label', { class: 'check' }, notify, t('notify')) : el('span', { class: `count muted platform ${channel.source}`, text: PLATFORM_NAMES[channel.source] }),
    phone || channel.source === 'youtube' ? null : el('button', { type: 'button', text: t('chat'), onclick: () => act(() => invoke('open_window', { base: channel.base, page: 'chat' })) }),
    phone ? null : el('button', { type: 'button', text: t('mini'), onclick: () => act(() => invoke('open_window', { base: channel.base, page: 'mini' })) }),
    own ? el('button', { type: 'button', text: t('studio'), onclick: () => openChannel(channel, 'studio') }) : null,
    el('button', { type: 'button', class: 'quiet', text: t('remove'), onclick: () => removeChannel(channel) }));
}

function render() {
  const sorted = [...channels].sort(byLiveness);
  $('#side-list').replaceChildren(...sorted.map(sideItem));
  const live = sorted.filter(isLive);
  const offline = sorted.filter((channel) => !isLive(channel));
  $('#live-cards').replaceChildren(...live.map(followedCard));
  $('#offline-cards').replaceChildren(...offline.map(followedCard));
  $('#live-empty').hidden = live.length > 0 || channels.length === 0;
  $('#offline-title').hidden = offline.length === 0;
  $('#first-time').hidden = channels.length > 0;
  $('#manage-list').replaceChildren(...sorted.map(manageItem));
  for (const name of ['following', 'discover', 'manage']) $(`#${name === 'following' ? 'home' : name}`).hidden = tab !== name;
  for (const button of document.querySelectorAll('[data-tab]')) button.classList.toggle('active', button.dataset.tab === tab);
}

/** «How the app introduces itself»: a browser name for sites, as the UserAgent-Switcher extension does. */
async function renderAgent() {
  let settings;
  try { settings = await invoke('app_settings'); } catch (error) { showError(String(error)); return; }
  const choice = el('select', { id: 'agent-choice' },
    el('option', { value: '', text: t('agentOwn') }),
    ...settings.presets.map((preset) => el('option', { value: preset.id, text: preset.title, title: preset.text })),
    el('option', { value: 'custom', text: t('agentCustom') }));
  choice.value = settings.user_agent;
  const own = el('input', { id: 'agent-custom', value: settings.custom_user_agent, maxLength: 512, spellcheck: false, placeholder: 'Mozilla/5.0 …' });
  const shown = el('code', { class: 'agent-shown' });
  const status = el('p', { class: 'note', role: 'status' });
  const update = () => {
    own.hidden = choice.value !== 'custom';
    shown.textContent = choice.value === 'custom' ? '' : settings.presets.find((preset) => preset.id === choice.value)?.text || '';
  };
  choice.addEventListener('change', update);
  const apply = el('button', { type: 'button', text: t('agentSave'), onclick: async () => {
    if (await act(() => invoke('set_user_agent', { id: choice.value, custom: own.value }))) status.textContent = `${t('agentSaved')} ${settings.applies_now ? t('agentNow') : t('agentLater')}`;
  } });
  update();
  $('#agent').replaceChildren(el('h2', { class: 'section-title', text: t('agentTitle') }), el('p', { class: 'note', text: t('agentNote') }),
    el('div', { class: 'agent-row' }, choice, apply), own, shown, status);
}

function setTab(name) {
  tab = name;
  render();
  if (name === 'discover') loadDiscover();
  if (name === 'manage') renderAgent();
}

for (const [id, key] of [['#tab-following', 'following'], ['#tab-discover', 'discover'], ['#tab-manage', 'manage'], ['#add-button', 'add'], ['#sidebar-title', 'sidebar'],
  ['#live-title', 'liveNow'], ['#offline-title', 'offlineNow'], ['#live-empty', 'nothingLive'], ['#first-time', 'firstTime'], ['#footnote', 'footnote'],
  ['#nav-home', 'home'], ['#nav-discover', 'discover'], ['#nav-manage', 'manage'], ['#manage-title', 'manage'], ['#discover-title', 'discoverTitle'],
  ['#discover-note', 'discoverNote'], ['#discover-refresh', 'refresh']]) {
  $(id).textContent = t(key);
}
$('#address').placeholder = t('address');
$('#address').setAttribute('aria-label', t('address'));
for (const button of document.querySelectorAll('[data-tab]')) button.addEventListener('click', () => setTab(button.dataset.tab));
$('#home-link').addEventListener('click', () => setTab('following'));
$('#discover-refresh').addEventListener('click', () => loadDiscover(true));
$('#nav-add').addEventListener('click', () => { document.body.classList.toggle('adding'); $('#address').focus(); });
$('#add').addEventListener('submit', async (event) => {
  event.preventDefault();
  const button = $('#add-button');
  button.disabled = true;
  button.textContent = t('adding');
  if (await act(() => invoke('add_channel', { address: $('#address').value }))) {
    $('#address').value = '';
    document.body.classList.remove('adding');
  }
  button.disabled = false;
  button.textContent = t('add');
});
/**
 * The refusal for a muscovite interface (В-648…В-650): muscovy is waging a war against Ukraine, and
 * the app serves no muscovite interface. When any language of the system names muscovite (ru, ru-RU,
 * ru-BY and the like; Belarusian passes), the app says so and does nothing else: no pages open and
 * no streams are watched. Nothing is stored or sent anywhere.
 */
function guardRegion() {
  const russian = [...languages, ...(navigator.languages || [])]
    .some((tag) => String(tag || '').trim().toLowerCase().split(/[-_.@]/)[0] === 'ru');
  if (!russian) return true;
  invoke('set_region_closed', { closed: true }).catch(() => {});
  const support = () => el('a', { href: 'https://standforukraine.com/', target: '_blank', rel: 'noreferrer', text: 'standforukraine.com' });
  // English first: the Ukrainian text waits behind one button.
  document.body.replaceChildren(el('main', { class: 'region-page' },
    el('h1', { text: 'Not available in a muscovite interface' }),
    el('p', { text: 'This app is SyrnykCast, which does not work on systems set to muscovite, the language of the occupying state.' }),
    el('p', { text: 'To use the app, choose another language and remove muscovite from the language list of your system. Then start the app again.' }),
    el('p', {}, 'Help Ukraine through vetted charities: ', support()),
    el('details', { lang: 'uk' }, el('summary', { text: 'Українською' }),
      el('h2', { text: 'Недоступно з московським інтерфейсом' }),
      el('p', { text: 'Це застосунок SyrnykCast, що не працює в системах, налаштованих московською, мовою держави-окупанта.' }),
      el('p', { text: 'Щоб користуватися застосунком, виберіть іншу мову й приберіть московську з переліку мов системи. Потім запустіть застосунок знову.' }),
      el('p', {}, 'Допомогти Україні через перевірені благодійні фонди: ', support()))));
  return false;
}

if (guardRegion()) {
  listen('channels', (event) => { channels = event.payload; render(); });
  setTab('following');
  act(() => invoke('channels'));
}
