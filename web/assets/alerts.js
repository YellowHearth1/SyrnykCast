// On-screen alerts for OBS: follows, subscriptions, gifts, raids, Super Chats, memberships and
// channel point rewards from Twitch, YouTube and this site, one at a time.
//
// How each kind looks and sounds is set in the creator's panel («Сповіщення») and read from
// /api/v1/alerts/settings; the options follow what streamers know from Streamlabs' Alert Box and
// Twitch alerts. Drawing is shared with the panel's preview (alert-render.js). The address may
// still narrow things down for one OBS source:
//   /alerts?kinds=follow,raid&position=bottom&scale=1.5&duration=6&sound=0&demo=1
import { t } from './i18n.js';
import { amountCount } from './alert-amount.js';
import {
  LEAVE_MS, SAMPLES, buildCard, buildFilmCard, filmWords, matchingVariant, placeAlerts, playSound, resolveStyle, screenEffect, showAlert, shows, throwParticles, values, withChoice,
} from './alert-render.js';
import { FILM_HOME, simplePlace, standAt } from './alert-place.js';
import { listen } from './overlay-socket.js';

const params = new URLSearchParams(location.search);
const number = (name, min, max) => {
  const value = Number(params.get(name));
  return params.has(name) && Number.isFinite(value) ? Math.min(max, Math.max(min, value)) : null;
};
const KINDS = ['follow', 'subscription', 'resub', 'gift', 'raid', 'support', 'membership', 'milestone', 'redemption', 'clip'];
// «subscription» in the address also means renewed subscriptions, as it did before they were separate.
const chosen = (params.get('kinds') || '').split(',').flatMap((kind) => (kind === 'subscription' ? ['subscription', 'resub'] : [kind])).filter((kind) => KINDS.includes(kind));
const override = {
  kinds: new Set(chosen.length ? chosen : KINDS),
  position: ['top', 'center', 'bottom'].includes(params.get('position')) ? params.get('position') : null,
  scale: number('scale', 0.5, 3),
  duration: number('duration', 2, 60),
  mute: params.get('sound') === '0',
  demo: params.get('demo') === '1',
};
/** More waiting alerts than this are dropped, so a wave of follows cannot block the screen for an hour. */
const MAX_WAITING = 30;

const place = document.getElementById('alerts');
const effects = document.getElementById('alert-effects');
/** This page is the scene with the other parts beside the alerts (scene.js, В-705). */
const onScene = Boolean(document.getElementById('scene'));
const waiting = [];
let config = null;
let showing = false;
/** The alert on screen now, to move it when the settings change. */
let current = null;

async function next() {
  const alert = waiting.shift();
  if (!alert) { showing = false; return; }
  showing = true;
  const style = withChoice(resolveStyle(config, alert.kind, alert.variant), alert.choice);
  const node = await buildCard(config, style, alert);
  current = showAlert(place, node, config, alert.kind, override);
  const seconds = override.duration ?? style.duration;
  if (!override.mute) playSound(style.sound, style.volume);
  // Not tied to animation frames: a hidden OBS source would hold them back and throw them late.
  throwParticles(effects, style, node);
  screenEffect(effects, place, style, seconds);
  setTimeout(() => {
    node.classList.add('leaving');
    setTimeout(() => {
      node.remove();
      current?.stop();
      current = null;
      setTimeout(next, config.gap * 100);
    }, LEAVE_MS);
  }, seconds * 1000);
}

/** Puts an alert in line unless its kind is off, from another platform, or below the threshold. */
function enqueue(alert, forced = false) {
  const style = config?.kinds[alert.kind];
  if (!style || !override.kinds.has(alert.kind)) return;
  if (!forced && !shows(style, alert.platform, alert.count)) return;
  if (waiting.length >= MAX_WAITING) return;
  alert.variant ??= matchingVariant(style, alert.platform, alert.count);
  waiting.push(alert);
  if (!showing) next();
}

/** Which alert a chat event is, if any. */
function fromEvent(event) {
  if (event.t === 'message' && event.message.clip && !event.message.hidden) {
    // A clip shown in the site's chat (В-121); its title is the viewer's text.
    const { author, platform, clip } = event.message;
    enqueue({ kind: 'clip', platform, count: 0, values: values({ name: author, platform, message: clip.title }) });
  } else if (event.t === 'message' && event.message.notice && !event.message.hidden) {
    const { notice, platform, author, text } = event.message;
    // Streamers who keep Donatello's own widget turn these off, so a donation is not shown twice.
    // Donation alerts belong to Donatello's own widget unless the streamer chose ours.
    if (notice.detail === 'Donatello' && config?.donatello !== true) return;
    const kinds = { follow: 'follow', gift: 'gift', raid: 'raid', support: 'support', membership: 'membership', milestone: 'milestone' };
    const kind = notice.kind === 'subscription' ? (notice.count > 1 ? 'resub' : 'subscription') : kinds[notice.kind];
    if (!kind) return;
    // A support notice has no count: its variations go by the whole amount (В-278).
    const count = kind === 'support' ? amountCount(notice.amount) : notice.count || 0;
    enqueue({ kind, platform, count, choice: notice.choice, values: values({ name: author, count, amount: notice.amount, level: notice.level, platform, message: text }) });
  } else if (event.t === 'redemption') {
    const { redemption } = event;
    enqueue({ kind: 'redemption', platform: 'syrnykcast', count: 0, values: values({ name: redemption.display_name, reward: redemption.reward_title, platform: 'syrnykcast', message: redemption.input }) });
  } else if (event.t === 'alert_test') {
    const sample = SAMPLES[event.kind];
    if (!sample || !config) return;
    // A test of a variation shows that variation with a number that fits it.
    const variant = Number.isInteger(event.variant) ? config.kinds[event.kind]?.variants?.[event.variant] : null;
    const platform = variant?.platform || sample.platform;
    const count = Math.max(sample.count || 0, variant?.min_count || 0);
    enqueue({ kind: event.kind, platform, count, variant, values: values({ ...sample, platform, count }) }, true);
  } else if (event.t === 'alerts_changed') {
    loadConfig();
  } else if (event.t === 'cinema_changed') {
    showFilm();
  }
}

/** How long the «Зараз дивимось» card stays on screen. */
const FILM_MS = 9000;
/** The film on now as last seen, so only a new one is shown; `undefined` until the first look. */
let filmOnNow;

/**
 * «Зараз дивимось» with the poster when the streamer puts a film on in the «Кінозал»
 * (В-417). `?film=0` in the address turns it off.
 */
async function showFilm() {
  if (params.get('film') === '0') return;
  const board = await fetch('/api/v1/cinema', { cache: 'no-store' }).then((response) => response.json()).catch(() => null);
  if (!board) return;
  const now = board.now || null;
  // The first look only remembers what is on, so a page opened mid-film does not announce it.
  const first = filmOnNow === undefined;
  const same = !first && (now?.id ?? null) === (filmOnNow?.id ?? null);
  filmOnNow = now;
  if (first || same || !now) return;
  const card = buildFilmCard(now, filmWords(t));
  let remove = () => card.remove();
  if (config?.film_place) {
    // Where the constructor put it (В-705): a layer over the whole source, with the card on it.
    const layer = document.createElement('div');
    layer.className = 'film-place';
    const standing = standAt(layer, card, config.film_place);
    layer.append(standing.box);
    document.body.append(layer);
    standing.settle();
    remove = () => { standing.stop(); layer.remove(); };
  } else {
    document.body.append(card);
  }
  setTimeout(() => card.classList.add('leaving'), FILM_MS);
  setTimeout(remove, FILM_MS + 800);
}

/** The streamer's own CSS, as a style sheet of this site; reloaded when the settings change. */
function reloadCustomCss() {
  const link = document.getElementById('alert-custom-css');
  if (link) link.href = `/api/v1/alerts/custom.css?v=${Date.now()}`;
}

async function loadConfig() {
  try {
    const response = await fetch('/api/v1/alerts/settings', { cache: 'no-store' });
    if (!response.ok) return;
    config = await response.json();
  } catch { return; }
  if (onScene) {
    // On the scene everything grows and shrinks with the source, so the simple places do too.
    config.place ||= simplePlace(config);
    config.film_place ||= FILM_HOME;
  }
  if (current) current.follow(config);
  else placeAlerts(place, config, override);
  reloadCustomCss();
}

function demo() {
  const banner = document.createElement('div');
  banner.className = 'alerts-demo-note';
  banner.textContent = t('alertsDemo');
  document.body.append(banner);
  let index = 0;
  const show = () => {
    const kind = KINDS[index % KINDS.length];
    index += 1;
    fromEvent({ t: 'alert_test', kind });
  };
  show();
  setInterval(show, 7000);
}

await loadConfig();
// A donation that came while OBS had no connection is still announced.
listen('alerts', fromEvent, () => { loadConfig(); showFilm(); }, (messages) => messages.forEach((message) => fromEvent({ t: 'message', message })));
if (override.demo) demo();
