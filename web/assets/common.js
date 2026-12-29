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
const READ_WAITS = [60_000];
/**
 * The same for a while after the page noticed that its live connection had died that way
 * (`steady-socket.js`). The ones that carry requests died with it, up to six of them, and a browser
 * notices only while it waits: each request that is given up ends one.
 */
const READ_WAITS_AFTER_DEATH = [...Array(6).fill(2000), 60_000];
const AFTER_DEATH_MS = 30_000;
let diedAt = 0;
globalThis.addEventListener?.('connections-died', () => { diedAt = Date.now(); inflight.clear(); });

/** `fetch` for a read, over another connection when the first ones turn out dead. */
async function read(path, init) {
  const waits = Date.now() - diedAt < AFTER_DEATH_MS ? READ_WAITS_AFTER_DEATH : READ_WAITS;
  for (let tries = 0; ; tries += 1) {
    try {
      const response = await fetch(path, { ...init, signal: AbortSignal.timeout?.(waits[tries]) });
      return { response, text: await response.text() };
    } catch (error) {
      if (error.name !== 'TimeoutError') throw error;
      if (tries === waits.length - 1) throw new Error(FAILED);
    }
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

export const $ = (selector, root = document) => root.querySelector(selector);

/** A date and time in the page's language: i18n.js sets it to the viewer's, the panel stays Ukrainian. */
export function formatTime(ms) {
  return new Intl.DateTimeFormat(document.documentElement.lang || 'uk', { dateStyle: 'short', timeStyle: 'short' }).format(new Date(ms));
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
