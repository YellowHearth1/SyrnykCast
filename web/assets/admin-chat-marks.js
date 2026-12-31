// «Значки в чаті сайту» (В-705): the streamer places the platform logo and the role badges before
// names in the site's own chat. The viewers' pages need no code for it: the server writes one rule per
// placed badge into /theme.css (own_look.rs), and markTransform below says the same to the
// constructor and to the preview of the look.
import { el } from './common.js';
import { MARK_LABELS, markLines, marksCard } from './admin-marks.js';
import { nameMarks } from './chat.js';
import { NAME_HUES } from './name-colors.js';

const CAP = 'var(--cap-h, var(--cap-default))';
const selector = (key) => `:is(.msg, .notice-line) > ${key === 'logo' ? '.tag' : `.badge.${key}`}`;

/** The place of one badge as CSS; `none` also takes away what the saved look says on this page. */
export function markTransform(placement) {
  if (!placement) return 'none';
  const { dx = 0, dy = 0, scale = 100, rotate = 0 } = placement;
  return `translate(calc(${CAP} * ${dx / 100}), calc(${CAP} * ${dy / 100})) rotate(${rotate}deg) scale(${scale / 100})`;
}

/** Puts the badges of the site's chat inside `root` where `marks` say. */
export function placeSiteMarks(root, marks, keys = Object.keys(MARK_LABELS)) {
  for (const key of keys) for (const node of root.querySelectorAll(selector(key))) node.style.setProperty('transform', markTransform(marks?.[key]));
}

/**
 * The card in «Вигляд». `own` is the streamer's look being edited, `dress(root)` gives the lines the
 * colours, letters and sizes chosen on the page, `changed()` refreshes the preview.
 */
export function chatMarksCard({ own, dress, changed, save, updates, botName }) {
  return marksCard({
    title: 'Значки в чаті сайту',
    note: 'Переставте логотип платформи й значки ролей у чаті на вашому сайті: тягніть значок мишею чи пальцем, змінюйте розмір кутовою ручкою рамки, повертайте круглою ручкою над нею. Те саме роблять кнопки й поля під сценою. Поки нічого не змінено, значки стоять рівно з літерами імені. Чат для OBS має власні місця в розділі «Чат на екрані».',
    saved: 'Збережено. Глядачі побачать це, коли оновлять сторінку.',
    afterReset: 'Збережіть, щоб це побачили глядачі.',
    save, updates,
    scene: {
      marks: () => own.marks || {},
      set: (marks) => { own.marks = marks; changed(); },
      async draw(stage) {
        const lines = markLines(botName).map((message, index) => {
          const author = el('span', { class: 'author', text: message.author });
          author.dataset.hue = String(NAME_HUES[index * 2]);
          return el('div', { class: 'msg' }, ...nameMarks(message), author, `: ${message.text}`);
        });
        const root = el('div', { class: 'chat marks-scene' }, el('div', { class: 'messages' }, ...lines));
        stage.replaceChildren(root);
        await dress(root);
        placeSiteMarks(root, own.marks);
      },
      find: (stage) => Object.keys(MARK_LABELS).flatMap((key) => [...stage.querySelectorAll(selector(key))].map((node) => [key, node])),
      place: (stage, key) => placeSiteMarks(stage, own.marks, [key]),
    },
  });
}
