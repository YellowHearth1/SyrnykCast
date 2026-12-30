// «Друзі каналу» (В-127…В-129): streamers and authors of open projects whose first message of a
// stream shows a card with their links in the site's chat. A friend is added from chat, by the
// account the platform gave, so nobody can get the card by taking the same name. Nothing changes
// until «Зберегти».
import { api, el } from './common.js';
import { card, check, field, flash, input, mergeList, run } from './admin-ui.js';

const PLATFORMS = { syrnykcast: 'цей сайт', twitch: 'Twitch', youtube: 'YouTube' };

function friendCard(friend, limits, remove) {
  const name = input(friend.name, { maxLength: limits.name, autocomplete: 'off' });
  name.addEventListener('input', () => { friend.name = name.value; });
  const kind = el('select', {}, el('option', { value: 'streamer', text: 'Стример' }), el('option', { value: 'author', text: 'Автор відкритого проєкту' }));
  kind.value = friend.kind;
  kind.addEventListener('input', () => { friend.kind = kind.value; });
  const description = el('textarea', { value: friend.description, rows: 2, maxLength: limits.description, placeholder: 'Грає в стратегії й робить моди' });
  description.addEventListener('input', () => { friend.description = description.value; });
  const links = el('textarea', { value: friend.links.join('\n'), rows: 2, placeholder: 'https://twitch.tv/…' });
  links.addEventListener('input', () => { friend.links = links.value.split('\n').map((link) => link.trim()).filter(Boolean); });
  const enabled = check('Показувати картку', friend.enabled);
  enabled.box.addEventListener('input', () => { friend.enabled = enabled.box.checked; });
  const shoutout = check('Shoutout на Twitch', friend.shoutout !== false);
  shoutout.box.addEventListener('input', () => { friend.shoutout = shoutout.box.checked; });
  return el('section', { class: 'card stack' },
    el('p', { class: 'note', text: `Акаунт: ${PLATFORMS[friend.platform] || friend.platform}, ідентифікатор ${friend.platform_user_id}` }),
    el('div', { class: 'grid-2' }, field('Ім\'я на картці', name), field('Хто це', kind)),
    field('Кілька слів про людину', description),
    field(`Посилання, кожне з нового рядка (до ${limits.links})`, links, 'Канал, репозиторій чи сайт. Лише адреси, що починаються з https://.'),
    el('div', { class: 'row wrap' }, enabled, ...(friend.platform === 'twitch' ? [shoutout] : []), el('button', { type: 'button', class: 'danger', text: 'Прибрати', onclick: remove })));
}

/** The panel. */
export async function friendsPanel() {
  const answer = await api('/api/v1/admin/channel-friends');
  const { limits } = answer;
  let list = answer.friends;
  let base = structuredClone(list);
  const root = el('div', { class: 'stack' });

  function draw() {
    const cards = list.map((friend, index) => friendCard(friend, limits, () => {
      const before = structuredClone(list);
      list.splice(index, 1);
      draw();
      flash(`«${friend.name}» прибрано. Збережіть, щоб це діяло.`, false, () => { list = before; draw(); });
    }));
    root.replaceChildren(
      card('Друзі каналу',
        el('p', { class: 'note', text: 'Коли друг каналу вперше за етер пише в чат, під його повідомленням на цьому сайті з\'являється картка з посиланнями. Один раз за етер, навіть якщо людина перепідключиться. На Twitch і YouTube картка не йде. Другу з Twitch бот робить shoutout на Twitch, якщо це не вимкнено: не частіше разу на дві хвилини й одного каналу раз на годину, як дозволяє Twitch.' }),
        el('p', { class: 'note', text: 'Щоб додати людину, натисніть її повідомлення в чаті й виберіть «До друзів». Так картка прив\'язана до самого акаунта, а не до імені, яке може взяти будь-хто.' })),
      ...cards,
      list.length ? el('div', { class: 'row wrap sticky-save' },
        el('button', { class: 'primary', type: 'button', text: 'Зберегти друзів', onclick: async () => {
          const saved = await run(async () => api('/api/v1/admin/channel-friends', { method: 'PUT', body: mergeList(base, list, (await api('/api/v1/admin/channel-friends')).friends, (friend) => `${friend.platform} ${friend.platform_user_id}`) }), 'Друзів каналу збережено.');
          if (saved) { list = saved.friends; base = structuredClone(list); draw(); }
        } })) : el('p', { class: 'note', text: 'Поки нікого немає.' }));
  }
  draw();
  return [root];
}
