// «Buy Me a Coffee» in the creator's panel (В-691): the owner pastes the webhook's signing secret
// here and the site's address into Buy Me a Coffee, and each donation shows in chat at once.
import { api, el, formatTime } from './common.js';
import { card, copyRow, field, flash, input, run } from './admin-ui.js';
import { foreignSupportCard } from './admin-foreign.js';

const EVENTS = ['donation.created', 'membership.started', 'recurring_donation.started'];

/** The Buy Me a Coffee section; `reload` draws it again after a change. */
export async function buyMeACoffeePanel(reload) {
  const setup = await api('/api/v1/admin/buy-me-a-coffee');
  const li = (...parts) => el('li', {}, ...parts);
  const secret = input('', { type: 'password', autocomplete: 'off', spellcheck: false, placeholder: setup.enabled ? 'Збережено. Вставте новий, щоб замінити' : '' });
  const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: async () => {
    if (!secret.value.trim()) { flash('Вставте ключ підпису зі сторінки вебхука на Buy Me a Coffee.', true); return; }
    if (await run(() => api('/api/v1/admin/buy-me-a-coffee', { method: 'PUT', body: { token: secret.value } }), 'Збережено. Надішліть тестову подію з Buy Me a Coffee.')) reload();
  } });
  const remove = setup.enabled ? el('button', { class: 'danger', type: 'button', text: 'Відключити', onclick: async () => {
    if (!confirm('Відключити Buy Me a Coffee? Нові донати звідти перестануть з\'являтися в чаті.')) return;
    if (await run(() => api('/api/v1/admin/buy-me-a-coffee', { method: 'DELETE' }), 'Buy Me a Coffee відключено.')) reload();
  } }) : null;
  return [
    card('Донати з Buy Me a Coffee',
      el('p', { class: 'note', text: 'Кожен донат, нове членство й новий щомісячний донат з\'являються в чаті рядком «Підтримка» в ту ж секунду, а на Twitch і YouTube ідуть так само, як донати Donatello. Якщо донатер приховав свою примітку, у чаті буде лише його ім\'я й сума. Повернення, продовження й скасування в чаті не показуються.' }),
      el('p', { class: 'note', text: 'Buy Me a Coffee платить у доларах та інших валютах. Що платіж дає на сайті (гаманець за вашим курсом чи рівень підписки), задайте в картці «Що дає платіж на сайті».' }),
      el('p', { class: 'note', text: 'Сайт має бути доступний з інтернету за вашим доменом (HTTPS): до сайту лише в домашній мережі Buy Me a Coffee не достукається.' }),
      setup.enabled
        ? el('p', { class: 'note', text: setup.last_at ? `Останній донат з Buy Me a Coffee: ${formatTime(setup.last_at)}.` : 'Від Buy Me a Coffee ще нічого не надходило.' })
        : el('p', { class: 'note', text: 'Ще не підключено.' })),
    card('Підключення',
      el('ol', {},
        li('Увійдіть на buymeacoffee.com і відкрийте в налаштуваннях сторінку вебхуків.'),
        li('Створіть вебхук: адресу нижче вставте в поле з адресою, а з подій виберіть ', ...EVENTS.flatMap((name, i) => [i ? ', ' : null, el('code', { text: name })]), '.'),
        li('На сторінці створеного вебхука скопіюйте ключ підпису («Secret») і вставте його сюди.'),
        li('Натисніть «Зберегти» тут, а потім надішліть тестову подію з Buy Me a Coffee: у чаті має з\'явитися пробний донат.')),
      copyRow('Адреса вебхука', setup.url).node,
      field('Ключ підпису вебхука', secret, 'Сервер зберігає його зашифрованим і більше ніде не показує. Не показуйте його на етері: хто знає ключ, той може надсилати на сайт несправжні донати. Тоді створіть новий ключ на Buy Me a Coffee (старий одразу перестає діяти) і вставте сюди.'),
      el('div', { class: 'row' }, save, remove)),
    await foreignSupportCard('bmc'),
  ];
}
