// «Чат на екрані»: the chat of every platform as an OBS source. Every change shows at once in the
// preview, drawn by the same code as the OBS page (chat-overlay-render.js); saving updates open
// OBS sources without reloading them.
import { fitCapHeights } from './cap-height.js';
import { api, el } from './common.js';
import { card, check, copyRow, field, flash, input, run } from './admin-ui.js';
import {
  FITS, FONT_TYPES, GENERIC_FONTS, IMAGE_TYPES, WEIGHTS, choose, colour, fileSlot, grid, hasUkrainianLetters, listLocalFonts, section, shownWhen, slider, toggle,
} from './style-controls.js';
import { PLATFORM_NAMES, SAMPLES, applyOverlay, messageNode, placeMark, platformLogo, sampleMessage, usesLightNames } from './chat-overlay-render.js';
import { fontFamily } from './fonts.js';

const PLATFORMS = ['syrnykcast', 'twitch', 'youtube'];
const IMAGE_PATH = '/api/v1/admin/alerts/image';
const FONT_PATH = '/api/v1/admin/alerts/font';
const NEWEST = [['bottom', 'Знизу, старі йдуть угору'], ['top', 'Згори, старі йдуть униз']];
const SIDES = [['left', 'Ліворуч'], ['right', 'Праворуч']];
const ARRANGEMENTS = [['inline', 'Ім\'я й текст в одному рядку'], ['stacked', 'Ім\'я над текстом']];
const ENTRANCES = [['slide', 'Виїжджає збоку'], ['rise', 'Піднімається знизу'], ['fade', 'Проявляється'], ['pop', 'Вискакує'], ['none', 'Одразу']];
const MARKS = [['logo', 'Логотип платформи'], ['plate', 'Логотип на кружечку'], ['stripe', 'Смуга кольору платформи'], ['nothing', 'Нічого, лише вигляд платформи']];
const BADGE_COLORS = [['platform', 'Свої кольори ролей'], ['accent', 'Колір платформи з налаштувань'], ['plain', 'Колір тексту, без плашок']];
const NAME_COLORS = [['person', 'Свій колір кожної людини'], ['platform', 'Колір платформи'], ['single', 'Один колір для всіх']];
const FILLS = [['clear', 'Нічого, видно етер'], ['color', 'Колір'], ['gradient', 'Градієнт'], ['image', 'Своя картинка або GIF']];
const SCENES = [['game', 'Над грою'], ['dark', 'Над темним'], ['light', 'Над світлим'], ['checks', 'Над шахівкою']];

/** Ready looks; each changes only what it names, the rest stays the streamer's. */
const THEMES = [
  { name: 'Класичний', swatch: ['#14121c', '#ffffff', '#9146ff'], apply: (s) => { Object.assign(s.bubble, { fill: 'color', color: '#14121c', opacity: 62, radius: 12, border: 0, padding: 8, shadow: false }); Object.assign(s.text, { stroke: 0, shadow: 18, shadow_x: 0, shadow_y: 6, font: '', uppercase_names: false }); s.platform_mark = 'logo'; s.badge_colors = 'platform'; } },
  { name: 'Прозорий з обведенням', swatch: ['#38719f', '#ffffff', '#000000'], apply: (s) => { Object.assign(s.bubble, { fill: 'clear', border: 0, padding: 4, shadow: false }); Object.assign(s.text, { stroke: 7, stroke_color: '#000000', shadow: 30, shadow_y: 8, weight: 700 }); s.platform_mark = 'plate'; } },
  { name: 'Бульбашки', swatch: ['#2b1f4a', '#ffffff', '#11324a'], apply: (s) => { Object.assign(s.bubble, { fill: 'gradient', color: '#2b1f4a', color_to: '#11324a', angle: 135, opacity: 88, radius: 22, padding: 10, shadow: true }); Object.assign(s.text, { stroke: 0, shadow: 0, shadow_y: 0 }); s.arrangement = 'stacked'; s.entrance = 'pop'; } },
  { name: 'Смуги платформ', swatch: ['#0f1117', '#ffffff', '#ff0033'], apply: (s) => { Object.assign(s.bubble, { fill: 'color', color: '#0f1117', opacity: 80, radius: 4, padding: 8 }); s.platform_mark = 'stripe'; s.badge_colors = 'accent'; s.name_colors = 'platform'; } },
  { name: 'Світлий', swatch: ['#fff8e8', '#241a0c', '#ffc23d'], apply: (s) => { Object.assign(s.bubble, { fill: 'color', color: '#fff8e8', opacity: 94, radius: 14, border: 0, padding: 9, shadow: true }); Object.assign(s.text, { color: '#241a0c', stroke: 0, shadow: 0, shadow_y: 0 }); s.name_colors = 'person'; } },
  { name: 'Неон', swatch: ['#07070c', '#e8fdff', '#00f0ff'], apply: (s) => { Object.assign(s.bubble, { fill: 'color', color: '#07070c', opacity: 70, radius: 6, border: 2, border_color: '#00f0ff', padding: 8 }); Object.assign(s.text, { color: '#e8fdff', shadow: 40, shadow_color: '#00f0ff', shadow_x: 0, shadow_y: 0, stroke: 0, uppercase_names: true }); s.platform_mark = 'plate'; } },
  { name: 'Ретро-гра', swatch: ['#1b1b2f', '#ffffff', '#ff4fd8'], apply: (s) => { Object.assign(s.bubble, { fill: 'color', color: '#1b1b2f', opacity: 92, radius: 0, border: 3, border_color: '#ff4fd8', padding: 8 }); Object.assign(s.text, { font: 'monospace', uppercase_names: true, stroke: 0, shadow: 0, shadow_x: 8, shadow_y: 8, shadow_color: '#ff4fd8' }); s.entrance = 'none'; } },
  { name: 'Великий для телефонів', swatch: ['#14121c', '#ffffff', '#ffc23d'], apply: (s) => { s.text.size = 32; s.text.line_height = 130; s.max_messages = 6; s.gap = 10; } },
];

/** The preview: the same column as in OBS over a picture, with sample messages. */
function preview(settings, botName) {
  const root = el('div', { class: 'co-root' });
  const stage = el('div', { class: 'co-stage', 'data-scene': 'game' }, root);
  const scene = el('select', {}, ...SCENES.map(([id, text]) => el('option', { value: id, text })));
  scene.addEventListener('input', () => { stage.dataset.scene = scene.value; });
  let pending = null;
  const refresh = () => {
    clearTimeout(pending);
    // A slider sends many changes a second; drawing once they settle keeps the panel smooth.
    pending = setTimeout(async () => {
      await applyOverlay(root, settings);
      const light = usesLightNames(settings);
      const messages = SAMPLES.map((_, index) => sampleMessage(index, botName))
        .filter((message) => settings.platforms.includes(message.platform))
        .filter((message) => !(settings.hide_bot && message.badges.includes('bot')))
        .filter((message) => !(message.notice && !settings.show_notices))
        .slice(-settings.max_messages);
      const nodes = messages.map((message) => messageNode(message, settings, new Map(), light));
      if (settings.newest === 'top') nodes.reverse();
      root.replaceChildren(...nodes);
      fitCapHeights(root);
    }, 60);
  };
  refresh();
  const node = el('div', { class: 'stack co-preview' }, stage, el('div', { class: 'row' }, field('Фон перегляду', scene)));
  return { node, refresh };
}

/** Width of the badge constructor's stage, pixels of the OBS source: room for the start of each line. */
const BADGE_STAGE_WIDTH = 300;
const MARK_LABELS = {
  logo: 'Логотип платформи', owner: 'Власник', moderator: 'Модератор', vip: 'VIP', subscriber: 'Підписник',
  member: 'Учасник каналу', verified: 'Підтверджений акаунт', bot: 'Бот',
};
const MARK_SHIFT = 100;

/** Lines that carry every badge once (the owner and a moderator never share a line) and the logo. */
function constructorMessages(botName) {
  const now = Date.now();
  return [
    { id: 'le-1', platform: 'twitch', author: 'Модераторка', author_id: 'le1', is_moderator: true, badges: ['vip', 'subscriber'], text: 'Привіт!', sent_at_ms: now },
    { id: 'le-2', platform: 'youtube', author: 'Учасник', author_id: 'le2', badges: ['member', 'verified'], text: 'Звук чудовий', sent_at_ms: now },
    { id: 'le-3', platform: 'syrnykcast', author: 'Власник', author_id: 'le3', is_owner: true, badges: [], text: 'Дякую!', sent_at_ms: now },
    { id: 'le-4', platform: 'syrnykcast', author: botName, author_id: 'bot', badges: ['bot'], text: '!правила', sent_at_ms: now },
  ];
}

/** The capital height around a badge in pixels: the unit its shift is stored in. */
function capHeight(node) {
  const probe = el('span');
  probe.style.setProperty('display', 'inline-block');
  probe.style.setProperty('width', '0');
  probe.style.setProperty('height', 'var(--cap-h, var(--cap-default))');
  node.after(probe);
  const height = probe.offsetHeight || 1;
  probe.remove();
  return height;
}

/**
 * The scene of the badge constructor (В-705): the same lines as in OBS, drawn by the same code, at
 * the text size of the settings. The editor works in pixels; a shift is stored in hundredths of
 * the capital height, so it follows the text size.
 */
function badgeScene(settings, shown, botName) {
  const caps = new Map();
  let scene = null;
  return {
    width: BADGE_STAGE_WIDTH,
    async render(stage) {
      const look = { ...settings, show_badges: true, marks: settings.marks || {} };
      const root = el('div', { class: 'co-root' });
      await applyOverlay(root, look);
      root.dataset.entrance = 'none';
      const light = usesLightNames(look);
      root.replaceChildren(...constructorMessages(botName).map((message) => messageNode(message, look, new Map(), light)));
      stage.replaceChildren(root);
      fitCapHeights(root);
      scene = stage;
    },
    items(stage) {
      const first = new Map();
      for (const node of stage.querySelectorAll('[data-mark-key]')) if (!first.has(node.dataset.markKey)) first.set(node.dataset.markKey, node);
      return [...first].map(([key, node]) => {
        const cap = capHeight(node);
        caps.set(key, cap);
        const placement = { dx: 0, dy: 0, scale: 100, rotate: 0, ...settings.marks?.[key] };
        return {
          id: key, label: MARK_LABELS[key] || key, node,
          value: { x: (placement.dx / 100) * cap, y: (placement.dy / 100) * cap, scale: placement.scale, rotate: placement.rotate },
          limits: { x: [-cap, cap], y: [-cap, cap], scale: [50, 200], rotate: [-180, 180] },
        };
      });
    },
    onChange(key, value) {
      const cap = caps.get(key) || 1;
      const shift = (px) => Math.max(-MARK_SHIFT, Math.min(MARK_SHIFT, Math.round((px / cap) * 100)));
      const placement = { dx: shift(value.x), dy: shift(value.y), scale: value.scale, rotate: value.rotate };
      const marks = { ...settings.marks };
      if (placement.dx || placement.dy || placement.scale !== 100 || placement.rotate) marks[key] = placement;
      else delete marks[key];
      settings.marks = marks;
      for (const node of scene?.querySelectorAll(`[data-mark-key="${key}"]`) || []) placeMark(node, key, settings);
      shown.refresh();
      return { x: (placement.dx / 100) * cap, y: (placement.dy / 100) * cap, scale: placement.scale, rotate: placement.rotate };
    },
  };
}

/**
 * The card of the badge constructor. The editor loads only when it is opened (В-706) and then
 * takes the whole window on a sheet of its own, like a photo editor, so the stage has room and the
 * hints stay beside it. The sheet hangs on <body>: a transformed ancestor would pin a fixed
 * element to itself instead of the window.
 */
function badgeConstructor(settings, shown, updates, save, botName) {
  let editor = null;
  let sheet = null;
  let pending = null;
  const reset = (status) => {
    const before = structuredClone(settings.marks || {});
    editor?.resetAll();
    settings.marks = {};
    shown.refresh();
    const text = 'Значки повернуто на рівні місця. Збережіть, щоб це пішло в OBS.';
    if (status) status.textContent = text;
    else flash(text, false, () => { settings.marks = before; shown.refresh(); });
  };
  const buttons = (status) => [
    el('button', { type: 'button', class: 'primary', text: 'Зберегти', onclick: async () => {
      const saved = await save(true);
      if (status) status.textContent = saved ? 'Збережено. Чат в OBS оновився сам.' : 'Не збережено: подивіться повідомлення внизу сторінки після закриття.';
    } }),
    el('button', { type: 'button', text: 'Скинути', title: 'Повернути всі значки на рівні місця', onclick: () => reset(status) }),
  ];
  const close = () => {
    editor?.close();
    editor = null;
    sheet?.remove();
    sheet = null;
    document.documentElement.classList.remove('le-locked');
    open.focus();
  };
  const open = el('button', { type: 'button', text: 'Відкрити конструктор', onclick: async () => {
    open.disabled = true;
    try {
      const { openLayoutEditor } = await import('./layout-editor.js');
      const host = el('div', { class: 'le-host' });
      const status = el('p', { class: 'note', role: 'status' });
      sheet = el('section', { class: 'card stack le-full', role: 'dialog', 'aria-modal': 'true', 'aria-label': 'Конструктор значків' },
        el('div', { class: 'row wrap le-sheet-head' }, el('h2', { text: 'Конструктор значків' }), ...buttons(status),
          el('button', { type: 'button', text: 'Закрити конструктор', onclick: close })),
        status, host);
      document.body.append(sheet);
      document.documentElement.classList.add('le-locked');
      editor = openLayoutEditor(host, badgeScene(settings, shown, botName));
    } catch (error) {
      close();
      flash(`Конструктор не відкрився: ${error.message}. Оновіть сторінку й спробуйте ще раз.`, true);
    } finally {
      open.disabled = false;
    }
  } });
  // Other cards change the text size, the fonts or the badges; the stage follows them.
  updates.push(() => {
    if (!editor) return;
    clearTimeout(pending);
    pending = setTimeout(() => editor?.refresh(), 150);
  });
  return card('Конструктор значків',
    el('p', { class: 'note', text: 'Переставте логотип платформи й значки ролей з точністю до пікселя: тягніть значок мишею чи пальцем, змінюйте розмір кутовою ручкою рамки, повертайте круглою ручкою над нею. Те саме роблять кнопки й поля під сценою. Поки нічого не змінено, значки стоять рівно з літерами імені.' }),
    el('div', { class: 'row wrap' }, open, ...buttons(null)));
}

/** A font: one of the computer's, a generic family, or an uploaded file, with a check for Ґ Є І Ї. */
function fontEditor(look, changed, datalist, { label, empty }) {
  const coverage = el('small', { class: 'err', hidden: true });
  const check = async () => {
    const family = await fontFamily(look);
    const generic = !family || !family.startsWith('"');
    coverage.hidden = generic || hasUkrainianLetters(family);
    coverage.textContent = `У шрифті ${family} немає літер Ґ, Є, І чи Ї (або його немає на цьому комп'ютері): браузер підставить інші, і слова виглядатимуть зшитими з різних шрифтів.`;
  };
  const update = () => { check(); changed(); };
  const name = input(look.font, { maxLength: 64, placeholder: empty, autocomplete: 'off', list: datalist.id });
  name.addEventListener('input', () => { look.font = name.value.trim(); update(); });
  check();
  return el('div', { class: 'stack-tight' },
    field(label, name),
    coverage,
    fileSlot(look, 'font_file', { path: FONT_PATH, accept: FONT_TYPES, empty: 'Або свій файл шрифту (WOFF2, WOFF, TTF, OTF до 4 МіБ): працює на будь-якому комп\'ютері.', picture: false }, update));
}

/** A box under each message or the background of the column. */
function surfaceEditor(surface, changed, updates, { clearText }) {
  const fills = FILLS.map(([id, text]) => [id, id === 'clear' ? clearText : text]);
  return el('div', { class: 'stack' },
    field('Чим заповнити', choose(surface, 'fill', fills, changed)),
    shownWhen(grid(field('Колір', colour(surface, 'color', changed)), field('Другий колір градієнта', colour(surface, 'color_to', changed))), () => ['color', 'gradient'].includes(surface.fill), updates),
    shownWhen(field('Напрямок градієнта', slider(surface, 'angle', { min: 0, max: 359, unit: '°' }, changed)), () => surface.fill === 'gradient', updates),
    shownWhen(el('div', { class: 'stack-tight' },
      field('Картинка або GIF', fileSlot(surface, 'image', { path: IMAGE_PATH, accept: IMAGE_TYPES, empty: 'Фото, візерунок, анімований GIF.' }, changed)),
      field('Як заповнити', choose(surface, 'fit', FITS, changed))), () => surface.fill === 'image', updates),
    shownWhen(field('Прозорість фону', slider(surface, 'opacity', { min: 0, max: 100, unit: ' %', format: (value) => `${value} % видно` }, changed)), () => surface.fill !== 'clear', updates),
    grid(field('Заокруглення кутів', slider(surface, 'radius', { min: 0, max: 60, unit: ' px' }, changed)), field('Відступ усередині', slider(surface, 'padding', { min: 0, max: 40, unit: ' px' }, changed))),
    grid(field('Рамка', slider(surface, 'border', { min: 0, max: 12, unit: ' px' }, changed)), field('Колір рамки', colour(surface, 'border_color', changed))),
    toggle(surface, 'shadow', 'Тінь під ним', changed));
}

function platformCard(platform, settings, changed, datalist) {
  const look = settings.platform_looks[platform];
  const svg = platformLogo(platform);
  svg.style.fill = look.accent;
  const recolour = () => { svg.style.fill = look.accent; changed(); };
  return el('fieldset', { class: 'alert-section' }, el('legend', {}, svg, PLATFORM_NAMES[platform]),
    fontEditor(look, changed, datalist, { label: 'Шрифт людей з цієї платформи', empty: 'Як у всього чату' }),
    grid(field('Колір платформи', colour(look, 'accent', recolour)), field('Колір імен', colour(look, 'name_color', changed))),
    colour(look, 'text_color', changed, { optional: 'Свій колір тексту', fallback: '#ffffff' }),
    colour(look, 'bubble_color', changed, { optional: 'Свій колір підкладки', fallback: '#14121c' }));
}

function hiddenNames(settings, changed) {
  const box = el('textarea', { rows: 4, spellcheck: false, value: settings.hidden_names.join('\n'), placeholder: 'Nightbot\nStreamElements' });
  box.addEventListener('input', () => {
    settings.hidden_names = box.value.split('\n').map((line) => line.trim()).filter(Boolean);
    changed();
  });
  return box;
}

/** `botName` is the bot's name from «Сайт»; the samples and notes use it. */
export async function chatOverlayPanel(botName) {
  let settings = await api('/api/v1/chat-overlay/settings');
  const root = el('div', { class: 'stack' });

  async function save(loud = true) {
    const saved = await run(() => api('/api/v1/admin/chat-overlay', { method: 'PUT', body: settings }), loud ? 'Збережено. Чат в OBS оновився сам.' : '');
    if (saved) settings = saved;
    if (saved && !loud) flash('');
    return saved;
  }

  function draw() {
    const datalist = el('datalist', { id: 'chat-overlay-fonts' }, ...GENERIC_FONTS.map(([id, text]) => el('option', { value: id, label: text })));
    const shown = preview(settings, botName);
    const updates = [];
    const changed = () => { for (const update of updates) update(); shown.refresh(); };
    const address = copyRow('Адреса для OBS', `${location.origin}/chat-overlay`);
    const platformBoxes = PLATFORMS.map((platform) => {
      const box = check(PLATFORM_NAMES[platform], settings.platforms.includes(platform));
      box.box.addEventListener('input', () => {
        settings.platforms = PLATFORMS.filter((name) => (name === platform ? box.box.checked : settings.platforms.includes(name)));
        changed();
      });
      return box;
    });
    const themes = el('div', { class: 'theme-grid' }, ...THEMES.map((theme) => {
      const button = el('button', { type: 'button', class: 'theme-swatch', text: theme.name, onclick: () => {
        const before = structuredClone(settings);
        theme.apply(settings);
        draw();
        flash(`Тему «${theme.name}» застосовано. Подивіться перегляд і збережіть.`, false, () => { settings = before; draw(); });
      } });
      const [background, text, accent] = theme.swatch;
      button.style.setProperty('--swatch-bg', background);
      button.style.setProperty('--swatch-text', text);
      button.style.setProperty('--swatch-accent', accent);
      return button;
    }));
    const css = el('textarea', { value: settings.custom_css, rows: 6, spellcheck: false, placeholder: '.co-name { letter-spacing: .04em; }', 'aria-label': 'Власний CSS чату на екрані' });
    css.addEventListener('input', () => { settings.custom_css = css.value; });
    const findFonts = 'queryLocalFonts' in window
      ? el('button', { type: 'button', text: "Показати шрифти цього комп'ютера", onclick: () => listLocalFonts(datalist, fontsNote) })
      : el('small', { class: 'note', text: "Список шрифтів комп'ютера показують Chromium і Chrome. Тут назву можна вписати: усі назви показує команда fc-list : family." });
    const fontsNote = el('small', { class: 'note', text: '' });

    const form = el('div', { class: 'stack' },
      card('Чат на екрані етеру',
        el('p', { class: 'note', text: 'Повідомлення з цього сайту, Twitch і YouTube в одному стовпчику поверх етеру. Біля кожного імені логотип платформи й значки людини з неї: власник, модератор, VIP, підписник, учасник, бот. Збережене OBS підхопить сам.' }),
        address.node,
        el('ol', {}, ...['OBS → Джерела → + → Браузер.', 'Вставте адресу. Ширина 440, висота 1080 або як вам зручно на сцені.',
          'Щоб показати лише одну платформу в цьому джерелі, допишіть до адреси ?platforms=twitch (або youtube, syrnykcast).'].map((text) => el('li', { text }))),
        el('p', { class: 'note', text: `Бот каналу всюди зветься «${botName}», хоч би як звався його акаунт на Twitch чи YouTube. Ім'я змінюється в розділі «Сайт».` }),
        el('div', { class: 'row wrap' },
          el('button', { type: 'button', text: 'Показати зразок в OBS', onclick: async () => { if (await save(false)) await run(() => api('/api/v1/admin/chat-overlay/test', { method: 'POST' }), 'Зразки повідомлень надіслано у відкриті джерела OBS.'); } }),
          el('a', { href: '/chat-overlay?demo=1', target: '_blank', rel: 'noopener', text: 'Відкрити сторінку з прикладами' }))),
      card('Готові теми',
        el('p', { class: 'note', text: 'Одне натискання змінює вигляд, усе інше лишається вашим. Потім можна підправити під себе.' }),
        themes),
      card('Що показувати',
        el('div', { class: 'row wrap' }, ...platformBoxes),
        shownWhen(el('p', { class: 'err', text: 'Не вибрано жодної платформи: чат на екрані буде порожній.' }), () => settings.platforms.length === 0, updates),
        grid(field('Скільки повідомлень на екрані', slider(settings, 'max_messages', { min: 1, max: 50 }, changed)),
          field('Через скільки зникає повідомлення', slider(settings, 'hide_after', { min: 0, max: 600, step: 5, format: (value) => (value ? `${value} с` : 'не зникає') }, changed))),
        el('div', { class: 'row wrap' },
          toggle(settings, 'show_badges', 'Значки людей', changed), toggle(settings, 'show_avatars', 'Аватарки людей сайту', changed), toggle(settings, 'show_name_plates', 'Плашки під іменами', changed),
          toggle(settings, 'show_time', 'Час', changed), toggle(settings, 'show_replies', 'Кому відповідають', changed),
          toggle(settings, 'show_notices', 'Підписки, рейди, підтримка', changed), toggle(settings, 'show_redemptions', 'Нагороди за бали', changed)),
        el('div', { class: 'row wrap' }, toggle(settings, 'hide_bot', 'Сховати повідомлення бота', changed), toggle(settings, 'hide_commands', 'Сховати команди з «!»', changed)),
        field('Не показувати цих людей і ботів', hiddenNames(settings, changed), 'Кожне ім\'я з нового рядка, наприклад інші боти каналу.')),
      card('Розташування',
        grid(field('Нові повідомлення', choose(settings, 'newest', NEWEST, changed)), field('Біля якого краю', choose(settings, 'side', SIDES, changed))),
        grid(field('Ім\'я й текст', choose(settings, 'arrangement', ARRANGEMENTS, changed)), field('Як з\'являється нове', choose(settings, 'entrance', ENTRANCES, changed))),
        field('Відстань між повідомленнями', slider(settings, 'gap', { min: 0, max: 40, unit: ' px' }, changed))),
      card('Платформи',
        el('p', { class: 'note', text: 'Як відрізнити, хто звідки: логотип, значки й свій вигляд для кожної платформи.' }),
        grid(field('Що показує платформу', choose(settings, 'platform_mark', MARKS, changed)), field('Кольори значків', choose(settings, 'badge_colors', BADGE_COLORS, changed))),
        el('div', { class: 'co-platform-cards' }, ...PLATFORMS.map((platform) => platformCard(platform, settings, changed, datalist)))),
      badgeConstructor(settings, shown, updates, save, botName),
      card('Імена',
        grid(field('Колір імен', choose(settings, 'name_colors', NAME_COLORS, changed)),
          shownWhen(field('Колір для всіх', colour(settings, 'name_color', changed)), () => settings.name_colors === 'single', updates)),
        colour(settings, 'bot_color', changed, { optional: `Свій колір імені бота «${botName}»`, fallback: '#7ee0c3' }),
        grid(field('Товщина імен', choose(settings.text, 'name_weight', WEIGHTS, changed)), el('div', { class: 'row' }, toggle(settings.text, 'uppercase_names', 'Імена великими літерами', changed)))),
      card('Текст',
        fontEditor(settings.text, changed, datalist, { label: 'Шрифт усього чату', empty: 'Шрифт сайту' }),
        el('div', { class: 'row' }, findFonts), fontsNote,
        grid(field('Розмір', slider(settings.text, 'size', { min: 12, max: 72, unit: ' px' }, changed)), field('Товщина тексту', choose(settings.text, 'weight', WEIGHTS, changed))),
        grid(field('Висота рядка', slider(settings.text, 'line_height', { min: 120, max: 200, format: (value) => (value / 100).toFixed(2).replace('.', ',') }, changed)),
          field('Відстань між літерами, % розміру', slider(settings.text, 'letter_spacing', { min: -10, max: 50, unit: ' %' }, changed))),
        grid(field('Колір тексту', colour(settings.text, 'color', changed)), field('Розмір емоджі', slider(settings, 'emote_size', { min: 100, max: 300, step: 10, unit: ' %' }, changed))),
        grid(field('Обведення літер, % розміру', slider(settings.text, 'stroke', { min: 0, max: 20, unit: ' %' }, changed)), field('Колір обведення', colour(settings.text, 'stroke_color', changed))),
        grid(field('Розмиття тіні', slider(settings.text, 'shadow', { min: 0, max: 100, unit: ' %' }, changed)), field('Колір тіні', colour(settings.text, 'shadow_color', changed))),
        grid(field('Тінь праворуч', slider(settings.text, 'shadow_x', { min: -50, max: 50, unit: ' %' }, changed)), field('Тінь донизу', slider(settings.text, 'shadow_y', { min: -50, max: 50, unit: ' %' }, changed)))),
      card('Під кожним повідомленням', surfaceEditor(settings.bubble, changed, updates, { clearText: 'Нічого, лише текст' })),
      card('Фон усього чату', surfaceEditor(settings.background, changed, updates, { clearText: 'Прозорий, видно етер' })),
      el('details', { class: 'card' },
        el('summary', { text: 'Свій CSS для досвідчених' }),
        el('div', { class: 'stack' },
          el('p', { class: 'note', text: 'Діє лише на сторінці /chat-overlay, тобто в OBS. Класи: .co-root, .co-msg, .co-head, .co-name, .co-text, .co-badge, .co-logo, .co-notice, .co-reply; у кожного повідомлення є data-platform. Зовнішні шрифти й картинки не завантажаться: так налаштовано захист сайту.' }),
          css)),
      el('div', { class: 'row sticky-save' },
        el('button', { class: 'primary', type: 'button', text: 'Зберегти чат на екрані', onclick: () => save(true) }),
        el('button', { type: 'button', text: 'Повернути початкові', onclick: async () => {
          const before = structuredClone(settings);
          const defaults = await run(() => api('/api/v1/chat-overlay/settings?defaults=1'), '');
          if (!defaults) return;
          settings = defaults;
          draw();
          flash('Повернуто початкові налаштування. Збережіть, щоб вони пішли в OBS.', false, () => { settings = before; draw(); });
        } })));
    for (const update of updates) update();
    root.replaceChildren(datalist, el('div', { class: 'co-panel' }, form, el('div', { class: 'card co-preview-card' }, el('h2', { text: 'Перегляд' }), shown.node)));
  }
  draw();
  return [root];
}
