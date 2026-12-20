// Protection of the chat from a raid of trolls (В-772). Every switch starts off (В-773), and
// moderators and the streamer are never stopped by them. The server checks every post; this
// module is the one button in the Studio. The card in the settings is admin-chat-shield.js, so the
// Studio loads no code of the settings page.
import { api, el } from './common.js';
import { fill, t } from './i18n.js';

/** «Захист від навали» in the Studio: one press turns it on, the same press turns it back. */
export function raidGuardForm() {
  let on = false;
  let minutes = 1440;
  const state = el('p', { class: 'note', role: 'status' });
  const button = el('button', { type: 'button', role: 'switch' });
  const draw = () => {
    button.setAttribute('aria-checked', String(on));
    button.className = on ? 'danger' : 'primary';
    button.textContent = on ? t('shieldRaidStop') : t('shieldRaidStart');
    state.textContent = on ? fill('shieldRaidStateOn', { hours: Math.round(minutes / 60) }) : t('shieldRaidStateOff');
  };
  const show = (answer) => {
    on = answer.raid_guard;
    minutes = answer.raid_minutes;
    draw();
  };
  button.addEventListener('click', async () => {
    button.disabled = true;
    try {
      show(await api('/api/v1/mod/raid-guard', { method: 'POST', body: { on: !on } }));
    } catch (error) { state.textContent = error.message; } finally { button.disabled = false; }
  });
  draw();
  api('/api/v1/mod/raid-guard').then(show).catch(() => {});
  return el('div', { class: 'stack' }, el('h3', { text: t('shieldTitle') }),
    el('p', { class: 'note', text: t('shieldRaidIntro') }), button, state);
}
