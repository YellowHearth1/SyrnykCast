// Keys for the players, the same as on other video sites. They go by the place of the key, so they
// work with the Ukrainian layout too, and only while the page itself or the player has the focus:
// typing in the chat, choosing in a list or reading with a screen reader never starts them.
import { $ } from './common.js';

/** Fields and lists use the keys themselves; a focused button takes the space bar. */
const TYPING = 'input:not([type=range]), textarea, select, [contenteditable]';
const PRESSED_BY_SPACE = 'button, a, summary, [role=button]';
/** Going back or forward repeats while the key is held; the rest happens once. */
const HELD = new Set(['ArrowLeft', 'ArrowRight', 'KeyJ', 'KeyL']);

/** Whether a key pressed with the focus on `target` is for the player in `frame`. */
export function forPlayer(event, frame) {
  const { target, code } = event;
  if (event.defaultPrevented || event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return false;
  if (event.repeat && !HELD.has(code)) return false;
  if (target !== document.body && !target.closest?.(frame)) return false;
  if (target.closest?.(TYPING)) return false;
  // The volume and the timeline move with the arrows themselves.
  if (code.startsWith('Arrow') && target.closest?.('input')) return false;
  return !(code === 'Space' && target.closest?.(PRESSED_BY_SPACE));
}

/** An action that presses a button of the player, when the button is there to be pressed. */
export const press = (selector) => () => {
  const button = $(selector);
  if (!button || button.hidden || button.disabled) return false;
  button.click();
  return true;
};

/** The whole screen and back; one button only goes there. */
export const fullScreen = (selector) => () => {
  if (!document.fullscreenElement) return press(selector)();
  document.exitFullscreen();
  return true;
};

/** `actions` by the key's place (`KeyM`); an action that had nothing to do answers `false`. */
export function playerKeys(frame, actions) {
  document.addEventListener('keydown', (event) => {
    const action = actions[event.code];
    if (!action || !forPlayer(event, frame) || document.querySelector('dialog[open]')) return;
    if (action() !== false) event.preventDefault();
  });
}
