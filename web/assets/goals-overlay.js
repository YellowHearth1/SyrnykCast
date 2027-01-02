// Channel goals on the stream screen for OBS (В-571): the same goals as the card under the
// stream, each with its bar, the count and how many are left, and the fundraising goal (В-746) in
// the site's currency after them. The streamer adds /goals-overlay as a browser source;
// /goals-overlay?kind=followers, ?kind=subscribers, ?kind=fund, ?kind=jar (the streamer's monobank
// jar, В-629) or ?kind=envelope (their ПриватБанк envelope with both sums entered, В-628) shows one
// goal only. The page redraws when the server says a goal moved (`channel_goals_changed`,
// `fund_goal_changed` on the socket).
import { goalNode, readGoals } from './goals-overlay-render.js';
import { listen } from './overlay-socket.js';

const kind = new URLSearchParams(location.search).get('kind');
const root = document.getElementById('goals');

async function draw() {
  const all = await readGoals();
  if (!all) return;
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

await draw();
root.dataset.ready = 'true';
listen('goals', (event) => { if (['channel_goals_changed', 'fund_goal_changed'].includes(event.t)) draw(); }, draw);
