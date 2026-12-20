// The current game. A game from the catalog opens as its own page, loaded by the viewer's browser
// straight from the catalog's site in a sandboxed frame and coloured with this site's theme. Games
// from itch.io or added by the streamer use the small card built here. All text reaches the page
// through textContent, and links were checked by the server.
import { api, el, icon } from './common.js';
import { t } from './i18n.js';

const ALERT_TITLES = {
  hostile: 'gameAlertHostile',
  not_recommended: 'gameAlertNotRecommended',
  russian_translation: 'gameAlertTranslation',
  question: 'gameAlertQuestion',
};
/** With these the page offers nothing to buy and says so plainly. */
const SERIOUS_ALERTS = new Set(['hostile', 'not_recommended']);
/** The catalog page's colour settings and the theme values that fill them. */
const FRAME_COLOURS = {
  bg: '--bg', panel: '--panel', raised: '--raised', line: '--line', text: '--text', muted: '--muted',
  accent: '--accent', onaccent: '--on-accent', danger: '--danger', ok: '--ok',
};
/** The frame may run without telling its height for this long before the link to the page appears. */
const FRAME_SILENCE_MS = 8000;
const MIN_FRAME_HEIGHT = 200;
const MAX_FRAME_HEIGHT = 8000;

const outside = (url, props, ...children) => el('a', { ...props, href: url, target: '_blank', rel: 'noopener noreferrer' }, ...children);
const section = (title, ...content) => el('section', {}, el('h3', { text: title }), ...content);

function statusPill(text, tone) {
  const pill = el('span', { class: 'gc-status', text });
  pill.dataset.tone = tone;
  return pill;
}

function alertBlock(alert, provider) {
  const serious = SERIOUS_ALERTS.has(alert.kind);
  const body = el('div', {}, el('strong', { text: t(ALERT_TITLES[alert.kind]) }), el('p', { text: alert.text }));
  if (serious) body.append(el('p', { text: t('gameNoEndorsement') }));
  // The footer already names the catalog; another source deserves its own line.
  if (alert.source && alert.source !== provider) body.append(el('p', { class: 'gc-alert-source' }, alert.source_url ? outside(alert.source_url, { text: alert.source }) : alert.source));
  return el('div', { class: `gc-alert ${serious ? 'serious' : 'soft'}`, role: 'note' }, icon('alert-outline'), body);
}

function header(card) {
  const title = el('div', { class: 'gc-title' }, el('h2', { text: card.title }));
  if (card.byline) title.append(el('p', { class: 'gc-byline', text: card.byline }));
  if (card.status) title.append(statusPill(card.status, card.tone));
  const cover = card.cover ? el('img', { class: 'gc-cover', src: `/avatars/${card.cover}`, alt: '', loading: 'lazy', decoding: 'async' }) : null;
  return el('header', { class: 'gc-head' }, cover, title);
}

function links(list) {
  if (!list.length) return null;
  return section(t('gameWhere'), el('div', { class: 'gc-links' }, ...list.map((link) => outside(link.url, {}, icon('open-in-new'), link.label))));
}

function about(card) {
  if (!card.description && !card.genres.length) return null;
  return section(t('aboutGame'),
    card.description ? el('p', { class: 'gc-text', text: card.description }) : null,
    card.genres.length ? el('div', { class: 'gc-tags' }, ...card.genres.map((genre) => el('span', { text: genre }))) : null);
}

function footer(card) {
  const foot = el('footer', { class: 'gc-foot' });
  foot.append(card.source === 'manual' ? t('gameAddedByStreamer') : `${t('gameDataFrom')}: ${card.provider}`);
  if (card.page_url && card.source !== 'manual') foot.append(' · ', outside(card.page_url, { text: t('gameMore') }));
  if (card.unchecked) foot.append(el('p', { text: t('gameUnchecked') }));
  return foot;
}

const closeButton = (onClose) => el('button', { class: 'icon-button gc-close', type: 'button', title: t('close'), 'aria-label': t('close'), onclick: onClose }, icon('close'));

/** The small card: a summary in the studio, the whole card for games outside the catalog. */
export function gameCard(card, { onClose } = {}) {
  const root = el('article', { class: 'gc' });
  root.dataset.source = card.source;
  if (card.alert && SERIOUS_ALERTS.has(card.alert.kind)) root.dataset.warning = 'serious';
  const parts = [
    onClose ? closeButton(onClose) : null,
    header(card),
    card.alert ? alertBlock(card.alert, card.provider) : null,
    links(card.stores),
    about(card),
    footer(card),
  ];
  root.append(...parts.filter(Boolean));
  return root;
}

/** The catalog's address of the page with the colours of the current theme. */
function themedAddress(address) {
  const url = new URL(address);
  const styles = getComputedStyle(document.documentElement);
  for (const [name, variable] of Object.entries(FRAME_COLOURS)) {
    const value = styles.getPropertyValue(variable).trim().toLowerCase();
    if (/^#[0-9a-f]{6}$/.test(value)) url.searchParams.set(name, value.slice(1));
  }
  url.searchParams.set('scheme', styles.colorScheme === 'light' ? 'light' : 'dark');
  return url.href;
}

/**
 * The game's page from the catalog's site. The sandbox gives it no access to this page, its
 * cookies or its storage; it may only run its own script and open links in new tabs. All this page
 * accepts from it is how tall it wants to be and a request to close.
 */
function catalogPage(card, dialog) {
  const frame = document.createElement('iframe');
  frame.className = 'gc-frame';
  frame.title = card.title;
  frame.referrerPolicy = 'no-referrer';
  frame.setAttribute('sandbox', 'allow-scripts allow-popups allow-popups-to-escape-sandbox');
  frame.src = themedAddress(card.embed_url);
  const trouble = el('p', { class: 'note gc-frame-note', hidden: true }, `${t('gameLoadFailed')} `, card.page_url ? outside(card.page_url, { text: t('gameMore') }) : '');
  const silence = setTimeout(() => { trouble.hidden = false; }, FRAME_SILENCE_MS);
  const listen = (event) => {
    if (event.source !== frame.contentWindow) return;
    if (event.data?.type === 'yh1-game-close') { dialog.close(); return; }
    if (event.data?.type !== 'yh1-game') return;
    clearTimeout(silence);
    trouble.hidden = event.data.state !== 'failed' && event.data.state !== 'missing';
    const height = Number(event.data.h);
    if (height > 0) frame.style.height = `${Math.min(Math.max(height, MIN_FRAME_HEIGHT), MAX_FRAME_HEIGHT)}px`;
  };
  window.addEventListener('message', listen);
  dialog.addEventListener('close', () => { clearTimeout(silence); window.removeEventListener('message', listen); dialog.replaceChildren(); }, { once: true });
  const serious = card.alert && SERIOUS_ALERTS.has(card.alert.kind);
  return el('div', { class: 'gc-page' }, closeButton(() => dialog.close()), serious ? alertBlock(card.alert, card.provider) : null, frame, trouble);
}

let loaded = null;

/** Opens the current game. This server is asked again only when the game has changed. */
export async function openGameCard(dialog, version) {
  if (!dialog.dataset.ready) {
    dialog.dataset.ready = '1';
    dialog.addEventListener('click', (event) => { if (event.target === dialog) dialog.close(); });
  }
  dialog.replaceChildren(el('p', { class: 'note gc-loading', text: t('gameLoading') }));
  if (!dialog.open) dialog.showModal();
  try {
    if (loaded?.version !== version) loaded = { version, card: await api('/api/v1/game') };
    const { card } = loaded;
    if (!card) { dialog.close(); return; }
    dialog.classList.toggle('with-page', Boolean(card.embed_url));
    dialog.replaceChildren(card.embed_url ? catalogPage(card, dialog) : gameCard(card, { onClose: () => dialog.close() }));
  } catch {
    loaded = null;
    dialog.replaceChildren(el('p', { class: 'err gc-loading', text: t('gameLoadFailed') }));
  }
}
