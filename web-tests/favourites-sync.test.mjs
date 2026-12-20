// Favourite emoji follow the account (В-196): joining on a new device, which copy wins, when it is sent.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { favouritesChanged, joined, SEND_AFTER_MS, startFavouritesSync } from '../web/assets/favourites-sync.js';

const KEY = 'syrnyk-emotes-v1';

function fakeStorage(entries = {}) {
  const map = new Map(Object.entries(entries));
  return { getItem: (key) => map.get(key) ?? null, setItem: (key, value) => map.set(key, String(value)), removeItem: (key) => map.delete(key), map };
}

/** The server: keeps one list and a version that grows on every save. */
function fakeServer(kept = { favourites: null, updated_at: 0 }) {
  const calls = [];
  const server = {
    kept, calls,
    async fetch(path, init) {
      assert.equal(path, '/api/v1/me/emoji-favourites');
      calls.push(init.method);
      if (init.method === 'PUT') {
        server.kept = { favourites: JSON.parse(init.body).favourites, updated_at: server.kept.updated_at + 1 };
      }
      return { ok: true, json: async () => server.kept };
    },
  };
  return server;
}

function fakeEvents() {
  const target = new EventTarget();
  target.visibilityState = 'visible';
  return target;
}

function fakeClock() {
  const waiting = [];
  return { waiting, setTimeout: (run, ms) => { waiting.push({ run, ms }); return waiting.length; }, clearTimeout: (id) => { waiting[id - 1] = null; } };
}

const local = (storage) => JSON.parse(storage.getItem(KEY));

test('joined keeps the account order first and drops repeats', () => {
  assert.deepEqual(joined(['a', 'b'], ['c', 'a']), ['a', 'b', 'c']);
  assert.equal(joined(Array.from({ length: 150 }, (_, n) => `a${n}`), Array.from({ length: 150 }, (_, n) => `b${n}`)).length, 200);
});

test('a new device joins its stars with the account and sends the result', async () => {
  const storage = fakeStorage({ [KEY]: JSON.stringify({ favourites: ['u:🧀', 'Kappa'], recent: ['u:👍'] }) });
  const server = fakeServer({ favourites: ['Kappa', 'u:🇺🇦'], updated_at: 40 });
  const sync = startFavouritesSync({ storage, fetch: server.fetch, events: fakeEvents() });
  assert.equal(await sync.sync(), 'send');
  assert.deepEqual(server.kept.favourites, ['Kappa', 'u:🇺🇦', 'u:🧀']);
  assert.deepEqual(local(storage), { favourites: ['Kappa', 'u:🇺🇦', 'u:🧀'], recent: ['u:👍'] });
  assert.equal(await sync.sync(), 'none');
});

test('a new device with nothing new only takes the account list', async () => {
  const storage = fakeStorage();
  const server = fakeServer({ favourites: ['Kappa'], updated_at: 5 });
  const sync = startFavouritesSync({ storage, fetch: server.fetch, events: fakeEvents() });
  assert.equal(await sync.sync(), 'take');
  assert.deepEqual(server.calls, ['GET']);
  assert.deepEqual(local(storage).favourites, ['Kappa']);
});

test('an empty account gets this device stars', async () => {
  const storage = fakeStorage({ [KEY]: JSON.stringify({ favourites: ['u:🧀'], recent: [] }) });
  const server = fakeServer();
  const sync = startFavouritesSync({ storage, fetch: server.fetch, events: fakeEvents() });
  assert.equal(await sync.sync(), 'send');
  assert.deepEqual(server.kept, { favourites: ['u:🧀'], updated_at: 1 });
});

test('a star goes to the account a moment after the last one', async () => {
  const storage = fakeStorage();
  const events = fakeEvents();
  const clock = fakeClock();
  const server = fakeServer({ favourites: [], updated_at: 3 });
  const sync = startFavouritesSync({ storage, fetch: server.fetch, events, ...clock });
  await sync.sync();
  storage.setItem(KEY, JSON.stringify({ favourites: ['u:🧀'], recent: [] }));
  favouritesChanged(storage, events);
  favouritesChanged(storage, events);
  const live = clock.waiting.filter(Boolean);
  assert.equal(live.length, 1);
  assert.equal(live[0].ms, SEND_AFTER_MS);
  live[0].run();
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(server.kept.favourites, ['u:🧀']);
  assert.equal(storage.getItem(`${KEY}-changed`), null);
});

test('a newer list from another device replaces this one, and the recent list stays', async () => {
  const storage = fakeStorage({ [KEY]: JSON.stringify({ favourites: ['old'], recent: ['u:👍'] }), [`${KEY}-account`]: JSON.stringify({ syncedAt: 7 }) });
  const server = fakeServer({ favourites: ['new'], updated_at: 9 });
  const sync = startFavouritesSync({ storage, fetch: server.fetch, events: fakeEvents() });
  assert.equal(await sync.sync(), 'take');
  assert.deepEqual(local(storage), { favourites: ['new'], recent: ['u:👍'] });
});

test('a change made here while offline wins over the account', async () => {
  const storage = fakeStorage({ [KEY]: JSON.stringify({ favourites: ['mine'], recent: [] }), [`${KEY}-account`]: JSON.stringify({ syncedAt: 7 }), [`${KEY}-changed`]: '1' });
  const server = fakeServer({ favourites: ['other'], updated_at: 9 });
  const sync = startFavouritesSync({ storage, fetch: server.fetch, events: fakeEvents() });
  assert.equal(await sync.sync(), 'send');
  assert.deepEqual(server.kept.favourites, ['mine']);
});
