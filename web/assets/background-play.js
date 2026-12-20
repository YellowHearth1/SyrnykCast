// Picture in picture and listening with the screen off (requirement В-583). Picture in picture
// keeps the stream in a small window over other programs. When nobody can see the page (another
// tab, another program, a locked phone) the player asks the server for the sound only, like music,
// and the picture comes back as soon as the page is seen again.
import { t } from './i18n.js';

// A quick look at another tab keeps the picture: bringing it back waits for a key frame.
const HIDDEN_TO_SOUND_MS = 15000;

/** Safari on iPhone and iPad has its own way to the small window. */
const safariPip = (video) => !document.pictureInPictureEnabled && typeof video.webkitSetPresentationMode === 'function';

const canPip = (video) => (document.pictureInPictureEnabled && !video.disablePictureInPicture)
  || Boolean(video.webkitSupportsPresentationMode?.('picture-in-picture'));

const inPip = (video) => document.pictureInPictureElement === video || video.webkitPresentationMode === 'picture-in-picture';

async function togglePip(video) {
  if (safariPip(video)) {
    video.webkitSetPresentationMode(inPip(video) ? 'inline' : 'picture-in-picture');
    return;
  }
  if (inPip(video)) await document.exitPictureInPicture();
  else await video.requestPictureInPicture();
}

/** The picture-in-picture button: shown only where the browser can do it, off until video plays. */
function setupPipButton(video, button, changed) {
  if (!canPip(video)) return;
  const label = t('pictureInPicture');
  button.title = label;
  button.setAttribute('aria-label', label);
  button.hidden = false;
  const show = () => {
    const on = inPip(video);
    button.setAttribute('aria-pressed', String(on));
    button.disabled = !on && video.readyState === 0;
  };
  button.addEventListener('click', () => togglePip(video).catch(() => {}));
  for (const name of ['enterpictureinpicture', 'leavepictureinpicture', 'webkitpresentationmodechanged']) {
    video.addEventListener(name, () => { show(); changed(); });
  }
  for (const name of ['loadedmetadata', 'emptied']) video.addEventListener(name, show);
  show();
  // Chrome may open the small window by itself when the viewer leaves the tab during a stream.
  try {
    navigator.mediaSession?.setActionHandler('enterpictureinpicture', () => video.requestPictureInPicture().catch(() => {}));
  } catch { /* this browser has no such action */ }
}

/** Connects the player to what the viewer can see: the tab, the small window. */
export function setupBackgroundPlay({ video, player, button }) {
  let timer = null;
  const seen = () => document.visibilityState === 'visible' || inPip(video);
  const changed = () => {
    clearTimeout(timer);
    if (seen()) player.setUnseen(false);
    else timer = setTimeout(() => player.setUnseen(!seen()), HIDDEN_TO_SOUND_MS);
  };
  document.addEventListener('visibilitychange', changed);
  setupPipButton(video, button, changed);
}

let shownInfo = '';

/** The stream's title, channel and picture on the lock screen and in the system's media controls. */
export function setMediaInfo({ title, channel, artwork }) {
  if (!('mediaSession' in navigator) || typeof MediaMetadata !== 'function') return;
  const info = JSON.stringify([title, channel, artwork]);
  if (info === shownInfo) return;
  shownInfo = info;
  navigator.mediaSession.metadata = new MediaMetadata({ title: title || channel, artist: channel, artwork: artwork ? [{ src: artwork }] : [] });
}
