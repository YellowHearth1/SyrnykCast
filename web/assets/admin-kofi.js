// «Ko-fi» in the creator's panel (В-691): the owner pastes Ko-fi's verification token here and the
// site's address into Ko-fi, and each donation or membership payment shows in chat at once.
import { api, el, formatTime } from './common.js';
import { card, copyRow, field, flash, input, outsideLink, run } from './admin-ui.js';
import { foreignSupportCard } from './admin-foreign.js';

/** The Ko-fi section; `reload` draws it again after a change. */
export async function kofiPanel(reload) {
  const setup = await api('/api/v1/admin/kofi');
  const li = (...parts) => el('li', {}, ...parts);
  const token = input('', { type: 'password', autocomplete: 'off', spellcheck: false, placeholder: setup.enabled ? 'Збережено. Вставте новий, щоб замінити' : '' });
  const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: async () => {
    if (!token.value.trim()) { flash('Вставте Verification Token зі сторінки Webhooks на Ko-fi.', true); return; }
    if (await run(() => api('/api/v1/admin/kofi', { method: 'PUT', body: { token: token.value } }), 'Збережено. Надішліть тестовий донат з Ko-fi.')) reload();
  } });
  const remove = setup.enabled ? el('button', { class: 'danger', type: 'button', text: 'Відключити', onclick: async () => {
    if (!confirm('Відключити Ko-fi? Нові донати з Ko-fi перестануть з\'являтися в чаті.')) return;
    if (await run(() => api('/api/v1/admin/kofi', { method: 'DELETE' }), 'Ko-fi відключено.')) reload();
  } }) : null;
  return [
    card('Донати з Ko-fi',
      el('p', { class: 'note', text: 'Кожен донат і кожен платіж за членство на Ko-fi з\'являється в чаті рядком «Підтримка» в ту ж секунду, а на Twitch і YouTube іде так само, як донати Donatello. Якщо донатер на Ko-fi обрав приватний донат, у чаті буде «Анонім» без його слів. Замовлення з крамниці й комісії в чаті не показуються.' }),
      el('p', { class: 'note', text: 'Ko-fi платить у доларах, євро та інших валютах. Що платіж дає на сайті (гаманець за вашим курсом чи рівень підписки), задайте в картці «Що дає платіж на сайті».' }),
      el('p', { class: 'note', text: 'Сайт має бути доступний з інтернету за вашим доменом (HTTPS): до сайту лише в домашній мережі Ko-fi не достукається.' }),
      setup.enabled
        ? el('p', { class: 'note', text: setup.last_at ? `Останній донат з Ko-fi: ${formatTime(setup.last_at)}.` : 'Від Ko-fi ще нічого не надходило.' })
        : el('p', { class: 'note', text: 'Ще не підключено.' })),
    card('Підключення',
      el('ol', {},
        li('Увійдіть на ko-fi.com і відкрийте ', outsideLink('https://ko-fi.com/manage/webhooks', 'сторінку Webhooks'), '.'),
        li('Скопіюйте адресу нижче в поле «Webhook URL» і збережіть.'),
        li('Розгорніть «Advanced», скопіюйте «Verification Token» і вставте його сюди.'),
        li('Натисніть «Зберегти» тут, а потім тестову кнопку на Ko-fi: у чаті має з\'явитися пробний донат.')),
      copyRow('Адреса (поле «Webhook URL» на Ko-fi)', setup.url).node,
      field('Verification Token з Ko-fi', token, 'Сервер зберігає його зашифрованим і більше ніде не показує. Не показуйте його на етері: хто знає токен, той може надсилати на сайт несправжні донати. Тоді створіть новий на Ko-fi і вставте сюди.'),
      el('div', { class: 'row' }, save, remove)),
    await foreignSupportCard('kofi'),
  ];
}
