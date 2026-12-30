// Chapters of a recording: the games of the broadcast and the moments marked in it, as buttons
// under the player. A press goes there; the one on the screen is marked.
import { el } from './common.js';
import { t } from './i18n.js';
import { clock } from './recording-player.js';

/** The number of the chapter that `time` falls into, or -1 before the first one. */
export function chapterAt(chapters, time) {
  // A jump lands a hair before the asked second.
  return chapters.findLastIndex((chapter) => chapter.at <= time + 0.25);
}

export const chapterName = (chapter) => chapter.name || t(chapter.game ? 'recChapterNoGame' : 'recChapterMoment');

/**
 * The chapters as lines for a video's description: YouTube makes chapters of such lines when the
 * first one stands at 0:00.
 */
export function chapterLines(chapters) {
  const lines = chapters.map((chapter) => `${clock(chapter.at)} ${chapterName(chapter)}`);
  if (chapters.length && Math.floor(chapters[0].at) > 0) lines.unshift(`${clock(0)} ${t('recChapterStart')}`);
  return lines.join('\n');
}

function copyButton(chapters) {
  const button = el('button', { type: 'button', text: t('recChaptersCopy'), onclick: async () => {
    try {
      await navigator.clipboard.writeText(chapterLines(chapters));
      button.textContent = t('copied');
      setTimeout(() => { button.textContent = t('recChaptersCopy'); }, 2500);
    } catch { /* The browser does not let the page copy. */ }
  } });
  return button;
}

/** The list for `box`; returns what to call with the player's time. */
export function showChapters(box, chapters, seek) {
  box.hidden = !chapters.length;
  const buttons = chapters.map((chapter) => el('button', { type: 'button', class: 'recording-chapter', onclick: () => seek(chapter.at) },
    el('small', { text: clock(chapter.at) }), el('span', { text: chapterName(chapter) })));
  box.replaceChildren(el('div', { class: 'recording-chapters-title' }, el('h3', { text: t('recChapters') }), copyButton(chapters)), el('ol', {}, ...buttons.map((button) => el('li', {}, button))));
  let current = -1;
  return (time) => {
    const now = chapterAt(chapters, time);
    if (now === current) return;
    buttons[current]?.removeAttribute('aria-current');
    buttons[now]?.setAttribute('aria-current', 'true');
    current = now;
  };
}
