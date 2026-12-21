// The clips section (requirement В-540): clips viewers kept on the site, newest first. A card
// shows the frame from the middle of its clip; pressing it plays the clip right there, so the
// video loads only for the clips someone opens. Clips whose chat card a moderator deleted, or
// whose author is banned, are not listed (`recordings::kept::gallery`).
import { guardRegion } from './region-gate.js';
import { $, api, el } from './common.js';
import { language, t } from './i18n.js';
import { clock } from './recording-player.js';

guardRegion();

const list = $('#list');
const more = $('#more');
const note = $('#note');
const locale = language === 'en' ? 'en-GB' : language;
let oldest = null;

document.title = document.title.replace(/^[^·]+/, `${t('clipsTitle')} `);
$('h1').textContent = t('clipsTitle');
$('#back').textContent = t('recBack');
more.textContent = t('clipsMore');

function tile(clip) {
  const when = new Date(clip.created_at).toLocaleDateString(locale, { day: 'numeric', month: 'long', year: 'numeric' });
  const length = el('span', { class: 'clip-length', text: clock(clip.duration_ms / 1000) });
  const play = el('button', { class: 'clip-play', type: 'button', 'aria-label': t('clipsPlay').replace('{title}', clip.title) },
    clip.has_frame ? el('img', { src: `/api/v1/kept-clips/${clip.id}/frame`, alt: '', loading: 'lazy' }) : null, length);
  play.addEventListener('click', () => {
    const video = el('video', { src: `/api/v1/kept-clips/${clip.id}/video`, controls: true, autoplay: true, playsinline: true, preload: 'auto' });
    play.replaceWith(video);
    video.focus();
  });
  return el('li', { class: 'clip-tile' }, play, el('h2', { text: clip.title }), el('small', { text: `${clip.author} · ${when}` }));
}

async function load() {
  more.disabled = true;
  try {
    const answer = await api(`/api/v1/kept-clips${oldest ? `?before=${oldest}` : ''}`);
    list.append(...answer.clips.map(tile));
    if (answer.clips.length) oldest = answer.clips[answer.clips.length - 1].id;
    more.hidden = !answer.more;
    note.textContent = list.children.length ? '' : t('clipsNone');
  } catch (error) {
    note.textContent = error.message;
  } finally {
    more.disabled = false;
  }
}

more.addEventListener('click', load);
await load();
