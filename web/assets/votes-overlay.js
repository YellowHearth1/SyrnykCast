// The poll and the prediction on the stream screen for OBS (В-473, В-474): the question, every
// answer with its bar and share, the time left, and where to vote, so viewers on Twitch and
// YouTube see it too. The streamer adds /votes-overlay as a browser source; the page is empty and
// transparent while nothing runs and keeps the results up for as long as the site does.
// It reads /api/v1/votes again whenever the server says the votes moved (`votes_changed`).
import { api, gently } from './common.js';
import { listen } from './overlay-socket.js';
import { pollPlate, predictionPlate } from './votes-overlay-render.js';

const root = document.getElementById('votes');
/** Seconds between fresh reads while a poll or a prediction is on screen. */
const RECHECK_TICKS = 10;
let state = { poll: null, prediction: null };
let site = '';

function draw() {
  const plates = [];
  if (state.poll) plates.push(pollPlate(state.poll, site));
  if (state.prediction && state.prediction.state !== 'canceled') plates.push(predictionPlate(state.prediction, site));
  root.replaceChildren(...plates);
}

async function load() {
  const answer = await api('/api/v1/votes').catch(() => null);
  if (!answer) return;
  state = answer;
  draw();
}

// One page in OBS reads at once, and gathers the votes that come one after another.
const moved = gently(load, 0, 500);

// The site's own address, as on its QR code: OBS often opens this page on the streamer's computer.
const codes = await api('/api/v1/qr').catch(() => null);
site = codes?.site?.label || '';
await load();
// The countdown moves every second. Nothing is announced when the results stop being shown or the
// time runs out, so while something is on screen the page asks again every few seconds.
let ticks = 0;
setInterval(() => {
  if (!state.poll && !state.prediction) return;
  ticks += 1;
  if (ticks % RECHECK_TICKS === 0) load();
  else draw();
}, 1000);
root.dataset.ready = 'true';
listen('votes', (event) => { if (event.t === 'votes_changed') moved(); }, load);
