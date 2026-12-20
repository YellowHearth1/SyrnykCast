// What the signed-in person uses most in each menu of the chat (В-638): bot commands, rewards,
// emoji and stickers. The server counts and orders them, so the order is the same on a phone and
// a computer. The list is read when a menu opens and again after it closes, so a menu never
// reorders itself under the finger. Guests get nothing here: the emoji menu keeps their recent
// emoji in the browser.
import { api } from './common.js';

let loaded = null;

/** The lists `{ command, reward, emote, sticker }`, or null for a guest or when reading failed. */
export function frequent(chat) {
  if (!chat.viewer) return Promise.resolve(null);
  loaded ||= api('/api/v1/me/frequent').catch(() => null);
  return loaded;
}

/** Reads the lists again in the background, for the next time a menu opens. */
export function refreshFrequent(chat) {
  loaded = null;
  frequent(chat);
}

/** Counts an emoji picked in the emoji menu; the server counts the other menus itself. */
export function countEmote(chat, key) {
  if (chat.viewer) api('/api/v1/me/frequent', { method: 'POST', body: { kind: 'emote', item: key } }).catch(() => {});
}

/** Splits `items` into those among the `keys` used most, in that order, and the rest in their own order. */
export function splitFrequent(items, keys, keyOf) {
  const byKey = new Map(items.map((item) => [keyOf(item), item]));
  const top = (keys || []).map((key) => byKey.get(key)).filter(Boolean);
  const shown = new Set(top);
  return { top, rest: items.filter((item) => !shown.has(item)) };
}
