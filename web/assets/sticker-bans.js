// Stickers and sticker sets the moderators banned from the chat (В-771). A ban is made from a
// message in the chat; here the moderator sees every ban and lifts one with a press.
import { api, el } from './common.js';
import { fill, t } from './i18n.js';

const date = new Intl.DateTimeFormat(document.documentElement.lang || 'uk', { dateStyle: 'medium' });

/** One row: what is banned, by whom and why, and the button that lifts it. */
function banRow(ban, redraw, state) {
  const what = fill(ban.kind === 'pack' ? 'stickerBanPack' : 'stickerBanOne', { name: ban.name, count: ban.files });
  const who = fill('stickerBanBy', { actor: ban.actor, date: date.format(new Date(ban.created_at)) });
  const lift = el('button', { type: 'button', text: t('stickerBanLift') });
  lift.addEventListener('click', async () => {
    lift.disabled = true;
    try {
      await api(`/api/v1/mod/sticker-bans/${encodeURIComponent(ban.id)}`, { method: 'DELETE' });
      redraw();
    } catch (error) {
      state.textContent = error.message;
      lift.disabled = false;
    }
  });
  return el('li', {}, el('strong', { text: what }), ' ', el('span', { class: 'note', text: ban.reason ? `${who}. ${ban.reason}` : who }), ' ', lift);
}

/** «Заборонені набори» in the Studio. */
export function stickerBansForm() {
  const list = el('ul', { class: 'stack' });
  const state = el('p', { class: 'note', role: 'status' });
  const draw = () => api('/api/v1/mod/sticker-bans').then(({ bans }) => {
    list.replaceChildren(...bans.map((ban) => banRow(ban, draw, state)));
    state.textContent = bans.length ? '' : t('stickerBansNone');
  }).catch((error) => { state.textContent = error.message; });
  draw();
  return el('details', { class: 'stack' }, el('summary', { text: t('stickerBansTitle') }),
    el('p', { class: 'note', text: t('stickerBansIntro') }), list, state);
}
