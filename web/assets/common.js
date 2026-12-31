// Helpers shared by every page. All text reaches the page through textContent.

const FAILED = 'Не вдалося виконати запит.';
/** Reads that are on their way, by address: parts of a page that ask at once share one request. */
const inflight = new Map();
/** The last answer of each read and when it came, for parts of the page that can take it a little old. */
const recent = new Map();

/** Calls the JSON API and throws an Error with a readable message on failure. */
export function api(path, options = {}) {
  if ((options.method || 'GET') !== 'GET' || options.body !== undefined) return request(path, options);
  let shared = inflight.get(path);
  if (!shared) {
    shared = request(path, options).finally(() => inflight.delete(path));
    inflight.set(path, shared);
    shared.then(() => recent.set(path, { at: Date.now(), shared }), () => {});
  }
  // Each caller gets its own copy, so one part changing the answer does not change another's.
  return shared.then((data) => (data && typeof data === 'object' ? structuredClone(data) : data));
}

/** Like `api` for a read, but an answer this page got less than `maxAgeMs` ago is used again. */
export function apiRecent(path, maxAgeMs) {
  const kept = recent.get(path);
  if (!kept || Date.now() - kept.at > maxAgeMs) return api(path);
  return kept.shared.then((data) => (data && typeof data === 'object' ? structuredClone(data) : data));
}

/** How long a read waits for its answer; over a connection that died without a word it would wait for good. */
const READ_WAITS_MS = 60_000;
/** So long after the page noticed that its live connection had died that way (`steady-socket.js`), reads ask first. */
const AFTER_DEATH_MS = 30_000;
let diedAt = -Infinity;
/** The way to stop each read that is on its way. */
const reads = new Set();
// A browser keeps up to six connections to a site. What was loading when they died holds them for minutes,
// and with all six held nothing gets through. So reads that are on their way start again over new ones, the
// pictures are asked for anew, and the service worker lets go of the files it was loading.
globalThis.addEventListener?.('connections-died', () => {
  diedAt = Date.now();
  inflight.clear();
  for (const stop of reads) stop.abort();
  askPicturesAnew();
  globalThis.navigator?.serviceWorker?.getRegistration().then((worker) => {
    for (const one of [worker?.installing, worker?.waiting, worker?.active]) one?.postMessage('connections-died');
  }).catch(() => {});
});

/**
 * Ends the loading of the pictures that are on their way, which only taking their addresses away does, and
 * gives the addresses back once the site answers. In a chat full of emotes they alone hold every connection.
 */
function askPicturesAnew() {
  const waiting = [];
  for (const picture of globalThis.document?.images ?? []) {
    if (picture.complete) continue;
    const addresses = ['srcset', 'src'].filter((name) => picture.hasAttribute(name)).map((name) => [name, picture.getAttribute(name)]);
    for (const [name] of addresses) picture.removeAttribute(name);
    waiting.push(() => {
      // Meanwhile the page may have given it another picture.
      if (!picture.hasAttribute('src')) for (const [name, address] of addresses) picture.setAttribute(name, address);
    });
  }
  if (waiting.length) siteAnswers().then(() => waiting.forEach((giveBack) => giveBack()));
}

/** Questions whether the site is there: how many, how far apart, how long each waits, and the last one. */
const [PROBES, PROBE_EVERY_MS, PROBE_WAIT_MS, PROBES_WAIT_MS] = [7, 400, 2000, 12_000];

/**
 * Whether the site answers. The connections that carried requests may have died with the network, and one
 * sent into such a connection waits for good. A browser keeps up to six of them, so one question more goes
 * out while the ones before it hang. Each that is given up ends its connection; the first answer ends all.
 */
export function siteAnswers() {
  asking ??= askSite().finally(() => { asking = null; });
  return asking;
}
/** The question that is out now: parts of a page that ask at once share it. */
let asking = null;

function askSite() {
  const asked = [];
  let over = false;
  return new Promise((resolve) => {
    const decide = (there) => { over = true; clearInterval(more); asked.forEach((one) => one.abort()); resolve(there); };
    const ask = () => {
      const one = new AbortController();
      asked.push(one);
      // The last one waits longer: a server with much to do answers late.
      const last = asked.length === PROBES;
      if (last) clearInterval(more);
      let late = false;
      const limit = setTimeout(() => { if (last) decide(false); else { late = true; one.abort(); } }, last ? PROBES_WAIT_MS : PROBE_WAIT_MS);
      fetch('/healthz', { cache: 'no-store', signal: one.signal })
        .then((answer) => answer.ok, () => (late ? null : false))
        .then((there) => { clearTimeout(limit); if (there !== null && !over) decide(there); });
    };
    const more = setInterval(ask, PROBE_EVERY_MS);
    ask();
  });
}

/** `fetch` for a read, with the text of its answer. */
async function read(path, init) {
  if (Date.now() - diedAt < AFTER_DEATH_MS) await siteAnswers();
  const death = diedAt;
  const stop = new AbortController();
  const limit = setTimeout(() => stop.abort(), READ_WAITS_MS);
  reads.add(stop);
  try {
    const response = await fetch(path, { ...init, signal: stop.signal });
    return { response, text: await response.text() };
  } catch (error) {
    if (!stop.signal.aborted) throw error;
    if (death !== diedAt) return await read(path, init);
    throw new Error(FAILED);
  } finally {
    clearTimeout(limit);
    reads.delete(stop);
  }
}

async function request(path, options) {
  const init = { method: options.method || 'GET', headers: {}, credentials: 'same-origin' };
  if (options.body !== undefined) {
    init.headers['Content-Type'] = 'application/json';
    init.body = JSON.stringify(options.body);
  }
  let response;
  let text;
  // Only a read may be asked twice.
  if (init.method === 'GET') ({ response, text } = await read(path, init));
  else { response = await fetch(path, init); text = await response.text(); }
  let data = null;
  try { data = text ? JSON.parse(text) : null; } catch { data = null; }
  if (!response.ok) throw Object.assign(new Error(data?.error || FAILED), { data });
  return data;
}

/** Creates an element with properties and children. */
export function el(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (key === 'class') node.className = value;
    else if (key === 'text') node.textContent = value;
    else if (key.startsWith('on')) node.addEventListener(key.slice(2), value);
    else if (key in node && key !== 'list') node[key] = value;
    else node.setAttribute(key, value);
  }
  node.append(...children.filter((child) => child !== null && child !== undefined));
  return node;
}

/** Puts the children into `box` in place of the old ones. An empty slot is left out: `replaceChildren` itself would write the word «null». */
export function fillBox(box, ...children) {
  box.replaceChildren(...children.filter((child) => child !== null && child !== undefined));
}

export const $ = (selector, root = document) => root.querySelector(selector);

/** A date and time in the page's language: i18n.js sets it to the viewer's, the panel stays Ukrainian. */
export function formatTime(ms) {
  return new Intl.DateTimeFormat(document.documentElement.lang || 'uk', { dateStyle: 'short', timeStyle: 'short' }).format(new Date(ms));
}

/**
 * For news every open page hears at once, such as a vote: `work` runs after a moment each page picks
 * for itself, and however often the news repeats, at most once in `pauseMs`. The last one is never lost.
 */
export function gently(work, spreadMs = 1000, pauseMs = 2000) {
  let timer = 0;
  let last = -Infinity;
  return () => {
    if (timer) return;
    timer = setTimeout(() => { timer = 0; last = performance.now(); work(); }, Math.max(0, last + pauseMs - performance.now()) + Math.random() * spreadMs);
  };
}

/** Keeps the layout equal to the visible area when a phone keyboard opens. */
export function trackViewport() {
  const viewport = window.visualViewport;
  if (!viewport) return;
  const update = () => {
    document.documentElement.style.setProperty('--app-height', `${viewport.height}px`);
    const keyboardOpen = viewport.height < window.screen.height * 0.62 && document.activeElement?.tagName === 'INPUT';
    document.body.classList.toggle('keyboard-open', keyboardOpen);
    window.scrollTo(0, 0);
  };
  viewport.addEventListener('resize', update);
  document.addEventListener('focusin', update);
  document.addEventListener('focusout', () => setTimeout(update, 120));
  update();
}

export function registerServiceWorker() {
  navigator.serviceWorker?.register('/sw.js').catch(() => {});
}

/** Opens the appearance window; its code loads only when somebody asks for it. */
export function openLook(dialog) {
  return import('./look-panel.js').then((module) => module.openLookDialog(dialog));
}

const SVG = 'http://www.w3.org/2000/svg';

/** An icon from /assets/icons.svg (Material Design Icons, see THIRD-PARTY-NOTICES.md). */
export function icon(name) {
  const svg = document.createElementNS(SVG, 'svg');
  svg.setAttribute('class', 'icon');
  svg.setAttribute('aria-hidden', 'true');
  const use = document.createElementNS(SVG, 'use');
  use.setAttribute('href', `/assets/icons.svg#${name}`);
  svg.append(use);
  return svg;
}

/** Changes which icon an element shows. */
export function setIcon(holder, name) {
  holder.querySelector('use')?.setAttribute('href', `/assets/icons.svg#${name}`);
}

/** Adds the button that opens the appearance window. */
export function addLookButton(container, dialog, label) {
  if (!window.syrnykLook || !container || !dialog) return;
  container.append(el('button', { type: 'button', class: 'icon-button look-button', title: label, 'aria-label': label, onclick: () => openLook(dialog).catch(() => {}) }, icon('palette-outline')));
}

// Links outside the registry of safe sites stay plain text in chat; the page warns before a link
// is sent or saved. The registry comes from the server, which enforces it.
let safeSitesPromise = null;
export const loadSafeSites = () => (safeSitesPromise ||= api('/api/v1/media/safe-sites').catch(() => ({ names: '', sites: [] })));
