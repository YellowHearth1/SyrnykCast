// Small building blocks shared by the sections of the owner's settings page.
import { el, $ } from './common.js';

/**
 * Shows a result line above the section; an empty message hides it. With `undo`, the line gets a
 * «Скасувати» button that puts things back, so a change needs no «are you sure» question first.
 */
export function flash(message, failed = false, undo = null) {
  const good = $('#saved');
  const bad = $('#failed');
  good.hidden = failed || !message;
  bad.hidden = !failed || !message;
  const line = failed ? bad : good;
  line.textContent = message;
  if (undo && message) line.append(' ', el('button', { type: 'button', class: 'link-button', text: 'Скасувати', onclick: () => { undo(); flash(''); } }));
}

/** Buttons whose action has not ended yet. */
const busy = new WeakSet();

/**
 * Runs an action and reports its outcome. Returns its result, or null when it failed. A second
 * press of the same button before the first one ends does nothing: a double click adds one reward.
 */
export async function run(action, success = 'Збережено.') {
  const event = window.event;
  const button = event?.type === 'click' ? event.target.closest?.('button') : null;
  if (button && busy.has(button)) return null;
  if (button) busy.add(button);
  flash('');
  try {
    const result = await action();
    flash(success);
    return result ?? true;
  } catch (error) {
    flash(error.message, true);
    return null;
  } finally {
    if (button) busy.delete(button);
  }
}

/**
 * Lists such as the bot's commands are saved whole. What this page changed goes into what the
 * server has now, so a tab left open does not undo what another tab, a helper or the chat («До
 * друзів») saved since. `base` is what this page read, `key` tells the entries apart; an entry
 * changed in both places stays as it is here.
 */
export function mergeList(base, mine, now, key = (item) => item) {
  const before = new Map(base.map((item) => [key(item), JSON.stringify(item)]));
  const current = new Map(now.map((item) => [key(item), item]));
  const here = new Set(mine.map(key));
  const kept = mine.flatMap((item) => {
    if (before.get(key(item)) !== JSON.stringify(item)) return [item];
    return current.has(key(item)) ? [current.get(key(item))] : [];
  });
  return [...kept, ...now.filter((item) => !here.has(key(item)) && !before.has(key(item)))];
}

/**
 * A labelled control. A <label> names only its first control, so a second one inside (a colour
 * picker next to its own «own colour» box, say) takes the same words as its aria-label.
 */
export const field = (label, control, hint) => {
  const node = el('label', { class: 'field' }, label, hint ? el('small', { text: hint }) : null, control);
  if (typeof label === 'string') {
    for (const box of node.querySelectorAll('input:not([type=checkbox]):not([type=radio]), select, textarea')) {
      if (box !== node.control && !box.getAttribute('aria-label')) box.setAttribute('aria-label', label);
    }
  }
  return node;
};
export const input = (value, props = {}) => el('input', { value: value ?? '', ...props });

export const check = (label, checked) => {
  const box = el('input', { type: 'checkbox', checked });
  const node = el('label', { class: 'check' }, box, label);
  node.box = box;
  return node;
};

export const card = (title, ...children) => el('section', { class: 'card stack' }, title ? el('h2', { text: title }) : null, ...children);

/** A read-only value with a copy button. */
export function copyRow(label, value, secret) {
  const box = input(value, { readOnly: true, type: secret ? 'password' : 'text', autocomplete: 'off', 'aria-label': label });
  const row = el('div', { class: 'row' }, el('div', { class: 'grow' }, box),
    secret ? el('button', { type: 'button', text: 'Показати', onclick: () => { box.type = box.type === 'password' ? 'text' : 'password'; } }) : null,
    el('button', { type: 'button', text: 'Копіювати', onclick: () => navigator.clipboard?.writeText(box.value).then(() => flash('Скопійовано.')) }));
  return { node: el('div', { class: 'field' }, el('b', { text: label }), row), box };
}

/** A terminal command for the server's computer, with a copy button (scripts/login, scripts/bot). */
export function commandRow(command) {
  return el('div', { class: 'command-row' }, el('code', { class: 'code grow', text: command }),
    el('button', { type: 'button', text: 'Копіювати', onclick: () => navigator.clipboard?.writeText(command).then(() => flash('Скопійовано.')) }));
}

/** A link that opens another site in a new tab. */
export const outsideLink = (href, text) => el('a', { href, text, target: '_blank', rel: 'noreferrer' });
