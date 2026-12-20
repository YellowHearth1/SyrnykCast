// Keeps a signed-in viewer's favourite emoji the same on every device (В-196).
//
// The emoji menu keeps its own copy in this browser (emote-menu.js). After the page knows who is
// signed in, the account's copy is taken when it is newer than the last one this browser saw, and a
// changed star goes to the account a moment later, as for the look (look-sync.js). On the first
// sign-in on a device both lists are joined, so no favourite is lost. Recently used emoji stay on
// the device. Nothing here touches the page itself, so tests run it in Node.
import { plan } from './look-sync.js';

const KEY = 'syrnyk-emotes-v1';
const CHANGED = `${KEY}-changed`;
const STATE_KEY = `${KEY}-account`;
const EVENT = 'syrnyk-favourites-saved';
const PATH = '/api/v1/me/emoji-favourites';
/** Most favourites, as in the emoji menu and on the server. */
const MAX_FAVOURITES = 200;
/** Wait after the last star before sending. */
export const SEND_AFTER_MS = 1500;

/** The account's list first, then the ones only this device had. */
export function joined(account, local) {
  return [...new Set([...account, ...local])].slice(0, MAX_FAVOURITES);
}

const names = (list) => (Array.isArray(list) ? list.filter((name) => typeof name === 'string') : []);

function readSaved(storage) {
  try {
    const stored = JSON.parse(storage.getItem(KEY) || 'null');
    return { favourites: names(stored?.favourites), recent: names(stored?.recent) };
  } catch { return { favourites: [], recent: [] }; }
}

function readSyncedAt(storage) {
  try {
    const state = JSON.parse(storage.getItem(STATE_KEY) || 'null');
    return Number.isFinite(state?.syncedAt) ? state.syncedAt : null;
  } catch { return null; }
}

const quietly = (step) => { try { step(); } catch { /* Storage blocked; this is only a convenience. */ } };

/** Called by the emoji menu after a star is set or taken off. */
export function favouritesChanged(storage = globalThis.localStorage, events = globalThis.document) {
  quietly(() => storage.setItem(CHANGED, '1'));
  events?.dispatchEvent?.(new Event(EVENT));
}

async function request(fetcher, method, body) {
  const init = { method, headers: {}, credentials: 'same-origin' };
  if (body !== undefined) {
    init.headers['Content-Type'] = 'application/json';
    init.body = JSON.stringify(body);
  }
  const response = await fetcher(PATH, init);
  if (!response.ok) throw new Error(`favourites ${response.status}`);
  return response.json();
}

/**
 * Starts keeping the favourites in the account for a signed-in viewer. `env` is for tests:
 * `fetch`, `storage`, `events`, `setTimeout` and `clearTimeout`.
 */
export function startFavouritesSync(env = {}) {
  const storage = env.storage ?? globalThis.localStorage;
  const fetcher = env.fetch ?? globalThis.fetch?.bind(globalThis);
  const events = env.events ?? globalThis.document;
  const later = env.setTimeout ?? globalThis.setTimeout;
  const cancel = env.clearTimeout ?? globalThis.clearTimeout;
  if (!storage || !fetcher) return null;
  let timer = null;

  const changed = () => { try { return storage.getItem(CHANGED) === '1'; } catch { return false; } };
  const settle = (updatedAt) => {
    quietly(() => storage.removeItem(CHANGED));
    quietly(() => storage.setItem(STATE_KEY, JSON.stringify({ syncedAt: updatedAt })));
  };
  const keep = (favourites) => {
    const saved = readSaved(storage);
    quietly(() => storage.setItem(KEY, JSON.stringify({ ...saved, favourites })));
  };

  async function send() {
    const kept = await request(fetcher, 'PUT', { favourites: readSaved(storage).favourites.slice(0, MAX_FAVOURITES) });
    settle(kept.updated_at);
    return 'send';
  }

  async function sync() {
    const syncedAt = readSyncedAt(storage);
    const kept = await request(fetcher, 'GET');
    const account = kept.favourites ? names(kept.favourites) : null;
    if (syncedAt === null && account) {
      const both = joined(account, readSaved(storage).favourites);
      keep(both);
      if (both.length === account.length) { settle(kept.updated_at); return 'take'; }
      return send();
    }
    const step = plan({ syncedAt, changed: changed(), kept: { prefs: account, updated_at: kept.updated_at } });
    if (step === 'take') { keep(account); settle(kept.updated_at); return 'take'; }
    if (step === 'send') return send();
    return 'none';
  }

  const onSaved = () => {
    if (timer !== null) cancel(timer);
    timer = later(() => { timer = null; send().catch(() => {}); }, SEND_AFTER_MS);
  };
  // Another device may have changed the stars while this tab was hidden.
  const onVisible = () => { if (events.visibilityState === 'visible') sync().catch(() => {}); };
  events?.addEventListener?.(EVENT, onSaved);
  events?.addEventListener?.('visibilitychange', onVisible);
  return {
    sync,
    stop() {
      if (timer !== null) cancel(timer);
      events?.removeEventListener?.(EVENT, onSaved);
      events?.removeEventListener?.('visibilitychange', onVisible);
    },
  };
}
