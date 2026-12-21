// «monobank» in the creator's panel (В-626): the owner pastes a personal token from api.monobank.ua,
// picks one of their jars, and each top-up of it shows in chat, tops up wallets by code and counts
// towards the goal.
import { api, el, formatTime } from './common.js';
import { card, field, flash, input, outsideLink, run } from './admin-ui.js';

/** Whether viewers see how full the jar is, under the stream and at /goals-overlay?kind=jar. */
function jarShownChoice(shown) {
  const box = el('input', { type: 'checkbox', checked: shown, onchange: () => run(() => api('/api/v1/admin/monobank/shown', { method: 'PUT', body: { shown: box.checked } }), box.checked ? 'Банку видно глядачам.' : 'Банку сховано.') });
  return el('div', { class: 'stack-tight' },
    el('label', { class: 'check' }, box, el('span', { text: 'Показувати банку під етером: скільки зібрано, ціль і кнопку «Поповнити банку»' })),
    el('p', { class: 'note', text: `Для екрана етеру: ${location.origin}/goals-overlay?kind=jar (смуга з'являється, коли в банки є ціль). Сума оновлюється раз на кілька хвилин.` }));
}

/** The monobank section; `reload` draws it again after a change. */
export async function monobankPanel(reload) {
  const status = await api('/api/v1/admin/monobank');
  const li = (...parts) => el('li', {}, ...parts);
  const token = input('', { type: 'password', autocomplete: 'off', spellcheck: false, placeholder: status ? 'Збережено. Вставте новий, щоб замінити' : '' });
  const choice = el('div', { class: 'stack-tight' });
  const pick = (jar) => run(() => api('/api/v1/admin/monobank', { method: 'PUT', body: { token: token.value, jar_id: jar.id } }), `Підключено банку «${jar.title}».`).then((done) => { if (done) reload(); });
  const list = el('button', { class: 'primary', type: 'button', text: 'Показати мої банки', onclick: async () => {
    if (!token.value.trim()) { flash('Вставте токен з api.monobank.ua.', true); return; }
    const answer = await api('/api/v1/admin/monobank/jars', { method: 'POST', body: { token: token.value } }).catch((error) => { flash(error.message, true); return null; });
    if (!answer) return;
    choice.replaceChildren(...(answer.jars.length
      ? answer.jars.map((jar) => el('div', { class: 'list-row' },
        el('span', { class: 'grow', text: jar.title || 'Банка без назви' }),
        el('span', { class: 'note', text: jar.goal ? `${jar.balance} з ${jar.goal}` : String(jar.balance) }),
        jar.hryvnias ? null : el('span', { class: 'note', text: 'не в гривнях' }),
        el('button', { type: 'button', text: 'Вибрати', onclick: () => pick(jar) })))
      : [el('p', { class: 'note', text: 'У цьому акаунті немає банок. Створіть банку в застосунку monobank і натисніть ще раз за хвилину.' })]));
  } });
  const remove = status ? el('button', { class: 'danger', type: 'button', text: 'Відключити', onclick: async () => {
    if (!confirm('Відключити monobank? Нові поповнення банки перестануть з\'являтися в чаті.')) return;
    if (await run(() => api('/api/v1/admin/monobank', { method: 'DELETE' }), 'monobank відключено.')) reload();
  } }) : null;
  const state = status
    ? el('div', { class: 'list-row' }, el('b', { class: 'grow', text: `Банка: ${status.jar_title || 'без назви'}` }),
      status.connected ? el('span', { class: 'note', text: status.instant ? 'одразу' : 'раз на хвилину' }) : null,
      el('span', { class: `pill ${status.connected ? 'ok' : status.error ? 'bad' : ''}`, text: status.connected ? 'працює' : status.error ? 'помилка' : 'перевіряю…' }))
    : el('p', { class: 'note', text: 'Ще не підключено.' });
  return [
    card('Банка monobank',
      el('p', { class: 'note', text: 'Кожне поповнення вашої банки з\'являється в чаті рядком «Підтримка» з коментарем донатера, а на Twitch і YouTube іде так само, як донати Donatello. Імені донатера в чаті немає: monobank показує його лише вам. Код гаманця SC-… у коментарі поповнює гаманець глядача, а кожне поповнення в гривнях іде в ціль збору.' }),
      el('p', { class: 'note', text: 'Якщо сайт доступний з інтернету за HTTPS, monobank надсилає кожне поповнення одразу. Інакше сервер читає банку раз на хвилину, частіше monobank не дозволяє. Поки сайт вимкнений, нічого не губиться: після запуску сервер дочитує пропущене за останній місяць, поповнює гаманці й ціль, але старих рядків у чат не пише.' }),
      state, status?.error ? el('p', { class: 'err', text: status.error }) : null,
      status?.checked_at ? el('p', { class: 'note', text: `Остання вдала перевірка: ${formatTime(status.checked_at)}.` }) : null,
      status ? jarShownChoice(status.jar_shown) : null),
    card('Токен і банка',
      el('ol', {},
        li('Відкрийте ', outsideLink('https://api.monobank.ua/', 'api.monobank.ua'), ' і увійдіть через застосунок monobank.'),
        li('Скопіюйте особистий токен. Він дає лише читати: ним не можна нічого переказати.'),
        li('Вставте токен сюди й натисніть «Показати мої банки», потім «Вибрати» біля потрібної банки. Поповнення, зроблені до цього, не з\'являться.')),
      field('Особистий токен monobank', token, 'Сервер зберігає його зашифрованим і більше ніде не показує. Токен бачить усі ваші рахунки й виписки, тож не показуйте його на етері й нікому не надсилайте.'),
      el('div', { class: 'row' }, list, remove), choice),
  ];
}
