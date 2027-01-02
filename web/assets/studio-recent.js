// «Нещодавні етери» in the Studio: titles and games of the latest broadcasts, put back with one
// press. Nothing is saved until «Оновити», so the title can still be changed.
import { api, el, $ } from './common.js';
import { t } from './i18n.js';

export async function setupRecentStreams(viewer) {
  if (!viewer.permissions.includes('manage_stream')) return;
  const box = $('#recent-streams');
  const { streams = [] } = await api('/api/v1/admin/stream/recent').catch(() => ({}));
  if (!streams.length) return;
  const put = (id, value) => {
    const field = $(id);
    field.value = value;
    // The game picker forgets a game chosen for other words.
    field.dispatchEvent(new Event('input', { bubbles: true }));
  };
  box.replaceChildren(el('summary', { text: t('recentStreams') }), el('div', { class: 'stack-tight' }, ...streams.map((stream) => el('button', {
    type: 'button', class: 'recent-stream', onclick: () => {
      put('#title', stream.title);
      put('#game', stream.game);
      put('#game-url', stream.game_url);
      box.open = false;
      $('#stream button[type=submit]').focus();
    },
  }, el('span', { text: stream.title }), stream.game ? el('small', { class: 'note', text: stream.game }) : null))));
  box.hidden = false;
}
