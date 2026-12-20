// Getting into the chat: the rule points one by one, the streamer's form or
// the test, and where the viewer stands. Shown above the message box like the plain rules card;
// the code loads only when somebody who still has to pass presses the box.
import { api, el, icon } from './common.js';
import { t } from './i18n.js';

const clock = new Intl.DateTimeFormat(document.documentElement.lang || 'uk', { hour: '2-digit', minute: '2-digit' });
const fill = (key, values) => Object.entries(values).reduce((text, [name, value]) => text.replace(`{${name}}`, value), t(key));

function frame(card, ...body) {
  card.replaceChildren(el('h3', {}, icon('book-open-outline'), el('span', { text: t('admissionTitle') })), ...body);
  card.querySelector('button, input, textarea')?.focus();
}

const closeButton = (card) => el('button', { type: 'button', text: t('close'), onclick: () => card.remove() });

/** The streamer's rules as a fold-out above the form or the test, so they can be read first. */
function rulesFold(details) {
  if (!details.rules) return null;
  return el('details', { class: 'admission-rules' }, el('summary', { text: t('rulesTitle') }), el('p', { class: 'rules-text', text: details.rules }));
}

/** Sends what the viewer answered and shows the outcome. */
async function send(chat, card, details, body, error) {
  error.hidden = true;
  try {
    const result = await api('/api/v1/chat/admission', { method: 'POST', body: { version: details.version, ...body } });
    chat.admission = { mode: details.mode, gate: result.gate };
    if (result.gate.state === 'open') {
      card.remove();
      chat.showNotice(t('admissionWelcome'));
      chat.input.focus();
      return;
    }
    render(chat, card, { ...details, gate: result.gate, mistakes: result.mistakes });
  } catch (failure) {
    error.textContent = failure.message;
    error.hidden = false;
  }
}

/** Every rule point on its own page with a box, «Назад» to read the previous one, and a summary. */
function rulePoints(chat, card, details) {
  const points = details.points;
  const agreed = points.map(() => false);
  const error = el('p', { class: 'err', hidden: true });
  const page = (index) => {
    if (index >= points.length) { summary(); return; }
    const box = el('input', { type: 'checkbox', checked: agreed[index], onchange: () => { agreed[index] = box.checked; } });
    frame(card,
      el('p', { class: 'note', text: fill('admissionPoint', { n: index + 1, total: points.length }) }),
      el('progress', { max: points.length, value: index + 1 }),
      el('p', { class: 'rules-text', text: points[index] }),
      el('label', { class: 'check' }, box, el('span', { text: t('admissionAgreePoint') })),
      el('div', { class: 'row' },
        el('button', { type: 'button', text: t('admissionBack'), disabled: index === 0, onclick: () => page(index - 1) }),
        el('button', { type: 'button', class: 'primary', text: t('next'), onclick: () => page(index + 1) })));
  };
  const summary = () => {
    const declined = agreed.map((value, index) => (value ? null : index + 1)).filter(Boolean);
    frame(card,
      el('p', { class: 'note', text: `${t('admissionAllPoints')}. ${t('admissionAllPointsHint')}` }),
      el('ul', { class: 'admission-points' }, ...points.map((point, index) => el('li', {},
        el('button', { type: 'button', class: 'link-button', onclick: () => page(index) },
          el('span', { class: agreed[index] ? 'mark good' : 'mark err', text: agreed[index] ? '✓' : '✗', 'aria-hidden': 'true' }),
          // Rules are usually numbered by the streamer; a number is added only where they are not.
          el('span', { text: /^\d/.test(point) ? point : `${index + 1}. ${point}` }))))),
      el('p', { class: declined.length ? 'note warn' : 'note', text: declined.length ? fill('admissionDeclinedNote', { list: declined.join(', ') }) : t('admissionAllAgreed') }),
      error,
      el('div', { class: 'row' },
        el('button', { type: 'button', text: t('admissionBack'), onclick: () => page(points.length - 1) }),
        el('button', { type: 'button', class: 'primary', text: t('admissionSend'), onclick: () => send(chat, card, details, { agreed }, error) })));
  };
  page(0);
}

/** One question as a field: free text, or options to pick from. */
function questionField(question, index, quiz) {
  const title = `${index + 1}. ${question.text}`;
  if (question.kind === 'text') {
    const area = el('textarea', { rows: 2, maxLength: 1000, required: question.required });
    const label = el('label', { class: 'admission-question' }, el('span', { text: question.required ? title : `${title} (${t('admissionOptional')})` }), area);
    return { node: label, read: () => ({ text: area.value }) };
  }
  const name = `admission-${quiz ? 'quiz' : 'form'}-${index}`;
  const radios = question.options.map((option, choice) => {
    const radio = el('input', { type: 'radio', name, value: String(choice) });
    return { radio, node: el('label', { class: 'check' }, radio, el('span', { text: option })) };
  });
  const legend = question.required || quiz ? title : `${title} (${t('admissionOptional')})`;
  const node = el('fieldset', { class: 'admission-question' }, el('legend', { text: legend }), ...radios.map((item) => item.node));
  return { node, read: () => { const picked = radios.findIndex((item) => item.radio.checked); return { choice: picked < 0 ? null : picked }; } };
}

/** The form or the test: all questions on one page, then one button. */
function questions(chat, card, details, notes) {
  const quiz = details.mode === 'quiz';
  const fields = details.questions.map((question, index) => questionField(question, index, quiz));
  const error = el('p', { class: 'err', hidden: true });
  const intro = quiz
    ? [t('admissionQuizIntro'), details.allowed_mistakes ? fill('admissionQuizMistakes', { count: details.allowed_mistakes }) : ''].join(' ')
    : t('admissionFormIntro');
  frame(card, ...notes, el('p', { class: 'note', text: intro }), rulesFold(details), ...fields.map((field) => field.node), error,
    el('div', { class: 'row' },
      el('button', { type: 'button', text: t('close'), onclick: () => card.remove() }),
      el('button', { type: 'button', class: 'primary', text: quiz ? t('admissionCheck') : t('admissionSendForm'), onclick: () => send(chat, card, details, { answers: fields.map((field) => field.read()) }, error) })));
}

function render(chat, card, details) {
  const { gate } = details;
  const say = (text, kind = 'note') => frame(card, el('p', { class: kind, text }), el('div', { class: 'row' }, closeButton(card)));
  if (gate.state === 'open') { card.remove(); return; }
  if (gate.state === 'pending') { say(t('admissionPending')); return; }
  if (gate.state === 'refused') { say(t('admissionRefused'), 'err'); return; }
  const notes = [];
  if (gate.state === 'rejected') notes.push(el('p', { class: 'note warn', text: t('admissionRejected') }));
  if (gate.state === 'failed') {
    const failed = details.mistakes === undefined ? '' : `${fill('admissionFailed', { count: details.mistakes })} `;
    if (gate.retry_at > Date.now()) { say(`${failed}${fill('admissionRetryAt', { time: clock.format(new Date(gate.retry_at)) })}`, 'note warn'); return; }
    notes.push(el('p', { class: 'note warn', text: `${failed}${t('admissionRetryNow')}` }));
  }
  if (details.mode === 'rule_points') {
    if (notes.length) frame(card, ...notes, el('div', { class: 'row' }, el('button', { type: 'button', class: 'primary', text: t('next'), onclick: () => rulePoints(chat, card, details) })));
    else rulePoints(chat, card, details);
    return;
  }
  questions(chat, card, details, notes);
}

/** Opens the card above the message box with whatever the viewer has to do now. */
export async function showAdmission(chat) {
  const composer = chat.form.closest('.composer');
  composer.querySelector('.rules-card')?.remove();
  const card = el('section', { class: 'rules-card admission-card', role: 'dialog', 'aria-label': t('admissionTitle') });
  composer.append(card);
  try {
    const details = await api('/api/v1/chat/admission');
    chat.admission = { mode: details.mode, gate: details.gate };
    render(chat, card, details);
  } catch (failure) {
    frame(card, el('p', { class: 'err', text: failure.message || t('admissionLoadFailed') }), el('div', { class: 'row' }, closeButton(card)));
  }
}
