// «Резервні копії» in the creator's panel: the copies the server makes by itself on a schedule and
// before updates, one more now, a download and the way back.
import { api, el, fillBox } from './common.js';
import { card, check, commandRow, field, flash, input } from './admin-ui.js';

const size = (bytes) => (bytes >= 1e9
  ? `${(bytes / 1e9).toLocaleString('uk', { maximumFractionDigits: 1 })} ГБ`
  : `${(bytes / 1e6).toLocaleString('uk', { maximumFractionDigits: 1 })} МБ`);
const moment = (at) => new Date(at).toLocaleString('uk', { dateStyle: 'long', timeStyle: 'short' });
const address = (name, action = '') => `/api/v1/admin/backups/${encodeURIComponent(name)}${action}`;

/** How the last copy went, in words the owner can act on. */
function lastText(state) {
  if (!state.last) return ['note', state.settings.enabled ? 'Копій ще не було: першу сервер зробить сам протягом кількох хвилин, коли не триває етер.' : 'Копій ще не було.'];
  if (state.last.error) return ['err', `Остання спроба (${moment(state.last.at)}) не вдалася: ${state.last.error}`];
  return ['good', `Остання копія: ${moment(state.last.at)}, цілість перевірено.`];
}

/** The warning on the home page while the copies fail; nothing when they are made or switched off. */
export function backupWarning(state) {
  if (!state?.settings.enabled || !state.last?.error) return null;
  return card('Нову резервну копію не зроблено', el('p', { class: 'err', role: 'alert', text: state.last.error }),
    el('a', { class: 'button primary', href: '#backups', text: 'Відкрити «Резервні копії»' }));
}

export function backupsPanel() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  const act = async (work, done) => {
    try { const state = await work(); flash(done); if (state?.settings) show(state); } catch (error) { flash(error.message, true); }
  };
  const restoreSteps = el('div', { class: 'stack' });
  const copyRow = (copy) => el('li', { class: 'stack-tight' },
    el('span', { text: `${moment(copy.at)}, ${size(copy.bytes)}${copy.before_update ? ' (перед оновленням)' : ''}` }),
    el('div', { class: 'row' },
      el('a', { class: 'button', href: address(copy.name), download: '', text: 'Завантажити', 'aria-label': `Завантажити копію від ${moment(copy.at)}` }),
      el('button', { type: 'button', text: 'Відновити', 'aria-label': `Відновити з копії від ${moment(copy.at)}`, onclick: async () => {
        if (!confirm(`Після наступного запуску сервера сайт повернеться до стану на ${moment(copy.at)}. База з усім, що сталося пізніше, перейде в теку before-import-… поруч. Записи етерів і решта копій лишаться на місці. Продовжити?`)) return;
        await act(() => api(address(copy.name, '/restore'), { method: 'POST' }), 'Копію перевірено.');
        restoreSteps.replaceChildren(el('p', { class: 'good', text: 'Перезапустіть сервер, щоб завершити відновлення. Скасувати його можна в розділі «Перенесення сайту».' }),
          commandRow('docker compose restart syrnykcast'), commandRow('sudo systemctl restart syrnykcast'), commandRow('sudo dinitctl restart syrnykcast'));
      } }),
      el('button', { type: 'button', class: 'danger', text: 'Видалити', 'aria-label': `Видалити копію від ${moment(copy.at)}`, onclick: () => {
        if (confirm(`Видалити копію від ${moment(copy.at)}?`)) act(() => api(address(copy.name), { method: 'DELETE' }), 'Копію видалено.');
      } })));
  const show = (state) => {
    const chosen = state.settings;
    const enabled = check('Робити копії самостійно', chosen.enabled);
    const days = input(chosen.every_days, { type: 'number', min: 1, max: 30 });
    const keep = input(chosen.keep, { type: 'number', min: 1, max: 30 });
    const recordings = check(`Разом із записами етерів (зараз ${size(state.recordings_bytes)} у кожній копії)`, chosen.recordings);
    const [tone, words] = lastText(state);
    const now = el('button', { type: 'button', text: state.running ? 'Копія робиться…' : 'Зробити копію зараз', disabled: state.running, onclick: async () => {
      now.disabled = true;
      now.textContent = 'Копія робиться…';
      await act(() => api('/api/v1/admin/backups', { method: 'POST' }), 'Копія готова.');
      now.disabled = false;
      now.textContent = 'Зробити копію зараз';
    } });
    fillBox(box,
      el('p', { text: 'Копія — це архів, такий самий, як для перенесення: база, ключі, сертифікат, голоси й кліпи. Сервер робить його сам, не зупиняючи сайт, звіряє кожен файл і лишає кілька найновіших. Перед оновленням, яке змінює базу, він робить окрему копію.' }),
      el('p', { class: tone, role: 'status', text: words }),
      enabled,
      field('Раз на скільки днів', days, 'Від 1 до 30. Якщо триває етер, копія чекає, доки він закінчиться, але не довше доби.'),
      field('Скільки копій зберігати', keep, 'Від 1 до 30. Старіші видаляються, щойно готова нова.'),
      recordings,
      el('div', { class: 'row' }, el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => act(() => api('/api/v1/admin/backups', { method: 'PUT', body: {
        enabled: enabled.box.checked, every_days: Number(days.value) || 1, keep: Number(keep.value) || 3, recordings: recordings.box.checked,
      } }), 'Збережено.') }), now),
      el('p', { class: 'note', text: `Копії лежать у теці ${state.folder}${state.free_bytes == null ? '' : `, вільно ${size(state.free_bytes)}`}. ${state.own_folder ? '' : 'Це той самий диск, що й дані сайту: якщо він зламається, зникнуть і копії. Час від часу завантажуйте копію собі або задайте теку на іншому диску рядком backup_dir у файлі налаштувань сервера (посібник «Резервні копії»).'}` }),
      el('p', { class: 'note', text: 'У копії є ключ, який відкриває всі збережені паролі сервісів. Тримайте завантажені копії там, куди не мають доступу інші.' }),
      restoreSteps,
      state.copies.length ? el('ul', { class: 'plain-list stack' }, ...state.copies.map(copyRow)) : null);
  };
  api('/api/v1/admin/backups').then(show).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  return [card('Резервні копії', box)];
}
