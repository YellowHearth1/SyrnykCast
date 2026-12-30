// «Авто-відповіді»: the bot answers an ordinary message with one of the chosen phrases, in that
// message's chat. Built from the same pieces as «Команди бота»; nothing is stored until «Зберегти».
import { api, el } from './common.js';
import { card, check, field, flash, input, mergeList, run } from './admin-ui.js';
import { platformChecks, variableChips, whole } from './admin-bot-ui.js';

/** An auto-reply answers a person, but not to a command, so there is no count or text after it. */
const VARIABLES = ['user', 'game', 'title', 'uptime', 'site', 'commands'];

function blank() {
  return { name: '', phrases: [], response: '', enabled: true, cooldown_seconds: 120, platforms: [] };
}

function replyCard(reply, limits, remove) {
  const name = input(reply.name, { maxLength: limits.name, placeholder: 'Розклад', autocomplete: 'off' });
  name.addEventListener('input', () => { reply.name = name.value; });
  const phrases = input(reply.phrases.join(', '), { placeholder: 'коли стрім, розклад', autocomplete: 'off' });
  phrases.addEventListener('input', () => { reply.phrases = phrases.value.split(',').map((phrase) => phrase.trim()).filter(Boolean); });
  const response = el('textarea', { value: reply.response, rows: 2, maxLength: limits.response, placeholder: '{user}, етери щовечора о 19:00.' });
  response.addEventListener('input', () => { reply.response = response.value; });
  const cooldown = input(reply.cooldown_seconds, { type: 'number', min: 0, max: limits.cooldown, step: 1 });
  cooldown.addEventListener('input', () => { reply.cooldown_seconds = whole(cooldown.value, 0, limits.cooldown); });
  const enabled = check('Увімкнена', reply.enabled);
  enabled.box.addEventListener('input', () => { reply.enabled = enabled.box.checked; });
  return el('section', { class: 'card stack command-card' },
    el('div', { class: 'grid-2' }, field('Назва для вас', name),
      field('Фрази через кому', phrases, `Цілими словами, великі й малі літери однакові. До ${limits.phrases} фраз.`)),
    field('Що відповідає бот', response, 'Змінні в дужках бот замінить сам. Натисніть змінну, щоб вставити її.'),
    variableChips(response, VARIABLES, (value) => { reply.response = value; }),
    field('Пауза між відповідями в одному чаті, с', cooldown),
    platformChecks(reply),
    el('div', { class: 'row wrap' }, enabled, el('button', { type: 'button', class: 'danger', text: 'Прибрати', onclick: remove })));
}

/** The panel. */
export async function autoRepliesPanel() {
  const answer = await api('/api/v1/admin/auto-replies');
  const { limits } = answer;
  let list = answer.auto_replies;
  let base = structuredClone(list);
  const root = el('div', { class: 'stack' });

  function draw() {
    const cards = list.map((reply, index) => replyCard(reply, limits, () => {
      const before = structuredClone(list);
      list.splice(index, 1);
      draw();
      flash(`Авто-відповідь «${reply.name || '…'}» прибрано. Збережіть, щоб це діяло.`, false, () => { list = before; draw(); });
    }));
    root.replaceChildren(
      card('Авто-відповіді',
        el('p', { class: 'note', text: 'Хтось пише звичайне повідомлення з однією з фраз, наприклад «коли стрім», і бот відповідає під ним у тому самому чаті. Команди з «!» сюди не потрапляють. Перша авто-відповідь у списку, що підійшла, і відповідає.' }),
        el('p', { class: 'note', text: 'Відповідь проходить фільтр слів. Разом із командами бот відповідає щонайбільше 20 разів за хвилину на всі чати.' })),
      ...cards,
      el('div', { class: 'row wrap sticky-save' },
        el('button', { class: 'primary', type: 'button', text: 'Зберегти авто-відповіді', onclick: async () => {
          const saved = await run(async () => api('/api/v1/admin/auto-replies', { method: 'PUT', body: mergeList(base, list, (await api('/api/v1/admin/auto-replies')).auto_replies, (reply) => reply.name) }), 'Авто-відповіді збережено.');
          if (saved) { list = saved.auto_replies; base = structuredClone(list); draw(); }
        } }),
        el('button', { type: 'button', text: 'Додати авто-відповідь', disabled: list.length >= limits.replies, onclick: () => { list.push(blank()); draw(); root.querySelector('.command-card:last-of-type input')?.focus(); } })));
  }
  draw();
  return [root];
}
