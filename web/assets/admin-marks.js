// The badge constructor (В-705, В-709), one for the chat on the stream screen and for the site's own
// chat: the card with its buttons, the sheet over the whole window and the scene for the editor. Each
// chat brings its own lines, drawn by the same code as on its page, and its own way to place a badge.
// The editor itself (layout-editor.js) loads only when the constructor is opened (В-706).
import { el } from './common.js';
import { card, flash } from './admin-ui.js';

/** Width of the constructor's stage in pixels: room for the start of each line. */
const STAGE_WIDTH = 300;
/** What can be placed, in the words of the panel; the server knows the same names. */
export const MARK_LABELS = {
  logo: 'Логотип платформи', owner: 'Власник', moderator: 'Модератор', vip: 'VIP', subscriber: 'Підписник',
  member: 'Учасник каналу', follower: 'Стежить за каналом', verified: 'Підтверджений акаунт', bot: 'Бот',
};
const MARK_SHIFT = 100;

/** Lines that carry every badge once (a role never shares a line with one it replaces) and the logo. */
export function markLines(botName) {
  const now = Date.now();
  return [
    { id: 'le-1', platform: 'twitch', author: 'Модераторка', author_id: 'le1', is_moderator: true, badges: ['vip', 'subscriber'], text: 'Привіт!', sent_at_ms: now },
    { id: 'le-2', platform: 'youtube', author: 'Учасник', author_id: 'le2', badges: ['member', 'verified'], text: 'Звук чудовий', sent_at_ms: now },
    { id: 'le-3', platform: 'syrnykcast', author: 'Власник', author_id: 'le3', is_owner: true, badges: [], text: 'Дякую!', sent_at_ms: now },
    { id: 'le-4', platform: 'syrnykcast', author: botName, author_id: 'bot', badges: ['bot'], text: '!правила', sent_at_ms: now },
    { id: 'le-5', platform: 'syrnykcast', author: 'Глядачка', author_id: 'le5', follows: true, badges: [], text: 'Вітаю!', sent_at_ms: now },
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
 * The scene of the constructor. The editor works in pixels; a shift is stored in hundredths of the
 * capital height, so it follows the text size. `draw(stage)` shows the lines, `find(stage)` lists
 * `[key, node]` of every badge on them, `marks()` and `set(marks)` read and store the placements and
 * `place(stage, key)` moves the badges of that kind on the lines.
 */
function marksScene({ draw, find, place, marks, set }) {
  const caps = new Map();
  let scene = null;
  return {
    width: STAGE_WIDTH,
    async render(stage) {
      await draw(stage);
      scene = stage;
    },
    items(stage) {
      const first = new Map();
      for (const [key, node] of find(stage)) if (!first.has(key)) first.set(key, node);
      return [...first].map(([key, node]) => {
        const cap = capHeight(node);
        caps.set(key, cap);
        const placement = { dx: 0, dy: 0, scale: 100, rotate: 0, ...marks()[key] };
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
      const next = { ...marks() };
      if (placement.dx || placement.dy || placement.scale !== 100 || placement.rotate) next[key] = placement;
      else delete next[key];
      set(next);
      if (scene) place(scene, key);
      return { x: (placement.dx / 100) * cap, y: (placement.dy / 100) * cap, scale: placement.scale, rotate: placement.rotate };
    },
  };
}

/**
 * The card of the constructor. Opened, it takes the whole window on a sheet of its own, like a photo
 * editor, so the stage has room and the hints stay beside it. The sheet hangs on <body>: a
 * transformed ancestor would pin a fixed element to itself instead of the window.
 *
 * `scene` is what marksScene takes; `save()` stores the settings and tells whether it worked;
 * `saved` and `afterReset` are the words for the two buttons; `updates` are called when other cards
 * change what the lines look like.
 */
export function marksCard({ title, note, scene, save, saved, afterReset, updates }) {
  let editor = null;
  let sheet = null;
  let pending = null;
  const reset = (status) => {
    const before = structuredClone(scene.marks());
    editor?.resetAll();
    scene.set({});
    const text = `Значки повернуто на рівні місця. ${afterReset}`;
    if (status) status.textContent = text;
    else flash(text, false, () => scene.set(before));
  };
  const buttons = (status) => [
    el('button', { type: 'button', class: 'primary', text: 'Зберегти', onclick: async () => {
      const worked = await save();
      if (status) status.textContent = worked ? saved : 'Не збережено: подивіться повідомлення внизу сторінки після закриття.';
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
      editor = openLayoutEditor(host, marksScene(scene));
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
  return card(title, el('p', { class: 'note', text: note }), el('div', { class: 'row wrap' }, open, ...buttons(null)));
}
