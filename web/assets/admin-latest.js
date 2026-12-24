// «Останнє відео й допис» (В-117): the streamer pastes a YouTube or PeerTube channel, a Bluesky
// or Fediverse profile and a Spotify playlist; the server reads the public feeds, shows what
// viewers will see under the stream and looks again every half hour.
import { api, el } from './common.js';
import { card, check, field, input, run } from './admin-ui.js';

const DATE = new Intl.DateTimeFormat('uk', { dateStyle: 'medium' });

/** What the card under the stream shows now, as the streamer checks it. */
function preview(found) {
  if (!found?.video && !found?.post && !found?.spotify) return el('p', { class: 'note', text: 'Поки що нічого не показується.' });
  const lines = [];
  if (found.video) lines.push(el('p', {}, 'Відео: ', el('a', { href: found.video.url, target: '_blank', rel: 'noopener', text: found.video.title }), ` · ${DATE.format(found.video.published_ms)}`));
  if (found.post) lines.push(el('p', {}, 'Допис: ', el('a', { href: found.post.url, target: '_blank', rel: 'noopener', text: found.post.text.slice(0, 80) || 'без тексту' }), ` · ${DATE.format(found.post.published_ms)}`));
  if (found.spotify) lines.push(el('p', { text: `Spotify: ${found.spotify.kind}, кнопка плеєра під етером` }));
  return el('div', { class: 'stack' }, ...lines);
}

export function latestCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  api('/api/v1/admin/latest').then(({ settings, found }) => {
    const enabled = check('Показувати під етером', settings.enabled);
    const video = input(settings.video, { maxLength: 300, spellcheck: false, placeholder: 'https://www.youtube.com/@назва' });
    const post = input(settings.post, { maxLength: 300, spellcheck: false, placeholder: '@назва@сервер чи назва.bsky.social' });
    const spotify = input(settings.spotify, { maxLength: 300, spellcheck: false, placeholder: 'https://open.spotify.com/playlist/…' });
    const shown = el('div', {}, preview(found));
    const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти й перевірити', onclick: async () => {
      const answer = await run(() => api('/api/v1/admin/latest', { method: 'PUT', body: { enabled: enabled.box.checked, video: video.value, post: post.value, spotify: spotify.value } }), 'Збережено. Нижче те, що бачать глядачі.');
      if (answer) shown.replaceChildren(preview(enabled.box.checked ? answer.found : null));
    } });
    box.replaceChildren(enabled,
      field('Канал з відео', video, 'YouTube: youtube.com/channel/UC… чи youtube.com/@назва. PeerTube: адреса каналу (…/c/назва) чи облікового запису (…/a/назва). Порожнє поле — без відео.'),
      field('Профіль з дописами', post, 'Bluesky: bsky.app/profile/назва чи назва.bsky.social. Fediverse (Mastodon й сумісні): https://сервер/@назва чи @назва@сервер. Порожнє поле — без допису.'),
      field('Плейлист Spotify', spotify, 'Посилання «Поділитися» на плейлист, альбом, виконавця чи подкаст. Плеєр Spotify завантажується в глядача лише після натискання кнопки, бо тоді Spotify бачить цей перегляд.'),
      save, shown,
      el('p', { class: 'note', text: 'Сервер читає відкриті стрічки цих сайтів без ключів і без входу, раз на пів години. Картинку відео він зберігає в себе, тож браузери глядачів не звертаються до інших сайтів, доки людина не відкриє посилання. Допис під попередженням про вміст показується лише попередженням.' }));
  }).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  return card('Останнє відео й допис', box);
}
