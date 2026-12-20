// Channel goals as viewers see them (requirement В-571), like on Twitch: the streamer's words, a
// progress bar and how many are left. The money goal is the fundraising goal in fund-goal.js.
import { el } from './common.js';
import { fill, t } from './i18n.js';

/** One goal, as the server sends it (`kind`, `title`, `target`, `current`, `left`, `reached`). */
function goalBlock(goal) {
  const title = goal.title || t(goal.kind === 'subscribers' ? 'channelGoalSubscribers' : 'channelGoalFollowers');
  const shown = Math.min(goal.current, goal.target);
  const sum = fill('channelGoalProgress', { current: goal.current, target: goal.target });
  return el('div', { class: goal.reached ? 'fund-goal reached' : 'fund-goal', role: 'group', 'aria-label': title },
    el('b', { class: 'goal-title', text: title }),
    el('progress', { class: 'goal-bar', max: String(goal.target), value: String(shown), 'aria-label': sum }),
    el('small', { class: 'goal-sum', text: goal.reached ? `${sum}. ${t('channelGoalReached')}` : `${sum}. ${fill('channelGoalLeft', { left: goal.left })}` }));
}

/** The card with every goal, or null when the streamer set none. */
export function channelGoalsCard(goals) {
  if (!goals?.length) return null;
  return el('article', { class: 'panel support-board channel-goals-card' },
    el('h3', { text: t('channelGoalsTitle') }), ...goals.map(goalBlock));
}
