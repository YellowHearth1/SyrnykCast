// The chat on the stream screen for OBS: messages from this site, Twitch and YouTube in one column.
//
// How it looks is set in the creator's panel («Чат на екрані») and read from
// /api/v1/chat-overlay/settings; the messages come from the same socket as the site's chat, so
// messages the filter hid never arrive and deleted ones disappear here too. One OBS source may
// still narrow things down in its address:
//   /chat-overlay?platforms=twitch,youtube&demo=1
import { fitCapHeight, watchCapHeights } from './cap-height.js';
import { api } from './common.js';
import { channelEmotes } from './chat.js';
import { listen } from './overlay-socket.js';
import { LEAVE_MS, applyOverlay, messageNode, redemptionNode, sampleMessage, shows, usesLightNames } from './chat-overlay-render.js';

const params = new URLSearchParams(location.search);
const onlyPlatforms = (params.get('platforms') || '').split(',').filter((name) => ['syrnykcast', 'twitch', 'youtube'].includes(name));
const demo = params.get('demo') === '1';
/** A new sample every few seconds on the demo page, so the column fills up and moves. */
const DEMO_EVERY_MS = 2200;

const root = document.getElementById('chat-overlay');
watchCapHeights();
const botName = document.body.dataset.botName || 'Bot';
let settings = null;
let emotes = new Map();
let light = false;
let samples = 0;
const timers = new Map();

async function loadSettings() {
  settings = await api('/api/v1/chat-overlay/settings');
  if (onlyPlatforms.length) settings.platforms = settings.platforms.filter((platform) => onlyPlatforms.includes(platform));
  await applyOverlay(root, settings);
  light = usesLightNames(settings);
  // The streamer's own CSS may have changed with the settings.
  const css = document.getElementById('chat-overlay-custom-css');
  css.href = `/api/v1/chat-overlay/custom.css?v=${Date.now()}`;
}

async function loadEmotes() {
  const answer = await api('/api/v1/emotes').catch(() => ({ emotes: [] }));
  // Kept for subscribers (В-745): only the channel emoji a message carries are drawn.
  emotes = channelEmotes(new Map(answer.emotes.map((emote) => [emote.name, emote])), answer.kept_for_subscribers);
}

function remove(node) {
  clearTimeout(timers.get(node));
  timers.delete(node);
  node.classList.add('co-leaving');
  setTimeout(() => node.remove(), LEAVE_MS);
}

/** When the last messages came, the newest last. */
const arrivals = [];
/**
 * So many messages within a second come in without their entrance: it could not be followed anyway,
 * and entrances one over another redraw the page in every frame, which OBS needs for the stream.
 */
const QUICK = 5;

function inHurry() {
  const now = performance.now();
  arrivals.push(now);
  if (arrivals.length > QUICK) arrivals.shift();
  return arrivals.length === QUICK && now - arrivals[0] < 1000;
}

/** Puts a message in the column, drops the oldest beyond the limit and sets its fading. */
function place(node) {
  if (!inHurry()) {
    node.classList.add('co-new');
    node.addEventListener('animationend', () => node.classList.remove('co-new'), { once: true });
  }
  if (settings.newest === 'top') root.prepend(node); else root.append(node);
  // Each platform may have its own font, so each message is measured (cached per font).
  fitCapHeight(node);
  const live = [...root.children].filter((child) => !child.classList.contains('co-leaving'));
  const extra = live.length - settings.max_messages;
  const oldest = settings.newest === 'top' ? live.slice(-extra) : live.slice(0, extra);
  if (extra > 0) for (const old of oldest) { clearTimeout(timers.get(old)); timers.delete(old); old.remove(); }
  if (settings.hide_after > 0) timers.set(node, setTimeout(() => remove(node), settings.hide_after * 1000));
}

/** Messages waiting for the next frame: a flood is drawn at once, not one layout per message (В-710). */
const queue = [];
let drawing = 0;
let fallback = 0;
/** A hidden page gets no frames (OBS hides sources out of the scene), so a timer draws them too. */
const FLUSH_FALLBACK_MS = 250;

function addMessage(message) {
  if (!settings || !shows(settings, message)) return;
  queue.push(message);
  // Only what fits on screen is drawn; older messages would leave at once.
  if (queue.length > settings.max_messages) queue.splice(0, queue.length - settings.max_messages);
  if (!drawing) {
    drawing = requestAnimationFrame(flush);
    fallback = setTimeout(flush, FLUSH_FALLBACK_MS);
  }
}

function flush() {
  cancelAnimationFrame(drawing);
  clearTimeout(fallback);
  drawing = 0;
  for (const message of queue.splice(0)) {
    document.getElementById(`co-${message.id}`)?.remove();
    place(messageNode(message, settings, emotes, light));
  }
}

function addSamples() {
  for (let index = 0; index < 5; index += 1) addMessage(sampleMessage(samples++, botName));
}

/** Messages already on screen are drawn again with new settings. */
function redrawSamples() {
  if (demo) { root.replaceChildren(); addSamples(); }
}

function handle(event) {
  if (event.t !== 'message') flush();
  if (event.t === 'message') addMessage(event.message);
  else if (event.t === 'deleted') document.getElementById(`co-${event.id}`)?.remove();
  else if (event.t === 'user_cleared') {
    if (event.person_id) root.querySelectorAll(`.co-msg[data-person="${CSS.escape(event.person_id)}"]`).forEach((node) => node.remove());
    if (event.author_id) root.querySelectorAll(`.co-msg[data-author="${CSS.escape(event.author_id)}"]`).forEach((node) => node.remove());
  } else if (event.t === 'platform_cleared') root.querySelectorAll(`.co-msg[data-platform="${CSS.escape(event.platform)}"]`).forEach((node) => node.remove());
  else if (event.t === 'redemption' && settings?.show_redemptions) place(redemptionNode(event.redemption, settings));
  else if (event.t === 'chat_overlay_changed') loadSettings().then(redrawSamples).catch(() => {});
  else if (event.t === 'chat_overlay_test') addSamples();
}

await Promise.all([loadSettings(), loadEmotes()]);
listen('chat', handle, () => { root.dataset.ready = 'true'; }, (messages, history) => {
  // Deleted while nobody listened: what a moderator took away must not stay on the stream.
  const kept = new Set(history.map((message) => `co-${message.id}`));
  if (!demo) root.querySelectorAll('.co-msg[id]:not(.co-redemption)').forEach((node) => { if (!kept.has(node.id)) node.remove(); });
  messages.forEach(addMessage);
});
if (demo) {
  addSamples();
  setInterval(() => addMessage(sampleMessage(samples++, botName)), DEMO_EVERY_MS);
}
