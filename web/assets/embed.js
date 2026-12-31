// The player on other sites (/embed). The owner names the sites that may show it («Програвач на
// інших сайтах»); the browser refuses every other one. In a frame of another site the browser sends
// no sign-in, so here is only the picture, the sound and a link to the site with everything else.
import { guardRegion } from './region-gate.js';
import { $, api, setIcon } from './common.js';
import { t } from './i18n.js';
import { Player } from './player.js';
import { fullScreen, playerKeys, press } from './player-keys.js';

/** How often the frame asks whether the channel is live; the spread keeps many frames apart. */
const STATUS_MS = 10_000;

guardRegion();

const video = $('#video');
const player = new Player({ video, message: $('#player-message'), frame: $('#player') });
const site = $('#site');

function setupSound() {
  const button = $('#sound');
  const show = () => {
    const label = video.muted ? t('unmute') : t('mute');
    setIcon(button, video.muted ? 'volume-off' : 'volume-high');
    button.setAttribute('aria-label', label);
    button.title = label;
  };
  button.addEventListener('click', () => { video.muted = !video.muted; video.play().catch(() => {}); });
  video.addEventListener('volumechange', show);
  show();
}

function setupFullscreen() {
  const button = $('#fullscreen');
  // The other site decides whether its frame may fill the screen.
  button.hidden = !document.fullscreenEnabled;
  button.title = t('fullscreen');
  button.setAttribute('aria-label', t('fullscreen'));
  button.addEventListener('click', () => {
    if (document.fullscreenElement) document.exitFullscreen(); else $('#player').requestFullscreen().catch(() => {});
  });
}

async function refresh() {
  const status = await api('/api/v1/status').catch(() => null);
  if (status) {
    $('#live-pill').hidden = !status.live;
    $('#live-pill').textContent = t('live');
    site.textContent = status.live && status.title ? status.title : t('embedOpenSite');
    site.title = t('embedOpenSite');
    player.setLive(status.live, status.returning);
  }
  setTimeout(refresh, STATUS_MS * (0.75 + Math.random() * 0.5));
}

setupSound();
setupFullscreen();
playerKeys('#player', { KeyM: press('#sound'), KeyF: fullScreen('#fullscreen') });
// Nobody sees a frame in a hidden tab: only the sound is sent then (requirement В-583).
document.addEventListener('visibilitychange', () => player.setUnseen(document.hidden));
refresh();
