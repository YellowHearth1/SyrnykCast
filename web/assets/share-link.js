// «Поділитися» for a recording or a clip: the system's own share window on a phone, a copied link
// on a computer.
import { el } from './common.js';
import { t } from './i18n.js';

/** A button that shares what `link()` returns at the moment of the press: `{ title, url }`. */
export function shareButton(link) {
  const button = el('button', { type: 'button', text: t('share'), onclick: async () => {
    const data = link();
    try {
      if (navigator.share) { await navigator.share(data); return; }
      await navigator.clipboard.writeText(data.url);
      button.textContent = t('linkCopied');
      setTimeout(() => { button.textContent = t('share'); }, 2500);
    } catch { /* The viewer closed the share window. */ }
  } });
  return button;
}
