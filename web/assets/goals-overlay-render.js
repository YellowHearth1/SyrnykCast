// How the goals look on the stream screen (В-571, В-746, В-629, В-628): shared by the page for OBS
// (goals-overlay.js) and the constructor of the scene (admin-scene-editor.js). The strings are
// Ukrainian like the rest of the streamer's panel.
import { api } from './common.js';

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
export function goalNode(goal) {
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

/** Every goal the streamer set, or null when the server did not answer. */
export async function readGoals() {
  const [channel, fund] = await Promise.all([api('/api/v1/channel-goals').catch(() => null), api('/api/v1/goal').catch(() => null)]);
  if (!channel) return null;
  return [
    ...channel.goals,
    ...(fund?.goal && fund.currency ? [fundAsGoal(fund.goal, fund.currency)] : []),
    ...(fund?.jar?.goal ? [jarAsGoal(fund.jar)] : []),
    ...(fund?.envelope?.goal && fund.envelope.raised != null ? [envelopeAsGoal(fund.envelope)] : []),
  ];
}
