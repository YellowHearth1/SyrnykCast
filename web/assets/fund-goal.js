// The channel's fundraising goal as viewers see it (requirement В-746): the streamer's words, how
// much is raised of how much in the site's own currency, and what happens when it is reached.
import { el } from './common.js';
import { t, money } from './i18n.js';

/**
 * A small block with the goal's progress, or null when there is no goal. `goal` is what the
 * server sends (`title`, `target`, `raised`, `percent`, `reached`); `currency` names the money.
 */
export function goalBlock(goal, currency) {
  if (!goal || !currency) return null;
  const raised = Math.max(0, Math.min(goal.raised, goal.target));
  const sum = t('goalProgress').replace('{raised}', money(raised, currency)).replace('{target}', money(goal.target, currency));
  const bar = el('progress', { class: 'goal-bar', max: String(goal.target), value: String(raised), 'aria-label': sum });
  return el('div', { class: goal.reached ? 'fund-goal reached' : 'fund-goal', role: 'group', 'aria-label': t('goalTitle') },
    el('b', { class: 'goal-title', text: goal.title || t('goalTitle') }),
    bar,
    el('small', { class: 'goal-sum', text: goal.reached ? t('goalReached') : `${sum}. ${t('goalPromise')}` }));
}
