// The request player for OBS: plays the video and music requests one
// after another in YouTube's privacy-enhanced player and tells the server how much each played,
// so what was not played goes back to the viewer.
//
// The page is added to OBS as a browser source by the address from the creator's panel; the
// address carries the player's secret key. YouTube's player is driven by window messages, the same
// ones its own script sends, so no outside script is loaded and the page's policy stays strict.
//
//   /requests/player?key=…&caption=0   no caption under the video

const PLAYER_ORIGIN = 'https://www.youtube-nocookie.com';
const IDLE_CHECK_MS = 5000;
/** A request with no word from the player for this long after its end is counted as played. */
const SILENCE_MS = 15000;
const MAX_RECONNECT_MS = 30000;
// YouTube player states.
const ENDED = 0;

const params = new URLSearchParams(location.search);
const key = params.get('key') || '';
const showCaption = params.get('caption') !== '0';
const box = document.getElementById('request-player');
const frameBox = document.getElementById('request-frame');
const caption = document.getElementById('request-caption');
const note = document.getElementById('request-note');

/** The request playing now and what the player said about it. */
let current = null;
let busy = false;

async function call(path, body) {
  const response = await fetch(path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ key, ...body }) });
  if (response.status === 403) throw new Error('key');
  if (!response.ok) throw new Error(String(response.status));
  return response.json();
}

function showNote(text) {
  note.textContent = text;
  note.hidden = !text;
}

/** Asks the server what to play and starts it, unless it already plays. */
async function refresh() {
  if (busy) return;
  busy = true;
  try {
    const { item } = await call('/api/v1/requests/player/next', {});
    showNote('');
    play(item);
  } catch (error) {
    showNote(error.message === 'key' ? 'Адреса програвача застаріла: скопіюйте нову в панелі автора («Замовлення відео»).' : '');
  } finally {
    busy = false;
  }
}

function play(item) {
  if (!item) { stop(); return; }
  if (current?.item.id === item.id) return;
  stop();
  const elapsed = Math.max(0, Math.floor((Date.now() - item.started_at) / 1000));
  const start = item.start_s + Math.min(elapsed, item.end_s - item.start_s);
  const query = new URLSearchParams({
    autoplay: '1', start: String(start), end: String(item.end_s), enablejsapi: '1', origin: location.origin,
    controls: '0', rel: '0', playsinline: '1', iv_load_policy: '3', disablekb: '1',
  });
  const frame = document.createElement('iframe');
  frame.src = `${PLAYER_ORIGIN}/embed/${encodeURIComponent(item.video_id)}?${query}`;
  frame.allow = 'autoplay; encrypted-media';
  // The site sends no referrer anywhere; YouTube's player needs the site's address to start.
  frame.referrerPolicy = 'strict-origin-when-cross-origin';
  frame.title = item.title || 'YouTube';
  frame.addEventListener('load', () => listen(frame));
  frameBox.replaceChildren(frame);
  caption.textContent = showCaption ? `${item.title}${item.person_name ? ` — замовлення ${item.person_name}` : ''}` : '';
  box.hidden = false;
  current = { item, frame, played: elapsed, heard: Date.now(), reported: false };
}

function stop() {
  frameBox.replaceChildren();
  box.hidden = true;
  current = null;
}

/** Asks YouTube's player to send its state, as its own script does. */
function listen(frame) {
  const send = (message) => frame.contentWindow?.postMessage(JSON.stringify(message), PLAYER_ORIGIN);
  send({ event: 'listening', id: 1, channel: 'widget' });
  send({ event: 'command', func: 'addEventListener', args: ['onStateChange'], id: 1, channel: 'widget' });
  send({ event: 'command', func: 'addEventListener', args: ['onError'], id: 1, channel: 'widget' });
  send({ event: 'command', func: 'playVideo', args: [], id: 1, channel: 'widget' });
}

async function report(ending) {
  if (!current || current.reported) return;
  current.reported = true;
  const { item, played } = current;
  try {
    const { item: next } = await call('/api/v1/requests/player/report', { id: item.id, ending, played_s: Math.round(played) });
    play(next);
  } catch {
    stop();
  }
}

window.addEventListener('message', (event) => {
  if (event.origin !== PLAYER_ORIGIN || !current || event.source !== current.frame.contentWindow) return;
  let data;
  try { data = typeof event.data === 'string' ? JSON.parse(event.data) : event.data; } catch { return; }
  current.heard = Date.now();
  const info = data?.info;
  if (data?.event === 'infoDelivery' && info && typeof info.currentTime === 'number') {
    current.played = Math.max(current.played, info.currentTime - current.item.start_s);
  }
  const state = data?.event === 'onStateChange' ? info : info?.playerState;
  if (state === ENDED) report('ended');
  if (data?.event === 'onError') report('failed');
});

/** Ends a request the player went quiet about, so the queue never stalls. */
setInterval(() => {
  if (!current) { refresh(); return; }
  const length = (current.item.end_s - current.item.start_s) * 1000;
  if (Date.now() - current.item.started_at > length + SILENCE_MS) {
    current.played = Math.max(current.played, length / 1000);
    report('ended');
  }
}, IDLE_CHECK_MS);

let delay = 1000;
function connect() {
  const socket = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/v1/ws`);
  socket.onopen = () => { delay = 1000; refresh(); };
  socket.onmessage = (frame) => {
    try { if (JSON.parse(frame.data).t === 'requests_changed') refresh(); } catch { /* ignore a broken frame */ }
  };
  socket.onclose = () => {
    setTimeout(connect, delay);
    delay = Math.min(delay * 2, MAX_RECONNECT_MS);
  };
}

if (!key) showNote('Додайте в OBS адресу програвача з панелі автора («Замовлення відео»): у ній є ключ.');
else connect();
