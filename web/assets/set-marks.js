// The author's marks on stickers and emoji as viewers see them (В-767…В-769). A picture without
// «Вільне до завантаження» is protected: the page offers no «Save image» on it and it cannot be
// dragged out of the chat. That only makes copying harder (a screenshot still works); nothing is
// tracked and nothing is sent anywhere. A free picture gets a «Download» link instead, and
// «Зроблено за допомогою ШІ» goes into its tooltip.
import { el } from './common.js';
import { t } from './i18n.js';

/** The marks a picture shows: its own and its set's. */
export const shownMarks = (own, set) => ({
  free_download: Boolean(own?.free_download || set?.free_download),
  ai_made: Boolean(own?.ai_made || set?.ai_made),
});

/** A tooltip that tells the AI mark. */
export const markedTitle = (name, marks) => (marks?.ai_made ? `${name} · ${t('markAiMade')}` : name);

/** Takes «Save image» and dragging away from a protected picture; returns the picture. */
export function guardPicture(img, marks) {
  if (marks?.free_download) return img;
  img.draggable = false;
  img.addEventListener('contextmenu', (event) => event.preventDefault());
  return img;
}

/** The link that saves a free picture under its name. */
export const downloadLink = (hash, name) => el('a', { class: 'button', href: `/avatars/${hash}`, download: name, text: t('markDownload') });
