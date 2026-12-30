// The poll and the prediction on the stream screen for OBS (В-473, В-474): the question, every
// answer with its bar and share, the time left, and where to vote, so viewers on Twitch and
// YouTube see it too. The streamer adds /votes-overlay as a browser source; the page is empty and
// transparent while nothing runs and keeps the results up for as long as the site does.
// It reads /api/v1/votes again whenever the server says the votes moved (`votes_changed`).
// Strings are Ukrainian like the rest of the streamer's panel.
import { api, gently } from './common.js';

const root = document.getElementById('votes');
const MAX_RECONNECT_MS = 15000;
/** Seconds between fresh reads while a poll or a prediction is on screen. */
const RECHECK_TICKS = 10;
let state = { poll: null, prediction: null };
let site = '';

const node = (tag, className, text) => Object.assign(document.createElement(tag), { className, textContent: text ?? '' });

/** «1 голос», «3 голоси», «5 голосів». */
function counted(number, [one, few, many]) {
  const rule = new Intl.PluralRules('uk').select(number);
  return `${number} ${rule === 'one' ? one : rule === 'few' ? few : many}`;
}

/** «1:05» until `at`, or null once it has passed. */
function left(at) {
  const seconds = Math.ceil((at - Date.now()) / 1000);
  if (seconds <= 0) return null;
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}

function bar(percent) {
  const track = node('div', 'go-track');
  const fill = node('div', 'go-fill');
  fill.style.width = `${Math.max(0, Math.min(100, percent))}%`;
  track.append(fill);
  return track;
}

function answerRow(text, percent, count, mark) {
  const row = node('div', mark ? `go-answer ${mark}` : 'go-answer');
  const head = node('div', 'go-head');
  head.append(node('span', 'go-title', text), node('span', 'go-count', `${percent}%`));
  row.append(head, bar(percent), node('div', 'go-note', count));
  return row;
}

function pollPlate(poll) {
  const box = node('section', 'go-goal');
  const most = Math.max(...poll.answers.map((answer) => answer.votes));
  const total = poll.answers.reduce((sum, answer) => sum + answer.votes, 0);
  box.append(node('h2', '', poll.question));
  for (const answer of poll.answers) {
    const mark = total && answer.votes === most ? (poll.ended ? 'won' : 'lead') : '';
    box.append(answerRow(answer.text, answer.percent, counted(answer.votes, ['голос', 'голоси', 'голосів']), mark));
  }
  const time = poll.ended ? null : left(poll.ends_at);
  box.append(node('div', 'go-note', time ? `Голосуйте на ${site || 'сайті'} · ще ${time}` : `Голосування завершено · ${counted(total, ['голос', 'голоси', 'голосів'])}`));
  return box;
}

function predictionPlate(prediction) {
  const box = node('section', 'go-goal');
  const total = prediction.outcomes.reduce((sum, outcome) => sum + outcome.points, 0);
  box.append(node('h2', '', prediction.title));
  prediction.outcomes.forEach((outcome, index) => {
    const percent = total ? Math.round((outcome.points / total) * 100) : 0;
    const mark = prediction.winner == null ? '' : prediction.winner === index ? 'won' : 'lost';
    box.append(answerRow(outcome.text, percent, `${counted(outcome.points, ['бал', 'бали', 'балів'])} · ${counted(outcome.people, ['людина', 'людини', 'людей'])}`, mark));
  });
  const time = prediction.state === 'open' ? left(prediction.locks_at) : null;
  const words = {
    open: time ? `Ставки на ${site || 'сайті'} · ще ${time}` : 'Ставки закрито',
    locked: 'Ставки закрито, чекаємо результату',
    resolved: 'Результат відомий',
  };
  box.append(node('div', 'go-note', words[prediction.state] || ''));
  return box;
}

function draw() {
  const plates = [];
  if (state.poll) plates.push(pollPlate(state.poll));
  if (state.prediction && state.prediction.state !== 'canceled') plates.push(predictionPlate(state.prediction));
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

function connect(delay = 1000) {
  const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
  const socket = new WebSocket(`${scheme}://${location.host}/api/v1/ws`);
  let opened = false;
  socket.onopen = () => { opened = true; load(); };
  socket.onmessage = (event) => { if (JSON.parse(event.data).t === 'votes_changed') moved(); };
  socket.onclose = () => setTimeout(() => connect(opened ? 1000 : Math.min(delay * 2, MAX_RECONNECT_MS)), opened ? 1000 : delay);
}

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
connect();
