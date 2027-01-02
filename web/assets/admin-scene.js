// «Сцена для OBS» (В-705, В-709): one address for OBS with the chat, the goals, the poll, the alerts and
// the wall of emoji, what of it is shown, and the constructor of places. The page is /scene (scene.js).
import { api, el } from './common.js';
import { obsPageLine, sendSample } from './admin-obs-pages.js';
import { card, check, copyRow, flash, run } from './admin-ui.js';
import { placeInWords } from './admin-stage.js';
import { readGoals } from './goals-overlay-render.js';
import { manualPanel } from './manual-setup.js';

/** The parts that have a place on the scene, bottom to top. */
const NAMES = { chat: 'Чат', goals: 'Цілі й збори', votes: 'Голосування й ставки' };
/** `[name, title, what it shows, section with its own settings, the words of the link]`. */
const PARTS = [
  ['chat', NAMES.chat, 'Повідомлення сайту, Twitch і YouTube в одному стовпчику.', 'chat_overlay', 'Вигляд чату'],
  ['goals', NAMES.goals, 'Цілі каналу, ціль збору, банка monobank і конверт ПриватБанку, якщо їх задано.', 'channel', 'Цілі каналу'],
  ['votes', NAMES.votes, 'Видно, поки триває голосування чи ставки, і трохи після.', 'votes', 'Голосування'],
  ['alerts', 'Сповіщення', 'Нові послідовники, підписки, рейди, донати. Вигляд, звук і місце задає розділ «Сповіщення».', 'alerts', 'Налаштувати сповіщення'],
  ['emotes', 'Стіна емоджі', 'Емоджі з чату літають на весь екран.', 'stream', 'Про стіну емоджі'],
];
const SEPARATE = [['Чат', '/chat-overlay'], ['Цілі', '/goals-overlay'], ['Голосування', '/votes-overlay'], ['Сповіщення', '/alerts'], ['Стіна емоджі', '/emotes']];

/** `botName` is the bot's name from «Сайт», for the sample messages. */
export async function scenePanel(botName) {
  let settings = await api('/api/v1/scene/settings');
  const save = async () => {
    const saved = await run(() => api('/api/v1/admin/scene', { method: 'PUT', body: settings }), 'Збережено. Сцена в OBS оновилася сама.');
    if (saved) settings = Object.assign(settings, saved);
    return Boolean(saved);
  };

  const places = el('ul', { class: 'stack-tight' });
  /** Why something on the scene stays empty; not a fault, so it is not shown as one. */
  const empty = el('div', { class: 'stack-tight', role: 'status' });
  const isOn = (name) => (name in NAMES ? settings.widgets[name].on : settings[name]);
  async function update() {
    const shown = Object.keys(NAMES).filter(isOn);
    places.replaceChildren(...shown.map((name) => {
      const { place, width, height } = settings.widgets[name];
      return el('li', {}, el('b', { text: NAMES[name] }), ` — ${placeInWords(place)}, ширина ${width} px${height ? `, висота ${height} px` : ''}`);
    }));
    open.disabled = shown.length === 0;
    const notes = [];
    if (!PARTS.some(([name]) => isOn(name))) notes.push('Усе вимкнено: сцена в OBS буде порожня. Увімкніть хоч щось.');
    if (isOn('goals') && (await readGoals())?.length === 0) notes.push('Цілей ще немає, тож їхнє місце на сцені порожнє. Додайте ціль у розділі «Канал» або вимкніть «Цілі й збори» тут.');
    empty.replaceChildren(...notes.map((text) => el('p', { class: 'note', text })));
  }

  const rows = PARTS.map(([name, title, about, section, link]) => {
    const choice = check(title, isOn(name));
    choice.box.addEventListener('change', async () => {
      const set = (on) => { if (name in NAMES) settings.widgets[name].on = on; else settings[name] = on; };
      set(choice.box.checked);
      if (!await save()) { choice.box.checked = !choice.box.checked; set(choice.box.checked); }
      update();
    });
    return el('div', { class: 'stack-tight' }, choice, el('p', { class: 'note' }, `${about} `, el('a', { href: `#${section}`, text: link })));
  });

  const open = el('button', { type: 'button', text: 'Відкрити конструктор', onclick: async () => {
    open.disabled = true;
    try {
      const { openScene } = await import('./admin-scene-editor.js');
      await openScene({ settings, names: NAMES, botName, save, closed: () => { update(); open.focus(); } });
    } catch (error) {
      flash(`Конструктор не відкрився: ${error.message}. Оновіть сторінку й спробуйте ще раз.`, true);
    } finally {
      open.disabled = false;
    }
  } });
  const back = el('button', { type: 'button', text: 'Повернути перші місця', onclick: async () => {
    const before = structuredClone(settings.widgets);
    const first = await run(() => api('/api/v1/scene/settings?defaults=1'), '');
    if (!first) return;
    for (const name of Object.keys(NAMES)) Object.assign(settings.widgets[name], first.widgets[name], { on: before[name].on });
    if (!await save()) settings.widgets = before;
    update();
  } });
  const sample = el('button', { type: 'button', text: 'Показати зразок в OBS', onclick: async () => {
    const sent = 'Зразки повідомлень і сповіщення надіслано у відкриті джерела OBS.';
    if (isOn('chat')) await sendSample('/api/v1/admin/chat-overlay/test', undefined, 'scene', sent);
    if (isOn('alerts')) await sendSample('/api/v1/admin/alerts/test', { kind: 'follow', variant: null }, 'scene', sent);
  } });
  update();

  return [
    card('Одна адреса для OBS',
      el('p', { class: 'note', text: 'Чат, цілі, голосування й сповіщення в одному джерелі. Місця й розміри вибираєте тут, а OBS підхоплює їх сам: нічого переставляти в програмі не треба.' }),
      copyRow('Адреса для OBS', `${location.origin}/scene`).node,
      obsPageLine('scene', { name: 'Сцена для OBS', address: `${location.origin}/scene`, sound: true }),
      el('ol', { class: 'plain-steps' }, ...['OBS → Джерела → + → Браузер.', 'Вставте адресу. Ширина 1920, висота 1080 (або розмір вашого полотна в OBS).',
        'Позначте «Керувати аудіо через OBS», щоб чути звуки сповіщень у мікшері.',
        'Поставте джерело вище за гру й камеру. Пересувати й розтягувати його в OBS не треба.'].map((text) => el('li', { text }))),
      el('div', { class: 'row wrap' }, sample, el('a', { href: '/scene?demo=1', target: '_blank', rel: 'noopener', text: 'Відкрити сторінку з прикладами' })),
      manualPanel({
        did: [['Адреса', `${location.origin}/scene`], ['Розмір джерела', '1920×1080']],
        state: PARTS.map(([name, title]) => [title, isOn(name) ? 'увімкнено' : 'вимкнено']),
        change: ['Кожну частину можна додати в OBS і окремим джерелом та пересувати вже там. Не додавайте те саме двічі: сповіщення пролунають удруге. Адреси окремих сторінок:',
          ...SEPARATE.map(([title, path]) => copyRow(title, `${location.origin}${path}`).node)],
      })),
    card('Що показувати', ...rows, empty),
    card('Місця на сцені',
      el('p', { class: 'note', text: 'У конструкторі кожну частину видно на сцені 1920×1080: тягніть її мишею чи пальцем, змінюйте розмір, ширину й кут.' }),
      places, el('div', { class: 'row wrap' }, open, back)),
  ];
}
