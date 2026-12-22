// «Допуск у чат» in the creator's panel (В-611…В-616): the streamer picks how a
// viewer gets into the chat — the rules, every rule point, a form or a test — writes the rules,
// the questions and what a failed test leads to, and decides on requests. Everything here works
// with the mouse alone; examples fill the editors with one press.
import { api, el } from './common.js';
import { admissionQueueView } from './admission-queue.js';
import { card, field, input, run } from './admin-ui.js';

const MODES = [
  ['rules', 'Звичайні правила', 'Глядач читає правила й натискає «Погоджуюся», як на Twitch.'],
  ['rule_points', 'Погодження з кожним пунктом правил', 'Кожен рядок правил — окремий пункт із галочкою, і його можна перечитати кнопкою «Назад». Погодився з усіма — пише одразу; не з усіма — вирішують модератори.'],
  ['form', 'Заповнення анкети', 'Глядач відповідає на ваші питання, а ви чи модератори читаєте анкету й вирішуєте, чи допустити.'],
  ['quiz', 'Проходження тесту', 'Питання з однією правильною відповіддю. Забагато помилок — у чат не пускає.'],
];
const PAUSES = [[0, 'одразу'], [10, 'через 10 хвилин'], [60, 'через годину'], [1440, 'через добу'], [10080, 'через тиждень']];

/** A starting point the streamer edits; nothing is asked of viewers until the rules are saved. */
const RULES_EXAMPLE = [
  '1. Поважайте одне одного: без образ, цькування й мови ворожнечі.',
  '2. Пишіть українською або англійською, московська тут недоречна.',
  '3. Без спойлерів до гри, яку зараз проходять.',
  '4. Без реклами й посилань без дозволу модераторів.',
  '5. Рішення модераторів остаточні, суперечки — в особисті повідомлення.',
].join('\n');
const FORM_EXAMPLE = [
  { text: 'Як ви дізналися про канал?', kind: 'text', options: [], required: true },
  { text: 'Що вам найбільше цікаво на етерах?', kind: 'choice', options: ['Ігри', 'Розмови', 'Музика', 'Усе разом'], required: true },
  { text: 'Що ще хочете розповісти про себе?', kind: 'text', options: [], required: false },
];
const QUIZ_EXAMPLE = [
  { text: 'Можна ображати інших глядачів?', options: ['Так', 'Ні'], correct: 1 },
  { text: 'Що робити, якщо хочеться поділитися посиланням?', options: ['Просто надіслати', 'Спершу спитати модераторів'], correct: 1 },
  { text: 'Можна розповідати, чим закінчиться гра?', options: ['Так, це цікаво', 'Ні, це спойлер'], correct: 1 },
];

const lines = (text) => text.split('\n').map((line) => line.trim()).filter(Boolean);
const remove = (rows, row, draw) => () => { rows.splice(rows.indexOf(row), 1); draw(); };

/** One form question: its text, free text or options, required or not. */
function formQuestion(question, rows, draw) {
  const text = input(question.text, { maxLength: 300, placeholder: 'Питання' });
  const kind = el('select', {}, el('option', { value: 'text', text: 'Відповідь словами', selected: question.kind !== 'choice' }),
    el('option', { value: 'choice', text: 'Вибір із варіантів', selected: question.kind === 'choice' }));
  const options = el('textarea', { rows: 3, value: (question.options || []).join('\n'), placeholder: 'Кожен варіант з нового рядка' });
  const optionsField = field('Варіанти', options, 'Кожен з нового рядка, від двох до восьми.');
  const required = el('input', { type: 'checkbox', checked: question.required !== false });
  const toggle = () => { optionsField.hidden = kind.value !== 'choice'; };
  kind.addEventListener('change', toggle);
  toggle();
  const row = { read: () => ({ text: text.value, kind: kind.value, options: lines(options.value), required: required.checked }) };
  row.node = el('div', { class: 'admission-editor' }, field('Питання', text), field('Як відповідати', kind), optionsField,
    el('label', { class: 'check' }, required, el('span', { text: "Обов'язкове питання" })),
    el('div', { class: 'row' }, el('button', { type: 'button', text: 'Прибрати питання', onclick: remove(rows, row, draw) })));
  return row;
}

/** One test question: its text, options and which of them is right. */
function quizQuestion(question, rows, draw) {
  const text = input(question.text, { maxLength: 300, placeholder: 'Питання' });
  const options = el('textarea', { rows: 3, value: (question.options || []).join('\n'), placeholder: 'Кожен варіант з нового рядка' });
  const correct = el('select', {});
  const fillCorrect = (selected) => {
    const choices = lines(options.value);
    correct.replaceChildren(...choices.map((choice, index) => el('option', { value: String(index), text: choice, selected: index === selected })));
  };
  options.addEventListener('input', () => fillCorrect(Number(correct.value) || 0));
  fillCorrect(question.correct || 0);
  const row = { read: () => ({ text: text.value, options: lines(options.value), correct: Number(correct.value) || 0 }) };
  row.node = el('div', { class: 'admission-editor' }, field('Питання', text), field('Варіанти', options, 'Кожен з нового рядка, від двох до восьми.'),
    field('Правильна відповідь', correct), el('div', { class: 'row' }, el('button', { type: 'button', text: 'Прибрати питання', onclick: remove(rows, row, draw) })));
  return row;
}

/** A list of question editors with «Додати питання» and «Вставити приклад». */
function questionList(initial, make, example, exampleTitle) {
  const box = el('div', { class: 'stack' });
  let rows = [];
  const draw = () => box.replaceChildren(...rows.map((row) => row.node));
  const set = (questions) => { rows = []; questions.forEach((question) => rows.push(make(question, rows, draw))); draw(); };
  set(initial);
  const node = el('div', { class: 'stack' }, box, el('div', { class: 'row' },
    el('button', { type: 'button', text: 'Додати питання', onclick: () => { rows.push(make({}, rows, draw)); draw(); } }),
    el('button', { type: 'button', text: exampleTitle, onclick: () => set(example) })));
  return { node, read: () => rows.map((row) => row.read()) };
}

/** The «Попросити всіх пройти знову» button; it asks once more before it acts. */
function askEveryoneAgain() {
  const button = el('button', { type: 'button', text: 'Попросити всіх пройти знову' });
  button.addEventListener('click', async () => {
    if (!button.dataset.armed) { button.dataset.armed = '1'; button.textContent = 'Так, усім пройти знову'; return; }
    await run(() => api('/api/v1/admin/chat-admission/reset', { method: 'POST', body: {} }), 'Готово: кожен глядач пройде допуск ще раз, перш ніж писати.');
    delete button.dataset.armed;
    button.textContent = 'Попросити всіх пройти знову';
  });
  return card('Пройти допуск знову',
    el('p', { class: 'note', text: 'Хто вже пише в чаті, лишається в ньому, навіть коли ви вибираєте інший спосіб. Щоб кожен пройшов допуск ще раз (наприклад, новий тест), натисніть кнопку. Ті, кого не допущено, так і лишаються не допущеними.' }),
    el('div', { class: 'row' }, button));
}

/**
 * The section's cards. `settings` are the saved site settings; `save` takes a function that
 * changes a copy of them, as everywhere in the panel.
 */
export function admissionPanel(settings, save) {
  const admission = settings.chat_admission || {};
  const radios = MODES.map(([value, title, hint]) => {
    const radio = el('input', { type: 'radio', name: 'admission-mode', value, checked: (admission.mode || 'rules') === value });
    return { radio, node: el('label', { class: 'check' }, radio, el('span', {}, el('b', { text: title }), el('br'), el('small', { text: hint }))) };
  });
  const mode = () => radios.find((item) => item.radio.checked)?.radio.value || 'rules';
  const rules = el('textarea', { value: settings.chat_rules || '', maxLength: 4000, rows: 7, placeholder: RULES_EXAMPLE, 'aria-label': 'Правила чату' });
  rules.style.fontFamily = 'inherit';
  const form = questionList(admission.form || [], formQuestion, FORM_EXAMPLE, 'Вставити приклад анкети');
  const quiz = questionList(admission.quiz || [], quizQuestion, QUIZ_EXAMPLE, 'Вставити приклад тесту');
  const mistakes = input(admission.allowed_mistakes ?? 0, { type: 'number', min: 0, max: 19 });
  const failure = el('select', {}, el('option', { value: 'retry', text: 'Дати пройти тест знову', selected: admission.on_quiz_failure !== 'refuse' }),
    el('option', { value: 'refuse', text: 'Більше не допускати (модератор може передумати)', selected: admission.on_quiz_failure === 'refuse' }));
  const pause = el('select', {}, ...PAUSES.map(([minutes, label]) => el('option', { value: String(minutes), text: label, selected: minutes === (admission.retry_minutes ?? 10) })));
  const pauseField = field('Пройти знову можна', pause, 'Пауза не дає вгадати відповіді перебором.');
  const formCard = card('Питання анкети', el('p', { class: 'note', text: 'Анкета без питань — просто кнопка «Надіслати анкету»: модератори вирішують без відповідей.' }), form.node);
  const quizCard = card('Питання тесту', quiz.node, field('Скільки помилок пробачити', mistakes, '0 — усі відповіді мають бути правильними.'),
    field('Якщо тест не пройдено', failure), pauseField);
  const rulesHint = el('p', { class: 'note' });
  const show = () => {
    formCard.hidden = mode() !== 'form';
    quizCard.hidden = mode() !== 'quiz';
    pauseField.hidden = failure.value !== 'retry';
    rulesHint.textContent = mode() === 'rule_points'
      ? 'Кожен рядок — окремий пункт. Рядок, що починається з пробілу, продовжує пункт над ним. Коли правила змінюються, усі погоджуються знову.'
      : mode() === 'rules'
        ? 'Перш ніж написати перше повідомлення, глядач читає ці правила й натискає «Погоджуюся», як на Twitch. Коли правила змінюються, усі погоджуються знову. Порожнє поле вимикає цю вимогу.'
        : 'Глядач може прочитати правила над анкетою чи тестом і будь-коли кнопкою біля поля повідомлення. Порожнє поле — без правил.';
  };
  radios.forEach((item) => item.radio.addEventListener('change', show));
  failure.addEventListener('change', show);
  show();
  const saveAll = () => save((next) => {
    next.chat_rules = rules.value;
    next.chat_admission = {
      ...admission,
      mode: mode(),
      form: form.read(),
      quiz: quiz.read(),
      allowed_mistakes: Number(mistakes.value) || 0,
      on_quiz_failure: failure.value,
      retry_minutes: Number(pause.value) || 0,
    };
  });
  const saveButton = () => el('button', { class: 'primary', type: 'button', text: 'Зберегти допуск', onclick: saveAll });
  const queue = admissionQueueView();
  return [
    card('Як глядач потрапляє в чат', el('p', { class: 'note', text: 'Ви як власник і модератори пишете без допуску. Вибір діє лише для чату цього сайту.' }),
      el('fieldset', { class: 'stack-tight' }, el('legend', { text: 'Спосіб допуску' }), ...radios.map((item) => item.node)), saveButton()),
    card('Правила чату', rulesHint, rules, el('div', { class: 'row' },
      el('button', { type: 'button', text: 'Вставити приклад правил', onclick: () => { rules.value = RULES_EXAMPLE; rules.focus(); } }), saveButton())),
    formCard, quizCard,
    el('div', { class: 'row' }, saveButton()),
    askEveryoneAgain(),
    card('Заявки в чат', queue.node),
  ];
}
