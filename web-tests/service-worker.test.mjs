// What the service worker answers when the device or the network lets it down. The worker is a script
// for its own global scope, so it runs here in a scope made for it.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { createContext, runInContext } from 'node:vm';

const code = readFileSync(new URL('../web/sw.js', import.meta.url), 'utf8');
const SITE = 'https://stream.example.ua';

/** The worker with these `caches` and this `fetch`; the result answers like the browser asks it. */
function worker({ caches, fetch }) {
  const listeners = {};
  const self = { addEventListener: (name, listener) => { listeners[name] = listener; } };
  runInContext(code, createContext({ self, caches, fetch, Response, URL, setTimeout, location: { origin: SITE } }));
  return async (path) => {
    let answer = null;
    const request = { url: `${SITE}${path}`, method: 'GET', mode: 'no-cors' };
    listeners.fetch({ request, respondWith: (promise) => { answer = promise; }, waitUntil: () => {} });
    return answer;
  };
}

const full = { open: async () => ({ match: async () => undefined, put: async () => { throw new Error('QuotaExceededError'); } }) };
const closed = { open: async () => { throw new Error('SecurityError'); } };
const PATHS = ['/assets/app.css', '/assets/chat.js', '/avatars/1.webp', '/api/v1/channel'];

for (const [what, caches] of [['full', full], ['closed to sites', closed]]) {
  test(`a device whose storage is ${what} still gets the site's files`, async () => {
    const ask = worker({ caches, fetch: async (request) => new Response(`from the site: ${request.url}`) });
    for (const path of PATHS) assert.equal(await (await ask(path)).text(), `from the site: ${SITE}${path}`, path);
  });
}

test('a file that is neither kept nor to be had is a plain network error', async () => {
  const caches = { open: async () => ({ match: async () => undefined, put: async () => {} }) };
  const ask = worker({ caches, fetch: async () => { throw new TypeError('NetworkError'); } });
  assert.equal((await ask('/avatars/1.webp')).type, 'error');
  assert.equal((await ask('/assets/chat.js')).type, 'error');
  assert.equal((await ask('/api/v1/channel')).status, 503);
});
