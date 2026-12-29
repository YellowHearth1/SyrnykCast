// Viewer page: player, stream information, chat and sign-in.
import { api, apiRecent, el, $, trackViewport, registerServiceWorker, addLookButton, openLook, icon, setIcon } from './common.js';
import { t, count, language, money } from './i18n.js';
import { Chat, chatMarkup, loadSubscriptionOffer } from './chat.js';
import { Player } from './player.js';
import { chosenAmong } from './quality-steps.js';
import { setupBackgroundPlay, setMediaInfo } from './background-play.js';
import { guardRegion } from './region-gate.js';
import { outsideHref } from './trusted-domains.js';
import { parsePanelText } from './panel-text.js';

// A browser set to the muscovite language is refused first (В-648).
guardRegion();

trackViewport();
registerServiceWorker();

const video = $('#video');
const player = new Player({ video, message: $('#player-message'), latency: $('#latency'), quality: $('#quality'), frame: $('#player'), onFallback: () => fallBack(), onDirect: () => rewind?.endFallback() });
// Economy mode (В-486) changes the automatic quality at once.
document.addEventListener('syrnyk-look-change', () => player.fitScreen());

const look = window.syrnykLook;

/** Remembers a layout switch together with the viewer's other appearance choices. */
function toggleLayout(key) {
  if (!look) { document.documentElement.classList.toggle(key === 'theatre' ? 'theatre' : 'chat-collapsed'); return; }
  const prefs = look.read();
  prefs[key] = !prefs[key];
  look.save(prefs);
  look.apply(prefs);
}

/** Theatre mode, a collapsible chat and the Share button. */
function setupLayoutControls() {
  const theatre = $('#theatre');
  theatre.title = t('theatre');
  theatre.setAttribute('aria-label', t('theatre'));
  theatre.addEventListener('click', () => toggleLayout('theatre'));
  document.addEventListener('keydown', (event) => {
    if (event.altKey && event.code === 'KeyT') { event.preventDefault(); toggleLayout('theatre'); }
    const inTheatre = document.documentElement.classList.contains('theatre');
    if (event.key === 'Escape' && inTheatre && !document.querySelector('dialog[open]')) toggleLayout('theatre');
  });
  $('#chat-title').textContent = t('chatTitle');
  for (const [id, label] of [['#chat-collapse', 'collapseChat'], ['#chat-expand', 'expandChat']]) {
    const button = $(id);
    button.title = t(label);
    button.setAttribute('aria-label', t(label));
    button.addEventListener('click', () => toggleLayout('chatCollapsed'));
  }
  // Arrows point the way the chat folds, whichever side it is on.
  const placeChat = () => {
    const left = document.documentElement.dataset.chat === 'left';
    setIcon($('#chat-collapse'), left ? 'arrow-collapse-left' : 'arrow-collapse-right');
    setIcon($('#chat-expand'), left ? 'arrow-collapse-right' : 'arrow-collapse-left');
  };
  placeChat();
  document.addEventListener('syrnyk-look-change', placeChat);
  const share = $('#share');
  const shareLabel = $('#share-label');
  shareLabel.textContent = t('share');
  share.setAttribute('aria-label', t('share'));
  share.addEventListener('click', async () => {
    const data = { title: document.title, url: location.origin + '/' };
    try {
      if (navigator.share) await navigator.share(data);
      else { await navigator.clipboard.writeText(data.url); shareLabel.textContent = t('linkCopied'); setTimeout(() => { shareLabel.textContent = t('share'); }, 2500); }
    } catch { /* The viewer closed the share sheet. */ }
  });
}

let liveSince = null;
const pad = (value) => String(value).padStart(2, '0');

/** Shows how long the stream has been running, like the uptime on Twitch. */
function showUptime() {
  // A hidden tab draws nothing; `visibilitychange` brings the clock up to date.
  if (document.hidden) return;
  const node = $('#uptime');
  const stat = $('#uptime-stat');
  if (stat.hidden !== !liveSince) stat.hidden = !liveSince;
  const title = t('uptime');
  if (stat.title !== title) stat.title = title;
  if (!liveSince) return;
  const seconds = Math.max(0, Math.floor((Date.now() - liveSince) / 1000));
  node.textContent = `${Math.floor(seconds / 3600)}:${pad(Math.floor(seconds / 60) % 60)}:${pad(seconds % 60)}`;
}

const VOLUME_KEY = 'syrnyk-volume';
/** Controls stay visible this long after the last touch or mouse movement. */
const CONTROLS_IDLE_MS = 2800;

function savedVolume() {
  try { const value = Number(localStorage.getItem(VOLUME_KEY)); return Number.isFinite(value) && value > 0 && value <= 1 ? value : 0.7; } catch { return 0.7; }
}

/**
 * Sound, quality and full screen. Browsers start a page muted, so the first press of the sound
 * button or the slider brings back the volume the viewer had last time.
 */
function setupControls() {
  const sound = $('#sound');
  const slider = $('#volume');
  const frame = $('#player');
  const show = () => {
    const level = video.muted ? 0 : video.volume;
    slider.value = String(Math.round(level * 100));
    setIcon(sound, level === 0 ? 'volume-off' : level < 0.34 ? 'volume-low' : level < 0.67 ? 'volume-medium' : 'volume-high');
    const label = video.muted ? t('unmute') : t('mute');
    sound.setAttribute('aria-label', label);
    sound.title = label;
  };
  video.volume = savedVolume();
  show();
  sound.addEventListener('click', () => { video.muted = !video.muted; if (!video.muted && video.volume === 0) video.volume = 0.7; video.play().catch(() => {}); show(); });
  slider.addEventListener('input', () => {
    const level = Number(slider.value) / 100;
    video.volume = level;
    video.muted = level === 0;
    try { if (level > 0) localStorage.setItem(VOLUME_KEY, String(level)); } catch { /* remembering is only a convenience */ }
    video.play().catch(() => {});
    show();
  });
  video.addEventListener('volumechange', show);
  $('#quality').append(...['auto', 'high', 'medium', 'low', 'audio'].map((value) => el('option', { value, text: t(value === 'audio' ? 'audioOnly' : value) })));
  $('#quality').addEventListener('change', (event) => { wishedQuality = event.target.value; });
  $('#quality').addEventListener('auto-changed', () => { if (lastStatus) showQualities(lastStatus); });
  $('#cover-audio-label').textContent = t('audioOnly');
  const fullscreen = $('#fullscreen');
  fullscreen.title = t('fullscreen');
  fullscreen.addEventListener('click', () => {
    if (document.fullscreenElement) document.exitFullscreen();
    else if (frame.requestFullscreen) frame.requestFullscreen();
    else video.webkitEnterFullscreen?.();
  });
  document.addEventListener('fullscreenchange', () => setIcon(fullscreen, document.fullscreenElement ? 'fullscreen-exit' : 'fullscreen'));
  setupBackgroundPlay({ video, player, button: $('#pip') });
  // On touch screens there is no hover: a tap shows the controls for a moment.
  let idle = null;
  const wake = () => { frame.classList.add('show-controls'); clearTimeout(idle); idle = setTimeout(() => frame.classList.remove('show-controls'), CONTROLS_IDLE_MS); };
  frame.addEventListener('pointerdown', wake);
  frame.addEventListener('pointermove', wake, { passive: true });
}

let currentGame = null;

/** The strip under the player. A warning about the game stays visible at all times. */
function showGame(status) {
  currentGame = status;
  const game = $('#game');
  const badge = status.game_card;
  const alert = badge?.alert;
  const serious = alert === 'hostile' || alert === 'not_recommended';
  game.hidden = !status.game;
  game.disabled = !badge && !status.game_url;
  if (badge) game.dataset.source = badge.source; else delete game.dataset.source;
  if (alert) game.dataset.alert = alert; else delete game.dataset.alert;
  game.replaceChildren(icon(alert ? 'alert-outline' : 'gamepad-variant-outline'), el('small', { text: t('gameNow') }), el('span', { text: status.game }),
    badge?.status ? el('em', { text: badge.status }) : '', game.disabled ? '' : el('b', { text: t(serious ? 'gameWhy' : 'aboutGame') }));
}

function setupGameStrip() {
  $('#game').addEventListener('click', () => {
    const badge = currentGame?.game_card;
    if (badge) import('./game-card.js').then((module) => module.openGameCard($('#game-card'), badge.updated_at_ms)).catch(() => {});
    else if (currentGame?.game_url) window.open(currentGame.game_url, '_blank', 'noopener,noreferrer');
  });
}

let lastStatus = null;
/** What the viewer chose in the menu, also while the broadcast does not have it. */
let wishedQuality = 'auto';

/** H.264 profiles from the lightest; a decoder of one plays the lighter ones too. */
const H264_PROFILES = ['baseline', 'main', 'extended', 'high'];
const PROFILE_IDS = { 42: 'baseline', '4d': 'main', 58: 'extended', 64: 'high' };

/** Codecs this browser receives over WebRTC, and the strongest H.264 profile it takes. */
const receivable = (() => {
  const codecs = globalThis.RTCRtpReceiver?.getCapabilities?.('video')?.codecs || [];
  const names = new Set();
  let profile = -1;
  for (const codec of codecs) {
    const name = codec.mimeType.split('/')[1]?.toLowerCase();
    names.add(name);
    const id = /profile-level-id=([0-9a-f]{2})/i.exec(codec.sdpFmtpLine || '')?.[1]?.toLowerCase();
    if (name === 'h264' && PROFILE_IDS[id]) profile = Math.max(profile, H264_PROFILES.indexOf(PROFILE_IDS[id]));
  }
  return { names, profile };
})();

/** Whether this browser plays a quality: its codec and, for H.264, its profile. Unknown means yes. */
function playable(layer) {
  if (!layer.codec || !receivable.names.size) return true;
  if (!receivable.names.has(layer.codec)) return false;
  if (layer.codec !== 'h264' || !layer.profile || receivable.profile < 0) return true;
  return H264_PROFILES.indexOf(layer.profile) <= receivable.profile;
}

/** «AV1», «HEVC», «H.264 High». */
function codecLabel(layer) {
  const names = { h264: 'H.264', h265: 'HEVC', h266: 'VVC', vp8: 'VP8', vp9: 'VP9', av1: 'AV1' };
  const name = names[layer?.codec] || layer?.codec || '?';
  return layer?.profile && layer.profile !== 'baseline' ? `${name} ${layer.profile[0].toUpperCase()}${layer.profile.slice(1)}` : name;
}

/**
 * The quality menu (requirements В-487 and В-490). When the broadcast
 * tells its picture heights, every quality is its own choice with numbers: «Авто · 720p»,
 * «1080p · 10 Мбіт/с», «144p · 180 кбіт/с», «Лише звук · 104 кбіт/с». Otherwise the plain names
 * «Висока», «Середня», «Низька» with numbers, each picking the layer the relay gives for it
 * (`layer_for` in `relay.rs`).
 */
function showQualities(status) {
  lastStatus = status;
  const select = $('#quality');
  const offered = status.live ? status.layers || [] : [];
  // Only what this browser plays (В-498…В-500): the relay sends nothing else either.
  const layers = offered.filter(playable);
  const unplayable = offered.find((layer) => !playable(layer));
  player.setUnplayable(offered.length && !layers.length
    ? { codec: codecLabel(unplayable), lacking: unplayable.codec === 'h264' && !receivable.names.has('h264') } : null);
  const sized = layers.length > 0 && layers.every((layer) => layer.height > 0);
  const decimal = new Intl.NumberFormat(document.documentElement.lang, { maximumFractionDigits: 1 });
  const rate = (kbps) => (kbps >= 1000 ? `${decimal.format(kbps / 1000)} ${t('mbps')}` : `${kbps} ${t('kbps')}`);
  // «1080p60», «2160p144»: the frame rate is named from 45 up (В-493, В-494); a measured
  // 30 sometimes reads 33, which would look like a rate of its own.
  const picture = (layer) => `${layer.height}p${layer.fps >= 45 ? layer.fps : ''}`;
  const last = layers.length - 1;
  const named = { high: layers[0], medium: layers[Math.ceil(last / 2)], low: layers[last] };
  // When the browser plays none of the qualities, only the sound is left to choose.
  const choices = offered.length && !layers.length ? [['auto'], ['audio']] : sized
    ? [['auto'], ...layers.map((layer) => [`h:${layer.height}`, layer]), ['audio']]
    : [['auto'], ['high', named.high], ['medium', named.medium], ['low', named.low], ['audio']];
  const values = choices.map(([value]) => value);
  if (values.join() !== [...select.options].map((option) => option.value).join()) {
    const chosen = select.value;
    select.replaceChildren(...values.map((value) => el('option', { value })));
    select.value = chosenAmong(values, wishedQuality);
    if (select.value !== chosen) player.chooseQuality(select.value);
  }
  // After the broadcast ends the player keeps the last heights: nothing is left to switch.
  if (status.live) player.setLayers(sized ? layers.map((layer) => layer.height) : []);
  choices.forEach(([value, layer], index) => {
    const parts = [];
    if (value === 'auto') {
      parts.push(t('auto'));
      if (player.autoHeight()) parts.push(`${player.autoHeight()}p`);
    } else if (value === 'audio') {
      parts.push(t('audioOnly'));
      if (status.live && status.audio_kbps) parts.push(rate(status.audio_kbps));
    } else {
      parts.push(sized ? picture(layer) : t(value));
      if (!sized && layer?.height) parts.push(picture(layer));
      if (layer?.kbps) parts.push(rate(layer.kbps));
    }
    select.options[index].textContent = parts.join(' · ');
  });
}

function showStatus(status) {
  const live = $('#live');
  live.textContent = status.live ? t('live') : t(status.returning ? 'reconnecting' : 'offline');
  live.classList.toggle('on', status.live);
  $('.channel-avatar-wrap').classList.toggle('is-live', status.live);
  const viewers = count(status.viewers, 'viewers');
  $('#viewers').textContent = viewers;
  $('#viewers-stat').hidden = !status.live;
  $('#live-pill').textContent = t('live');
  $('#live-pill').hidden = !status.live;
  $('#viewer-pill-count').textContent = String(status.viewers);
  $('#viewer-pill').hidden = !status.live;
  $('#viewer-pill').title = viewers;
  liveSince = status.live ? status.live_since_ms : null;
  showUptime();
  // A finished broadcast closes the player first: the quality menu changes next, and its choice
  // must not go to a connection that is being closed.
  if (!status.live) player.setLive(false, status.returning);
  $('#title').textContent = status.title;
  setMediaInfo({ title: status.title, channel: $('.cover-name').textContent, artwork: channelData?.avatar ? `/avatars/${channelData.avatar}` : '' });
  showQualities(status);
  showGame(status);
  const next = $('#next-stream');
  next.hidden = status.live || status.returning || !next.dataset.ready;
  if (status.live) player.setLive(true);
  showRewind(status.live);
}

/**
 * Going back in the broadcast (requirement В-733). Its code loads with the first live broadcast
 * seen, so a visitor of an offline channel downloads nothing for it.
 */
let rewind = null;
let rewindLoading = null;
function showRewind(live) {
  if (rewind) { rewind.setLive(live); return; }
  if (!live || rewindLoading) return;
  rewindLoading = import('./rewind.js').then(({ Rewind }) => {
    rewind = new Rewind({ frame: $('#player'), liveVideo: video, player });
    rewind.setLive(live);
    return rewind;
  }).catch(() => { rewindLoading = null; });
}

/** WebRTC does not reach the site: the picture comes the backup way, through rewind's pieces. */
function fallBack() {
  showRewind(true);
  (rewind ? Promise.resolve(rewind) : rewindLoading)?.then((loaded) => {
    if (loaded) loaded.useFallback();
    else player.fallbackUnavailable();
  });
}

/** Sign-in and account dialogs live in their own file, loaded on the first click. */
const accountDialogs = () => import('./account-dialog.js').then((module) => { module.setProviders(providers, ownerLoginHere); return module; });
let providers = [];
let ownerLoginHere = false;

/** «Стежити» next to «Поділитися»: the first follow of a person is announced on stream. */
async function setupFollow(viewer) {
  const button = $('#follow');
  const label = $('#follow-label');
  const counter = $('#follow-count');
  const draw = (state) => {
    button.hidden = false;
    button.setAttribute('aria-pressed', String(state.following));
    label.textContent = state.following ? t('following') : t('follow');
    setIcon(button, state.following ? 'heart' : 'heart-outline');
    counter.hidden = state.followers < 1;
    counter.textContent = `${t('followers')}: ${new Intl.NumberFormat(document.documentElement.lang).format(state.followers)}`;
  };
  let state = await api('/api/v1/follow').catch(() => null);
  if (!state) return;
  draw(state);
  // The bell for notifications about the next stream; it shows only to followers (В-422).
  let bell = null;
  if (viewer) {
    import('./live-notify.js').then((module) => module.createBell($('#notify'), $('#notify-label')))
      .then((created) => { bell = created; bell?.update(state.following); }).catch(() => {});
  }
  button.title = viewer ? '' : t('followSignIn');
  button.addEventListener('click', async () => {
    if (!viewer) { accountDialogs().then((module) => module.openLogin()); return; }
    button.disabled = true;
    try {
      state = await api('/api/v1/follow', { method: 'POST', body: { follow: !state.following } });
      draw(state);
      bell?.update(state.following);
    } catch { /* The button keeps its old state; nothing changed on the server. */ }
    button.disabled = false;
  });
}

/**
 * «Підписатися ₴»: shows the tiers and how to pay with the personal code. The button follows the
 * free-site switch without a reload (В-588).
 */
async function setupSubscribe(viewer) {
  const button = $('#subscribe');
  const note = el('span', { class: 'note subscribe-note', role: 'status', hidden: true });
  button.after(note);
  let offer = null;
  // The first read is the one the chat makes for the badges anyway; later ones ask again.
  let first = true;
  const refresh = async () => {
    offer = first ? await loadSubscriptionOffer() : await api('/api/v1/subscriptions').catch(() => null);
    first = false;
    button.hidden = !offer?.enabled;
    if (!offer?.enabled) return;
    note.hidden = true;
    $('#subscribe-label').textContent = t('subscribe');
    $('#subscribe-mark').replaceChildren(icon(offer.currency.icon));
  };
  button.addEventListener('click', async () => {
    if (!viewer) { accountDialogs().then((module) => module.openLogin()); return; }
    // The site may have become free after this page was opened: ask again before offering a price.
    await refresh();
    if (!offer?.enabled) {
      note.textContent = offer?.free_site ? t('freeSiteNow') : '';
      note.hidden = !offer?.free_site;
      return;
    }
    const mine = await api('/api/v1/me/subscription').catch(() => null);
    import('./subscribe-dialog.js').then((module) => module.openSubscribe(offer, mine)).catch(() => {});
  });
  document.addEventListener('free-site-changed', refresh);
  await refresh();
}

/**
 * The poll and the prediction over the video too (В-635…В-637), seen only when the chat is not:
 * the chat hidden on a computer, or the video on the whole screen. The same cards as above the
 * chat, so a vote or a bet works the same in both places, and «Пізніше» folds both.
 */
function watchVotesOverVideo(viewer, chat) {
  const box = el('div', { class: 'votes player-votes', hidden: true });
  $('#player').append(box);
  const overVideo = { votesBox: box, viewer, votesOverVideo: true, loadPoints: () => chat.loadPoints?.() };
  // Like the box above the chat, the cards' code loads only while a poll or a prediction runs (В-706).
  const draw = async () => {
    const data = await api('/api/v1/votes').catch(() => null);
    if ((!data?.poll && !data?.prediction) || data.place?.over_video === false) { box.replaceChildren(); box.hidden = true; return; }
    import('./votes-panel.js').then((module) => module.showVotes(overVideo, data)).catch(() => {});
  };
  document.addEventListener('syrnyk-votes-folded', () => { draw(); chat.loadVotes?.(); });
  chat.onVotesChanged = draw;
  draw();
}

/** «Замовити відео»: YouTube video and music requests, when the streamer opened them. */
async function setupRequests(viewer) {
  const open = await api('/api/v1/requests').catch(() => null);
  if (!open?.enabled) return;
  const button = $('#request');
  $('#request-label').textContent = t('requestButton');
  button.hidden = false;
  button.addEventListener('click', async () => {
    if (!viewer) { accountDialogs().then((module) => module.openLogin()); return; }
    const mine = await api('/api/v1/me/requests').catch(() => null);
    if (mine) import('./request-dialog.js').then((module) => module.openRequests(mine)).catch(() => {});
  });
}

/** «Кінозал»: the button that finds and orders films, and the card under the stream. */
// The button and the card under the stream read «Кінозал» once while the page opens.
let cinemaRead = null;
const cinemaOnOpen = () => (cinemaRead ??= api('/api/v1/cinema').catch(() => null));

async function setupCinema(viewer) {
  const board = await cinemaOnOpen();
  if (!board?.enabled) return;
  const { openCinema } = await import('./cinema-dialog.js');
  const button = $('#cinema');
  $('#cinema-label').textContent = t('cinemaButton');
  button.hidden = false;
  button.addEventListener('click', async () => {
    if (!viewer) { accountDialogs().then((module) => module.openLogin()); return; }
    openCinema(await api('/api/v1/cinema'));
  });
}

function showAccount(viewer) {
  const box = $('#account');
  if (!viewer) { box.append(el('button', { class: 'primary', type: 'button', text: t('signIn'), onclick: () => accountDialogs().then((module) => module.openLogin()) })); return; }
  const picture = el('span', { class: 'account-initial', 'aria-hidden': 'true', text: viewer.avatar ? '' : [...viewer.display_name][0]?.toUpperCase() || '' });
  if (viewer.avatar) picture.style.backgroundImage = `url(/avatars/${viewer.avatar})`;
  box.append(el('button', { class: 'account-button', type: 'button', onclick: () => accountDialogs().then((module) => module.accountForm(viewer)) }, picture, el('span', { text: viewer.display_name })));
}

let channelData = null;
const renderedAbout = new WeakSet();

/**
 * The cards under the stream read their first drawing from one answer (`/api/v1/about`, В-486)
 * instead of nine requests; a card that draws again later asks its own address.
 */
let aboutAnswer = null;
const aboutTaken = new Set();
function aboutPart(key, path, fallback = null) {
  if (aboutTaken.has(key)) return api(path).catch(() => fallback);
  aboutTaken.add(key);
  aboutAnswer ??= api('/api/v1/about').catch(() => null);
  return aboutAnswer.then((answer) => (answer && key in answer ? answer[key] : api(path))).catch(() => fallback);
}

/**
 * The streamer's order of the cards under the stream (В-575): each built-in card has its place in
 * the list from «Порядок карток під етером», and the streamer's own panels sit together at
 * «channel». «Підтримайте оборону України» keeps its own first-or-last choice.
 */
const CARD_CLASSES = [['cinema-card', 'cinema'], ['fund-goal-card', 'fund_goal'], ['channel-goals-card', 'channel_goals'],
  ['subscribers-card', 'subscribers'], ['site-qr-card', 'site_qr'], ['own-site', 'own_site'], ['latest-card', 'latest'], ['about-ratings', 'ratings'], ['support-board', 'support_board']];
let cardOrder = null;
function cardPlace(card, order) {
  if (card.classList.contains('support-ukraine')) return card.classList.contains('at-end') ? 1000 : -1;
  const id = CARD_CLASSES.find(([name]) => card.classList.contains(name))?.[1] || 'channel';
  const index = order.indexOf(id);
  return index < 0 ? order.length : index;
}
function keepCardOrder(panels) {
  cardOrder ??= aboutPart('order', '/api/v1/about-order').then((answer) => answer.order).catch(() => []);
  const place = () => cardOrder.then((order) => {
    for (const card of panels.children) card.style.order = String(cardPlace(card, order));
  });
  new MutationObserver(place).observe(panels, { childList: true });
  place();
}

/** Builds the description only when someone is about to see it, to spare weak devices. */
function renderAbout(target) {
  if (!channelData || renderedAbout.has(target)) return;
  renderedAbout.add(target);
  target.replaceChildren(...aboutContent(channelData));
  const panels = target.querySelector('.panels');
  if (panels) keepCardOrder(panels);
  addSupportBoard(target);
  addSubscribers(target);
  addFundGoal(target);
  addChannelGoals(target);
  addCinemaCard(target);
  addSupportUkraine(target);
  addOwnSite(target);
  addLatest(target);
  addSiteQr(target);
}

/**
 * Spotify's own player for the streamer's playlist (В-117). It loads only when the viewer presses
 * the button, as Spotify then sees the visit; the page's frame rule allows Spotify and nothing more.
 */
function spotifyPlayer({ kind, id }) {
  const section = el('section', { class: 'latest-item' }, el('h3', { text: t('latestSpotify') }));
  const note = el('p', { class: 'note', text: t('latestSpotifyNote') });
  const start = el('button', { type: 'button', text: t('latestSpotifyStart'), onclick: () => {
    const frame = el('iframe', { class: 'latest-spotify', src: `https://open.spotify.com/embed/${kind}/${id}`, title: t('latestSpotify'),
      allow: 'encrypted-media; clipboard-write', loading: 'lazy', referrerPolicy: 'no-referrer' });
    frame.setAttribute('sandbox', 'allow-scripts allow-same-origin allow-popups');
    start.replaceWith(frame);
    note.remove();
  } });
  section.append(start, note);
  return section;
}

const PLATFORMS = { youtube: 'YouTube', peertube: 'PeerTube', bluesky: 'Bluesky', fediverse: 'Fediverse' };

/**
 * The streamer's newest video and post (В-117), read by the server from public feeds. The video's
 * picture comes from this site; links open the other site only when pressed.
 */
async function addLatest(target) {
  const found = await aboutPart('latest', '/api/v1/latest', null);
  if (!found?.video && !found?.post && !found?.spotify) return;
  const date = new Intl.DateTimeFormat(language, { dateStyle: 'medium' });
  const meta = (item) => el('p', { class: 'note latest-meta', text: `${PLATFORMS[item.platform] || ''} · ${date.format(item.published_ms)}` });
  const link = (href, ...children) => el('a', { href, target: '_blank', rel: 'noopener noreferrer', class: 'latest-link' }, ...children);
  const video = found.video ? el('section', { class: 'latest-item' },
    el('h3', { text: t('latestVideo') }),
    found.video.picture ? link(found.video.url, el('img', { class: 'latest-picture', src: `/avatars/${found.video.picture}`, alt: '', loading: 'lazy' })) : null,
    el('p', { class: 'latest-title' }, link(found.video.url, document.createTextNode(found.video.title))),
    meta(found.video)) : null;
  const post = found.post ? el('section', { class: 'latest-item' },
    el('h3', { text: t('latestPost') }),
    el('blockquote', { class: 'latest-text', text: found.post.text }),
    el('p', { class: 'latest-title' }, link(found.post.url, document.createTextNode(t('latestOpenPost')))),
    meta(found.post)) : null;
  const spotify = found.spotify ? spotifyPlayer(found.spotify) : null;
  const card = el('article', { class: 'panel latest-card' }, video, post, spotify);
  let panels = target.querySelector('.panels');
  if (!panels) { panels = el('div', { class: 'panels' }); target.append(panels); }
  panels.append(card);
}

/**
 * «Підтримайте оборону України»: the first card under the stream unless the streamer moved it
 * after the channel's cards (В-420, В-741). Each fund is a banner in the viewer's language.
 */
async function addSupportUkraine(target) {
  const banner = await aboutPart('support_banner', '/api/v1/support-banner', null);
  if (!banner?.enabled || !banner.links.length) return;
  const english = language === 'en';
  const pick = (link, key) => (english && link[`${key}_en`]) || link[key] || '';
  // A card the streamer titled keeps its words; an untitled one speaks the viewer's language.
  const title = banner.title || t('supportUkraineTitle');
  const text = banner.title ? banner.text : (banner.text || t('supportUkraineText'));
  const card = el('article', { class: `panel support-ukraine${banner.position === 'last' ? ' at-end' : ''}` },
    el('h3', { text: title }),
    text ? el('p', { class: 'note', text }) : null,
    el('div', { class: 'support-ukraine-links' }, ...banner.links.map((link) => el('a', { class: 'support-ukraine-link', href: pick(link, 'url'), target: '_blank', rel: 'noopener noreferrer' },
      el('b', { text: pick(link, 'name') }),
      pick(link, 'note') ? el('span', { text: pick(link, 'note') }) : null))));
  let panels = target.querySelector('.panels');
  if (!panels) { panels = el('div', { class: 'panels' }); target.append(panels); }
  if (banner.position === 'last') panels.append(card);
  else panels.prepend(card);
}

/** The streamer's own site with its sections from the site's map (В-421). */
async function addOwnSite(target) {
  const site = await aboutPart('own_site', '/api/v1/own-site', null);
  if (!site?.url) return;
  const link = (href, child) => el('a', { href, target: '_blank', rel: 'noopener', class: 'own-site-link' }, child);
  const picture = site.picture ? link(site.url, el('img', { class: 'own-site-picture', src: `/avatars/${site.picture}`, alt: '', loading: 'lazy' })) : null;
  const card = el('article', { class: 'panel own-site' }, picture,
    el('h3', {}, link(site.url, document.createTextNode(site.title || new URL(site.url).host))),
    site.description ? el('p', { class: 'note', text: site.description }) : null,
    site.links.length ? el('nav', { class: 'own-site-sections', 'aria-label': site.title }, ...site.links.map((item) => link(item.url, document.createTextNode(item.label)))) : null);
  let panels = target.querySelector('.panels');
  if (!panels) { panels = el('div', { class: 'panels' }); target.append(panels); }
  panels.append(card);
}

/** «Кінозал» under the stream: the film on now and what is planned. */
async function addCinemaCard(target) {
  const board = await cinemaOnOpen();
  if (!board) return;
  const { cinemaCard } = await import('./cinema-dialog.js');
  const card = cinemaCard(board);
  if (!card) return;
  let panels = target.querySelector('.panels');
  if (!panels) { panels = el('div', { class: 'panels' }); target.append(panels); }
  panels.prepend(card);
}

/** The channel's subscribers with their tier and months, under the stream. */
async function addSubscribers(target) {
  // A free site has no subscribers; the card leaves and comes back with the switch (В-588).
  document.addEventListener('free-site-changed', () => {
    target.querySelector('.subscribers-card')?.remove();
    drawSubscribers(target);
  });
  await drawSubscribers(target);
}

async function drawSubscribers(target) {
  const people = await aboutPart('subscribers', '/api/v1/subscribers', []);
  if (!people.length) return;
  const { subscriptionBadge } = await import('./chat.js');
  const card = el('article', { class: 'panel support-board subscribers-card' },
    el('h3', { text: t('subscribersTitle') }),
    el('ul', { class: 'support-list' }, ...people.slice(0, 30).map((person) => el('li', {},
      subscriptionBadge({ badge: person.badge, months: person.months }),
      el('span', { class: 'support-name', text: person.name }),
      el('span', { class: 'support-amount', text: t('subscriberLine').replace('{tier}', person.tier_name).replace('{months}', String(person.months)) })))));
  let panels = target.querySelector('.panels');
  if (!panels) { panels = el('div', { class: 'panels' }); target.append(panels); }
  panels.append(card);
}

/**
 * «Підтримали канал»: totals, the most generous supporters and the latest donations from Donatello,
 * without the people the streamer hid. Shown only when the streamer turned it on.
 */
async function addSupportBoard(target) {
  const board = await aboutPart('board', '/api/v1/donatello/board', null);
  if (!board?.enabled || (!board.top.length && !board.recent.length)) return;
  const list = (people, ordered) => el(ordered ? 'ol' : 'ul', { class: 'support-list' },
    ...people.map((person) => el('li', {}, el('span', { class: 'support-name', text: person.name }), el('span', { class: 'support-amount', text: person.amount }))));
  const card = el('article', { class: 'panel support-board' },
    el('h3', { text: t('supportTitle') }),
    el('p', { class: 'support-total' }, el('strong', { text: board.total }), el('span', { text: count(board.count, 'donations') })),
    board.top.length ? el('div', {}, el('h4', { text: t('supportTop') }), list(board.top, true)) : null,
    board.recent.length ? el('div', {}, el('h4', { text: t('supportRecent') }), list(board.recent, false)) : null,
    board.page_url ? el('a', { class: 'button primary support-button', href: board.page_url, rel: 'noopener noreferrer', target: '_blank', text: t('supportButton') }) : null);
  let panels = target.querySelector('.panels');
  if (!panels) { panels = el('div', { class: 'panels' }); target.append(panels); }
  panels.prepend(card);
}

/** The streamer's monobank jar (В-629): how full it is and where to top it up. With `choice` the
 * button opens the window where a viewer picks a GIF, a sound, a vote or a video (В-578); `jar` is
 * null when the site does not know how full the jar is. */
function jarCard(jar, choice) {
  const sum = !jar ? null : jar.goal ? t('jarProgress').replace('{raised}', jar.raised).replace('{goal}', jar.goal) : t('jarRaised').replace('{raised}', jar.raised);
  const button = choice
    ? el('button', { type: 'button', class: 'primary support-button', text: t('jarButton'), onclick: () => import('./jar-dialog.js').then((module) => module.openJar(choice)).catch(() => {}) })
    : jar.url ? el('a', { class: 'button primary support-button', href: jar.url, rel: 'noopener noreferrer', target: '_blank', text: t('jarButton') }) : null;
  return el('article', { class: 'panel support-board jar-card' },
    el('h3', { text: jar?.title || choice?.title || t('jarTitle') }),
    jar?.goal ? el('progress', { class: 'goal-bar', max: String(jar.goal), value: String(Math.min(Math.max(jar.raised, 0), jar.goal)), 'aria-label': sum }) : null,
    sum ? el('small', { class: 'goal-sum', text: sum }) : null,
    button);
}

/** The streamer's ПриватБанк envelope (В-628): its link, a QR code for a phone and the sums they enter by hand. */
async function envelopeCard(envelope) {
  const { qrSvg } = await import('./qr-draw.js');
  const hryvnias = (sum) => new Intl.NumberFormat(document.documentElement.lang).format(sum);
  const sum = envelope.raised == null ? null
    : envelope.goal ? t('jarProgress').replace('{raised}', hryvnias(envelope.raised)).replace('{goal}', hryvnias(envelope.goal))
      : t('jarRaised').replace('{raised}', hryvnias(envelope.raised));
  return el('article', { class: 'panel support-board envelope-card' },
    el('h3', { text: envelope.title || t('envelopeTitle') }),
    envelope.percent != null ? el('progress', { class: 'goal-bar', max: '100', value: String(envelope.percent), 'aria-label': sum }) : null,
    sum ? el('small', { class: 'goal-sum', text: sum }) : null,
    envelope.qr ? el('div', { class: 'envelope-qr' }, qrSvg(envelope.qr, { title: t('envelopeQr') })) : null,
    el('a', { class: 'button primary support-button', href: envelope.url, rel: 'noopener noreferrer', target: '_blank', text: t('envelopeButton') }));
}

/** Earlier fundraising goals (В-629): what each raised, folded so it does not crowd the stream. */
function archiveCard(archive, currency) {
  const date = new Intl.DateTimeFormat(document.documentElement.lang, { dateStyle: 'medium' });
  const line = (old) => el('li', {},
    el('b', { text: old.title || t('goalTitle') }), ' ',
    el('span', { text: t('goalProgress').replace('{raised}', money(Math.max(0, old.raised), currency)).replace('{target}', money(old.target, currency)) }),
    old.reached_at ? el('span', { class: 'good', text: ` ${t('goalArchiveReached')}` }) : null,
    el('small', { class: 'note', text: ` ${date.format(new Date(old.ended_at))}` }));
  return el('article', { class: 'panel support-board goal-archive-card' },
    el('details', {}, el('summary', { text: t('goalArchive').replace('{n}', String(archive.length)) }),
      el('ul', { class: 'goal-archive' }, ...archive.map(line))));
}

/** The site's own QR code (В-580), folded under the stream so a viewer can open it on a phone. */
async function addSiteQr(target) {
  const codes = await aboutPart('qr', '/api/v1/qr', null);
  if (!codes?.site) return;
  const { qrSvg } = await import('./qr-draw.js');
  const card = el('article', { class: 'panel support-board site-qr-card' },
    el('details', {}, el('summary', { text: t('siteQr') }),
      el('div', { class: 'envelope-qr' }, qrSvg(codes.site, { label: codes.site.label, title: t('siteQrHint') })),
      el('p', { class: 'note', text: t('siteQrHint') })));
  let panels = target.querySelector('.panels');
  if (!panels) { panels = el('div', { class: 'panels' }); target.append(panels); }
  panels.append(card);
}

/** The channel's fundraising goal (В-746): its progress, and that it opens the streamer's stickers
 * and emoji; redrawn whenever the goal starts, ends or moves. */
async function addFundGoal(target) {
  const { goalBlock } = await import('./fund-goal.js');
  const draw = async () => {
    const answer = await aboutPart('goal', '/api/v1/goal', null);
    // A running goal says where to give: the Donatello page, or its collection when the goal counts one.
    const give = answer?.goal && !answer.goal.reached && answer.donatello_url
      ? el('a', { class: 'button primary support-button', href: answer.donatello_url, rel: 'noopener noreferrer', target: '_blank', text: answer.goal.donatello_goal ? t('goalDonateTo').replace('{name}', answer.goal.donatello_goal) : t('supportButton') })
      : null;
    const card = answer?.goal ? el('article', { class: 'panel support-board fund-goal-card' }, el('h3', { text: t('goalTitle') }), goalBlock(answer.goal, answer.currency), give) : null;
    place('.fund-goal-card', card);
    place('.jar-card', answer?.jar || answer?.jar_choice ? jarCard(answer.jar, answer.jar_choice) : null);
    place('.envelope-card', answer?.envelope ? await envelopeCard(answer.envelope) : null);
    place('.goal-archive-card', answer?.archive?.length ? archiveCard(answer.archive, answer.currency) : null);
  };
  // A card replaces its old self in place, so the panels under the stream do not jump around.
  const place = (selector, card) => {
    const old = target.querySelector(selector);
    if (old) { if (card) old.replaceWith(card); else old.remove(); return; }
    if (!card) return;
    let panels = target.querySelector('.panels');
    if (!panels) { panels = el('div', { class: 'panels' }); target.append(panels); }
    panels.append(card);
  };
  document.addEventListener('fund-goal-changed', draw);
  await draw();
}

/** Channel goals (В-571): followers and subscribers, redrawn whenever a count or a goal changes. */
async function addChannelGoals(target) {
  const { channelGoalsCard } = await import('./channel-goals.js');
  const draw = async () => {
    const answer = await aboutPart('channel_goals', '/api/v1/channel-goals', null);
    const card = channelGoalsCard(answer?.goals);
    const old = target.querySelector('.channel-goals-card');
    if (old) { if (card) old.replaceWith(card); else old.remove(); return; }
    if (!card) return;
    let panels = target.querySelector('.panels');
    if (!panels) { panels = el('div', { class: 'panels' }); target.append(panels); }
    panels.append(card);
  };
  document.addEventListener('channel-goals-changed', draw);
  await draw();
}

function watchDesktopAbout() {
  const target = $('#about-desktop');
  if (!('IntersectionObserver' in window)) { renderAbout(target); return; }
  const observer = new IntersectionObserver((entries) => {
    if (entries.some((entry) => entry.isIntersecting)) { renderAbout(target); observer.disconnect(); }
  }, { rootMargin: '200px' });
  target.style.minHeight = '1px';
  observer.observe(target);
}

/** What the description needs from /api/v1/me: the chat rules and whether the owner is looking. */
const aboutViewer = { rules: '', owner: false };

/** Services whose logo is shown next to a link, by the address's host. */
const LINK_BRANDS = [
  [/(^|\.)twitch\.tv$/, 'twitch'], [/(^|\.)(youtube\.com|youtu\.be)$/, 'youtube'], [/(^|\.)github\.com$/, 'github'],
  [/(^|\.)gitlab\.com$/, 'gitlab'], [/(^|\.)codeberg\.org$/, 'codeberg'], [/(^|\.)bsky\.app$/, 'bluesky'],
  [/(^|\.)steamcommunity\.com$/, 'steam'], [/(^|\.)fluxer\.app$/, 'fluxer'],
];
const SVG_NS = 'http://www.w3.org/2000/svg';

function linkIcon(url) {
  let host = '';
  try { host = new URL(url).hostname; } catch { return icon('web'); }
  const brand = LINK_BRANDS.find(([pattern]) => pattern.test(host))?.[1];
  // A path like /@name is the usual shape of a Mastodon or other Fediverse profile.
  const fediverse = !brand && /\/@[^/]+\/?$/.test(new URL(url).pathname);
  if (!brand && !fediverse) return icon('web');
  const svg = document.createElementNS(SVG_NS, 'svg');
  svg.setAttribute('class', 'icon');
  svg.setAttribute('aria-hidden', 'true');
  const use = document.createElementNS(SVG_NS, 'use');
  use.setAttribute('href', `/assets/brands.svg#brand-${brand || 'mastodon'}`);
  svg.append(use);
  return svg;
}

/** Plain text with web addresses turned into links; nothing else is interpreted. */
function linkified(text) {
  const nodes = [];
  let last = 0;
  for (const match of text.matchAll(/https?:\/\/[^\s<>"«»]+/g)) {
    // A full stop or bracket right after an address belongs to the sentence.
    const address = match[0].replace(/[.,;:!?)\]]+$/, '');
    if (match.index > last) nodes.push(document.createTextNode(text.slice(last, match.index)));
    // An outside address opens the warning page first, unless this device trusts its domain (В-735).
    nodes.push(el('a', { href: outsideHref(address), text: address.replace(/^https?:\/\//, ''), rel: 'noopener noreferrer nofollow ugc', target: '_blank' }));
    last = match.index + address.length;
  }
  if (last < text.length) nodes.push(document.createTextNode(text.slice(last)));
  return nodes;
}

/** The channel's emoji by name, read once and only for a panel that names one. */
let panelEmotes = null;

/** Puts the channel's emoji in place of their names; a name the channel has no emoji for stays text. */
function fillPanelEmotes(box) {
  const named = [...box.querySelectorAll('.panel-emote')];
  if (!named.length) return;
  panelEmotes ??= apiRecent('/api/v1/emotes', 60_000).then((answer) => new Map((answer?.emotes || []).map((emote) => [emote.name, emote]))).catch(() => new Map());
  panelEmotes.then((emotes) => {
    for (const node of named) {
      const emote = emotes.get(node.dataset.emote);
      if (emote) node.replaceWith(el('img', { class: 'emote', src: `/avatars/${emote.hash}`, alt: node.textContent, title: node.dataset.emote, loading: 'lazy', height: 26 }));
    }
  });
}

/** A panel's text with the owner's marks: bold, links, larger and smaller lines, emoji (В-572). */
function panelBody(text) {
  const lines = parsePanelText(text).map(({ size, parts }) => el('span', { class: `panel-line ${size === 'normal' ? '' : `panel-${size}`}`.trim() },
    ...parts.map((part) => part.kind === 'bold' ? el('strong', { text: part.text })
      : part.kind === 'link' ? el('a', { href: outsideHref(part.url), text: part.text, rel: 'noopener noreferrer nofollow ugc', target: '_blank' })
        : part.kind === 'emote' ? el('span', { class: 'panel-emote', 'data-emote': part.name, text: part.text })
          : document.createTextNode(part.text))));
  const body = el('p', { class: 'panel-text' }, ...lines);
  fillPanelEmotes(body);
  return body;
}

function nextStreamText(channel) {
  if (!channel.next_stream_at_ms && !channel.next_stream_note) return '';
  const when = channel.next_stream_at_ms ? new Intl.DateTimeFormat(document.documentElement.lang, { weekday: 'long', day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' }).format(new Date(channel.next_stream_at_ms)) : '';
  return `${t('nextStream')}: ${[when, channel.next_stream_note].filter(Boolean).join(', ')}`;
}

/**
 * The channel's description, laid out like the About part of a Twitch channel: who it is, where else
 * to find them, then the chat rules and the streamer's own panels.
 */
function aboutContent(channel) {
  const nodes = [];
  if (channel.banner) {
    const banner = el('div', { class: 'about-banner' });
    banner.style.backgroundImage = `url(/avatars/${channel.banner})`;
    nodes.push(banner);
  }
  const links = (channel.social_links || []).map((link) => el('a', { href: outsideHref(link.url), rel: 'me noopener noreferrer', target: '_blank' }, linkIcon(link.url), el('span', { text: link.title || link.url })));
  const cards = [];
  // The next stream is already shown on the player and under the channel name, so it is not repeated here.
  if (channel.tagline || links.length) {
    cards.push(el('article', { class: 'panel about-intro' },
      el('h3', { text: t('aboutChannelNamed').replace('{name}', channel.site_name || '') }),
      channel.tagline ? el('p', {}, ...linkified(channel.tagline)) : null,
      links.length ? el('div', { class: 'about-links' }, ...links) : null));
  }
  // The server fills in a default description, so the hint looks at what only the owner can add.
  if (aboutViewer.owner && !links.length && !(channel.panels || []).length) {
    cards.push(el('article', { class: 'panel about-owner-hint' },
      el('h3', { text: t('aboutEmptyTitle') }), el('p', { text: t('aboutEmptyHint') }),
      el('a', { class: 'button primary', href: '/admin#channel', text: t('aboutFill') })));
  }
  if (aboutViewer.rules) cards.push(el('article', { class: 'panel about-rules' }, el('h3', { text: t('rulesTitle') }), el('p', {}, ...linkified(aboutViewer.rules))));
  for (const panel of channel.panels || []) {
    // The picture leads where the panel's link does, as on Twitch (В-572).
    const picture = panel.image ? el('img', { class: 'panel-picture', src: `/avatars/${panel.image}`, alt: panel.image_alt || '', loading: 'lazy' }) : null;
    const linkedPicture = picture && panel.link_url ? el('a', { class: 'panel-picture-link', href: outsideHref(panel.link_url), rel: 'noopener noreferrer', target: '_blank' }, picture) : picture;
    cards.push(el('article', { class: panel.wide ? 'panel is-wide' : 'panel' }, panel.title ? el('h3', { text: panel.title }) : null, linkedPicture, panelBody(panel.text || ''),
      panel.link_url ? el('a', { class: 'panel-link', href: outsideHref(panel.link_url), rel: 'noopener noreferrer', target: '_blank' }, linkIcon(panel.link_url), el('span', { text: panel.link_title || panel.link_url })) : null));
  }
  // The viewers' ratings: their own module, loaded only with the description.
  const ratings = el('article', { class: 'panel about-ratings', hidden: true });
  const fill = () => import('./ratings-card.js').then((module) => module.fillRatings(ratings)).catch(() => {});
  fill();
  // The subscribers' list in the ratings follows the free-site switch (В-588).
  document.addEventListener('free-site-changed', fill);
  cards.push(ratings);
  if (cards.length) nodes.push(el('div', { class: 'panels' }, ...cards));
  return nodes;
}

function showChannel(channel) {
  for (const target of [$('#channel-avatar'), $('#cover-avatar')]) {
    if (channel.avatar) target.style.backgroundImage = `url(/avatars/${channel.avatar})`;
  }
  if (channel.banner) $('#player').style.backgroundImage = `url(/avatars/${channel.banner})`;
  channelData = channel;
  watchDesktopAbout();
  const text = nextStreamText(channel);
  if (!text) return;
  const node = $('#next-stream');
  node.replaceChildren(icon('calendar-clock'), el('span', { text }));
  node.dataset.ready = '1';
  node.hidden = $('#live').classList.contains('on');
  const cover = $('#cover-next');
  cover.textContent = text;
  cover.hidden = false;
}

function setupTabs() {
  const show = (about) => {
    if (about) renderAbout($('#about'));
    $('#chat').hidden = about;
    $('#about').hidden = !about;
    $('#tab-chat').setAttribute('aria-selected', String(!about));
    $('#tab-about').setAttribute('aria-selected', String(about));
  };
  $('#tab-chat').textContent = t('chatTab');
  $('#tab-about').textContent = t('aboutTab');
  $('#tab-chat').addEventListener('click', () => show(false));
  $('#tab-about').addEventListener('click', () => show(true));
}

/** A design shared as a link (#design=…) is offered, never applied without asking. */
function offerSharedDesign() {
  if (!location.hash.startsWith('#design=')) return;
  const code = location.hash.slice('#design='.length);
  import('./look-panel.js').then((module) => module.offerDesignFromLink($('#look'), code)).catch(() => {});
}

/** A link to past broadcasts once the site keeps any (requirement В-708). */
async function showRecordingsLink() {
  const answer = await api('/api/v1/recordings').catch(() => null);
  const link = $('#recordings-link');
  if (!answer?.recordings?.length || !link) return;
  link.textContent = t('recordingsLink');
  link.hidden = false;
}

/** A link to the clips section once viewers kept any clip (requirement В-540). */
async function showClipsLink() {
  const answer = await api('/api/v1/kept-clips').catch(() => null);
  const link = $('#clips-link');
  if (!answer?.clips?.length || !link) return;
  link.textContent = t('clipsLink');
  link.hidden = false;
}

async function main() {
  addLookButton($('#look-slot'), $('#look'), t('lookButton'));
  setupLayoutControls();
  setInterval(showUptime, 1000);
  document.addEventListener('visibilitychange', showUptime);
  setupControls();
  setupTabs();
  setupGameStrip();
  player.show(t('waiting'));
  showRecordingsLink();
  showClipsLink();
  const me = await api('/api/v1/me');
  if (me.setup_needed) { location.href = '/setup'; return; }
  providers = me.providers;
  ownerLoginHere = Boolean(me.owner_login);
  showAccount(me.viewer);
  if (me.viewer) import('./look-sync.js').then((sync) => sync.startLookSync()?.sync()).catch(() => {});
  if (me.viewer) import('./favourites-sync.js').then((sync) => sync.startFavouritesSync()?.sync()).catch(() => {});
  setupFollow(me.viewer);
  setupSubscribe(me.viewer);
  setupRequests(me.viewer);
  setupCinema(me.viewer);
  aboutViewer.rules = me.chat_rules?.text || '';
  aboutViewer.owner = Boolean(me.viewer?.roles?.includes('owner'));
  api('/api/v1/channel').then(showChannel).catch(() => {});
  const root = $('#chat');
  root.innerHTML = chatMarkup({ settings: true });
  $('.chat-settings', root).addEventListener('click', () => openLook($('#look')).catch(() => {}));
  // Tomatoes (В-581) load with the page but never hold it up; their events come through the chat.
  // Their code loads only once the streamer turns them on (В-706), and never holds the page up.
  let tomatoes = null;
  let checking = null;
  const loadTomatoes = () => {
    if (tomatoes) return tomatoes;
    checking ??= api('/api/v1/tomatoes').catch(() => null).then((offer) => {
      checking = null;
      if (!offer?.enabled) return null;
      tomatoes ??= import('./tomatoes.js').then((module) => module.setupTomatoes(me.viewer, () => accountDialogs().then((dialogs) => dialogs.openLogin()), offer)).catch(() => null);
      return tomatoes;
    });
    return checking;
  };
  loadTomatoes();
  // The chat read aloud on this page (В-640): loaded only once the streamer lets viewers have it.
  let reading = null;
  const readAloud = (event) => {
    if (!reading && (event.t !== 'speak' || !['choice', 'on'].includes(event.viewers))) return;
    reading ??= import('./viewer-tts.js').then((module) => module.setupReading()).catch(() => null);
    reading.then((handler) => handler?.handle(event));
  };
  const chat = new Chat({ root, viewer: me.viewer, onStatus: showStatus, rules: me.chat_rules, admission: me.chat_admission,
    onEvent: (event) => {
      if (event.t === 'tomato' || event.t === 'tomatoes_changed') loadTomatoes().then((handler) => handler?.handle(event));
      else if (event.t === 'status') tomatoes?.then((handler) => handler?.handle(event));
      if (event.t === 'speak' || event.t === 'speak_skip' || event.t === 'deleted') readAloud(event);
    } });
  await chat.start();
  watchVotesOverVideo(me.viewer, chat);
  offerSharedDesign();
  window.addEventListener('hashchange', offerSharedDesign);
  // A link to a shared pack (`/?pack=<id>`, В-463) opens the pack with «Додати собі».
  const linkedPack = new URLSearchParams(location.search).get('pack');
  if (/^[0-9a-f]{32}$/.test(linkedPack || '')) {
    import('./packs-dialog.js').then((module) => module.openSharedPack(linkedPack)).catch((error) => chat.showError(error.message));
  }
  const problem = new URLSearchParams(location.search).get('login_error');
  const messages = { taken: 'loginTaken', owner: 'loginOwner', banned: 'loginBanned' };
  if (problem) chat.showError(t(messages[problem] || 'loginFailed'));
}

main();
