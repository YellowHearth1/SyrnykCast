// Channel goals on the stream screen for OBS (В-571): the same goals as the card under the
// stream, each with its bar, the count and how many are left, and the fundraising goal (В-746) in
// the site's currency after them. The streamer adds /goals-overlay as a browser source;
// /goals-overlay?kind=followers, ?kind=subscribers, ?kind=fund, ?kind=jar (the streamer's monobank
// jar, В-629) or ?kind=envelope (their ПриватБанк envelope with both sums entered, В-628) shows one
// goal only. The page
// redraws when the server says a goal moved (`channel_goals_changed`, `fund_goal_changed` on the
// socket), and the strings are Ukrainian like the rest of the streamer's panel.
import { api } from './common.js';

const kind = new URLSearchParams(location.search).get('kind');
const root = document.getElementById('goals');
const MAX_RECONNECT_MS = 15000;

const node = (tag, className, text) => Object.assign(document.createElement(tag), { className, textContent: text ?? '' });

/** «1 послідовник», «3 послідовники», «5 послідовників». */
function counted(number, [one, few, many]) {
  const rule = new Intl.PluralRules('uk').select(number);
  return `${number} ${rule === 'one' ? one : rule === 'few' ? few : many}`;
}

const WORDS = {
  followers: { title: 'Ціль: послідовники', forms: ['послідовник', 'послідовники', 'послідовників'] },
  subscribers: { title: 'Ціль: підписники', forms: ['підписник', 'підписники', 'підписників'] },
};

/** The fundraising goal in the shape of a channel goal, with the site's currency for its words. */
function fundAsGoal(goal, currency) {
  const raised = Math.max(0, Math.min(goal.raised, goal.target));
  return {
    kind: 'fund', title: goal.title, target: goal.target, current: raised, left: goal.target - raised, reached: goal.reached,
    words: { title: 'Збір', forms: [currency.name_one, currency.name_few, currency.name_many], done: 'Зібрано! Дякуємо!' },
  };
}

/** One goal as the server sends it (`kind`, `title`, `target`, `current`, `left`, `reached`). */
function goalNode(goal) {
  const words = goal.words || WORDS[goal.kind] || WORDS.followers;
  const box = node('section', goal.reached ? 'go-goal reached' : 'go-goal');
  box.dataset.kind = goal.kind;
  const head = node('div', 'go-head');
  head.append(node('span', 'go-title', goal.title || words.title), node('span', 'go-count', `${goal.current} / ${goal.target}`));
  const track = node('div', 'go-track');
  const fill = node('div', 'go-fill');
  fill.style.width = `${Math.min(100, goal.target ? (goal.current / goal.target) * 100 : 0)}%`;
  track.append(fill);
  track.setAttribute('role', 'progressbar');
  track.setAttribute('aria-valuemin', '0');
  track.setAttribute('aria-valuemax', String(goal.target));
  track.setAttribute('aria-valuenow', String(Math.min(goal.current, goal.target)));
  const note = node('div', 'go-note', goal.reached ? words.done || 'Досягнуто! Дякуємо!' : `Залишилося: ${counted(goal.left, words.forms)}`);
  box.append(head, track, note);
  return box;
}

/** The streamer's monobank jar with a goal (В-629), in the shape of a channel goal. */
function jarAsGoal(jar) {
  const raised = Math.max(0, Math.min(jar.raised, jar.goal));
  return {
    kind: 'jar', title: jar.title, target: jar.goal, current: raised, left: jar.goal - raised, reached: raised >= jar.goal,
    words: { title: 'Банка', forms: ['гривня', 'гривні', 'гривень'], done: 'Банку наповнено! Дякуємо!' },
  };
}

/** The streamer's ПриватБанк envelope with both sums entered by hand (В-628). */
function envelopeAsGoal(envelope) {
  const raised = Math.max(0, Math.min(envelope.raised, envelope.goal));
  return {
    kind: 'envelope', title: envelope.title, target: envelope.goal, current: raised, left: envelope.goal - raised, reached: raised >= envelope.goal,
    words: { title: 'Конверт', forms: ['гривня', 'гривні', 'гривень'], done: 'Конверт наповнено! Дякуємо!' },
  };
}

async function draw() {
  const [channel, fund] = await Promise.all([api('/api/v1/channel-goals').catch(() => null), api('/api/v1/goal').catch(() => null)]);
  if (!channel) return;
  const all = [
    ...channel.goals,
    ...(fund?.goal && fund.currency ? [fundAsGoal(fund.goal, fund.currency)] : []),
    ...(fund?.jar?.goal ? [jarAsGoal(fund.jar)] : []),
    ...(fund?.envelope?.goal && fund.envelope.raised != null ? [envelopeAsGoal(fund.envelope)] : []),
  ];
  const goals = all.filter((goal) => !kind || goal.kind === kind);
  // Keep the old bars where they were, so the width slides to the new count instead of jumping.
  const old = new Map([...root.querySelectorAll('.go-goal')].map((box) => [box.dataset.kind, box]));
  const next = goals.map((goal) => {
    const fresh = goalNode(goal);
    const before = old.get(goal.kind);
    if (before) {
      const width = fresh.querySelector('.go-fill').style.width;
      before.replaceChildren(...fresh.childNodes);
      before.className = fresh.className;
      const fill = before.querySelector('.go-fill');
      fill.style.width = before.dataset.width || '0%';
      requestAnimationFrame(() => { fill.style.width = width; });
      before.dataset.width = width;
      return before;
    }
    fresh.dataset.width = fresh.querySelector('.go-fill').style.width;
    return fresh;
  });
  root.replaceChildren(...next);
}

function connect(delay = 1000) {
  const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
  const socket = new WebSocket(`${scheme}://${location.host}/api/v1/ws`);
  let opened = false;
  socket.onopen = () => { opened = true; draw(); };
  socket.onmessage = (event) => { if (['channel_goals_changed', 'fund_goal_changed'].includes(JSON.parse(event.data).t)) draw(); };
  socket.onclose = () => setTimeout(() => connect(opened ? 1000 : Math.min(delay * 2, MAX_RECONNECT_MS)), opened ? 1000 : delay);
}

await draw();
root.dataset.ready = 'true';
connect();
