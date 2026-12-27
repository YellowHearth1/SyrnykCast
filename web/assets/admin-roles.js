// «Ролі»: what each role allows, the site's own roles and their deletion. Only the owner opens it.
import { api, el } from './common.js';
import { card, check, field, input, run } from './admin-ui.js';
import { RIGHTS } from './admin-rights.js';

const PATH = '/api/v1/admin/roles';

/** «3 людини», «5 людей». */
function peopleCount(count) {
  const [ten, hundred] = [count % 10, count % 100];
  const word = ten === 1 && hundred !== 11 ? 'людина' : ten >= 2 && ten <= 4 && (hundred < 12 || hundred > 14) ? 'людини' : 'людей';
  return `${count} ${word}`;
}

/** The name and the rights of one role; `role` is null for a new one. */
function roleForm(role, reload, close) {
  const title = input(role?.title, { maxLength: 32, placeholder: 'Ведучий ігор' });
  const boxes = RIGHTS.map(([id, label, hint]) => {
    const node = check(label, Boolean(role?.permissions.includes(id)));
    node.right = id;
    return { node, line: el('div', { class: 'stack-tight' }, node, hint ? el('small', { class: 'note', text: hint }) : null) };
  });
  const save = async () => {
    const permissions = boxes.filter(({ node }) => node.box.checked).map(({ node }) => node.right);
    const body = role ? { id: role.id, title: title.value, color: role.color, permissions }
      : { id: `role-${crypto.getRandomValues(new Uint32Array(1))[0].toString(36)}`, title: title.value, permissions, new: true };
    if (await run(() => api(PATH, { method: 'POST', body }), role ? 'Роль збережено.' : 'Роль створено. Дайте її людям у списку вище.')) reload();
  };
  const remove = async () => {
    const holders = role.people ? ` Її втратять: ${peopleCount(role.people)}.` : '';
    if (confirm(`Видалити роль «${role.title}»?${holders}`) && await run(() => api(`${PATH}/${encodeURIComponent(role.id)}`, { method: 'DELETE' }), 'Роль видалено.')) reload();
  };
  return el('div', { class: 'stack' }, field('Назва', title), el('b', { text: 'Що дозволяє' }), ...boxes.map(({ line }) => line),
    el('div', { class: 'row wrap' },
      el('button', { class: 'primary', type: 'button', text: role ? 'Зберегти' : 'Створити', onclick: save }),
      role?.defaults ? el('button', { type: 'button', text: 'Типові права', onclick: () => { for (const { node } of boxes) node.box.checked = role.defaults.includes(node.right); } }) : null,
      close ? el('button', { type: 'button', text: 'Скасувати', onclick: close }) : null,
      role && !role.builtin ? el('button', { class: 'danger', type: 'button', text: 'Видалити роль', onclick: remove }) : null));
}

/** The cards under the list of people. */
export function roleCards(roles, reload) {
  const rows = roles.map((role) => {
    const box = el('div', { class: 'stack' });
    const summary = () => {
      const given = RIGHTS.filter(([id]) => role.permissions.includes(id)).map(([, label]) => label);
      const what = role.id === 'owner' ? 'Дозволено все. Змінити не можна.' : given.join(', ') || 'Нічого не дозволяє, лише позначка.';
      box.replaceChildren(el('div', { class: 'list-row' },
        el('div', { class: 'grow stack-tight' }, el('strong', { text: role.title }), el('span', { class: 'note', text: what })),
        el('span', { class: 'note', text: peopleCount(role.people) }),
        role.id === 'owner' ? null : el('button', { type: 'button', text: 'Змінити', 'aria-label': `Змінити роль: ${role.title}`, onclick: () => box.replaceChildren(roleForm(role, reload, summary)) })));
    };
    summary();
    return box;
  });
  return [card('Ролі', el('p', { class: 'note', text: 'Людина з роллю бачить у панелі автора лише ті розділи, які ви їй дозволили. Ключі, гроші й налаштування сайту лишаються тільки у власника.' }), ...rows),
    card('Нова роль', roleForm(null, reload))];
}
