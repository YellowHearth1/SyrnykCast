// «Вручну» → «Ручне налаштування» (В-757): every setting and setup step has the easy way (a wizard,
// a ready script, automatic detection) and, next to it, a manual way for that one item. There is no
// global «expert mode»: each card or step carries its own panel. The panel shows what the easy way
// set up (values, files, commands, services), the current state and the checks, and how to change
// all of it by hand, so a problem that appears later can be found and fixed there.
import { el } from './common.js';
import { t } from './i18n.js';

/** A command or a path in a box, with a button that copies it. */
export function codeLine(text) {
  const copy = el('button', { type: 'button', text: t('manualCopy') });
  copy.addEventListener('click', () => {
    navigator.clipboard.writeText(text).then(() => { copy.textContent = t('copied'); }, () => {});
  });
  return el('div', { class: 'manual-code' }, el('code', { class: 'code', text }), copy);
}

function section(titleKey, ...content) {
  const items = content.flat().filter((item) => item !== null && item !== undefined && item !== '');
  return items.length ? el('section', { class: 'stack manual-section' }, el('h4', { text: t(titleKey) }), ...items) : null;
}

/** `[label, value]` pairs as a list of terms and values. */
function values(rows) {
  const shown = rows.filter(([, value]) => value !== null && value !== undefined && value !== '');
  return shown.length ? el('dl', { class: 'manual-values' }, ...shown.flatMap(([label, value]) => [el('dt', { text: label }), el('dd', { text: String(value) })])) : null;
}

const LEVEL = { ok: ['ok', 'checkOk'], warn: ['bad', 'checkWarn'], error: ['bad', 'checkBad'], info: ['', 'checkNote'] };

/** Check results, the same as the setup wizard shows them. */
export function checkList(checks) {
  return checks.map((item) => {
    const [style, key] = LEVEL[item.level] || LEVEL.info;
    return el('div', { class: 'list-row' }, el('span', { class: `pill ${style}`, text: t(key) }),
      el('div', { class: 'grow' }, el('b', { text: item.title }), item.detail ? el('p', { class: 'note', text: item.detail }) : null));
  });
}

/**
 * The «Вручну» button with its «Ручне налаштування» panel, for one item.
 *
 * - `did`: `[label, value]` pairs the easy way chose;
 * - `files`, `commands`: paths and commands it wrote or runs (each gets a copy button);
 * - `services`: programs and services it relies on;
 * - `state`: `[label, value]` pairs of what is true now;
 * - `checks`: `{level, title, detail}` results;
 * - `change`: paragraphs (strings) or elements, such as fields, to change everything by hand.
 */
export function manualPanel({ did = [], files = [], commands = [], services = [], state = [], checks = [], change = [] }) {
  const body = el('div', { class: 'stack manual-body' },
    el('h3', { text: t('manualTitle') }),
    section('manualDid', values(did),
      files.length ? [el('p', { class: 'note', text: t('manualFiles') }), ...files.map(codeLine)] : null,
      commands.length ? [el('p', { class: 'note', text: t('manualCommands') }), ...commands.map(codeLine)] : null,
      services.length ? el('p', { text: `${t('manualServices')}: ${services.join(', ')}` }) : null),
    section('manualState', values(state)),
    section('manualChecks', checkList(checks)),
    section('manualChange', change.map((item) => (typeof item === 'string' ? el('p', { text: item }) : item))));
  return el('details', { class: 'manual' }, el('summary', { text: t('manual') }), body);
}
