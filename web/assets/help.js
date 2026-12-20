import { el, $ } from './common.js';
import { watchTerms } from './glossary.js';
import { PROMPTS, buildPrompt } from './prompts.js';

// Technical words get explanations for newcomers (В-495, В-496).
watchTerms();

$('#prompts').append(...PROMPTS.map(([title, task]) => {
  const text = buildPrompt(task);
  const button = el('button', { type: 'button', text: 'Скопіювати', onclick: () => navigator.clipboard.writeText(text).then(() => { button.textContent = 'Скопійовано'; }) });
  return el('div', { class: 'list-row' }, el('b', { class: 'grow', text: title }), button);
}));

// A link such as /help#bots opens that section instead of leaving it folded.
const openLinkedSection = () => {
  const target = location.hash.length > 1 ? document.getElementById(decodeURIComponent(location.hash.slice(1))) : null;
  if (target instanceof HTMLDetailsElement) { target.open = true; target.scrollIntoView(); }
};
openLinkedSection();
window.addEventListener('hashchange', openLinkedSection);
