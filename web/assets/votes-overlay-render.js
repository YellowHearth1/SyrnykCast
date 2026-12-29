// How the poll and the prediction look on the stream screen (В-473, В-474): shared by the page for OBS
// (votes-overlay.js) and the constructor of the scene (admin-scene-editor.js). `site` is the address
// viewers vote at. The strings are Ukrainian like the rest of the streamer's panel.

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

export function pollPlate(poll, site) {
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

export function predictionPlate(prediction, site) {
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
