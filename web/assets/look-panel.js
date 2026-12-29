// The «Вигляд» window: each viewer shapes the site for themselves and can share the result as a
// design that works on every SyrnykCast site. Every change is applied at once and kept in this
// browser (see look.js) and, for a signed-in viewer, in the account (look-sync.js, В-164). Loaded
// only when the window is opened.
import { api, el } from './common.js';
import { t as common, language } from './i18n.js';
import { lookSync } from './look-sync.js';
import { forgetDomain, trustedDomains } from './trusted-domains.js';

/** Words of this window only, so the page itself loads less. */
const STRINGS = {
  uk: {
    chatPlace: 'Де чат', placeRight: 'Праворуч від відео', placeBelow: 'Під відео', placeOverlay: 'Поверх відео, напівпрозорий',
    placeLeft: 'Ліворуч від відео', placeHidden: 'Сховати чат', placeNote: 'На телефоні у вертикальному положенні чат завжди під відео.',
    overlayOpacity: 'Непрозорість чату поверх відео', emoteScale: 'Розмір емоджі', showZebra: 'Чергувати фон рядків',
    showLines: 'Лінії між повідомленнями', showMentions: "Підсвічувати повідомлення з моїм ім'ям", pageSection: 'Сторінка',
    compactPage: 'Компактно: без рядка каналу й опису під відео', economy: 'Економний режим: найлегша якість, без аватарок, картинок посилань і анімацій', hideGame: 'Сховати плашку гри', theatreToggle: 'Режим кінотеатру',
    allColours: 'Усі кольори', autoColour: 'Автоматично', colourLine: 'Рамки', colourLive: 'Позначка «наживо»', designSection: 'Мій дизайн',
    designNote: 'Збережіть свій вигляд як код, файл або посилання й поділіться ним. Він працює на будь-якому сайті SyrnykCast.',
    offerDesign: 'Запропонувати стримеру', offerQueued: 'Надіслано: стример побачить дизайн і вирішить, чи додати його в галерею.',
    offerAlready: 'Цей дизайн уже є в галереї або чекає на стримера.', offerTooMany: 'У вас уже три дизайни чекають на стримера. Дочекайтеся його рішення.',
    offerFull: 'Стример ще не переглянув попередні пропозиції. Спробуйте пізніше.', offerNeedsName: 'Дайте дизайну назву, щоб запропонувати його.',
    offerSignIn: 'Щоб запропонувати дизайн стримеру, увійдіть на сайт.',
    galleryTitle: 'Дизайни від стримера', galleryNote: 'Стример зібрав для глядачів готові дизайни. Натисніть назву, щоб застосувати; свій вигляд перед тим можна зберегти кодом.', galleryHasCss: 'з власним CSS',
    designName: 'Назва дизайну', unnamedDesign: 'без назви', copyCode: 'Скопіювати код', copyLink: 'Скопіювати посилання',
    downloadFile: 'Зберегти файлом', pasteHere: 'Вставте код, посилання або тему стримера', applyPasted: 'Застосувати вставлене',
    openFile: 'Відкрити файл', designBad: 'Це не схоже на дизайн SyrnykCast.', copied: 'Скопійовано', copyFailed: 'Не вдалося скопіювати',
    linkTooLong: 'Скопійовано, але посилання задовге: краще поділитися кодом', customCss: 'Власний CSS',
    customCssNote: 'Діє лише у вашому браузері й лише на сторінках трансляції. Сторінки налаштувань він не змінює й нічого не завантажує з інтернету.',
    designFromLink: 'Застосувати дизайн із посилання?',
    designReplace: 'Ваш поточний вигляд буде замінено. Повернути типовий можна кнопкою «Скинути все» у вікні «Вигляд».',
    designHasCss: 'Цей дизайн містить власний CSS. Він може змінити будь-що на сторінці, але не може нічого завантажити з інтернету чи виконати програму.',
    apply: 'Застосувати', lookTitle: 'Вигляд сайту', lookNote: 'Ці налаштування зберігаються лише в цьому браузері й діють на всіх сторінках сайту.',
    lookStorageOff: 'Браузер не дає зберегти налаштування: вони діятимуть, доки відкрита сторінка.', streamerLook: 'Оформлення стримера',
    streamerThemeIs: 'Тема стримера:', streamerOwnColours: 'власні кольори стримера', useStreamerLayout: 'Шрифт, розміри, місце чату й значків від стримера',
    useStreamerCss: 'Додаткові стилі CSS від стримера', useStreamerHtml: 'Блоки HTML від стримера над і під плеєром',
    noStreamerLook: 'Не застосовувати оформлення стримера',
    useStreamerFonts: 'Шрифти стримера', useStreamerChatBg: 'Фон чату від стримера',
    comfortTitle: 'Зручний вигляд', comfortNote: 'Кольори й шрифт вашого пристрою, звичайні розміри, без шрифтів, фонів і стилів стримера. Решту можна змінити будь-коли пізніше.',
    comfortOn: 'Увімкнути зручний вигляд', comfortActive: 'Зручний вигляд увімкнено.', comfortBack: 'Повернути оформлення стримера',
    deviceFont: 'Шрифт мого пристрою', deviceFontNote: 'Назва будь-якого шрифту, встановленого на цьому пристрої. Порожньо — шрифт зі списку вище.', themeSection: 'Тема', themeStreamer: 'Як у стримера', themeAuto: 'Як на пристрої',
    themeCustom: 'Власні кольори', colourBg: 'Фон', colourPanel: 'Панелі', colourText: 'Текст', colourAccent: 'Акцент', colourRaised: 'Кнопки',
    colourMuted: 'Другорядний текст', colourOnAccent: 'Текст на акценті', colourDanger: 'Помилки', colourOk: 'Успіх', lightTheme: 'Світла тема',
    hardToRead: 'Важко читати:', textSection: 'Текст', uiScale: 'Розмір інтерфейсу', chatScale: 'Розмір тексту чату', font: 'Шрифт',
    fontNote: 'Ubuntu Sans і Fixel вбудовано в сайт. Решта шрифтів береться з вашого пристрою, сайт нічого не вантажить зі сторонніх серверів. Якщо такого шрифту немає, браузер візьме схожий.', fontFixel: 'Fixel, український шрифт від MacPaw', fontUbuntu: 'Ubuntu Sans, основний шрифт сайту', fontSystem: 'Системний',
    fontClassic: 'Класичний', fontRounded: 'Заокруглений', fontSerif: 'Із засічками', fontMono: 'Моноширинний', fontReadable: 'Для легкого читання',
    density: 'Відстань між повідомленнями', densityCompact: 'Щільно', densityNormal: 'Звично', densityRoomy: 'Просторо', radius: 'Заокруглення кутів',
    chatSection: 'Чат', chatWidth: 'Ширина чату', showAvatars: 'Аватарки', showTags: 'Значки платформ', showBadges: 'Позначки власника й модераторів',
    showNameColors: 'Кольорові імена', showTime: 'Час повідомлень', accessSection: 'Доступність', reduceMotion: 'Менше руху',
    underlineLinks: 'Підкреслювати посилання', strongFocus: 'Помітна рамка фокусу клавіатури', resetLook: 'Скинути все', done: 'Готово',
    byDefault: 'Типово',
    trustedTitle: 'Довірені домени', trustedNote: 'Посилання на ці домени відкриваються одразу, без попередження. Домен додається прапорцем «Довіряти…» на сторінці попередження. Список зберігається лише в цьому браузері й нікуди не надсилається.',
    trustedEmpty: 'Довірених доменів немає.', trustedRemove: 'Прибрати',
    lookAccountNote: 'Ці налаштування зберігаються у вашому обліковому записі й діють на всіх ваших пристроях і в застосунку.',
    lookAccountOff: 'Ці налаштування зберігаються лише на цьому пристрої.',
    lookAccountSync: 'Однаковий вигляд на всіх моїх пристроях',
  },
  en: {
    chatPlace: 'Chat position', placeRight: 'Right of the video', placeBelow: 'Under the video', placeOverlay: 'Over the video, see-through',
    placeLeft: 'Left of the video', placeHidden: 'Hide the chat', placeNote: 'On a phone held upright the chat is always under the video.',
    overlayOpacity: 'Opacity of the chat over the video', emoteScale: 'Emoji size', showZebra: 'Alternate row background',
    showLines: 'Lines between messages', showMentions: 'Highlight messages that mention me', pageSection: 'Page',
    compactPage: 'Compact: no channel row or description under the video', economy: 'Economy mode: the lightest quality, no avatars, link pictures or animations', hideGame: 'Hide the game strip', theatreToggle: 'Theatre mode',
    allColours: 'All colours', autoColour: 'Automatic', colourLine: 'Borders', colourLive: 'Live mark', designSection: 'My design',
    designNote: 'Save your look as a code, a file or a link and share it. It works on every SyrnykCast site.', designName: 'Design name',
    offerDesign: 'Offer to the streamer', offerQueued: 'Sent: the streamer will see the design and decide whether to add it to the gallery.',
    offerAlready: 'This design is already in the gallery or waiting for the streamer.', offerTooMany: 'Three of your designs already wait for the streamer. Wait for their decision.',
    offerFull: 'The streamer has not looked at earlier offers yet. Try later.', offerNeedsName: 'Give the design a name to offer it.',
    offerSignIn: 'Sign in to the site to offer a design to the streamer.',
    galleryTitle: 'Designs from the streamer', galleryNote: 'The streamer picked ready designs for viewers. Press a name to apply it; you can save your own look as a code first.', galleryHasCss: 'with custom CSS',
    unnamedDesign: 'unnamed', copyCode: 'Copy code', copyLink: 'Copy link', downloadFile: 'Save as a file',
    pasteHere: 'Paste a code, a link or a streamer theme', applyPasted: 'Apply pasted', openFile: 'Open a file',
    designBad: 'This does not look like a SyrnykCast design.', copied: 'Copied', copyFailed: 'Could not copy',
    linkTooLong: 'Copied, but the link is long: a code is safer to share', customCss: 'Custom CSS',
    customCssNote: 'Works only in your browser and only on stream pages. It does not change settings pages and cannot load anything from the internet.',
    designFromLink: 'Apply the design from the link?',
    designReplace: 'Your current look will be replaced. Reset everything in the Appearance window brings the default back.',
    designHasCss: 'This design has custom CSS. It can change anything on the page, but it cannot load anything from the internet or run a program.',
    apply: 'Apply', lookTitle: 'Site appearance', lookNote: 'These settings are kept in this browser only and apply to every page of the site.',
    lookStorageOff: 'This browser does not allow saving, so the settings last only while the page is open.', streamerLook: "Streamer's design",
    streamerThemeIs: "Streamer's theme:", streamerOwnColours: "the streamer's own colours", useStreamerLayout: "Streamer's font, sizes, chat position and badge places",
    useStreamerCss: "Streamer's extra CSS styles", useStreamerHtml: "Streamer's HTML blocks above and below the player",
    noStreamerLook: "Don't use the streamer's design",
    useStreamerFonts: "Streamer's fonts", useStreamerChatBg: "Streamer's chat background",
    comfortTitle: 'Comfortable look', comfortNote: "Your device's colours and font, ordinary sizes, none of the streamer's fonts, backgrounds or styles. Everything else can be changed any time later.",
    comfortOn: 'Turn on the comfortable look', comfortActive: 'The comfortable look is on.', comfortBack: "Bring back the streamer's design",
    deviceFont: 'A font of my device', deviceFontNote: 'The name of any font installed on this device. Empty uses the font chosen above.', themeSection: 'Theme', themeStreamer: 'As the streamer set it', themeAuto: 'As on my device',
    themeCustom: 'My own colours', colourBg: 'Background', colourPanel: 'Panels', colourText: 'Text', colourAccent: 'Accent', colourRaised: 'Buttons',
    colourMuted: 'Secondary text', colourOnAccent: 'Text on accent', colourDanger: 'Errors', colourOk: 'Success', lightTheme: 'Light theme',
    hardToRead: 'Hard to read:', textSection: 'Text', uiScale: 'Interface size', chatScale: 'Chat text size', font: 'Font',
    fontNote: 'Ubuntu Sans and Fixel come with the site. Other fonts come from your device; nothing is loaded from other servers. If a font is missing, the browser picks a similar one.', fontFixel: 'Fixel, a Ukrainian typeface by MacPaw', fontUbuntu: 'Ubuntu Sans, the site\'s main font', fontSystem: 'System',
    fontClassic: 'Classic', fontRounded: 'Rounded', fontSerif: 'Serif', fontMono: 'Monospace', fontReadable: 'Easy reading', density: 'Message spacing',
    densityCompact: 'Compact', densityNormal: 'Normal', densityRoomy: 'Roomy', radius: 'Rounded corners', chatSection: 'Chat', chatWidth: 'Chat width',
    showAvatars: 'Avatars', showTags: 'Platform marks', showBadges: 'Owner and moderator marks', showNameColors: 'Coloured names',
    showTime: 'Message time', accessSection: 'Accessibility', reduceMotion: 'Less motion', underlineLinks: 'Underline links',
    strongFocus: 'Clear keyboard focus frame', resetLook: 'Reset everything', done: 'Done', byDefault: 'Default',
    trustedTitle: 'Trusted domains', trustedNote: 'Links to these domains open at once, without the warning. A domain is added with the box «Trust…» on the warning page. The list is kept in this browser only and is sent nowhere.',
    trustedEmpty: 'No trusted domains.', trustedRemove: 'Remove',
    lookAccountNote: 'These settings are kept in your account and apply on all your devices and in the app.',
    lookAccountOff: 'These settings are kept on this device only.',
    lookAccountSync: 'Same look on all my devices',
  },
};
const t = (key) => STRINGS[language]?.[key] ?? STRINGS.uk[key] ?? common(key);

const look = window.syrnykLook;
const FONTS = [['ubuntu', 'fontUbuntu'], ['fixel', 'fontFixel'], ['system', 'fontSystem'], ['classic', 'fontClassic'], ['rounded', 'fontRounded'], ['serif', 'fontSerif'], ['mono', 'fontMono'], ['readable', 'fontReadable']];
const DENSITIES = [['compact', 'densityCompact'], ['normal', 'densityNormal'], ['roomy', 'densityRoomy']];
const PLACES = [['right', 'placeRight'], ['below', 'placeBelow'], ['overlay', 'placeOverlay'], ['left', 'placeLeft']];
const SWATCH_KEYS = ['bg', 'panel', 'text', 'accent'];
const EXTRA_COLOURS = [['raised', 'colourRaised'], ['line', 'colourLine'], ['muted', 'colourMuted'], ['danger', 'colourDanger'], ['ok', 'colourOk'], ['live', 'colourLive']];
/** The stylesheet defaults, used when a viewer switched off the streamer's layout. */
const APP_LAYOUT = Object.freeze({ text_scale: 100, chat_scale: 100, radius: 6, chat_width: 350 });
const COLOUR_NAMES = { bg: 'colourBg', panel: 'colourPanel', raised: 'colourRaised', text: 'colourText', muted: 'colourMuted', accent: 'colourAccent', 'on-accent': 'colourOnAccent', danger: 'colourDanger', ok: 'colourOk' };
/** Links longer than this may be cut by messengers. */
const LONG_LINK = 6000;

let catalogue = null;

/** Built-in themes and the streamer's look, fetched once per page. */
async function loadCatalogue() {
  catalogue ??= await api('/api/v1/look');
  return catalogue;
}

const themeName = (theme) => (language === 'uk' ? theme.name_uk : theme.name_en);

/** A small strip of a theme's main colours, so people choose by looking. */
function swatchColours(colours) {
  const strip = el('span', { class: 'swatch-colors', 'aria-hidden': 'true' });
  for (const key of SWATCH_KEYS) {
    const part = el('span');
    part.style.background = colours[key];
    strip.append(part);
  }
  return strip;
}

function swatch(label, colours, selected, onPick) {
  return el('button', { type: 'button', class: 'swatch', 'aria-pressed': String(selected), onclick: onPick }, swatchColours(colours), el('span', { text: label }));
}

const check = (label, checked, onChange) => {
  const box = el('input', { type: 'checkbox', checked, onchange: () => onChange(box.checked) });
  return el('label', { class: 'check' }, box, label);
};

const choice = (label, value, options, onChange) => {
  const select = el('select', { onchange: () => onChange(select.value || null) },
    ...options.map(([id, text]) => el('option', { value: id ?? '', text, selected: (value ?? '') === (id ?? '') })));
  return el('label', { class: 'field' }, label, select);
};

/** A slider with its value shown and a button back to the default. */
function range(label, value, [fallback, fallbackLabel], [min, max, step], unit, onChange) {
  const output = el('output');
  const slider = el('input', { type: 'range', min, max, step, value: value ?? fallback, 'aria-label': label });
  const show = (current) => { output.textContent = current === null ? `${fallbackLabel} (${fallback}${unit})` : `${current}${unit}`; };
  show(value);
  slider.addEventListener('input', () => { const number = Number(slider.value); show(number); onChange(number); });
  const back = el('button', { type: 'button', class: 'ghost', text: t('byDefault'), onclick: () => { slider.value = fallback; show(null); onChange(null); } });
  return el('div', { class: 'field range-field stack' }, el('div', { class: 'row' }, el('b', { class: 'grow', text: label }), output, back), slider);
}

function colourInput(label, value, onChange) {
  const box = el('input', { type: 'color', value, oninput: () => onChange(box.value) });
  return el('label', { class: 'colour-field' }, box, label);
}

function problemList(palette) {
  const found = look.problems(palette);
  if (!found.length) return null;
  return el('div', { class: 'stack' }, el('p', { class: 'err', text: t('hardToRead') }),
    el('ul', { class: 'problems' }, ...found.map(([front, back, ratio]) => el('li', { text: `${t(COLOUR_NAMES[front])} / ${t(COLOUR_NAMES[back])}: ${ratio}:1` }))));
}

/** Copies text and briefly says so on the button. */
async function copyWithNote(button, text, done = t('copied')) {
  const label = button.textContent;
  try { await navigator.clipboard.writeText(text); button.textContent = done; } catch { button.textContent = t('copyFailed'); }
  setTimeout(() => { button.textContent = label; }, 2500);
}

function download(name, text) {
  const url = URL.createObjectURL(new Blob([text], { type: 'application/json' }));
  const link = el('a', { href: url, download: name });
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

const fileName = (name) => `${(name || 'syrnykcast-design').toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '-').replace(/^-|-$/g, '') || 'syrnykcast-design'}.json`;

/** Opens the window inside `dialog`. */
export async function openLookDialog(dialog) {
  if (!look) return;
  const data = await loadCatalogue();
  const channel = data.channel;
  let prefs = look.read();
  const stored = look.canStore();

  const update = (change, redraw = false) => {
    prefs = { ...prefs, ...change };
    look.save(prefs);
    look.apply(prefs);
    if (redraw) draw();
  };

  /** What a field falls back to: the streamer's value, or the plain default when that is off. */
  const base = () => (prefs.streamerLayout ? channel.layout : APP_LAYOUT);
  const baseLabel = () => t(prefs.streamerLayout ? 'asStreamer' : 'byDefault');
  const fallback = (key) => [base()[key], baseLabel()];

  function streamerSection() {
    const preset = data.presets.find((theme) => theme.id === channel.theme);
    const name = channel.custom_colours ? t('streamerOwnColours') : preset ? themeName(preset) : channel.theme;
    const rows = [el('p', { class: 'note', text: `${t('streamerThemeIs')} «${name}»` }),
      check(t('useStreamerLayout'), prefs.streamerLayout, (on) => update({ streamerLayout: on }, true))];
    if (channel.has_custom_css) rows.push(check(t('useStreamerCss'), prefs.streamerCss, (on) => update({ streamerCss: on })));
    if (channel.has_custom_html) rows.push(check(t('useStreamerHtml'), prefs.streamerHtml, (on) => update({ streamerHtml: on })));
    if (channel.has_own_fonts) rows.push(check(t('useStreamerFonts'), prefs.streamerFonts !== false, (on) => update({ streamerFonts: on })));
    if (channel.has_chat_background) rows.push(check(t('useStreamerChatBg'), prefs.streamerChatBg !== false, (on) => update({ streamerChatBg: on })));
    rows.push(el('button', { type: 'button', text: t('noStreamerLook'), onclick: () => update({
      theme: prefs.theme === 'streamer' ? 'auto' : prefs.theme, streamerLayout: false, streamerCss: false, streamerHtml: false,
    }, true) }));
    return el('section', { class: 'stack' }, el('h3', { text: t('streamerLook') }), ...rows);
  }

  function customColours() {
    const problems = el('div');
    const showProblems = () => problems.replaceChildren(...[problemList(look.derivePalette(prefs.custom))].filter(Boolean));
    const setColour = (key) => (value) => { update({ custom: { ...prefs.custom, [key]: value } }); showProblems(); };
    const derived = look.derivePalette({ ...prefs.custom, ...Object.fromEntries(EXTRA_COLOURS.map(([key]) => [key, undefined])) });
    const extras = EXTRA_COLOURS.map(([key, label]) => el('div', { class: 'row' },
      colourInput(t(label), prefs.custom[key] || derived[key], setColour(key)),
      prefs.custom[key] ? el('button', { type: 'button', class: 'ghost', text: t('autoColour'), onclick: () => {
        const next = { ...prefs.custom };
        delete next[key];
        update({ custom: next }, true);
      } }) : null));
    const details = el('details', {}, el('summary', { text: t('allColours') }), el('div', { class: 'colour-grid' }, ...extras));
    const node = el('div', { class: 'stack' },
      el('div', { class: 'colour-grid' },
        colourInput(t('colourBg'), prefs.custom.bg, setColour('bg')), colourInput(t('colourPanel'), prefs.custom.panel, setColour('panel')),
        colourInput(t('colourText'), prefs.custom.text, setColour('text')), colourInput(t('colourAccent'), prefs.custom.accent, setColour('accent'))),
      check(t('lightTheme'), prefs.custom.light, (on) => update({ custom: { ...prefs.custom, light: on } })), details, problems);
    showProblems();
    return node;
  }

  function themeSection() {
    const pick = (theme) => () => update({ theme }, true);
    const autoTheme = data.presets.find((theme) => theme.id === data.auto.dark);
    const tiles = [
      swatch(t('themeStreamer'), channel.tokens, prefs.theme === 'streamer', pick('streamer')),
      swatch(t('themeAuto'), autoTheme.palette, prefs.theme === 'auto', pick('auto')),
      ...data.presets.map((theme) => swatch(themeName(theme), theme.palette, prefs.theme === theme.id, pick(theme.id))),
      swatch(t('themeCustom'), prefs.custom, prefs.theme === 'custom', pick('custom')),
    ];
    return el('section', { class: 'stack' }, el('h3', { text: t('themeSection') }), el('div', { class: 'swatches' }, ...tiles),
      prefs.theme === 'custom' ? customColours() : null);
  }

  function textSection() {
    const fonts = [[null, baseLabel()], ...FONTS.map(([id, key]) => [id, t(key)])];
    return el('section', { class: 'stack' }, el('h3', { text: t('textSection') }),
      range(t('uiScale'), prefs.textScale, fallback('text_scale'), [80, 160, 5], ' %', (value) => update({ textScale: value })),
      range(t('chatScale'), prefs.chatScale, fallback('chat_scale'), [80, 220, 5], ' %', (value) => update({ chatScale: value })),
      range(t('emoteScale'), prefs.emoteScale, [100, t('byDefault')], [100, 300, 10], ' %', (value) => update({ emoteScale: value })),
      choice(t('font'), prefs.font, fonts, (value) => update({ font: value })), el('p', { class: 'note', text: t('fontNote') }),
      deviceFont(),
      choice(t('density'), prefs.density, [[null, baseLabel()], ...DENSITIES.map(([id, key]) => [id, t(key)])], (value) => update({ density: value })),
      range(t('radius'), prefs.radius, fallback('radius'), [0, 16, 1], ' px', (value) => update({ radius: value })));
  }

  function chatSection() {
    const places = [[null, baseLabel()], ...PLACES.map(([id, key]) => [id, t(key)]), ['hidden', t('placeHidden')]];
    const current = prefs.chatCollapsed ? 'hidden' : prefs.chatSide;
    const place = choice(t('chatPlace'), current, places, (value) => {
      if (value === 'hidden') update({ chatCollapsed: true }, true);
      else update({ chatSide: value, chatCollapsed: false }, true);
    });
    const overlay = document.documentElement.dataset.chat === 'overlay';
    return el('section', { class: 'stack' }, el('h3', { text: t('chatSection') }), place, el('p', { class: 'note', text: t('placeNote') }),
      overlay ? range(t('overlayOpacity'), prefs.overlayOpacity, [72, t('byDefault')], [20, 100, 2], ' %', (value) => update({ overlayOpacity: value })) : null,
      range(t('chatWidth'), prefs.chatWidth, fallback('chat_width'), [260, 520, 10], ' px', (value) => update({ chatWidth: value })),
      el('div', { class: 'grid-2' },
        check(t('showAvatars'), prefs.avatars, (on) => update({ avatars: on })), check(t('showTags'), prefs.platformTags, (on) => update({ platformTags: on })),
        check(t('showBadges'), prefs.badges, (on) => update({ badges: on })), check(t('showNameColors'), prefs.nameColors, (on) => update({ nameColors: on })),
        check(t('showTime'), prefs.timestamps, (on) => update({ timestamps: on })), check(t('showMentions'), prefs.mentions, (on) => update({ mentions: on })),
        check(t('showZebra'), prefs.zebra, (on) => update({ zebra: on })), check(t('showLines'), prefs.separators, (on) => update({ separators: on }))));
  }

  function pageSection() {
    return el('section', { class: 'stack' }, el('h3', { text: t('pageSection') }),
      check(t('economy'), prefs.economy ?? Boolean(navigator.connection?.saveData), (on) => update({ economy: on })),
      check(t('compactPage'), prefs.compactPage, (on) => update({ compactPage: on })),
      check(t('hideGame'), prefs.hideGameStrip, (on) => update({ hideGameStrip: on })),
      check(t('theatreToggle'), prefs.theatre, (on) => update({ theatre: on })));
  }

  function accessSection() {
    return el('section', { class: 'stack' }, el('h3', { text: t('accessSection') }),
      check(t('reduceMotion'), prefs.reduceMotion, (on) => update({ reduceMotion: on })),
      check(t('underlineLinks'), prefs.underlineLinks, (on) => update({ underlineLinks: on })),
      check(t('strongFocus'), prefs.strongFocus, (on) => update({ strongFocus: on })));
  }

  function designSection() {
    const name = el('input', { value: prefs.name, maxLength: 60, placeholder: t('unnamedDesign'), oninput: () => update({ name: name.value }) });
    const pasted = el('textarea', { spellcheck: false, placeholder: t('pasteHere'), rows: 3 });
    const message = el('p', { class: 'note', role: 'status' });
    const design = () => look.exportDesign(prefs);
    const take = (text) => {
      try {
        const incoming = look.readDesign(text);
        prefs = { ...look.DEFAULTS, custom: { ...look.DEFAULTS.custom }, ...incoming, theatre: prefs.theatre, chatCollapsed: prefs.chatCollapsed };
        look.save(prefs);
        look.apply(prefs);
        draw();
        return true;
      } catch { message.textContent = t('designBad'); message.className = 'err'; return false; }
    };
    const file = el('input', { type: 'file', accept: '.json,application/json', hidden: true, onchange: async () => {
      const chosen = file.files?.[0];
      if (chosen && chosen.size <= look.MAX_DESIGN_CSS * 2) take(await chosen.text()); else message.textContent = t('designBad');
    } });
    const link = el('button', { type: 'button', text: t('copyLink'), onclick: () => {
      const url = `${location.origin}/#design=${look.encodeLink(design())}`;
      copyWithNote(link, url, url.length > LONG_LINK ? t('linkTooLong') : t('copied'));
    } });
    const code = el('button', { type: 'button', text: t('copyCode'), onclick: () => copyWithNote(code, JSON.stringify(design())) });
    const answers = { queued: 'offerQueued', already_there: 'offerAlready', too_many: 'offerTooMany', queue_full: 'offerFull', unusable: 'designBad' };
    const offer = el('button', { type: 'button', text: t('offerDesign'), onclick: async () => {
      if (!prefs.name?.trim()) { message.textContent = t('offerNeedsName'); message.className = 'err'; return; }
      offer.disabled = true;
      try {
        const result = await api('/api/v1/me/design-suggestions', { method: 'POST', body: { name: prefs.name, code: look.encodeLink(design()) } });
        message.textContent = t(answers[result.outcome] || 'designBad');
        message.className = result.outcome === 'queued' ? 'note' : 'err';
      } catch (error) {
        // A signed-out viewer gets the server's «Спершу увійдіть.»; this window says it in the page's language.
        message.textContent = !error.data || error.data.error === 'Спершу увійдіть.' ? t('offerSignIn') : error.data.error;
        message.className = 'err';
      } finally { offer.disabled = false; }
    } });
    const offered = (data.designs || []).map((entry) => {
      let incoming = null;
      try { incoming = look.readDesign(`#design=${entry.code}`); } catch { return null; }
      return el('button', { type: 'button', text: incoming.css ? `${entry.name} (${t('galleryHasCss')})` : entry.name,
        onclick: () => take(`#design=${entry.code}`) });
    }).filter(Boolean);
    const gallery = offered.length ? el('div', { class: 'stack' }, el('h4', { text: t('galleryTitle') }),
      el('p', { class: 'note', text: t('galleryNote') }), el('div', { class: 'row' }, ...offered)) : null;
    return el('section', { class: 'stack' }, el('h3', { text: t('designSection') }), gallery, el('p', { class: 'note', text: t('designNote') }),
      el('label', { class: 'field' }, t('designName'), name),
      el('div', { class: 'row' }, code, link,
        el('button', { type: 'button', text: t('downloadFile'), onclick: () => download(fileName(prefs.name), JSON.stringify(design(), null, 2)) }), offer),
      pasted, el('div', { class: 'row' },
        el('button', { type: 'button', class: 'primary', text: t('applyPasted'), onclick: () => take(pasted.value) }),
        el('button', { type: 'button', text: t('openFile'), onclick: () => file.click() }), file),
      message);
  }

  function cssSection() {
    const box = el('textarea', { value: prefs.css, spellcheck: false, rows: 5, maxLength: look.MAX_DESIGN_CSS, placeholder: '.msg { font-weight: 500; }' });
    let timer = null;
    box.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(() => update({ css: box.value }), 300); });
    return el('details', {}, el('summary', { text: t('customCss') }), el('div', { class: 'stack' }, el('p', { class: 'note', text: t('customCssNote') }), box));
  }

  /** Any font installed on the viewer's device, by name; applied once the name is valid. */
  function deviceFont() {
    const box = el('input', { value: prefs.fontName || '', maxLength: 64, autocomplete: 'off', spellcheck: false, placeholder: 'Ubuntu, Noto Sans, Comic Neue…' });
    box.addEventListener('change', () => {
      const name = box.value.trim();
      // A name with quotes or brackets could break the page's styles, so it is refused.
      const clean = look.sanitize({ fontName: name }).fontName ?? '';
      box.value = clean;
      update({ fontName: clean });
    });
    return el('label', { class: 'field' }, t('deviceFont'), el('small', { text: t('deviceFontNote') }), box);
  }

  /** The comfortable look: on top, so a viewer who feels uneasy finds it first. */
  function comfortSection() {
    const active = Object.entries(look.COMFORT).every(([key, value]) => prefs[key] === value);
    return el('section', { class: 'stack comfort' }, el('h3', { text: t('comfortTitle') }), el('p', { class: 'note', text: t('comfortNote') }),
      active
        ? el('div', { class: 'row' }, el('span', { class: 'good', text: t('comfortActive') }),
          el('button', { type: 'button', text: t('comfortBack'), onclick: () => update({ ...look.DEFAULTS, custom: prefs.custom, theatre: prefs.theatre, chatCollapsed: prefs.chatCollapsed }, true) }))
        : el('button', { type: 'button', class: 'primary', text: t('comfortOn'), onclick: () => update({ ...look.COMFORT }, true) }));
  }

  /** Domains whose links open without the warning (В-735), kept in this browser only. */
  function trustSection() {
    const rows = trustedDomains().map((domain) => el('div', { class: 'row trusted-domain' },
      el('span', { text: domain }),
      el('button', { type: 'button', text: t('trustedRemove'), 'aria-label': `${t('trustedRemove')}: ${domain}`, onclick: () => { forgetDomain(domain); draw(); } })));
    return el('section', { class: 'stack trusted-domains' }, el('h3', { text: t('trustedTitle') }), el('p', { class: 'note', text: t('trustedNote') }),
      ...(rows.length ? rows : [el('p', { class: 'note', text: t('trustedEmpty') })]));
  }

  /** Where the settings live; a signed-in viewer can keep one device apart from the account. */
  function whereKept() {
    const sync = lookSync();
    if (!sync || !stored) return [el('p', { class: 'note', text: stored ? t('lookNote') : t('lookStorageOff') })];
    const on = document.documentElement.dataset.lookAccount !== 'off';
    return [el('p', { class: 'note', text: on ? t('lookAccountNote') : t('lookAccountOff') }),
      check(t('lookAccountSync'), on, (value) => {
        sync.setOn(value).then(() => { prefs = look.read(); draw(); }).catch(() => draw());
      })];
  }

  function draw() {
    const scroll = dialog.scrollTop;
    dialog.replaceChildren(el('div', { class: 'stack' },
      el('h2', { text: t('lookTitle') }), ...whereKept(),
      comfortSection(), streamerSection(), themeSection(), textSection(), chatSection(), pageSection(), accessSection(), trustSection(), designSection(), cssSection(),
      el('div', { class: 'row' },
        el('button', { type: 'button', class: 'primary', text: t('done'), onclick: () => dialog.close() }),
        el('button', { type: 'button', class: 'danger', text: t('resetLook'), onclick: () => { prefs = look.reset(); look.apply(prefs); draw(); } }))));
    dialog.scrollTop = scroll;
  }

  draw();
  if (!dialog.open) dialog.showModal();
}

/** Asks before applying a design that arrived in a link, then removes it from the address. */
export function offerDesignFromLink(dialog, code) {
  if (!look) return;
  let incoming;
  try { incoming = look.readDesign(`#design=${code}`); } catch { return; }
  history.replaceState(null, '', location.pathname + location.search);
  const close = () => dialog.close();
  dialog.replaceChildren(el('div', { class: 'stack' },
    el('h2', { text: t('designFromLink') }),
    el('p', { text: `«${incoming.name || t('unnamedDesign')}»` }),
    el('p', { class: 'note', text: t('designReplace') }),
    incoming.css ? el('p', { class: 'err', text: t('designHasCss') }) : null,
    el('div', { class: 'row' },
      el('button', { type: 'button', class: 'primary', text: t('apply'), onclick: () => {
        const current = look.read();
        const prefs = { ...look.DEFAULTS, custom: { ...look.DEFAULTS.custom }, ...incoming, theatre: current.theatre, chatCollapsed: current.chatCollapsed };
        look.save(prefs);
        look.apply(prefs);
        close();
      } }),
      el('button', { type: 'button', text: t('cancel'), onclick: close }))));
  if (!dialog.open) dialog.showModal();
}
