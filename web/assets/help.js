import { el, $ } from './common.js';
import { PROMPTS, PROMPTS_EN, buildPrompt } from './prompts.js';
import { language, t } from './i18n.js';

// The page is written in Ukrainian; every other language reads the English text, which comes
// from its own file so the Ukrainian page stays plain HTML.
const english = language !== 'uk';
if (english) {
  const text = await fetch('/assets/help-en.html').then((response) => (response.ok ? response.text() : '')).catch(() => '');
  const page = new DOMParser().parseFromString(`<main>${text}</main>`, 'text/html').querySelector('main');
  if (page?.querySelector('h1')) {
    $('main').replaceChildren(...page.childNodes);
    document.documentElement.lang = 'en';
    document.title = document.title.replace(/^[^·]+/, `${t('helpTitle')} `);
  } else {
    document.documentElement.lang = 'uk';
  }
} else {
  document.documentElement.lang = 'uk';
}

// Technical words get explanations for newcomers (В-495, В-496).
// The glossary (В-496) loads after the page's own code, so the page shows first; it marks the
// words already there and every word added later.
import('./glossary.js').then(({ watchTerms }) => watchTerms());

$('#prompts').append(...(english ? PROMPTS_EN : PROMPTS).map(([title, task]) => {
  const text = buildPrompt(task, english);
  const button = el('button', { type: 'button', text: t('copy'), onclick: () => navigator.clipboard.writeText(text).then(() => { button.textContent = t('copied'); }) });
  return el('div', { class: 'list-row' }, el('b', { class: 'grow', text: title }), button);
}));

// A link such as /help#bots opens that section instead of leaving it folded.
const openLinkedSection = () => {
  const target = location.hash.length > 1 ? document.getElementById(decodeURIComponent(location.hash.slice(1))) : null;
  if (target instanceof HTMLDetailsElement) { target.open = true; target.scrollIntoView(); }
};
openLinkedSection();
window.addEventListener('hashchange', openLinkedSection);
