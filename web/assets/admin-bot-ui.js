// Pieces shared by the bot's panels («Команди бота», «Таймери бота», «Авто-відповіді»), so the
// same control looks and works the same in each.
import { el } from './common.js';
import { check } from './admin-ui.js';

const PLATFORMS = [['syrnykcast', 'Цей сайт'], ['twitch', 'Twitch'], ['youtube', 'YouTube']];

/** What every variable of the bot's texts means. */
const MEANINGS = {
  user: "ім'я того, хто написав",
  game: 'поточна гра',
  title: 'назва етеру',
  uptime: 'скільки триває етер',
  site: 'адреса сайту',
  count: 'скільки разів команду вже викликали',
  args: 'текст після команди',
  commands: 'усі команди для глядачів',
  quote: 'цитата: за номером після команди або випадкова',
  addquote: 'зберігає текст після команди як цитату й дає її номер',
};

/** The human name of a chat, for result lines. */
export const platformName = (id) => PLATFORMS.find(([known]) => known === id)?.[1] ?? id;

/** Buttons that put `{variable}` into the text field where the cursor is. */
export function variableChips(field, variables, changed) {
  return el('div', { class: 'row wrap command-variables' }, ...variables.map((variable) => el('button', {
    type: 'button', class: 'chip', text: `{${variable}}`, title: MEANINGS[variable] ?? '',
    onclick: () => {
      const at = field.selectionStart ?? field.value.length;
      field.setRangeText(`{${variable}}`, at, field.selectionEnd ?? at, 'end');
      field.focus();
      changed(field.value);
    },
  })));
}

/**
 * Ticks for the chats an item works in. An empty list on the server means «every chat»; here
 * that is three ticked boxes.
 */
export function platformChecks(item, label = 'Де працює:') {
  const boxes = PLATFORMS.map(([id, name]) => {
    const box = check(name, item.platforms.length === 0 || item.platforms.includes(id));
    box.box.addEventListener('input', () => {
      const chosen = PLATFORMS.map(([other]) => other).filter((other, index) => boxes[index].box.checked);
      item.platforms = chosen.length === PLATFORMS.length ? [] : chosen;
    });
    return box;
  });
  return el('div', { class: 'row wrap' }, el('span', { class: 'note', text: label }), ...boxes);
}

/** A whole number from a field, kept between `min` and `max`. */
export const whole = (value, min, max) => Math.max(min, Math.min(max, Math.round(Number(value) || 0)));
