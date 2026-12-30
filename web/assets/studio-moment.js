// «Розділи запису» in the Studio: marks the moment on the air, and it becomes a chapter of the
// recording, as `/marker` in the site's chat does.
import { api, el } from './common.js';
import { fill, language, t } from './i18n.js';

export function momentForm() {
  const name = el('input', { type: 'text', maxLength: 100, placeholder: t('momentExample') });
  const button = el('button', { type: 'button', class: 'primary', text: t('momentMark') });
  const undo = el('button', { type: 'button', text: t('momentUndo'), hidden: true });
  const state = el('p', { class: 'note', role: 'status' });
  let last = 0;
  const act = async (action) => {
    button.disabled = undo.disabled = true;
    try { await action(); } catch (error) { state.textContent = error.message; } finally { button.disabled = undo.disabled = false; }
  };
  const mark = () => act(async () => {
    const said = name.value.trim();
    last = (await api('/api/v1/mod/marker', { method: 'POST', body: { name: said } })).at;
    name.value = '';
    const time = new Date(last).toLocaleTimeString(language, { hour: '2-digit', minute: '2-digit', second: '2-digit' });
    state.textContent = said ? fill('momentMarkedAs', { time, name: said }) : fill('momentMarked', { time });
    undo.hidden = false;
  });
  button.addEventListener('click', mark);
  name.addEventListener('keydown', (event) => { if (event.key === 'Enter' && !button.disabled) { event.preventDefault(); mark(); } });
  undo.addEventListener('click', () => act(async () => {
    await api(`/api/v1/mod/marker/${last}`, { method: 'DELETE' });
    undo.hidden = true;
    state.textContent = t('momentTakenBack');
  }));
  return el('div', { class: 'stack', id: 'moment-form' }, el('h3', { text: t('momentTitle') }), el('p', { class: 'note', text: t('momentIntro') }),
    el('label', { class: 'field' }, t('momentName'), name), el('div', { class: 'row' }, button, undo), state);
}
