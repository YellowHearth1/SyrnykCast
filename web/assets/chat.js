// The chat column, used by the viewer page and the studio.
import { api, el, $, gently, icon, loadSafeSites } from './common.js';
import { ROLE_GLYPHS, glyph, platformMark, roleBadge, roleTitle } from './badges.js';
import { SUB_STEP_MONTHS, stepPicture } from './sub-steps.js';
import { count, ordinal, t } from './i18n.js';
import { watchLength } from './message-length.js';
import { steadySocket } from './steady-socket.js';
import { fitCapHeight, watchCapHeights } from './cap-height.js';
import { paintPlate } from './name-plate.js';
import { linkNode } from './link-safety.js';
import { ownEmojiById, ownEmojiForFlag, ownEmojiImage } from './own-emoji.js';
import { downloadLink, guardPicture, markedTitle, shownMarks } from './set-marks.js';
import { hiddenPacks, hidePack, showPack } from './hidden-packs.js';
import { CHANGED_EVENT, blockPerson, blockedPeople, personKey } from './blocked-people.js';
import { NAME_HUES, nameIndex, readableColor, setBadgeTints, toneColor } from './name-colors.js';

const MAX_RENDERED = 300;
/** Pages read the fundraising goal again within this many milliseconds of it moving. */
const FUND_GOAL_SPREAD_MS = 3000;
const NEAR_BOTTOM_PX = 80;
/** A scroll this soon after the viewer's wheel, touch or key is the viewer's own. */
const USER_SCROLL_MS = 600;
/** Queued messages are drawn by this time even without a frame (В-710). */
const FLUSH_FALLBACK_MS = 250;
/**
 * After drawing, the chat rests this many times longer than its drawing took, but no longer than
 * MAX_REST_MS: a quick computer shows each message at once, a slow one gathers them (В-706).
 */
const REST_TIMES = 20;
const MAX_REST_MS = 400;
/** So many of the newest messages are laid out at once; one screen holds about as many. */
const FRESH = 15;
/** Frames that draw or change messages: while the history loads they wait and apply on top. */
const ABOUT_MESSAGES = new Set(['message', 'deleted', 'user_cleared', 'platform_cleared', 'link_preview', 'redemption', 'stickers_banned']);
/** Each answers one message or command this page sent. */
const ANSWERS = new Set(['sent', 'error', 'notice', 'clip_started']);
const TIMEOUT_SECONDS = 600;
/** How often the balance on the points button is refreshed: points come once per interval. */
const POINTS_REFRESH_MS = 2 * 60 * 1000;
/** How soon a history that did not come is asked for again. */
const HISTORY_AGAIN_MS = 5000;
export const NOTICE_ICONS = { subscription: 'star-four-points-outline', gift: 'gift-outline', raid: 'share-variant-outline', announcement: 'alert-outline', support: 'star', membership: 'star-outline', milestone: 'calendar-clock', other: 'history', follow: 'heart-outline', rename: 'card-account-details-outline' };
/** How long the answered message stays highlighted after jumping to it. */
const JUMP_HIGHLIGHT_MS = 1600;
/** How long the note about a new achievement stays. */
const ACHIEVEMENT_TOAST_MS = 6000;

// Colours are read from the stylesheet once per change of look, not once per message.
let palette = null;
const readableNames = new Map();

function currentPalette() {
  if (!palette) {
    const styles = getComputedStyle(document.documentElement);
    const surfaces = ['--panel', '--raised'].map((name) => styles.getPropertyValue(name).trim());
    palette = { light: styles.colorScheme === 'light', surfaces };
    // Badges and logos take their colours from the same rule as names, fitted to this theme.
    setBadgeTints(document.documentElement, palette.light, surfaces);
  }
  return palette;
}

document.addEventListener('syrnyk-look-change', () => {
  palette = null;
  readableNames.clear();
  for (const author of document.querySelectorAll('.author[data-color-key]')) author.style.color = nameColor(author.dataset.colorKey, author.dataset.nameColor);
  for (const author of document.querySelectorAll('.author[data-name-style]')) applyNameStyle(author, JSON.parse(author.dataset.nameStyle));
});

/**
 * Gives each person a stable colour from the set, as streaming chats do, or the colour they chose
 * (here or on Twitch), readable on the current theme: a chosen colour too dark or too light keeps
 * its hue and only moves in lightness until it reaches 4.5:1 (name-colors.js).
 */
function nameColor(id, chosen) {
  const { light, surfaces } = currentPalette();
  const base = chosen || toneColor(NAME_HUES[nameIndex(id)], light);
  if (!readableNames.has(base)) readableNames.set(base, readableColor(base, surfaces));
  return readableNames.get(base);
}

/**
 * A paid subscriber's name (В-525): the letters filled with a gradient through
 * the zone colours, each made readable on the theme, and the texture laid over it.
 */
export function applyNameStyle(node, style) {
  const zones = (style.zones || []).map((zone) => nameColor('', zone));
  if (zones.length < 2) return;
  const layers = [`linear-gradient(90deg, ${zones.join(', ')})`];
  const textured = Boolean(style.texture && /^[0-9a-f]{64}$/.test(style.texture));
  if (textured) layers.unshift(`url("/avatars/${style.texture}")`);
  node.classList.add('styled-name');
  node.classList.toggle('textured', textured);
  node.style.backgroundImage = layers.join(', ');
  node.style.color = 'transparent';
}

/** A chosen name colour as it will look in chat with the current theme. */
export const readableNameColor = (color) => nameColor('', color);

// The list of achievements is loaded once and shared by every message, profile and menu.
let catalogPromise = null;
let catalogMap = new Map();
const english = () => document.documentElement.lang === 'en';
export const achievementTitle = (item) => (english() && item.title_en) || item.title;
export const achievementDescription = (item) => (english() && item.description_en) || item.description;

function fillBadge(node) {
  const item = catalogMap.get(node.dataset.achievement);
  node.hidden = !item;
  if (!item) return;
  node.title = achievementTitle(item);
  node.setAttribute('role', 'img');
  node.setAttribute('aria-label', node.title);
  node.replaceChildren(item.image ? el('img', { src: `/avatars/${item.image}`, alt: '', width: 16, height: 16 }) : icon(item.icon));
}

// Subscriber badges: eight steps by months paid, common to rare (badges.js). Each step has
// its own shape and colour; a picture the streamer uploaded for a step replaces the drawn badge.
let subscriptionOffer = null;
export const loadSubscriptionOffer = () => (subscriptionOffer ||= api('/api/v1/subscriptions').catch(() => ({ badge_images: [] })));

/** The site owner's picture for the badge's step, or the nearest lower step's (sub-steps.js). */
function fillSubBadge(node, offer) {
  const image = stepPicture(offer?.badge_images, Number(node.dataset.step));
  if (image) node.replaceChildren(el('img', { src: `/avatars/${image}`, alt: '', width: 16, height: 16 }));
}

/** The page's role → the Twitch badge set with the same meaning (В-693). */
const TWITCH_SETS = { owner: 'broadcaster', moderator: 'moderator', vip: 'vip', subscriber: 'subscriber' };

/**
 * A Twitch badge as Twitch draws it, a picture the server keeps (nothing loads from Twitch): the
 * channel's subscriber badge by version, or a role badge (В-693). The drawn badge when the
 * picture fails to load.
 */
function twitchBadge(role, version) {
  const title = roleTitle(role);
  const node = el('span', { class: `badge ${role}`, title });
  const picture = el('img', { src: `/api/v1/badges/twitch/${TWITCH_SETS[role]}/${encodeURIComponent(version)}`, alt: title, width: 16, height: 16, loading: 'lazy', decoding: 'async' });
  picture.addEventListener('error', () => node.replaceWith(roleBadge(role)), { once: true });
  node.append(picture);
  return node;
}

/** The badge of a role: Twitch's picture when the server keeps it for this author, else drawn. */
function authorRoleBadge(message, role) {
  if (role === 'subscriber' && message.sub_badge) return twitchBadge(role, message.sub_badge);
  if ((message.twitch_roles || []).includes(TWITCH_SETS[role])) return twitchBadge(role, '1');
  return roleBadge(role);
}

/**
 * What stands before a name: the platform's logo, then the badges of the roles, the subscription and
 * the achievements. The constructor of badges in the panel (admin-chat-marks.js) draws the same.
 */
export function nameMarks(message) {
  return [
    platformTag(message.platform),
    message.is_owner ? authorRoleBadge(message, 'owner') : message.is_moderator ? authorRoleBadge(message, 'moderator') : null,
    ...(message.badges || []).filter((badge) => ROLE_GLYPHS[badge]).map((badge) => authorRoleBadge(message, badge)),
    message.subscription ? subscriptionBadge(message.subscription) : null,
    // A follower of this site's channel (В-780), when nothing above already says more.
    message.follows && !message.is_owner && !message.is_moderator && !message.subscription ? roleBadge('follower') : null,
    ...(message.achievements || []).map(achievementBadge),
  ].filter(Boolean);
}

/** The host of the first link in the text when it is outside the registry, otherwise null. */
export function unsafeLinkHost(text, sites) {
  const found = text.match(/https?:\/\/[^\s]+/i);
  if (!found) return null;
  let host;
  try { host = new URL(found[0]).hostname.toLowerCase(); } catch { return null; }
  const under = (domain) => host === domain || host.endsWith(`.${domain}`);
  return sites.some((site) => site.pages.some(under)) ? null : host;
}

/** The subscriber badge next to a name. */
export function subscriptionBadge(subscription) {
  currentPalette();
  const step = Math.min(subscription.badge, SUB_STEP_MONTHS.length - 1);
  const title = t('subscriberBadge').replace('{months}', String(subscription.months));
  const node = el('span', { class: 'badge subscriber sub-badge', title, role: 'img', 'aria-label': title }, glyph(ROLE_GLYPHS.subscriber));
  node.dataset.step = String(step);
  loadSubscriptionOffer().then((offer) => fillSubBadge(node, offer));
  return node;
}

/** Every achievement of the channel by id; badges already on the page are filled in when it arrives. */
export function achievementCatalog() {
  catalogPromise ||= api('/api/v1/achievements').then(({ achievements }) => {
    catalogMap = new Map(achievements.map((item) => [item.id, item]));
    document.querySelectorAll('.badge.achievement').forEach(fillBadge);
    return catalogMap;
  }).catch(() => { catalogPromise = null; return catalogMap; });
  return catalogPromise;
}

/** The badge of one achievement; empty until the list has loaded. */
export function achievementBadge(id) {
  const node = el('span', { class: 'badge achievement' });
  node.dataset.achievement = id;
  fillBadge(node);
  return node;
}

const fill = (template, values) => template.replace(/\{(\w+)\}/g, (_, name) => values[name] ?? '');

/** One line describing a channel event in the reader's language. */
export function noticeText({ notice, author }) {
  const values = { name: author, count: notice.count, amount: notice.amount, level: notice.level ? ` (${notice.level})` : '', to: notice.recipient || '', old: notice.detail || '' };
  if (notice.kind === 'other') return notice.detail || fill(t('notice_other'), values);
  if (notice.kind === 'gift' && notice.recipient) return fill(t('notice_gift_to'), values);
  if (notice.kind === 'support' && notice.count > 0 && notice.amount) return fill(t('notice_support_monthly'), values);
  const variants = { subscription: notice.count > 1, gift: notice.count > 0, raid: notice.count > 0, support: Boolean(notice.amount), milestone: notice.count > 0 };
  return fill(t(`notice_${notice.kind}${variants[notice.kind] ? '_more' : ''}`), values);
}

/**
 * Message content as nodes: text stays text, only the site's own :emoji: and @mentions change,
 * and the flags the site draws itself (`own-emoji.js`) become its pictures.
 * `emotes` maps names to stored pictures; a mention of `own` is highlighted. `links` is what the
 * server decided about each link of the message (В-712); without it links stay plain text.
 */
export function richNodes(text, emotes, own, links) {
  const nodes = [];
  let cursor = 0;
  const mine = own?.toLowerCase();
  // Regional-indicator letters are matched in pairs from the start, as fonts pair them, so the
  // middle of 🇦🇷🇺🇸 is never taken for a flag of its own.
  for (const match of text.matchAll(/(https?:\/\/[^\s<>"]+)|:([\p{L}\p{N}_]{2,32}):|(?<![\p{L}\p{N}_])@([\p{L}\p{N}_.-]{2,40})|(\p{Regional_Indicator}{2})/gu)) {
    if (match[1]) {
      // A written link opens in a new tab, through the warning page unless the owner trusts its
      // domain, and tells the other site nothing about this page; a suspicious one never opens.
      const link = match[1].replace(/[.,!?;:)\]»"']+$/u, '');
      if (match.index > cursor) nodes.push(text.slice(cursor, match.index));
      nodes.push(linkNode(link, links));
      cursor = match.index + link.length;
      continue;
    }
    // The site's own flags win over a channel emoji of the same name, so no upload can bring the
    // flag of muscovy back under the name `moskovia` (В-665, see own-emoji.js).
    const drawn = match[2] ? ownEmojiById(match[2]) : match[4] ? ownEmojiForFlag(match[4]) : null;
    const emote = !drawn && match[2] ? emotes.get(match[2]) : null;
    if ((match[2] || match[4]) && !emote && !drawn) continue;
    if (match.index > cursor) nodes.push(text.slice(cursor, match.index));
    nodes.push(emote
      ? guardPicture(el('img', { class: 'emote', src: `/avatars/${emote.hash}`, alt: match[0], title: markedTitle(match[2], emote.marks), loading: 'lazy', height: 26 }), emote.marks)
      : drawn ? ownEmojiImage(drawn)
        : el('span', { class: match[3].toLowerCase() === mine ? 'at-name me' : 'at-name', text: match[0] }));
    cursor = match.index + match[0].length;
  }
  if (cursor < text.length) nodes.push(text.slice(cursor));
  return nodes;
}

/**
 * The channel's emoji every message may show: none while the streamer keeps them for subscribers
 * (В-745), because then the server adds the ones its author may use to the message itself.
 */
export const channelEmotes = (emotes, keptForSubscribers) => (keptForSubscribers ? new Map() : emotes);

/**
 * The channel's emoji plus the ones from the author's own packs that a message carries.
 * The channel's names win, so a personal picture never replaces the channel's emoji.
 */
export function emotesWith(emotes, own) {
  if (!own?.length) return emotes;
  const merged = new Map(emotes);
  for (const emote of own) if (!merged.has(emote.name)) merged.set(emote.name, emote);
  return merged;
}

/**
 * What a link shows, under its message (В-461): a small picture from the
 * site's own store and the page's title, never anything loaded from the linked site itself.
 */
export function linkCard(preview, href = null) {
  const picture = preview.image ? el('img', { class: 'link-card-image', src: `/avatars/${preview.image}`, alt: '', loading: 'lazy', decoding: 'async' }) : null;
  // The card opens what the message's link opens (В-712): the warning page or a trusted domain.
  const target = href ? { href, target: '_blank', rel: 'noopener noreferrer nofollow ugc' } : {};
  const tag = href ? 'a' : 'div';
  if (preview.kind === 'image') {
    return el(tag, { class: 'link-card is-image', ...target, title: preview.url }, picture);
  }
  return el(tag, { class: 'link-card', ...target },
    picture,
    el('span', { class: 'link-card-text' },
      preview.site ? el('small', { class: 'link-card-site', text: preview.site }) : null,
      preview.title ? el('b', { class: 'link-card-title', text: preview.title }) : null,
      preview.description ? el('span', { class: 'link-card-description', text: preview.description }) : null));
}

/**
 * The card of a friend of the channel under their first message of the stream (В-129): who they
 * are, the streamer's line and their links. It uses the link card's look.
 */
function friendCard(card) {
  return el('div', { class: 'link-card friend-card' },
    el('span', { class: 'link-card-text' },
      el('small', { class: 'link-card-site', text: t(card.kind === 'author' ? 'friendAuthor' : 'friendStreamer') }),
      el('b', { class: 'link-card-title', text: card.name }),
      card.description ? el('span', { class: 'link-card-description', text: card.description }) : null,
      card.links.length ? el('span', { class: 'row wrap' }, ...card.links.map((href) => el('a', { href, text: new URL(href).host, target: '_blank', rel: 'noopener noreferrer' }))) : null));
}

/**
 * A shared pack under a message that links to it (В-463), as Signal shows one: a few pictures,
 * the name and the author, and «Додати собі» that adds it to the sticker menu with one press.
 */
export function packCard(pack) {
  const status = el('small', { class: 'note', role: 'status' });
  const add = el('button', { type: 'button', class: 'primary', text: t('packAddToMine') });
  add.addEventListener('click', async () => {
    add.disabled = true;
    try {
      await api(`/api/v1/me/library/${encodeURIComponent(pack.id)}`, { method: 'POST' });
      add.textContent = t('packAddedToMine');
    } catch (error) {
      add.disabled = false;
      status.textContent = error.message;
    }
  });
  const kind = pack.kind === 'emoji' ? t('packKindEmoji') : t('packKindStickers');
  return el('div', { class: 'link-card pack-link-card' },
    el('span', { class: 'pack-preview' }, ...pack.items.map((item) => el('img', { src: `/avatars/${item.hash}`, alt: '', loading: 'lazy', decoding: 'async', width: 40, height: 40 }))),
    el('span', { class: 'link-card-text' },
      el('b', { class: 'link-card-title', text: pack.name }),
      el('span', { class: 'link-card-description', text: `${kind} · ${count(pack.count, 'packPictures')} · ${t('packBy').replace('{author}', pack.author)}` }),
      status),
    add);
}

/**
 * A clip kept on the site (В-121): its frame, title and length. The video loads only when the
 * card is pressed, so a chat full of clips costs viewers nothing.
 */
function clipCard(clip) {
  const total = Math.max(0, Math.round(clip.duration_ms / 1000));
  const length = `${Math.floor(total / 60)}:${String(total % 60).padStart(2, '0')}`;
  const frame = el('img', { class: 'clip-card-frame', src: `/api/v1/kept-clips/${clip.id}/frame`, alt: '', loading: 'lazy', decoding: 'async', width: 240, height: 135 });
  // A clip without a frame keeps its card with the title and length.
  frame.addEventListener('error', () => frame.remove(), { once: true });
  const title = () => el('b', { class: 'clip-card-title', text: clip.title });
  const card = el('button', { type: 'button', class: 'clip-card', 'aria-label': t('clipPlay').replace('{title}', clip.title) },
    el('span', { class: 'clip-card-picture' }, frame, el('span', { class: 'clip-card-length', text: length })), title());
  card.addEventListener('click', () => {
    const video = el('video', { class: 'clip-card-video', src: `/api/v1/kept-clips/${clip.id}/video`, controls: true, autoplay: true, playsInline: true });
    const playing = el('div', { class: 'clip-card is-playing' }, video, title());
    // A clip removed to make room for newer ones keeps its message; the card says it is gone.
    video.addEventListener('error', () => playing.replaceWith(el('p', { class: 'clip-card-gone', text: t('clipCardGone') })), { once: true });
    card.replaceWith(playing);
    video.focus();
  }, { once: true });
  return card;
}

/** The authors' marks of the stickers this viewer knows, by picture: the channel's and their packs'. */
export function stickerMarks(offer) {
  const marks = new Map();
  for (const sticker of offer?.stickers || []) marks.set(sticker.hash, shownMarks(sticker.marks, offer.terms?.marks));
  for (const pack of offer?.packs || []) for (const item of pack.items || []) marks.set(item.hash, shownMarks(item.marks, pack.marks));
  return marks;
}

/**
 * A sticker in a message: the picture from the site's store, named for screen readers. `marks` are
 * its author's (В-767…В-769), when the page knows them; without them the picture stays protected.
 */
const stickerImage = (sticker, marks) => (sticker.banned ? stickerBannedMark() : guardPicture(el('img', { class: 'sticker', src: `/avatars/${sticker.hash}`, alt: sticker.name, title: markedTitle(sticker.name, marks), loading: 'lazy', decoding: 'async', width: 112, height: 112 }), marks));

/** What stays of a sticker the moderators banned (В-771): a note in place of the picture. */
const stickerBannedMark = () => el('span', { class: 'note sticker-banned', text: t('stickerBanned') });

/** What a viewer sees of a sticker from a pack they hid for themselves (В-772), with a way back. */
const packHiddenMark = (onShow) => el('span', { class: 'note sticker-hidden' }, t('packHiddenForMe'), ' ',
  el('button', { type: 'button', class: 'link-button', text: t('showPackAgain'), onclick: onShow }));

const platformTag = platformMark;

const clock = new Intl.DateTimeFormat(document.documentElement.lang || 'uk', { hour: '2-digit', minute: '2-digit' });

export class Chat {
  constructor({ root, viewer, onStatus, onConnection, onEvent, rules = null, admission = null }) {
    this.root = root;
    this.viewer = viewer;
    this.rules = rules;
    // Packs this viewer hid for themselves (В-772); the list stays in this browser.
    this.hiddenPacks = new Set(hiddenPacks());
    // People this viewer blocked for themselves (В-772); the account window can unblock them.
    this.blocked = new Set(blockedPeople().map((item) => item.key));
    window.addEventListener(CHANGED_EVENT, () => this.applyBlocked(new Set(blockedPeople().map((item) => item.key))));
    // How this viewer gets into the chat and where they stand.
    this.admission = admission;
    this.onStatus = onStatus;
    this.onConnection = onConnection;
    // The page's own use of the events this socket brings, such as a changed request queue.
    this.onEvent = onEvent;
    this.list = $('.messages', root);
    watchCapHeights();
    this.votesBox = $('.votes', root);
    this.goalsBox = $('.chat-goals', root);
    // Every open page hears these at once and reads the news again. During a poll that would be a
    // request from each page for each vote, so they wait a moment and gather the repeats.
    this.votesMoved = gently(() => this.loadVotes());
    this.goalsMoved = gently(() => { document.dispatchEvent(new CustomEvent('channel-goals-changed')); this.loadGoals(); });
    this.rewardsMoved = gently(() => {
      this.loadPoints();
      import('./rewards-menu.js').then((module) => module.refreshRewards()).catch(() => {});
    });
    // A reached goal opens the streamer's emoji (В-746), so the list is read again too.
    this.fundMoved = gently(() => {
      this.loadEmotes().catch(() => {});
      this.loadGoals();
      document.dispatchEvent(new CustomEvent('fund-goal-changed'));
    }, FUND_GOAL_SPREAD_MS, FUND_GOAL_SPREAD_MS);
    this.below = $('.new-below', root);
    this.form = $('form', root);
    this.input = $('input', this.form);
    this.linkHint = $('.link-hint', root);
    this.input.addEventListener('input', () => this.checkLink());
    this.length = watchLength(this.input, $('.char-count', root));
    // Messages waiting for the next frame (В-710).
    this.queue = [];
    this.drawing = false;
    this.restUntil = 0;
    this.fresh = [];
    this.watched = [];
    // Frames about messages that arrived while the history loads (see `connect`).
    this.waiting = null;
    this.historyShown = false;
    // The chat follows the newest message until the viewer scrolls up. This is a state, not a
    // measurement: messages not drawn yet count as 24 px (`content-visibility`), so the distance
    // to the bottom is only right once the browser has drawn them.
    this.pinned = true;
    // No input yet. Zero would be a time too: the page's own scrolls in its first USER_SCROLL_MS
    // (the history, the first messages) would count as the viewer's and could unpin the chat.
    this.lastInput = -Infinity;
    for (const type of ['wheel', 'touchmove', 'keydown', 'mousedown']) {
      this.list.addEventListener(type, () => { this.lastInput = performance.now(); }, { passive: true });
    }
    this.list.addEventListener('scroll', () => {
      if (performance.now() - this.lastInput < USER_SCROLL_MS) this.pinned = this.nearBottom();
    }, { passive: true });
    // A phone's keyboard, a quoted message or a strip above the box takes room from the list, and a
    // picture or a font that comes late makes a message taller: the newest one stays in view, as
    // long as the viewer follows it.
    // The next frame scrolls: messages that come into view here would have to be measured again,
    // and the browser reports such a circle as an error of the page.
    this.sizes = new ResizeObserver(() => {
      cancelAnimationFrame(this.scrolling);
      this.scrolling = requestAnimationFrame(() => { if (this.pinned) this.scrollDown(); });
    });
    this.sizes.observe(this.list);
    this.errorBox = $('.chat-error', root);
    this.replyBox = $('.replying', root);
    this.replyTo = null;
    this.emotes = new Map();
    // What was sent and not answered yet, oldest first: the server answers each in turn.
    this.unsent = [];
    // The same of the connection before this one: whether it arrived, the history tells.
    this.adrift = [];
    this.connected = null;
    // The newest message of this person that the page has seen.
    this.lastOwn = null;
    this.input.placeholder = viewer ? t('chat') : t('signInToChat');
    this.input.disabled = !viewer;
    $('button[type=submit]', this.form).disabled = !viewer;
    $('button[type=submit]', this.form).textContent = t('send');
    const rulesButton = $('.rules-button', root);
    rulesButton.hidden = !this.rules?.text;
    rulesButton.addEventListener('click', () => this.showRules());
    // The rules appear as soon as someone starts to write, not only after they press send.
    this.input.addEventListener('focus', () => { if (this.admissionPending) this.openAdmission(); });
    this.emoteToggle = $('.emote-toggle', root);
    this.emoteToggle.setAttribute('aria-label', t('emotes'));
    this.emoteToggle.title = t('emotes');
    // The menu's code loads on the first press, so viewers who never open it never download it.
    this.emoteToggle.addEventListener('click', () => import('./emote-menu.js').then((module) => module.toggleEmoteMenu(this)).catch(() => {}));
    // Stickers (requirement В-182): the button shows only when the streamer switched them on.
    this.stickerToggle = $('.sticker-toggle', root);
    this.stickerToggle.setAttribute('aria-label', t('stickersAndMedia'));
    this.stickerToggle.title = t('stickersAndMedia');
    this.stickerToggle.addEventListener('click', () => import('./sticker-menu.js').then((module) => module.toggleStickerMenu(this)).catch(() => {}));
    // Subscribers with their own packs may also save stickers they see in the chat (В-453).
    // «Медіа» is free for every signed-in viewer, so the button is there even without stickers.
    if (viewer) {
      this.stickerToggle.hidden = false;
      api('/api/v1/stickers').then((offer) => { this.canSave = Array.isArray(offer?.saved); this.stickerMarks = stickerMarks(offer); }).catch(() => {});
    }
    this.pointsButton = $('.points-button', root);
    this.pointsButton.title = t('rewards');
    this.pointsButton.setAttribute('aria-label', t('rewards'));
    this.pointsButton.addEventListener('click', () => import('./rewards-menu.js').then((module) => module.toggleRewards(this)).catch(() => {}));
    achievementCatalog();
    this.queueButton = $('.queue-button', root);
    this.queueButton.addEventListener('click', () => import('./filter-queue.js').then((module) => module.openFilterQueue(this.viewer.permissions)).catch((error) => this.showError(error.message)));
    if (this.canModerate) api('/api/v1/mod/filter-queue').then(({ open }) => this.showQueue(open)).catch(() => {});
    this.admissionButton = $('.admission-button', root);
    this.admissionButton.addEventListener('click', () => import('./admission-queue.js').then((module) => module.openAdmissionQueue()).catch((error) => this.showError(error.message)));
    if (this.canModerate) api('/api/v1/mod/admission').then(({ open }) => this.showAdmissionQueue(open)).catch(() => {});
    this.evasionButton = $('.evasion-button', root);
    this.evasionButton.addEventListener('click', () => import('./ban-evasion.js').then((module) => module.openBanEvasionQueue()).catch((error) => this.showError(error.message)));
    if (this.canModerate) api('/api/v1/mod/ban-evasion').then(({ open }) => this.showBanEvasionQueue(open)).catch(() => {});
    this.below.textContent = t('newMessages');
    this.below.addEventListener('click', () => this.scrollDown());
    this.list.addEventListener('scroll', () => { if (this.nearBottom()) this.below.hidden = true; }, { passive: true });
    this.form.addEventListener('submit', (event) => this.submit(event));
    $('button', this.replyBox).addEventListener('click', () => this.clearReply());
    $('button', this.replyBox).textContent = t('cancel');
  }

  /** True when someone else's message names the signed-in viewer. */
  mentions(message) {
    const name = this.viewer?.display_name?.toLowerCase();
    return Boolean(name && name.length >= 2 && message.person_id !== this.viewer.id && message.text.toLowerCase().includes(name));
  }

  /** True when this message answers something the signed-in viewer wrote. */
  answersMe(message) {
    return Boolean(this.viewer && message.reply?.person_id === this.viewer.id && message.person_id !== this.viewer.id);
  }

  get canModerate() { return this.viewer?.permissions?.includes('delete_messages'); }

  /** Staff see how many removed messages wait for a decision; the button stays while any do. */
  showQueue(open) {
    this.queueButton.hidden = !this.canModerate || open === 0;
    $('.queue-count', this.queueButton).textContent = open > 99 ? '99+' : String(open);
  }

  /** Staff see how many people wait to be let into the chat. */
  showAdmissionQueue(open) {
    this.admissionButton.hidden = !this.canModerate || open === 0;
    $('.queue-count', this.admissionButton).textContent = open > 99 ? '99+' : String(open);
  }

  /** Staff see how many accounts signed in from a banned person's browser (В-703). */
  showBanEvasionQueue(open) {
    this.evasionButton.hidden = !this.canModerate || open === 0;
    $('.queue-count', this.evasionButton).textContent = open > 99 ? '99+' : String(open);
  }

  can(permission) { return this.viewer?.permissions?.includes(permission); }
  nearBottom() { return this.list.scrollHeight - this.list.scrollTop - this.list.clientHeight < NEAR_BOTTOM_PX; }
  scrollDown() { this.list.scrollTop = this.list.scrollHeight; this.below.hidden = true; this.pinned = true; }

  /**
   * Scrolls to the newest message and keeps it in view for a few frames: messages not drawn yet
   * count as 24 px (`content-visibility`), so the bottom moves once the browser draws them. Stops
   * as soon as the viewer scrolls up.
   */
  settleDown(frames = 4) {
    this.scrollDown();
    if (frames > 0) requestAnimationFrame(() => { if (this.pinned) this.settleDown(frames - 1); });
  }

  async loadEmotes() {
    const answer = await api('/api/v1/emotes').catch(() => ({ emotes: [] }));
    const { emotes, categories = [] } = answer;
    this.emoteList = emotes;
    this.emoteCategories = categories;
    this.emotes = new Map(emotes.map((emote) => [emote.name, emote]));
    // Kept for subscribers (В-745): a message shows only the channel emoji the server added to it.
    this.drawnEmotes = channelEmotes(this.emotes, answer.kept_for_subscribers);
    this.emotesLocked = answer.usable === false;
    this.emoteGoal = answer.goal ? { ...answer.goal, currency: answer.currency } : null;
    // Standard emoji are always there, so the button needs only a signed-in viewer.
    this.emoteToggle.hidden = !this.viewer;
  }

  /** Puts `:name:` into the message box where the cursor is. */
  insertEmote(name) {
    this.insertText(`:${name}:`);
  }

  /** Puts a word or a standard emoji at the cursor, with one space on each side. */
  insertText(token) {
    const { input } = this;
    const at = input.selectionStart ?? input.value.length;
    const before = input.value.slice(0, at).replace(/\s*$/, '');
    const after = input.value.slice(input.selectionEnd ?? at).replace(/^\s*/, '');
    input.value = `${before ? `${before} ` : ''}${token} ${after}`.slice(0, input.maxLength > 0 ? input.maxLength : undefined);
    const cursor = Math.min(input.value.length, (before ? before.length + 1 : 0) + token.length + 1);
    input.focus();
    input.setSelectionRange(cursor, cursor);
    this.length.update();
  }

  /** Builds message content; text stays text, only known :names: and @mentions change. */
  richText(text, own = null, links = undefined) {
    return richNodes(text, emotesWith(this.drawnEmotes || this.emotes, own), this.viewer?.display_name, links);
  }

  async start() {
    // The history loads once the connection listens (see `connect`) and is drawn once the emotes are known.
    this.emotesKnown = this.loadEmotes();
    this.connect();
    this.loadPoints();
    this.loadVotes();
    this.loadGoals();
    // Points arrive for watching, so the balance on the button is refreshed now and then: only while
    // the channel has points and the tab is in view (В-706). Turning points on sends `rewards_changed`.
    if (this.viewer) {
      const refresh = () => { if (this.pointsOn && !document.hidden) this.loadPoints(); };
      setInterval(refresh, POINTS_REFRESH_MS);
      document.addEventListener('visibilitychange', refresh);
    }
    await this.emotesKnown;
  }

  /** Shows the points button when the channel has rewards; for signed-in viewers it carries the balance. */
  async loadPoints() {
    const data = await api('/api/v1/rewards').catch(() => null);
    if (data) this.pointsOn = Boolean(data.points?.enabled);
    this.hasRewards = Boolean(data?.points?.enabled && data.rewards.length);
    // The same menu lists the bot's commands, so the button shows for them too (В-480).
    this.hasCommands = Boolean(data?.commands?.length);
    // And for the watch streak and instant playback (В-501…В-503).
    this.hasExtras = Boolean(data?.points?.enabled && (data.instant || data.streak?.enabled));
    if (data) this.showPoints(data.points);
  }

  showPoints(points) {
    this.pointsButton.hidden = !this.hasRewards && !this.hasCommands && !this.hasExtras;
    // The streamer may give the points an icon or a picture of their own.
    const mark = points.image ? el('img', { class: 'points-image', src: `/avatars/${points.image}`, alt: '', width: 18, height: 18 }) : icon(points.icon || 'star-four-points-outline');
    this.pointsButton.firstElementChild.replaceWith(mark);
    $('.points-balance', this.pointsButton).textContent = points.balance === null || points.balance === undefined ? '' : String(points.balance);
    if (points.text) this.pointsButton.title = `${t('rewards')} · ${points.text}`;
  }

  /** A redemption line in the chat, in the reward's colour. */
  addRedemption(redemption) {
    const node = el('div', { class: 'msg redemption-msg', id: `r-${redemption.id}` },
      icon('gift-outline'),
      el('span', { class: 'author', text: redemption.display_name }),
      ` ${t('redeems')} `,
      el('span', { class: 'reward-title', text: `«${redemption.reward_title}»` }),
      redemption.input ? el('span', { class: 'redemption-input', text: redemption.input }) : null);
    node.style.setProperty('--reward-color', redemption.color);
    const stick = this.pinned;
    this.list.append(node);
    while (this.list.children.length > MAX_RENDERED) this.list.firstElementChild.remove();
    if (stick) this.scrollDown(); else this.below.hidden = false;
    if (this.viewer && redemption.person_id === this.viewer.id) this.loadPoints();
  }

  /**
   * Draws the last messages from the server. Frames about messages that arrive meanwhile wait
   * and apply on top, in order: a message the history already holds is not drawn twice, and
   * one written after the history was read is not wiped by it.
   */
  async loadHistory() {
    const waiting = [];
    this.waiting = waiting;
    const [messages] = await Promise.all([api('/api/v1/chat/history?limit=100').catch(() => null), this.emotesKnown]);
    // After a reconnect a newer load draws instead; the frames it waits for are its own.
    if (this.waiting !== waiting) return;
    this.waiting = null;
    // Without an answer the page keeps what it shows, and asks again while it is connected: what was
    // said, or did not get through, during a break is known only from the history.
    if (!messages) {
      waiting.forEach((event) => this.handle(event));
      const connection = this.connected;
      if (connection) setTimeout(() => { if (this.connected === connection && !this.waiting) this.loadHistory(); }, HISTORY_AGAIN_MS);
      return;
    }
    this.returnUnsent(messages);
    const known = new Set(messages.map((message) => message.id));
    this.queue = this.queue.filter((message) => !known.has(message.id));
    this.list.replaceChildren(...messages.map((message) => this.render(message)));
    this.watchSizes([...this.list.children].slice(-FRESH));
    this.historyShown = true;
    fitCapHeight(this.list);
    this.settleDown();
    for (const frame of waiting) {
      if (frame.t !== 'message' || !known.has(frame.message.id)) this.handle(frame);
    }
  }

  /** Remembers the newest message of this person. */
  noteOwn(messages) {
    const own = this.viewer && messages.filter((message) => message.person_id === this.viewer.id).at(-1);
    if (own) this.lastOwn = own.id;
  }

  /**
   * What was sent into a connection that had died and is not in the history never reached anyone: it
   * goes back to the box, or, when something new is typed there already, is told in words.
   */
  returnUnsent(history) {
    const own = history.filter((message) => message.person_id === this.viewer?.id).map((message) => message.id);
    const arrived = own.length - 1 - own.lastIndexOf(this.lastOwn);
    const lost = this.adrift.splice(0).slice(arrived);
    this.noteOwn(history);
    if (!lost.length) return;
    const text = lost.map((one) => one.text).join(' ');
    if (this.input.value || lost.some((one) => !one.typed)) { this.showError(t('messageLost').replace('{text}', () => text)); return; }
    this.input.value = text;
    this.length.update();
    if (lost.length === 1 && lost[0].reply) this.startReply(lost[0].reply);
    this.showError(t('messageReturned'));
  }

  connect() {
    let listening = false;
    this.connection = steadySocket({
      // After a restart of the server every page reconnects at once; a spread of a few seconds
      // keeps a full chat from arriving in the same moment.
      spread: true,
      opened: () => {
        this.root.dataset.connected = 'true';
        this.connected = Symbol('this connection');
        listening = false;
        this.adrift.push(...this.unsent.splice(0));
      },
      heard: (event) => {
        if (!listening) {
          // The server listens before it sends the first frame, so the history read from now
          // on holds every message this connection will not bring. Read before that, a message
          // written in between would reach neither (on every reconnect as well).
          listening = true;
          this.loadHistory();
        }
        if (this.waiting && ABOUT_MESSAGES.has(event.t)) this.waiting.push(event);
        else this.handle(event);
      },
      closed: () => {
        delete this.root.dataset.connected;
        this.connected = null;
        // Without a working connection the page still shows what was written before.
        if (!listening && !this.historyShown) this.loadHistory();
      },
    });
  }

  handle(event) {
    // Whatever refers to messages on the page sees the ones still waiting for a frame.
    if (event.t !== 'message') this.flush();
    this.onEvent?.(event);
    if (ANSWERS.has(event.t)) this.unsent.shift();
    if (event.t === 'message') { this.noteOwn([event.message]); this.add(event.message); }
    else if (event.t === 'deleted') document.getElementById(`m-${event.id}`)?.remove();
    else if (event.t === 'user_cleared') this.clearUser(event);
    else if (event.t === 'stickers_banned') this.hideStickers(event.hashes);
    // Messages the streamer's page reads aloud (В-640): a moderator may stop the reading.
    else if (event.t === 'speak') { this.spoken ??= new Set(); this.spoken.add(event.id); }
    else if (event.t === 'platform_cleared') this.list.querySelectorAll(`.msg[data-platform="${event.platform}"]`).forEach((node) => node.remove());
    else if (event.t === 'status') this.onStatus?.(event.status);
    else if (event.t === 'connection') this.onConnection?.(event);
    else if (event.t === 'error') this.showError(event.message);
    else if (event.t === 'notice') this.showNotice(event.message);
    else if (event.t === 'clip_started') this.followClip(event);
    else if (event.t === 'redemption') this.addRedemption(event.redemption);
    else if (event.t === 'achievements_changed') { catalogPromise = null; achievementCatalog(); }
    else if (event.t === 'achievement_earned' && event.person_id === this.viewer?.id) this.celebrate(event.achievement_id);
    else if (event.t === 'watch_streak' && event.notice.person_id === this.viewer?.id) this.celebrateStreak(event.notice);
    else if (event.t === 'admission_queue') {
      this.showAdmissionQueue(event.open);
      import('./admission-queue.js').then((module) => module.refreshAdmissionQueue()).catch(() => {});
    }
    else if (event.t === 'ban_evasion') {
      this.showBanEvasionQueue(event.open);
      import('./ban-evasion.js').then((module) => module.refreshBanEvasionQueue()).catch(() => {});
    }
    else if (event.t === 'admission_decided' && event.person_id === this.viewer?.id) this.admissionDecided();
    else if (event.t === 'filter_queue') {
      this.showQueue(event.open);
      import('./filter-queue.js').then((module) => module.refreshFilterQueue()).catch(() => {});
    }
    else if (event.t === 'votes_changed') this.votesMoved();
    else if (event.t === 'free_site_changed') {
      // The owner made the site free or paid again (В-588): open pages follow without a reload.
      document.dispatchEvent(new CustomEvent('free-site-changed', { detail: { free: event.free_site } }));
      this.loadPoints();
      import('./rewards-menu.js').then((module) => module.refreshRewards()).catch(() => {});
    }
    else if (event.t === 'link_preview') {
      for (const node of this.list.querySelectorAll('.msg[data-link]')) {
        if (node.dataset.link === event.url && !node.querySelector('.link-card')) node.append(linkCard(event.preview, node.dataset.linkHref || null));
      }
    }
    else if (event.t === 'channel_goals_changed') {
      this.goalsMoved();
    }
    else if (event.t === 'fund_goal_changed') {
      this.fundMoved();
    }
    else if (event.t === 'friend_card') {
      const node = document.getElementById(`m-${event.message_id}`);
      if (node && !node.querySelector('.friend-card')) node.append(friendCard(event.card));
    }
    else if (event.t === 'rewards_changed') {
      this.rewardsMoved();
    }
  }

  /**
   * The channel's goals and the fundraising goal as a thin strip above the messages, when the
   * streamer turned that on (В-539): a name, a bar and the count, nothing to press.
   */
  async loadGoals() {
    if (!this.goalsBox) return;
    const answer = await api('/api/v1/channel-goals').catch(() => null);
    if (!answer?.chat) { this.goalsBox.replaceChildren(); this.goalsBox.hidden = true; return; }
    const fund = await api('/api/v1/goal').catch(() => null);
    const rows = answer.goals.map((goal) => ({
      title: goal.title || t(goal.kind === 'subscribers' ? 'channelGoalSubscribers' : 'channelGoalFollowers'),
      current: Math.min(goal.current, goal.target), target: goal.target, reached: goal.reached,
      text: `${goal.current} / ${goal.target}`,
    }));
    if (fund?.goal && fund.currency) {
      const raised = Math.max(0, Math.min(fund.goal.raised, fund.goal.target));
      rows.push({ title: fund.goal.title || t('goalTitle'), current: raised, target: fund.goal.target, reached: fund.goal.reached, text: `${fund.goal.percent}%` });
    }
    this.goalsBox.replaceChildren(...rows.map((row) => el('div', { class: row.reached ? 'chat-goal reached' : 'chat-goal', role: 'group', 'aria-label': `${row.title}: ${row.text}` },
      el('span', { class: 'chat-goal-title', text: row.title }),
      el('progress', { class: 'goal-bar', max: String(row.target), value: String(row.current) }),
      el('span', { class: 'chat-goal-count', text: row.text }))));
    this.goalsBox.hidden = rows.length === 0;
  }

  /** Shows the running poll and prediction above the messages; the card's code loads only when one runs. */
  loadVotes() {
    if (!this.votesBox && !this.onVotesChanged) return;
    api('/api/v1/votes').then((data) => {
      this.onVotesChanged?.(data);
      if (!this.votesBox) return;
      if ((!data?.poll && !data?.prediction) || data.place?.above_chat === false) { this.votesBox.replaceChildren(); this.votesBox.hidden = true; return; }
      import('./votes-panel.js').then((module) => module.showVotes(this, data)).catch(() => {});
    }).catch(() => {});
  }

  clearUser({ person_id: personId, author_id: authorId }) {
    for (const node of [...this.list.children]) {
      if ((personId && node.dataset.person === personId) || (authorId && node.dataset.author === authorId)) node.remove();
    }
  }

  /**
   * Queues a message for the next frame (В-710). Messages that arrive together are drawn
   * together, so a flood never makes the page lay itself out once per message; only the last
   * MAX_RENDERED wait, since older ones would be removed at once, as in a tab in the background.
   */
  add(message) {
    this.queue.push(message);
    if (this.queue.length > MAX_RENDERED) this.queue.splice(0, this.queue.length - MAX_RENDERED);
    if (this.drawing) return;
    this.drawing = true;
    const rest = Math.max(0, this.restUntil - performance.now());
    const draw = () => { this.frame = requestAnimationFrame(() => this.flush()); };
    if (rest > 0) this.resting = setTimeout(draw, rest); else draw();
    // A page without frames (hidden, or a webview in the background) still draws, less often.
    this.fallback = setTimeout(() => this.flush(), rest + FLUSH_FALLBACK_MS);
  }

  /**
   * Draws the queued messages at once: one measurement, one append, one scroll. The next ones wait a
   * little, in proportion to what this drawing took.
   */
  flush() {
    cancelAnimationFrame(this.frame);
    clearTimeout(this.resting);
    clearTimeout(this.fallback);
    this.drawing = false;
    const messages = this.queue.splice(0);
    if (!messages.length) return;
    const started = performance.now();
    const stick = this.pinned;
    // The newest are laid out whole at once, so the bottom is right already in this frame; those
    // before them do not fit in view and are left to the browser (`content-visibility`).
    for (const node of this.fresh) node.classList.remove('fresh');
    // A message may come twice: with the history, when that is quicker than the chat's own
    // connection, and by itself. The second one takes the place of the first.
    const drawn = new Map();
    for (const message of messages) drawn.set(message.id, this.render(message));
    const nodes = [];
    for (const node of drawn.values()) {
      const before = document.getElementById(node.id);
      if (before) before.replaceWith(node); else nodes.push(node);
    }
    this.fresh = nodes.slice(-FRESH);
    for (const node of this.fresh) node.classList.add('fresh');
    this.list.append(...nodes);
    this.watchSizes(this.fresh);
    // All names of the list share one font; later changes are caught by watchCapHeights.
    if (!this.list.style.getPropertyValue('--cap-h')) fitCapHeight(this.list);
    while (this.list.children.length > MAX_RENDERED) this.list.firstElementChild.remove();
    if (stick) this.settleDown(0);
    else if (nodes.length) {
      const reply = messages.findLast((message) => this.answersMe(message));
      this.below.textContent = reply ? fill(t('replyFrom'), { name: reply.author }) : t('newMessages');
      this.below.hidden = false;
    }
    const ended = performance.now();
    this.restUntil = ended + Math.min(MAX_REST_MS, (ended - started) * REST_TIMES);
  }

  /** The newest FRESH messages are watched for a change of their height, the older ones no more. */
  watchSizes(nodes) {
    for (const node of nodes) this.sizes.observe(node);
    this.watched.push(...nodes);
    for (const node of this.watched.splice(0, this.watched.length - FRESH)) this.sizes.unobserve(node);
  }

  /** The line above an answer: who is answered, on which platform, and what they said. */
  replyLine(message) {
    const { reply } = message;
    if (!reply) return null;
    const mine = this.answersMe(message);
    const line = el('div', { class: mine ? 'msg-reply for-me' : 'msg-reply' }, icon('reply-outline'), platformTag(reply.platform),
      mine ? el('b', { text: t('answersYou') }) : el('b', { text: reply.author }), reply.excerpt ? el('span', { text: reply.excerpt }) : null);
    if (reply.id) {
      line.classList.add('can-jump');
      line.addEventListener('click', (event) => {
        event.stopPropagation();
        const parent = document.getElementById(`m-${reply.id}`);
        if (!parent) return;
        parent.scrollIntoView({ block: 'center' });
        parent.classList.add('jumped');
        setTimeout(() => parent.classList.remove('jumped'), JUMP_HIGHLIGHT_MS);
      });
    }
    return line;
  }

  authorName(message) {
    const staff = this.canModerate;
    // Moderators open the moderation card; everybody else sees the profile of a signed-in person.
    const clickable = staff || Boolean(message.person_id);
    const author = el(clickable ? 'button' : 'span', { class: clickable ? 'author author-button' : 'author', text: message.author });
    if (clickable) {
      author.type = 'button';
      author.title = staff ? t('userCard') : t('profileTitle');
      author.addEventListener('click', (event) => { event.stopPropagation(); if (staff) this.openCard(message); else this.openProfile(message.person_id); });
    }
    // On a plate the colours come from the server, made readable on the plate (В-531…В-534); the
    // page's theme does not move them, so the theme listener above leaves this name alone.
    // The subscriber's font shows for everybody, on a plate too (В-587).
    if (message.name_font) author.dataset.nameFont = message.name_font;
    if (message.name_plate) {
      paintPlate(author, message.author, message.name_plate, { color: message.name_color, style: message.name_style });
      return author;
    }
    author.dataset.colorKey = `${message.platform}:${message.author_id}`;
    if (message.name_color) author.dataset.nameColor = message.name_color;
    author.style.color = nameColor(author.dataset.colorKey, message.name_color);
    if (message.name_style?.zones?.length >= 2) {
      author.dataset.nameStyle = JSON.stringify(message.name_style);
      applyNameStyle(author, message.name_style);
    }
    return author;
  }

  openCard(message) {
    import('./user-card.js').then((module) => module.openUserCard(message, this.viewer)).catch((error) => this.showError(error.message));
  }

  openProfile(personId) {
    import('./profile-card.js').then((module) => module.openProfile(personId, this.viewer)).catch((error) => this.showError(error.message));
  }

  /** A short note in the chat when the signed-in person earns an achievement. */
  async celebrate(id) {
    const item = (await achievementCatalog()).get(id);
    if (!item) return;
    this.root.querySelector('.achievement-toast')?.remove();
    const toast = el('div', { class: 'achievement-toast', role: 'status' }, achievementBadge(id),
      el('div', {}, el('small', { text: t('newAchievement') }), el('strong', { text: achievementTitle(item) })));
    this.root.append(toast);
    setTimeout(() => toast.remove(), ACHIEVEMENT_TOAST_MS);
  }

  /** «Друга серія поспіль! +300 балів»: the viewer's streak grew (В-502). */
  celebrateStreak(notice) {
    this.root.querySelector('.achievement-toast')?.remove();
    const points = notice.milestone ? t('streakToastMilestone') : t('streakToastPoints');
    const toast = el('div', { class: 'achievement-toast streak-toast', role: 'status' }, icon('fire'),
      el('div', {}, el('small', { text: t('streakTitle') }),
        el('strong', { text: t('streakToast').replace('{ordinal}', ordinal(notice.streak)) }),
        el('span', { class: 'streak-toast-points', text: points.replace('{points}', notice.total_text) })));
    this.root.append(toast);
    setTimeout(() => toast.remove(), ACHIEVEMENT_TOAST_MS);
    this.loadPoints();
    import('./rewards-menu.js').then((module) => module.refreshRewards()).catch(() => {});
  }

  /** Keeps a message's link in «Медіа» to send it again; free for everybody. */
  async saveLink(message) {
    this.list.querySelector('.msg-actions')?.remove();
    try {
      await api('/api/v1/me/media', { method: 'POST', body: { url: message.link } });
    } catch (error) { this.showError(error.message); return; }
    this.root.querySelector('.achievement-toast')?.remove();
    const toast = el('div', { class: 'achievement-toast', role: 'status' }, icon('check'),
      el('div', {}, el('small', { text: t('mediaAdded') }), el('strong', { text: message.preview?.title || message.link })));
    this.root.append(toast);
    setTimeout(() => toast.remove(), ACHIEVEMENT_TOAST_MS);
  }

  /** Saves the sticker of a message to send it again later, and says so for a moment. */
  async saveSticker(message) {
    this.list.querySelector('.msg-actions')?.remove();
    try {
      await api('/api/v1/me/saved', { method: 'POST', body: { message_id: message.id } });
    } catch (error) { this.showError(error.message); return; }
    this.root.querySelector('.achievement-toast')?.remove();
    const toast = el('div', { class: 'achievement-toast sticker-saved', role: 'status' }, stickerImage(message.sticker, this.stickerMarks?.get(message.sticker.hash)),
      el('div', {}, el('small', { text: t('stickerSavedTitle') }), el('strong', { text: message.sticker.name })));
    this.root.append(toast);
    setTimeout(() => toast.remove(), ACHIEVEMENT_TOAST_MS);
  }

  /** A subscription, raid, donation or announcement, set apart from ordinary messages. */
  renderNotice(message) {
    const { kind } = message.notice;
    const node = el('div', { class: `msg notice-msg notice-${kind}`, id: `m-${message.id}` }, icon(NOTICE_ICONS[kind] || NOTICE_ICONS.other),
      el('div', { class: 'notice-body' }, el('div', { class: 'notice-line' }, platformTag(message.platform), el('b', { text: noticeText(message) })),
        message.text ? el('div', { class: 'notice-comment' }, ...this.richText(message.text)) : null));
    node.dataset.author = message.author_id;
    node.dataset.platform = message.platform;
    if (message.person_id) node.dataset.person = message.person_id;
    return node;
  }

  render(message) {
    if (message.notice) return this.renderNotice(message);
    const node = el('div', { class: message.hidden ? 'msg hidden-msg' : 'msg', id: `m-${message.id}` });
    const blockKey = personKey(message);
    if (blockKey) {
      node.dataset.blockKey = blockKey;
      if (this.blocked.has(blockKey)) node.hidden = true;
    }
    if (this.mentions(message) || this.answersMe(message)) node.classList.add('mention');
    node.dataset.author = message.author_id;
    node.dataset.platform = message.platform;
    if (message.person_id) node.dataset.person = message.person_id;
    if (message.link) {
      node.dataset.link = message.link;
      const info = (message.links || []).find((item) => item.url === message.link);
      const href = info?.verdict === 'allowed' ? info.url : info?.go;
      if (href) node.dataset.linkHref = href;
    }
    node.append(...[this.replyLine(message)].filter(Boolean));
    const author = this.authorName(message);
    const sent = new Date(message.sent_at_ms);
    node.append(...[
      Number.isFinite(message.sent_at_ms) ? el('time', { class: 'msg-time', dateTime: sent.toISOString(), text: clock.format(sent) }) : null,
      ...nameMarks(message),
      message.avatar ? el('img', { class: 'avatar', src: `/avatars/${message.avatar}`, alt: '', loading: 'lazy', width: 18, height: 18 }) : null,
      author, ': ', ...(message.sticker ? [this.stickerSlot(message.sticker)] : message.clip ? [clipCard(message.clip)] : this.richText(message.text, message.own_emotes, message.links || [])),
    ].filter(Boolean));
    if (message.preview) node.append(linkCard(message.preview, node.dataset.linkHref || null));
    if (message.pack) node.append(packCard(message.pack));
    node.addEventListener('click', (event) => { if (!event.target.closest('button, a, video')) this.toggleActions(node, message); });
    return node;
  }

  toggleActions(node, message) {
    const open = $('.msg-actions', node);
    this.list.querySelector('.msg-actions')?.remove();
    if (open || !this.viewer) return;
    const actions = el('div', { class: 'msg-actions' },
      el('button', { type: 'button', text: t('reply'), onclick: () => this.startReply(message) }));
    if (message.sticker && this.canSave) actions.append(el('button', { type: 'button', text: t('saveSticker'), onclick: () => this.saveSticker(message) }));
    if (message.sticker && this.stickerMarks?.get(message.sticker.hash)?.free_download) actions.append(downloadLink(message.sticker.hash, message.sticker.name));
    if (message.link) actions.append(el('button', { type: 'button', text: t('addToMedia'), onclick: () => this.saveLink(message) }));
    if (this.canModerate) actions.append(el('button', { type: 'button', text: t('userCard'), onclick: () => this.openCard(message) }));
    if (message.sticker?.pack && !message.sticker.banned && !this.hiddenPacks.has(message.sticker.pack)) {
      actions.append(el('button', { type: 'button', text: t('hidePackForMe'), onclick: () => this.setPackHidden(message.sticker.pack, true) }));
    }
    if (this.canModerate && message.sticker && !message.sticker.banned) {
      actions.append(el('button', { type: 'button', class: 'danger', text: t('banSticker'), onclick: () => this.banSticker(message, false) }));
      if (message.sticker.pack) actions.append(el('button', { type: 'button', class: 'danger', text: t('banStickerPack'), onclick: () => this.banSticker(message, true) }));
    }
    if (this.canModerate && this.spoken?.has(message.id)) actions.append(el('button', { type: 'button', text: t('ttsSkip'), onclick: () => this.moderate('/api/v1/mod/tts/skip', 'POST') }));
    if (this.canModerate) actions.append(el('button', { type: 'button', text: t('delete'), onclick: () => this.moderate(`/api/v1/mod/messages/${encodeURIComponent(message.id)}`, 'DELETE') }));
    const ownMessage = message.person_id === this.viewer.id;
    // The author deletes a kept clip here; a moderator's «Delete» takes the clip with the message.
    if (message.clip && ownMessage && !this.canModerate) actions.append(el('button', { type: 'button', class: 'danger', text: t('clipRemove'), onclick: () => confirm(t('clipRemoveAsk').replace('{title}', message.clip.title)) && this.moderate(`/api/v1/kept-clips/${message.clip.id}`, 'DELETE') }));
    if (this.canModerate && message.hidden) actions.append(el('button', { type: 'button', text: t('allowLanguage'), onclick: () => this.moderate('/api/v1/mod/language-allowlist', 'POST', { platform: message.platform, platform_user_id: message.author_id, display_name: message.author }) }));
    if (!ownMessage && !this.canModerate) actions.append(el('button', { type: 'button', text: t('complain'), onclick: () => this.complain(message) }));
    if (!ownMessage && !message.is_owner && !message.is_moderator && personKey(message)) {
      actions.append(el('button', { type: 'button', text: t('blockForMe'), onclick: () => this.blockForMe(message) }));
    }
    if (!ownMessage && this.can('manage_bot')) actions.append(el('button', { type: 'button', text: t('addFriend'), onclick: () => this.moderate('/api/v1/mod/channel-friends', 'POST', { platform: message.platform, platform_user_id: message.author_id, display_name: message.author }) }));
    if (!ownMessage && this.can('timeout')) actions.append(el('button', { type: 'button', text: t('timeout'), onclick: () => this.sanction(message, { kind: 'timeout', seconds: TIMEOUT_SECONDS }) }));
    if (!ownMessage && this.can('ban')) actions.append(el('button', { type: 'button', class: 'danger', text: t('ban'), onclick: () => confirm(`${t('banAsk')} ${message.author}?`) && this.sanction(message, { kind: 'ban' }) }));
    node.append(actions);
  }

  /** Blocking for oneself (В-772): the person's messages disappear from this viewer's chat only. */
  blockForMe(message) {
    if (!confirm(t('blockForMeAsk').replace('{name}', message.author))) return;
    blockPerson(personKey(message), message.author);
    this.applyBlocked(new Set(blockedPeople().map((item) => item.key)));
    this.showNotice(t('blockedForMe').replace('{name}', message.author));
  }

  /** Hides the messages of blocked people already on the page and shows those of unblocked ones. */
  applyBlocked(keys) {
    this.blocked = keys;
    this.list.querySelector('.msg-actions')?.remove();
    this.list.querySelectorAll('.msg[data-block-key]').forEach((node) => { node.hidden = keys.has(node.dataset.blockKey); });
  }

  /** «Поскаржитися» (В-772): the message or sticker goes to the moderators; it stays in chat until they decide. */
  async complain(message) {
    if (!confirm(t('complainAsk').replace('{name}', message.author))) return;
    try {
      await api(`/api/v1/chat/messages/${encodeURIComponent(message.id)}/complaint`, { method: 'POST' });
      this.showNotice(t('complainSent'));
    } catch (error) { this.showError(error.message); }
  }

  /** «Заборонити наліпку» or «Заборонити набір» (В-771): the reason is optional and goes to the journal. */
  banSticker(message, wholePack) {
    const reason = prompt(wholePack ? t('banStickerPackAsk') : t('banStickerAsk'), '');
    if (reason === null) return;
    this.moderate('/api/v1/mod/sticker-bans', 'POST', { message_id: message.id, whole_pack: wholePack, reason });
  }

  /** A sticker's place in a message: the picture, or the note when its pack is hidden for this viewer. */
  stickerSlot(sticker) {
    const slot = el('span', { class: 'sticker-slot' });
    slot.sticker = sticker;
    this.fillStickerSlot(slot);
    return slot;
  }

  fillStickerSlot(slot) {
    const { sticker } = slot;
    const hidden = !sticker.banned && sticker.pack && this.hiddenPacks.has(sticker.pack);
    slot.replaceChildren(hidden ? packHiddenMark(() => this.setPackHidden(sticker.pack, false))
      : stickerImage(sticker, this.stickerMarks?.get(sticker.hash)));
  }

  /** «Приховати набір для мене» and back (В-772): every sticker of the pack on the page changes at once. */
  setPackHidden(pack, hidden) {
    this.hiddenPacks = new Set(hidden ? hidePack(pack) : showPack(pack));
    this.list.querySelector('.msg-actions')?.remove();
    this.list.querySelectorAll('.sticker-slot').forEach((slot) => { if (slot.sticker?.pack === pack) this.fillStickerSlot(slot); });
  }

  /** Every picture of the banned stickers on the page becomes the note, history included. */
  hideStickers(hashes) {
    const banned = new Set(hashes || []);
    this.list.querySelectorAll('.sticker-slot').forEach((slot) => {
      if (slot.sticker && banned.has(slot.sticker.hash)) slot.sticker = { ...slot.sticker, banned: true };
    });
    for (const hash of hashes || []) {
      this.list.querySelectorAll('img.sticker').forEach((image) => {
        if (image.getAttribute('src') === `/avatars/${hash}`) image.replaceWith(stickerBannedMark());
      });
    }
  }

  async sanction(message, kind) {
    const target = message.person_id
      ? { type: 'person', id: message.person_id }
      : { type: 'account', platform: message.platform, platform_user_id: message.author_id, display_name: message.author };
    await this.moderate('/api/v1/mod/sanctions', 'POST', { target, ...kind, reason: t('moderatorDecision') });
  }

  async moderate(path, method, body) {
    try {
      const result = await api(path, { method, body });
      const failed = result?.results?.filter((item) => !item.ok) || [];
      this.showError(failed.map((item) => `${item.platform}: ${item.detail}`).join('; '));
    } catch (error) { this.showError(error.message); }
  }

  startReply(message) {
    this.replyTo = message;
    $('span', this.replyBox).textContent = `${t('replyingTo')} ${message.author}`;
    this.replyBox.hidden = false;
    this.input.focus();
  }

  clearReply() { this.replyTo = null; this.replyBox.hidden = true; }

  showError(text) {
    this.errorBox.classList.remove('good');
    this.errorBox.textContent = text || '';
    this.errorBox.hidden = !text;
    clearTimeout(this.errorTimer);
    if (text) this.errorTimer = setTimeout(() => this.showError(''), 7000);
  }

  /**
   * «!кліп» (В-126): a line in the list that only this viewer sees, which turns into the clip's
   * download link and the form to keep it on the site once the server has cut it.
   */
  async followClip({ id, seconds }) {
    const status = el('p', { class: 'clip-status', role: 'status', text: t('chatClipMaking').replace('{n}', String(seconds)) });
    const line = el('div', { class: 'msg chat-clip' }, status);
    this.list.append(line);
    this.settleDown();
    const { followClip } = await import('./clip-panel.js');
    try {
      await followClip(id, status);
    } catch (error) {
      status.textContent = error.message;
    }
    if (this.pinned) this.settleDown();
  }

  /** Good news above the message box, such as being let into the chat. */
  showNotice(text) {
    this.showError(text);
    this.errorBox.classList.add('good');
  }

  /** True while a signed-in viewer still has to agree to the channel's chat rules. */
  get rulesPending() {
    return Boolean(this.viewer && this.rules?.version && !this.rules.accepted);
  }

  /** True while a signed-in viewer may not write yet, whichever way the streamer chose. */
  get admissionPending() {
    if (!this.viewer) return false;
    const state = this.admission?.gate?.state;
    if ((this.admission?.mode || 'rules') === 'rules' && (!state || state === 'needed')) return this.rulesPending;
    return Boolean(state && state !== 'open');
  }

  /** The plain rules keep their card; the other ways and every refusal load their own window. */
  openAdmission() {
    const state = this.admission?.gate?.state;
    if ((this.admission?.mode || 'rules') === 'rules' && (!state || state === 'needed')) { this.showRules(true); return; }
    import('./chat-admission.js').then((module) => module.showAdmission(this)).catch((error) => this.showError(error.message));
  }

  /** A moderator decided about this viewer: learn the outcome and say it. */
  async admissionDecided() {
    try {
      const details = await api('/api/v1/chat/admission');
      this.admission = { mode: details.mode, gate: details.gate };
      if (this.rules) this.rules.accepted = details.gate.state === 'open';
      this.form.closest('.composer').querySelector('.admission-card')?.remove();
      if (details.gate.state === 'open') this.showNotice(t('admissionWelcome'));
      else if (details.gate.state === 'refused') this.showError(t('admissionRefused'));
      else if (details.gate.state === 'rejected') this.showError(t('admissionRejected'));
    } catch { /* the next try to write asks the server again */ }
  }

  /**
   * Shows the chat rules above the message box, as Twitch does before the first message.
   * With `agree` the card asks for «Погоджуюся»; otherwise it only shows them again.
   */
  showRules(agree = this.rulesPending) {
    const composer = this.form.closest('.composer');
    composer.querySelector('.rules-card')?.remove();
    if (!this.rules?.text) return;
    const error = el('p', { class: 'err', hidden: true });
    const close = () => card.remove();
    const accept = async () => {
      error.hidden = true;
      try {
        await api('/api/v1/me/rules', { method: 'POST', body: { version: this.rules.version } });
        this.rules.accepted = true;
        if (this.admission) this.admission.gate = { state: 'open' };
        close();
        this.input.focus();
      } catch (failure) { error.textContent = failure.message; error.hidden = false; }
    };
    const card = el('section', { class: 'rules-card', role: 'dialog', 'aria-label': t('rulesTitle') },
      el('h3', {}, icon('book-open-outline'), el('span', { text: t('rulesTitle') })),
      el('p', { class: 'rules-text', text: this.rules.text }),
      error,
      el('div', { class: 'row' }, agree
        ? el('button', { type: 'button', class: 'primary', text: t('rulesAccept'), onclick: accept })
        : el('button', { type: 'button', text: t('close'), onclick: close })));
    composer.append(card);
    card.querySelector('button')?.focus();
  }

  /** Sends a ready text, such as a command pressed in the points menu, and leaves what the viewer typed alone. */
  /** Says under the field when the link being written will stay plain text. */
  /** The chat commands this person may type, shown while the message starts with «/». */
  commandHint(text) {
    if (!text.startsWith('/') || text.includes(' ')) return '';
    const name = t('commandName');
    const all = [
      ['ban', `/ban ${name}`], ['timeout', `/timeout ${name} 10m`], ['lift_sanctions', `/unban ${name}`],
      ['manage_roles', `/mod ${name}`], ['manage_roles', `/vip ${name}`], ['ban', '/clear'], ['manage_bot', '/slow 30'], ['manage_stream', '/marker'],
    ];
    const offered = all.filter(([permission, usage]) => this.can(permission) && usage.startsWith(text.toLowerCase())).map(([, usage]) => usage);
    return offered.length ? t('commandHint').replace('{commands}', offered.join(' · ')) : '';
  }

  async checkLink() {
    const text = this.input.value;
    const hint = this.commandHint(text);
    if (hint) {
      this.linkHint.textContent = hint;
      this.linkHint.hidden = false;
      return;
    }
    if (!/https?:\/\//i.test(text)) {
      this.linkHint.hidden = true;
      return;
    }
    const { names, sites } = await loadSafeSites();
    const unsafe = sites.length && unsafeLinkHost(this.input.value, sites);
    this.linkHint.hidden = !unsafe;
    if (unsafe) this.linkHint.textContent = t('linkNotPicture').replace('{sites}', names);
  }

  sendText(text) {
    if (this.admissionPending) { this.openAdmission(); return false; }
    if (!this.connection?.send({ t: 'send', text })) { this.showError(t('connecting')); return false; }
    this.unsent.push({ text });
    return true;
  }

  submit(event) {
    event.preventDefault();
    const text = this.input.value.trim();
    if (!text) return;
    const tooLong = this.length.tooLong();
    if (tooLong) { this.showError(tooLong); return; }
    if (this.admissionPending) { this.openAdmission(); return; }
    // The text stays in the box, so nothing typed is lost while the chat reconnects.
    if (!this.connection?.send({ t: 'send', text, reply_to: this.replyTo?.id ?? null })) { this.showError(t('connecting')); return; }
    this.unsent.push({ text, reply: this.replyTo, typed: true });
    this.input.value = '';
    this.length.update();
    this.clearReply();
    this.input.focus();
  }
}

/** The chat column's markup; `settings` adds the gear that opens the appearance window. */
const svg = (name) => `<svg class="icon" aria-hidden="true"><use href="/assets/icons.svg#${name}"></use></svg>`;

export function chatMarkup({ settings = false } = {}) {
  const gear = settings ? `<button class="icon-button chat-settings" type="button" title="${t('chatSettings')}" aria-label="${t('chatSettings')}">${svg('cog-outline')}</button>` : '';
  return `<div class="chat-goals" hidden></div><div class="votes" hidden></div><div class="messages" role="log" aria-live="polite"></div>
    <button class="new-below" type="button" hidden></button>
    <div class="composer"><div class="chat-error" role="alert" hidden></div><p class="note link-hint" role="status" hidden></p><p class="note char-count" hidden></p>
    <div class="replying" hidden><span></span><button type="button"></button></div>
    <form autocomplete="off">
      <div class="composer-field"><input enterkeyhint="send" aria-label="Повідомлення"><button class="icon-button sticker-toggle" type="button" hidden>${svg('sticker-emoji')}</button><button class="icon-button emote-toggle" type="button" hidden>${svg('emoticon-happy-outline')}</button></div>
      <div class="composer-actions">${gear}<button class="icon-button rules-button" type="button" hidden title="${t('rulesTitle')}" aria-label="${t('rulesTitle')}">${svg('book-open-outline')}</button><button class="points-button" type="button" hidden>${svg('star-four-points-outline')}<span class="points-balance"></span></button><button class="queue-button" type="button" hidden title="${t('filterQueue')}" aria-label="${t('filterQueue')}">${svg('shield-alert-outline')}<span class="queue-count"></span></button><button class="queue-button admission-button" type="button" hidden title="${t('admissionQueue')}" aria-label="${t('admissionQueue')}">${svg('account-plus-outline')}<span class="queue-count"></span></button><button class="queue-button evasion-button" type="button" hidden title="${t('banEvasionQueue')}" aria-label="${t('banEvasionQueue')}">${svg('shield-account')}<span class="queue-count"></span></button><span class="spacer"></span><button class="primary" type="submit"></button></div>
    </form></div>`;
}
