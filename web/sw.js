// Caches the site shell and keeps an offline page. Live video, chat and personal data are never cached.
const VERSION = 'syrnykcast-123';
const SHELL = [
  '/offline', '/assets/app.css', '/assets/common.js', '/assets/i18n.js', '/assets/locales/uk.js', '/assets/locales/en.js', '/assets/offline.js',
  '/assets/chat.js', '/assets/link-safety.js', '/assets/link-safety.css', '/assets/message-length.js', '/assets/steady-socket.js', '/assets/player.js', '/assets/quality-steps.js', '/assets/codecs.js', '/assets/background-play.js', '/assets/viewer.js', '/assets/panel-text.js', '/assets/syrnyk-64.png', '/assets/look.js', '/assets/look-panel.js', '/assets/look-sync.js', '/assets/favourites-sync.js', '/assets/hidden-packs.js', '/assets/blocked-people.js', '/assets/account-dialog.js', '/assets/admin-rights.js', '/assets/emote-menu.js', '/assets/own-emoji.js', '/assets/emoji/belarus.svg', '/assets/emoji/moskovia.svg', '/assets/game-card.js', '/assets/icons.svg', '/assets/brands.svg', '/assets/badges.svg', '/assets/badges/owner.png', '/assets/badges/owner@2x.png', '/assets/badges/moderator.png', '/assets/badges/moderator@2x.png', '/assets/badges/subscriber.png', '/assets/badges/subscriber@2x.png', '/assets/badges/follower.png', '/assets/badges/follower@2x.png', '/assets/badges/bot.png', '/assets/badges/bot@2x.png', '/assets/badges.js', '/assets/cap-height.js', '/assets/syrnyk-mark.png', '/assets/name-colors.js', '/assets/sub-steps.js',
  '/assets/fonts/UbuntuSans-latin.woff2', '/assets/fonts/UbuntuSans-cyrillic.woff2',
  '/themes.css', '/theme.css', '/custom.css', '/api/v1/channel',
];
const STYLESHEETS = new Set(['/themes.css', '/theme.css', '/custom.css']);
const NAVIGATION_TIMEOUT_MS = 4000;

self.addEventListener('install', (event) => {
  // The files are many, and the browser asks for them again at the next visit if they do not all come.
  event.waitUntil(caches.open(VERSION)
    .then((cache) => stoppable((signal) => cache.addAll(SHELL.map((path) => new Request(path, { signal, cache: 'no-cache' })))))
    .then(() => self.skipWaiting()));
});

self.addEventListener('activate', (event) => {
  event.waitUntil((async () => {
    for (const name of await caches.keys()) if (name !== VERSION) await caches.delete(name);
    await self.clients.claim();
  })());
});

function withTimeout(promise, ms) {
  return Promise.race([promise, new Promise((_, reject) => setTimeout(() => reject(new Error('timeout')), ms))]);
}

/** What this device keeps of the site, or an empty shelf when its storage is full or closed to sites. */
async function shelf() {
  try { return await caches.open(VERSION); } catch { return { match: async () => undefined, put: async () => {} }; }
}

/** The way to stop each file that is on its way. */
const loading = new Set();

/** Runs `load(signal)` so that a page that learns that the connections to the site died can end it. */
async function stoppable(load) {
  const stop = new AbortController();
  loading.add(stop);
  try { return await load(stop.signal); } finally { loading.delete(stop); }
}

self.addEventListener('message', (event) => {
  if (event.data === 'connections-died') for (const stop of loading) stop.abort();
});

const refresh = (cache, request) => stoppable(async (signal) => {
  const response = await fetch(request, { signal });
  // A file that found no room on the device is still a file that came.
  if (response.ok) await cache.put(request, response.clone()).catch(() => {});
  return response;
});

async function staleWhileRevalidate(event) {
  const cache = await shelf();
  const cached = await cache.match(event.request);
  const update = refresh(cache, event.request).catch(() => Response.error());
  if (cached) { event.waitUntil(update); return cached; }
  return update;
}

async function networkFirst(request) {
  const cache = await shelf();
  try { return await refresh(cache, request); } catch {
    return (await cache.match(request)) || Response.json({}, { status: 503 });
  }
}

/**
 * Code, styles and the icon sprite come from the server first, so a page never mixes files of two
 * versions right after an update (the server answers «not changed» cheaply thanks to ETag).
 * Without a connection, or when the server is too slow, the cached copy keeps the site working.
 */
async function freshFirst(request) {
  const cache = await shelf();
  try { return await withTimeout(refresh(cache, request), NAVIGATION_TIMEOUT_MS); } catch {
    return (await cache.match(request)) || Response.error();
  }
}

/** Pictures and fonts never change under the same address, so the cache answers at once. */
const LASTING = /^\/avatars\/|\.(?:woff2?|png|webp|gif|jpe?g|ogg|mp3|wav)$/;

async function navigation(request) {
  try { return await withTimeout(fetch(request), NAVIGATION_TIMEOUT_MS); } catch {
    const cache = await shelf();
    return (await cache.match('/offline')) || Response.error();
  }
}

self.addEventListener('fetch', (event) => {
  const { request } = event;
  const url = new URL(request.url);
  if (request.method !== 'GET' || url.origin !== location.origin) return;
  if (request.mode === 'navigate') { event.respondWith(navigation(request)); return; }
  if (url.pathname === '/api/v1/channel') { event.respondWith(networkFirst(request)); return; }
  if (LASTING.test(url.pathname)) { event.respondWith(staleWhileRevalidate(event)); return; }
  if (url.pathname.startsWith('/assets/') || STYLESHEETS.has(url.pathname)) event.respondWith(freshFirst(request));
});

/**
 * A notice from the site about a started stream (requirement В-422, `crates/syrnykcast/src/push.rs`).
 * The server writes the text in the language the viewer chose; the worker only shows it.
 */
self.addEventListener('push', (event) => {
  let notice = {};
  try { notice = event.data ? event.data.json() : {}; } catch { notice = {}; }
  const text = (value, fallback = '') => (typeof value === 'string' && value ? value : fallback);
  const url = new URL(text(notice.url, '/'), location.origin);
  const options = { body: text(notice.body), tag: text(notice.tag, 'live'), data: { url: url.origin === location.origin ? url.pathname : '/' } };
  if (text(notice.icon).startsWith('/avatars/')) options.icon = notice.icon;
  event.waitUntil(self.registration.showNotification(text(notice.title, location.hostname), options));
});

/** Opens the stream page, or brings forward a tab that already shows it. */
self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  const path = event.notification.data?.url || '/';
  event.waitUntil((async () => {
    const windows = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
    const open = windows.find((client) => new URL(client.url).pathname === path);
    if (open) return open.focus();
    return self.clients.openWindow(path);
  })());
});

/** The browser renewed the subscription: tell the site the new address, or nothing arrives again. */
self.addEventListener('pushsubscriptionchange', (event) => {
  const options = event.oldSubscription?.options;
  if (!options?.applicationServerKey) return;
  event.waitUntil((async () => {
    const fresh = event.newSubscription || await self.registration.pushManager.subscribe(options);
    // The worker does not know the viewer's language; the site keeps the one of the old address.
    await fetch('/api/v1/me/push', {
      method: 'POST', credentials: 'same-origin', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ ...fresh.toJSON(), replaces: event.oldSubscription.endpoint }),
    });
  })());
});
