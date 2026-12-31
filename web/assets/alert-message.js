// The words of a donation or a message on an alert in OBS. The chat shows a donor's words whole, but
// an alert is on the stream for seconds and has to fit the scene, so it shows their beginning.

/** Longest text on an alert: as long as a Twitch message, about nine lines of an ordinary card. */
export const ALERT_CHARS = 500;
/** How far back a cut looks for the end of a word. */
const WORD_SEARCH = 40;

/** `text` for an alert: whole when it fits, otherwise ending at a word with «…». */
export function alertWords(text) {
  const signs = [...new Intl.Segmenter('uk', { granularity: 'grapheme' }).segment(String(text ?? ''))].map((part) => part.segment);
  if (signs.length <= ALERT_CHARS) return String(text ?? '');
  let cut = ALERT_CHARS - 1;
  const space = signs.slice(cut - WORD_SEARCH, cut + 1).findLastIndex((sign) => /^\s$/u.test(sign));
  if (space > 0) cut = cut - WORD_SEARCH + space;
  return `${signs.slice(0, cut).join('').trimEnd()}…`;
}
