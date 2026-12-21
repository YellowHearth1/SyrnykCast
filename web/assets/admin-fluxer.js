// «Спільнота Fluxer» in the creator's panel (В-632): a bot in the streamer's Fluxer community gives
// subscribers a one-time invite and the «Передплатник» role while they pay.
import { api, el, formatTime } from './common.js';
import { card, field, flash, input, outsideLink, run } from './admin-ui.js';

/** The section; `reload` draws it again after a change. */
export async function fluxerPanel(reload) {
  const status = await api('/api/v1/admin/fluxer-community');
  const li = (...parts) => el('li', {}, ...parts);
  const token = input('', { type: 'password', autocomplete: 'off', spellcheck: false, placeholder: status ? 'Збережено. Вставте новий, щоб замінити' : '' });
  const guild = input(status?.guild_id || '', { inputmode: 'numeric', spellcheck: false });
  const channel = input(status?.channel_id || '', { inputmode: 'numeric', spellcheck: false });
  const role = input(status?.role_id || '', { inputmode: 'numeric', spellcheck: false });
  const save = el('button', { class: 'primary', type: 'button', text: status ? 'Перевірити й зберегти' : 'Підключити', onclick: async () => {
    if (!status && !token.value.trim()) { flash('Вставте токен бота Fluxer.', true); return; }
    const body = { token: token.value, guild_id: guild.value, channel_id: channel.value, role_id: role.value };
    if (await run(() => api('/api/v1/admin/fluxer-community', { method: 'PUT', body }), 'Спільноту збережено.')) reload();
  } });
  const remove = status ? el('button', { class: 'danger', type: 'button', text: 'Відключити', onclick: async () => {
    if (!confirm('Відключити спільноту Fluxer? Нові запрошення не видаватимуться, а ролі, які вже видано, лишаться у Fluxer: їх можна зняти там.')) return;
    if (await run(() => api('/api/v1/admin/fluxer-community', { method: 'DELETE' }), 'Спільноту відключено.')) reload();
  } }) : null;
  const problems = status?.problems?.length
    ? el('div', { class: 'stack-tight' }, el('p', { class: 'err', text: 'Що ще треба виправити у Fluxer:' }), el('ul', {}, ...status.problems.map((text) => li(text))))
    : null;
  const ready = status && !status.problems?.length && !status.error;
  const state = status
    ? el('div', { class: 'list-row' }, el('b', { class: 'grow', text: `Роль у передплатників: ${status.with_role}` }),
      el('span', { class: `pill ${ready ? 'ok' : 'bad'}`, text: ready ? 'працює' : 'потребує уваги' }))
    : el('p', { class: 'note', text: 'Ще не підключено.' });
  return [
    card('Спільнота Fluxer для передплатників',
      el('p', { class: 'note', text: 'Передплатник натискає «Отримати запрошення» у вікні «Підписатися» й отримує одноразове запрошення до вашої спільноти Fluxer, дійсне добу. Хто ввійшов на сайт через Fluxer, після вступу отримує роль передплатника, а коли підписка закінчується, бот роль знімає. Людину не виганяють: канали для передплатників просто зникають для неї.' }),
      el('p', { class: 'note', text: 'Без входу через Fluxer сервер не знає, хто вступив, тож роль не видається. Ролі звіряються кожні кілька хвилин і одразу після запуску сайту, тож підписка, що скінчилася, поки сайт був вимкнений, теж знімає роль.' }),
      state, problems, status?.error ? el('p', { class: 'err', text: status.error }) : null,
      status?.synced_at ? el('p', { class: 'note', text: `Ролі звірено: ${formatTime(status.synced_at)}.` }) : null),
    card('Бот і спільнота',
      el('ol', {},
        li('Створіть застосунок і бота в налаштуваннях розробника ', outsideLink('https://fluxer.app/', 'Fluxer'), ' і скопіюйте токен бота.'),
        li('Додайте бота до своєї спільноти й дайте його ролі права «Створювати запрошення» й «Керувати ролями». Роль бота має стояти вище за роль передплатників.'),
        li('Створіть роль «Передплатник» і канали, які бачить лише вона.'),
        li('Увімкніть режим розробника у Fluxer, скопіюйте номери спільноти, каналу для запрошень і ролі й вставте їх сюди.')),
      field('Токен бота', token, 'Сервер зберігає його зашифрованим і більше ніде не показує.'),
      field('Номер спільноти', guild, ''),
      field('Номер каналу, куди веде запрошення', channel, ''),
      field('Номер ролі передплатників', role, ''),
      el('div', { class: 'row' }, save, remove)),
  ];
}
