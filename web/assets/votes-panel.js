// Polls and predictions above the chat (В-473 and В-474): a compact card that
// shows the question, the answers with their share, the time left, and lets a signed-in viewer vote
// or bet channel points with one press. Loaded only while a poll or a prediction is on.
import { api, el, icon } from './common.js';
import { t, count, fill } from './i18n.js';

/** Seconds left as «1:05» or «0:09». */
const clockLeft = (endsAt) => {
  const left = Math.max(0, Math.round((endsAt - Date.now()) / 1000));
  return `${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}`;
};

function timer(endsAt, onEnd) {
  const node = el('span', { class: 'votes-timer', text: clockLeft(endsAt) });
  const tick = setInterval(() => {
    if (!node.isConnected) { clearInterval(tick); return; }
    node.textContent = clockLeft(endsAt);
    if (Date.now() >= endsAt) { clearInterval(tick); onEnd(); }
  }, 1000);
  return node;
}

/** A bar under an answer, as wide as its share. */
const bar = (percent) => {
  const fill = el('span', { class: 'votes-bar-fill' });
  fill.style.width = `${percent}%`;
  return el('span', { class: 'votes-bar', 'aria-hidden': 'true' }, fill);
};

function pollCard(chat, poll, reload) {
  const open = !poll.ended && Date.now() < poll.ends_at;
  const signedIn = Boolean(chat.viewer);
  const voted = poll.my_vote !== null && poll.my_vote !== undefined;
  const canBuy = open && signedIn && voted && poll.extra_vote_cost > 0;
  const status = el('p', { class: 'votes-note', role: 'status' });
  const amount = el('select', { 'aria-label': t('voteExtraCount') }, ...[1, 5, 10].map((n) => el('option', { value: String(n), text: `+${n}` })));
  const best = Math.max(...poll.answers.map((answer) => answer.votes));
  const answers = poll.answers.map((answer, index) => {
    const mine = poll.my_vote === index;
    const leading = !open && answer.votes > 0 && answer.votes === best;
    const label = el('span', { class: 'votes-answer-text' }, mine ? icon('check') : null, el('span', { text: answer.text }));
    const numbers = el('span', { class: 'votes-numbers', text: `${answer.percent} % · ${count(answer.votes, 'votes')}${answer.donated ? ` · ${fill('votesDonated', { n: answer.donated })}` : ''}` });
    const content = [el('span', { class: 'votes-answer-line' }, label, numbers), bar(answer.percent)];
    const clickable = open && signedIn && (!voted || canBuy);
    if (!clickable) return el('li', { class: `votes-answer${mine ? ' is-mine' : ''}${leading ? ' is-leading' : ''}` }, ...content);
    const button = el('button', { type: 'button', class: `votes-answer${mine ? ' is-mine' : ''}` }, ...content);
    button.addEventListener('click', async () => {
      button.disabled = true;
      const votes = voted ? Number(amount.value) : 1;
      try {
        await api('/api/v1/votes/poll/vote', { method: 'POST', body: { option: index, count: votes } });
        chat.loadPoints?.();
        await reload();
      } catch (error) { status.textContent = error.message; button.disabled = false; }
    });
    return el('li', {}, button);
  });
  const hint = !signedIn ? t('voteSignIn')
    : !open ? t('voteEnded')
      : !voted ? t('voteFree')
        : canBuy ? t('voteExtra').replace('{cost}', poll.extra_vote_text) : t('voteDone');
  return el('section', { class: 'votes-card', 'aria-label': t('pollTitle') },
    el('header', { class: 'votes-head' }, icon('forum-outline'), el('b', { text: t('pollTitle') }),
      open ? timer(poll.ends_at, reload) : el('span', { class: 'votes-timer', text: t('voteEndedShort') })),
    el('p', { class: 'votes-question', text: poll.question }),
    el('ul', { class: 'votes-answers' }, ...answers),
    el('div', { class: 'votes-foot' }, el('span', { class: 'votes-note', text: hint }), canBuy ? amount : null),
    status);
}

function predictionCard(chat, prediction, reload) {
  const open = prediction.state === 'open' && Date.now() < prediction.locks_at;
  const signedIn = Boolean(chat.viewer);
  const total = prediction.outcomes.reduce((sum, outcome) => sum + outcome.points, 0);
  const status = el('p', { class: 'votes-note', role: 'status' });
  const mine = prediction.my_bet;
  const amount = el('input', { type: 'number', min: 1, step: 1, value: '10', class: 'votes-amount', 'aria-label': t('betAmount') });
  const outcomes = prediction.outcomes.map((outcome, index) => {
    const share = total ? Math.round((outcome.points / total) * 100) : 0;
    const won = prediction.winner === index;
    const line = el('span', { class: 'votes-answer-line' },
      el('span', { class: 'votes-answer-text' }, won ? icon('trophy-outline') : null, el('span', { text: outcome.text })),
      el('span', { class: 'votes-numbers', text: `${outcome.points} · ${count(outcome.people, 'people')}` }));
    const canBet = open && signedIn && (!mine || mine[0] === index);
    if (!canBet) return el('li', { class: `votes-answer${won ? ' is-leading' : ''}${mine?.[0] === index ? ' is-mine' : ''}` }, line, bar(share));
    const button = el('button', { type: 'button', class: `votes-answer${mine?.[0] === index ? ' is-mine' : ''}` }, line, bar(share));
    button.addEventListener('click', async () => {
      button.disabled = true;
      try {
        await api('/api/v1/votes/prediction/bet', { method: 'POST', body: { outcome: index, amount: Number(amount.value) } });
        chat.loadPoints?.();
        await reload();
      } catch (error) { status.textContent = error.message; button.disabled = false; }
    });
    return el('li', {}, button);
  });
  const state = prediction.state === 'resolved' ? t('betResolved')
    : prediction.state === 'canceled' ? t('betCanceled')
      : !open ? t('betLocked')
        : !signedIn ? t('voteSignIn')
          : mine ? t('betMore') : t('betHow');
  return el('section', { class: 'votes-card', 'aria-label': t('predictionTitle') },
    el('header', { class: 'votes-head' }, icon('star-four-points-outline'), el('b', { text: t('predictionTitle') }),
      open ? timer(prediction.locks_at, reload) : null),
    el('p', { class: 'votes-question', text: prediction.title }),
    el('ul', { class: 'votes-answers' }, ...outcomes),
    el('div', { class: 'votes-foot' }, el('span', { class: 'votes-note', text: state }), open && signedIn ? amount : null),
    mine ? el('p', { class: 'votes-note', text: t('betMine').replace('{amount}', String(mine[1])).replace('{outcome}', prediction.outcomes[mine[0]]?.text || '') }) : null,
    status);
}

/** Where the viewer folded the choices away («Пізніше», В-635…В-637): kept for this tab only. */
const FOLDED_KEY = 'syrnyk-votes-folded';

/** Names what runs now, so a new poll or prediction unfolds again by itself. */
function runningKey(data) {
  return [data?.poll ? `p:${data.poll.question}:${data.poll.ends_at}` : '', data?.prediction ? `b:${data.prediction.title}:${data.prediction.locks_at}` : ''].join('|');
}

/** The folded choices: one line with what runs and its time left; pressing it opens them again. */
function foldedChip(data, unfold) {
  const poll = data.poll && !data.poll.ended && Date.now() < data.poll.ends_at ? data.poll : null;
  const prediction = data.prediction?.state === 'open' && Date.now() < data.prediction.locks_at ? data.prediction : null;
  const title = data.poll ? t('pollTitle') : t('predictionTitle');
  const endsAt = poll?.ends_at ?? prediction?.locks_at;
  return el('button', { type: 'button', class: 'votes-chip', 'aria-expanded': 'false', onclick: unfold },
    icon(data.poll ? 'forum-outline' : 'star-four-points-outline'), el('b', { text: title }),
    endsAt ? timer(endsAt, () => {}) : el('span', { class: 'votes-timer', text: t('voteEndedShort') }),
    el('span', { class: 'votes-chip-open', text: t('voteShow') }));
}

/** Choices already announced to screen readers on this page. */
const announced = new Set();

/**
 * Tells a screen reader once that a poll or prediction started (В-637): the cards' timers tick
 * every second, so the cards themselves are not a live region.
 */
function announce(data) {
  const news = [];
  if (data?.poll && !data.poll.ended) news.push([`p:${data.poll.question}:${data.poll.ends_at}`, t('voteAnnouncePoll').replace('{question}', data.poll.question)]);
  if (data?.prediction?.state === 'open') news.push([`b:${data.prediction.title}:${data.prediction.locks_at}`, t('voteAnnouncePrediction').replace('{question}', data.prediction.title)]);
  const fresh = news.filter(([key]) => !announced.has(key));
  if (!fresh.length) return;
  fresh.forEach(([key]) => announced.add(key));
  let region = document.getElementById('votes-announce');
  if (!region) {
    region = el('p', { id: 'votes-announce', class: 'visually-hidden', role: 'status', 'aria-live': 'polite' });
    document.body.append(region);
  }
  region.textContent = fresh.map(([, text]) => text).join(' ');
}

/**
 * Draws the running poll and prediction into the chat's box, or hides it when there is none.
 * `known` is the answer the caller has just read, so the page does not ask twice.
 */
export async function showVotes(chat, known) {
  const box = chat.votesBox;
  if (!box) return;
  const data = known !== undefined ? known : await api('/api/v1/votes').catch(() => null);
  const reload = () => showVotes(chat);
  const key = runningKey(data);
  const remember = (value) => { try { if (value) sessionStorage.setItem(FOLDED_KEY, value); else sessionStorage.removeItem(FOLDED_KEY); } catch { /* storage off */ } };
  let folded = '';
  try { folded = sessionStorage.getItem(FOLDED_KEY) || ''; } catch { folded = ''; }
  // The streamer chooses where the choice shows (В-636): above the chat, over the video, or both.
  const shown = chat.votesOverVideo ? data?.place?.over_video !== false : data?.place?.above_chat !== false;
  if (shown && !chat.votesOverVideo) announce(data);
  const cards = shown ? [data?.poll ? pollCard(chat, data.poll, reload) : null, data?.prediction ? predictionCard(chat, data.prediction, reload) : null].filter(Boolean) : [];
  box.hidden = !cards.length;
  if (!cards.length) { box.replaceChildren(); return; }
  if (folded === key) {
    box.replaceChildren(foldedChip(data, () => { remember(''); reload(); document.dispatchEvent(new Event('syrnyk-votes-folded')); }));
    box.classList.add('is-folded');
    return;
  }
  box.classList.remove('is-folded');
  // «Пізніше» folds every card into one line, so the chat keeps its room for the conversation.
  const later = el('button', { type: 'button', class: 'votes-later', 'aria-expanded': 'true', text: t('voteLater'), onclick: () => { remember(key); reload(); document.dispatchEvent(new Event('syrnyk-votes-folded')); } });
  box.replaceChildren(...cards, later);
}
