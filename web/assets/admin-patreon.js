// «Patreon» in the creator's panel (В-691): the owner pastes the webhook's secret and the page's
// currency here and the site's address into Patreon, and each new pledge shows in chat at once.
import { api, el, formatTime } from './common.js';
import { card, copyRow, field, flash, input, run } from './admin-ui.js';

/** The Patreon section; `reload` draws it again after a change. */
export async function patreonPanel(reload) {
  const setup = await api('/api/v1/admin/patreon');
  const li = (...parts) => el('li', {}, ...parts);
  const secret = input('', { type: 'password', autocomplete: 'off', spellcheck: false, placeholder: setup.enabled ? 'Збережено. Вставте новий, щоб замінити' : '' });
  const currency = input(setup.currency || 'USD', { maxLength: 3, size: 4, spellcheck: false, 'aria-label': 'Валюта сторінки Patreon' });
  const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: async () => {
    if (!secret.value.trim()) { flash('Вставте секрет вебхука зі сторінки вебхуків Patreon.', true); return; }
    if (await run(() => api('/api/v1/admin/patreon', { method: 'PUT', body: { token: secret.value, currency: currency.value } }), 'Збережено. Надішліть тестову подію з Patreon.')) reload();
  } });
  const remove = setup.enabled ? el('button', { class: 'danger', type: 'button', text: 'Відключити', onclick: async () => {
    if (!confirm('Відключити Patreon? Нові патрони звідти перестануть з\'являтися в чаті.')) return;
    if (await run(() => api('/api/v1/admin/patreon', { method: 'DELETE' }), 'Patreon відключено.')) reload();
  } }) : null;
  return [
    card('Нові патрони з Patreon',
      el('p', { class: 'note', text: 'Кожна нова підписка на вашу сторінку Patreon з\'являється в чаті рядком «Підтримка» з ім\'ям патрона й сумою, а на Twitch і YouTube іде так само, як донати Donatello. Зміни й скасування в чаті не показуються.' }),
      el('p', { class: 'note', text: 'До підписки на Patreon не можна дописати повідомлення, тож код глядача туди не потрапляє: така підписка не поповнює гаманець і не дає рівня на сайті.' }),
      el('p', { class: 'note', text: 'Поки Patreon не підключено, сервер нічого від нього не приймає й нічого не рахує. Сайт має бути доступний з інтернету за вашим доменом (HTTPS).' }),
      setup.enabled
        ? el('p', { class: 'note', text: setup.last_at ? `Останній новий патрон: ${formatTime(setup.last_at)}.` : 'Від Patreon ще нічого не надходило.' })
        : el('p', { class: 'note', text: 'Ще не підключено.' })),
    card('Підключення',
      el('ol', {},
        li('Увійдіть на patreon.com як автор і відкрийте сторінку вебхуків у порталі розробника Patreon.'),
        li('Додайте вебхук: адресу нижче вставте в поле з адресою, а з подій увімкніть ', el('code', { text: 'members:pledge:create' }), '.'),
        li('Скопіюйте секрет вебхука й вставте його сюди, а поруч — валюту вашої сторінки Patreon (USD, EUR чи іншу).'),
        li('Натисніть «Зберегти» тут, а потім надішліть тестову подію з Patreon: у чаті має з\'явитися пробна підтримка.')),
      copyRow('Адреса вебхука', setup.url).node,
      field('Секрет вебхука', secret, 'Сервер зберігає його зашифрованим і більше ніде не показує. Не показуйте його на етері: хто знає секрет, той може надсилати на сайт несправжні підписки. Тоді створіть вебхук заново на Patreon і вставте новий секрет сюди.'),
      field('Валюта сторінки Patreon', currency, 'Три латинські літери: у цій валюті Patreon рахує суми підписок.'),
      el('div', { class: 'row' }, save, remove)),
  ];
}
