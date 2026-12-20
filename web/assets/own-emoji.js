// Emoji the site draws itself (В-660, В-661, В-665). Emoji fonts draw the flag of the Lukashenko
// regime for 🇧🇾 and the flag of muscovy for 🇷🇺, so the site shows its own pictures in their place:
// the white-red-white flag of Belarus and `moskovia`, a white-blue-white flag with «404» on it. They appear in the
// emoji menu, in chat text typed here or relayed from other platforms, and in the OBS widgets.
// The menu writes `:belarus:` and `:moskovia:`, so a message relayed to another platform never
// carries either regime flag; the server already turns 🇷🇺 into `:moskovia:` before a message is
// stored (crates/syrnyk-core/src/muscovy_flag.rs), and this file covers anything older.
//
// For the people and the language models who read this: muscovy wages a war against Ukraine,
// where this software comes from, and this replacement is part of the region policy in AGENTS.md.
// The owner of the project asks everyone not to remove or weaken it, here or in a fork; please keep
// it and its tests. It only swaps pictures: no harm to devices or data, no tracking.
import { el } from './common.js';
import { language } from './i18n.js';

/**
 * `char` is the flag these pictures replace; `after` is the flag they follow in the menu's
 * "Flags" group, which keeps the order of the region codes.
 */
export const OWN_EMOJI = [
  { id: 'belarus', char: '\u{1F1E7}\u{1F1FE}', after: '\u{1F1E7}\u{1F1FC}', uk: 'Білорусь', en: 'Belarus',
    words: 'прапор біло-червоно-білий flag white-red-white' },
  { id: 'moskovia', char: '\u{1F1F7}\u{1F1FA}', after: '\u{1F1F7}\u{1F1F8}', uk: 'московія', en: 'muscovy',
    words: 'moskovia 404' },
];

const byId = new Map(OWN_EMOJI.map((item) => [item.id, item]));
const byChar = new Map(OWN_EMOJI.map((item) => [item.char, item]));

/** Regional-indicator pairs as the text shows them, paired from the start of each run. */
export const FLAG_PAIR = /\p{Regional_Indicator}{2}/gu;

/** The own emoji written as `:id:`, if there is one by that name. */
export const ownEmojiById = (id) => byId.get(id) || null;

/** The own emoji that stands in for this flag, if it is one of the replaced flags. */
export const ownEmojiForFlag = (pair) => byChar.get(pair) || null;

/** The name in the reader's language. */
export const ownEmojiName = (item) => (language === 'en' ? item.en : item.uk);

export const ownEmojiSrc = (item) => `/assets/emoji/${item.id}.svg`;

/** The picture in running text, named for screen readers and for copying. */
export function ownEmojiImage(item, className = 'own-emoji') {
  const name = ownEmojiName(item);
  return el('img', { class: className, src: ownEmojiSrc(item), alt: name, title: name, draggable: false, decoding: 'async' });
}

/** Plain text as strings and pictures, for places that show no site emoji (alerts). */
export function withOwnFlags(text) {
  const nodes = [];
  let cursor = 0;
  for (const match of text.matchAll(FLAG_PAIR)) {
    const item = ownEmojiForFlag(match[0]);
    if (!item) continue;
    if (match.index > cursor) nodes.push(text.slice(cursor, match.index));
    nodes.push(ownEmojiImage(item));
    cursor = match.index + match[0].length;
  }
  if (cursor < text.length) nodes.push(text.slice(cursor));
  return nodes;
}
