// The viewer's look follows the account (В-164): which copy wins, what is sent and when.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { merged, plan, SEND_AFTER_MS, startLookSync } from '../web/assets/look-sync.js';

const DEFAULTS = Object.freeze({ theme: 'streamer', custom: { light: false, bg: '#101014' }, avatars: true, theatre: false, chatCollapsed: false });

/** A stand-in for window.syrnykLook with the same storage rules. */
function fakeLook(storage) {
  const KEY = 'syrnyk-look-v1';
  const CHANGED = `${KEY}-changed`;
  const applied = [];
  return {
    KEY, CHANGED, DEFAULTS, applied,
    sanitize(data) {
      const out = {};
      for (const key of ['theme', 'custom', 'avatars']) if (data && key in data) out[key] = data[key];
      return out;
    },
    read() {
      const stored = JSON.parse(storage.getItem(KEY) || 'null');
      return { ...DEFAULTS, ...(stored || {}) };
    },
    save(prefs, { fromAccount = false } = {}) {
      storage.setItem(KEY, JSON.stringify(prefs));
      if (!fromAccount) storage.setItem(CHANGED, '1');
    },
    apply(prefs) { applied.push(prefs); },
  };
}

function fakeStorage(entries = {}) {
  const map = new Map(Object.entries(entries));
  return { getItem: (key) => map.get(key) ?? null, setItem: (key, value) => map.set(key, String(value)), removeItem: (key) => map.delete(key), map };
}

/** The server: keeps one copy and a version that grows on every save. */
function fakeServer(kept = { prefs: null, updated_at: 0 }) {
  const calls = [];
  const server = {
    kept, calls,
    async fetch(path, init) {
      assert.equal(path, '/api/v1/me/appearance');
      assert.equal(init.credentials, 'same-origin');
      calls.push(init.method);
      if (init.method === 'PUT') {
        server.kept = { prefs: JSON.parse(init.body).prefs, updated_at: server.kept.updated_at + 1 };
      }
      return { ok: true, json: async () => server.kept };
    },
  };
  return server;
}

function fakeEvents() {
  const listeners = new Map();
  return {
    visibilityState: 'visible',
    addEventListener: (name, fn) => listeners.set(name, fn),
    removeEventListener: (name) => listeners.delete(name),
    fire: (name) => listeners.get(name)?.(),
  };
}

function fakeTimers() {
  const pending = new Map();
  let next = 1;
  return {
    setTimeout: (fn, ms) => { assert.equal(ms, SEND_AFTER_MS); pending.set(next, fn); return next++; },
    clearTimeout: (id) => pending.delete(id),
    run() { const all = [...pending.values()]; pending.clear(); all.forEach((fn) => fn()); },
    get size() { return pending.size; },
  };
}

function setup({ local, server, state, changed = false } = {}) {
  const storage = fakeStorage();
  if (local) storage.setItem('syrnyk-look-v1', JSON.stringify(local));
  if (state) storage.setItem('syrnyk-look-v1-account', JSON.stringify(state));
  if (changed) storage.setItem('syrnyk-look-v1-changed', '1');
  const look = fakeLook(storage);
  const remote = fakeServer(server);
  const events = fakeEvents();
  const timers = fakeTimers();
  const sync = startLookSync({ look, storage, fetch: remote.fetch, events, ...timers });
  const syncedAt = () => JSON.parse(storage.getItem('syrnyk-look-v1-account')).syncedAt;
  return { storage, look, remote, events, timers, sync, syncedAt };
}

test('the plan: the account wins on a new device, then the latest change wins', () => {
  const kept = { prefs: { theme: 'sea' }, updated_at: 5 };
  assert.equal(plan({ syncedAt: null, changed: true, kept }), 'take');
  assert.equal(plan({ syncedAt: null, changed: false, kept: { prefs: null, updated_at: 0 } }), 'send');
  assert.equal(plan({ syncedAt: 5, changed: true, kept }), 'send');
  assert.equal(plan({ syncedAt: 4, changed: false, kept }), 'take');
  assert.equal(plan({ syncedAt: 5, changed: false, kept }), 'none');
});

test("the account's look keeps this device's window state", () => {
  const look = fakeLook(fakeStorage());
  const prefs = merged(look, { ...DEFAULTS, theatre: true, chatCollapsed: true }, { theme: 'sea', custom: { bg: '#ffffff' }, theatre: false });
  assert.equal(prefs.theme, 'sea');
  assert.equal(prefs.theatre, true);
  assert.equal(prefs.chatCollapsed, true);
  assert.deepEqual(prefs.custom, { light: false, bg: '#ffffff' });
});

test('a new device takes the look kept in the account and does not send it back', async () => {
  const { sync, look, remote, storage, syncedAt } = setup({
    local: { theme: 'pink', theatre: true }, changed: true, server: { prefs: { theme: 'sea', avatars: false }, updated_at: 7 },
  });
  assert.equal(await sync.sync(), 'take');
  assert.deepEqual(remote.calls, ['GET']);
  assert.equal(look.read().theme, 'sea');
  assert.equal(look.read().avatars, false);
  assert.equal(look.read().theatre, true);
  assert.equal(look.applied.length, 1);
  assert.equal(storage.getItem(look.CHANGED), null);
  assert.equal(syncedAt(), 7);
});

test('the first sign-in sends the look when the account has none', async () => {
  const { sync, remote, syncedAt } = setup({ local: { theme: 'pink', theatre: true } });
  assert.equal(await sync.sync(), 'send');
  assert.deepEqual(remote.calls, ['GET', 'PUT']);
  // Window state stays on the device.
  assert.deepEqual(remote.kept.prefs, { theme: 'pink', custom: DEFAULTS.custom, avatars: true });
  assert.equal(syncedAt(), 1);
});

test('a change here is sent once, a moment after the last one', async () => {
  const { sync, events, timers, look, remote } = setup({ server: { prefs: { theme: 'sea' }, updated_at: 3 }, state: { syncedAt: 3 } });
  assert.equal(await sync.sync(), 'none');
  look.save({ ...look.read(), theme: 'pink' });
  events.fire('syrnyk-look-saved');
  look.save({ ...look.read(), theme: 'forest' });
  events.fire('syrnyk-look-saved');
  assert.equal(timers.size, 1);
  timers.run();
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(remote.calls, ['GET', 'PUT']);
  assert.equal(remote.kept.prefs.theme, 'forest');
  assert.equal(remote.kept.updated_at, 4);
});

test('a newer copy from another device is taken when the tab comes back', async () => {
  const { sync, events, remote, look, syncedAt } = setup({ server: { prefs: { theme: 'sea' }, updated_at: 3 }, state: { syncedAt: 3 } });
  await sync.sync();
  remote.kept = { prefs: { theme: 'forest' }, updated_at: 9 };
  events.fire('visibilitychange');
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(look.read().theme, 'forest');
  assert.equal(syncedAt(), 9);
});

test('a device kept apart from the account neither reads nor sends', async () => {
  const { sync, events, timers, look, remote } = setup({ server: { prefs: { theme: 'sea' }, updated_at: 3 } });
  await sync.setOn(false);
  assert.equal(await sync.sync(), 'off');
  look.save({ ...look.read(), theme: 'pink' });
  events.fire('syrnyk-look-saved');
  assert.equal(timers.size, 0);
  assert.deepEqual(remote.calls, []);
  // Turned on again, the account's copy wins as on a new device.
  assert.equal(await sync.setOn(true), 'take');
  assert.equal(look.read().theme, 'sea');
});
