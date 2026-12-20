// How long a chat message may be (requirements В-700, В-710). The message box counts the
// characters left as the server counts them and refuses a longer text before sending. Every
// message is shown whole: the server removes heavy characters itself and checks the limit again.
import { api } from './common.js';
import { t } from './i18n.js';

/** The limit of a new site, used until the server answers. */
export const DEFAULT_LIMIT = 1000;
/** The counter appears once this share of the limit is used. */
const COUNTER_FROM = 0.8;

/** Characters as the server counts them: code points, so an emoji with one code point is one. */
export const charCount = (text) => [...String(text ?? '').trim()].length;

/**
 * Shows «Лишилося знаків: N» in `counter` while `input` nears the site's limit. Returns `update`
 * for text set by code (it fires no input event) and `tooLong`, the refusal to show on sending,
 * or an empty string when the text fits.
 */
export function watchLength(input, counter) {
  let limit = DEFAULT_LIMIT;
  const update = () => {
    const left = limit - charCount(input.value);
    counter.hidden = left > limit * (1 - COUNTER_FROM);
    counter.classList.toggle('over', left < 0);
    counter.textContent = left < 0 ? t('charsOver').replace('{n}', -left) : t('charsLeft').replace('{n}', left);
  };
  input.addEventListener('input', update);
  api('/api/v1/chat/limits').then((limits) => {
    if (Number.isInteger(limits?.max_message_chars)) limit = limits.max_message_chars;
    update();
  }).catch(() => {});
  const tooLong = () => (charCount(input.value) > limit ? t('messageTooLong').replace('{max}', limit) : '');
  return { update, tooLong };
}
