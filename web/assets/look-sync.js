// Keeps a signed-in viewer's look the same on every device and in the app (В-164).
//
// The browser keeps its own copy (look.js), so the page is drawn at once. After the page knows who
// is signed in, the account's copy is taken when it is newer than the last one this browser saw,
// and this browser's changes go to the account a moment after the last one. Window state such as
// theatre mode stays on the device. A viewer can turn this off for one device in «Вигляд».
// Nothing here touches the page itself, so tests run it in Node.

const STATE_KEY = 'syrnyk-look-v1-account';
const PATH = '/api/v1/me/appearance';
/** Wait after the last change before sending, so a slider does not send every step. */
export const SEND_AFTER_MS = 1500;

/**
 * What to do when a page opens.
 * - `take`: the account has a copy this browser has not seen, and nothing changed here since.
 * - `send`: this browser changed the look, or the account has none yet.
 * - `none`: both are the same.
 * On the first sign-in on a device the account's copy wins over whatever the device had.
 */
export function plan({ syncedAt, changed, kept }) {
  const hasKept = Boolean(kept?.prefs);
  if (syncedAt === null || syncedAt === undefined) return hasKept ? 'take' : 'send';
  if (changed) return 'send';
  if (hasKept && kept.updated_at > syncedAt) return 'take';
  return 'none';
}

/** The account's look on top of the defaults; window state of this device is kept. */
export function merged(look, local, prefs) {
  const own = look.sanitize(prefs);
  return {
    ...look.DEFAULTS,
    ...own,
    custom: { ...look.DEFAULTS.custom, ...(own.custom || {}) },
    theatre: local.theatre,
    chatCollapsed: local.chatCollapsed,
  };
}

function readState(storage) {
  try {
    const state = JSON.parse(storage.getItem(STATE_KEY) || 'null');
    if (state && typeof state === 'object') return { syncedAt: Number.isFinite(state.syncedAt) ? state.syncedAt : null, off: state.off === true };
  } catch { /* Storage blocked or damaged. */ }
  return { syncedAt: null, off: false };
}

function writeState(storage, state) {
  try { storage.setItem(STATE_KEY, JSON.stringify(state)); } catch { /* Storage blocked. */ }
}

async function request(fetcher, method, body) {
  const init = { method, headers: {}, credentials: 'same-origin' };
  if (body !== undefined) {
    init.headers['Content-Type'] = 'application/json';
    init.body = JSON.stringify(body);
  }
  const response = await fetcher(PATH, init);
  if (!response.ok) throw new Error(`appearance ${response.status}`);
  return response.json();
}

let current = null;

/**
 * Starts keeping the look in the account for a signed-in viewer. `env` is for tests: `look`
 * (window.syrnykLook), `fetch`, `storage`, `events` (where `syrnyk-look-saved` is heard),
 * `setTimeout` and `clearTimeout`.
 */
export function startLookSync(env = {}) {
  const look = env.look ?? globalThis.window?.syrnykLook;
  const storage = env.storage ?? globalThis.localStorage;
  const fetcher = env.fetch ?? globalThis.fetch?.bind(globalThis);
  const events = env.events ?? globalThis.document;
  const later = env.setTimeout ?? globalThis.setTimeout;
  const cancel = env.clearTimeout ?? globalThis.clearTimeout;
  if (!look || !storage || !fetcher) return null;
  let timer = null;
  let sentText = null;

  const changed = () => { try { return storage.getItem(look.CHANGED) === '1'; } catch { return false; } };
  const clearChanged = () => { try { storage.removeItem(look.CHANGED); } catch { /* Storage blocked. */ } };

  async function send() {
    const prefs = look.sanitize(look.read());
    const text = JSON.stringify(prefs);
    const state = readState(storage);
    if (text === sentText && state.syncedAt !== null) { clearChanged(); return 'none'; }
    const kept = await request(fetcher, 'PUT', { prefs });
    sentText = text;
    clearChanged();
    writeState(storage, { ...readState(storage), syncedAt: kept.updated_at });
    return 'send';
  }

  async function sync() {
    const state = readState(storage);
    if (state.off) return 'off';
    const kept = await request(fetcher, 'GET');
    const step = plan({ syncedAt: state.syncedAt, changed: changed(), kept });
    if (step === 'take') {
      const prefs = merged(look, look.read(), kept.prefs);
      look.save(prefs, { fromAccount: true });
      look.apply(prefs);
      clearChanged();
      sentText = JSON.stringify(look.sanitize(prefs));
      writeState(storage, { ...state, syncedAt: kept.updated_at });
      return 'take';
    }
    if (step === 'send') return send();
    return 'none';
  }

  const onSaved = () => {
    if (readState(storage).off) return;
    if (timer !== null) cancel(timer);
    timer = later(() => { timer = null; send().catch(() => {}); }, SEND_AFTER_MS);
  };
  // Another device may have changed the look while this tab was hidden.
  const onVisible = () => { if (events.visibilityState === 'visible') sync().catch(() => {}); };
  events?.addEventListener?.('syrnyk-look-saved', onSaved);
  events?.addEventListener?.('visibilitychange', onVisible);
  if (events?.documentElement) events.documentElement.dataset.lookAccount = readState(storage).off ? 'off' : 'on';

  current = {
    sync,
    /** Turns keeping the look in the account on or off for this device. */
    setOn(on) {
      writeState(storage, { syncedAt: null, off: !on });
      if (events?.documentElement) events.documentElement.dataset.lookAccount = on ? 'on' : 'off';
      return on ? sync() : Promise.resolve('off');
    },
    stop() {
      if (timer !== null) cancel(timer);
      events?.removeEventListener?.('syrnyk-look-saved', onSaved);
      events?.removeEventListener?.('visibilitychange', onVisible);
    },
  };
  return current;
}

/** The running sync of this page, for the «Вигляд» window; none when nobody is signed in. */
export function lookSync() {
  return current;
}
