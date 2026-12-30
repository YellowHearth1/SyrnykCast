// «Команди бота»: what the bot answers to `!гра`, `!етер` and the streamer's own commands, in every
// chat. Each answer shows at once with sample values, and nothing is stored until «Зберегти».
import { api, el } from './common.js';
import { card, check, field, flash, input, mergeList, run } from './admin-ui.js';
import { platformChecks, variableChips, whole } from './admin-bot-ui.js';

/** Variables of a command's answer, in the order the panel offers them. */
const VARIABLES = ['user', 'game', 'title', 'uptime', 'site', 'count', 'args', 'commands', 'quote', 'addquote'];

/** Fills a template the way the server does, with sample values, for the preview. */
function sample(template, list, game) {
  const values = {
    user: 'Олена', game: game || 'гру ще не вибрано', title: 'Вечірній етер', uptime: '1 год 5 хв',
    site: location.origin, count: '3', args: 'приклад', quote: '#3: «Я не впав, це тактика»', addquote: '4',
    commands: list.filter((item) => item.enabled && item.audience === 'everyone').map((item) => `!${item.name}`).join(', '),
  };
  return template.replace(/\{([a-z]+)\}/g, (whole, name) => values[name] ?? whole).trim().replace(/^[!/. ]+/, '');
}

function blank() {
  return { name: '', aliases: [], response: '', enabled: true, audience: 'everyone', cooldown_seconds: 10, platforms: [] };
}

/** The counter of `{count}`: the number of calls so far, which the streamer may set, for example to
 * zero for a new run of a game. It is stored at once, apart from «Зберегти команди». */
function counterRow(command, counts) {
  const value = input(counts[command.name] ?? 0, { type: 'number', min: 0, max: 1000000000, step: 1 });
  return el('div', { class: 'row wrap' }, field('Лічильник {count}', value, 'Скільки разів команду вже викликали. Наступний виклик покаже на одиницю більше.'),
    el('button', { type: 'button', text: 'Змінити лічильник', onclick: async () => {
      const saved = await run(() => api(`/api/v1/admin/commands/${encodeURIComponent(command.name)}/count`, { method: 'PUT', body: { value: whole(value.value, 0, 1000000000) } }), `Лічильник !${command.name} змінено.`);
      if (saved) { Object.assign(counts, saved.counts); value.value = counts[command.name] ?? 0; }
    } }));
}

function commandCard(command, list, { game, remove, changed, counts, saved }) {
  const preview = el('p', { class: 'note command-preview' });
  const show = () => { preview.textContent = command.response ? `Бот відповість: ${sample(command.response, list, game)}` : 'Напишіть відповідь бота.'; };
  const name = input(command.name, { maxLength: 25, placeholder: 'гра', autocomplete: 'off', spellcheck: false });
  name.addEventListener('input', () => { command.name = name.value.trim().replace(/^!+/, ''); changed(); });
  const aliases = input(command.aliases.join(', '), { placeholder: 'game, гра2', autocomplete: 'off', spellcheck: false });
  aliases.addEventListener('input', () => { command.aliases = aliases.value.split(',').map((alias) => alias.trim().replace(/^!+/, '')).filter(Boolean); });
  const response = el('textarea', { value: command.response, rows: 2, maxLength: 400, placeholder: 'Зараз граємо: {game}' });
  response.addEventListener('input', () => { command.response = response.value; show(); });
  const chips = variableChips(response, VARIABLES, (value) => { command.response = value; show(); });
  const enabled = check('Увімкнена', command.enabled);
  enabled.box.addEventListener('input', () => { command.enabled = enabled.box.checked; changed(); });
  const audience = el('select', {}, el('option', { value: 'everyone', text: 'Усі в чаті' }), el('option', { value: 'moderators', text: 'Лише стример і модератори' }));
  audience.value = command.audience;
  audience.addEventListener('input', () => { command.audience = audience.value; changed(); });
  const cooldown = input(command.cooldown_seconds, { type: 'number', min: 0, max: 3600, step: 1 });
  cooldown.addEventListener('input', () => { command.cooldown_seconds = whole(cooldown.value, 0, 3600); });
  show();
  return el('section', { class: 'card stack command-card' },
    el('div', { class: 'grid-2' }, field('Команда (без «!»)', name), field('Інші назви через кому', aliases)),
    field('Відповідь бота', response, 'Змінні в дужках бот замінить сам. Натисніть змінну, щоб вставити її.'), chips, preview,
    el('div', { class: 'grid-2' }, field('Хто може викликати', audience), field('Пауза між відповідями в одному чаті, с', cooldown)),
    platformChecks(command),
    saved && command.response.includes('{count}') ? counterRow(command, counts) : null,
    el('div', { class: 'row wrap' }, enabled, el('button', { type: 'button', class: 'danger', text: 'Прибрати', onclick: remove })));
}

/** The panel; `game` is the current game, for the sample answers. */
export async function commandsPanel(game) {
  const answer = await api('/api/v1/admin/commands');
  let list = answer.commands;
  let base = structuredClone(list);
  const counts = answer.counts;
  // A counter belongs to a stored command; a new or renamed one gets it after «Зберегти».
  let stored = new Set(list.map((command) => command.name));
  const root = el('div', { class: 'stack' });

  function draw() {
    const changed = () => {};
    const cards = list.map((command, index) => commandCard(command, list, {
      game,
      changed,
      counts,
      saved: stored.has(command.name),
      remove: () => {
        const before = structuredClone(list);
        list.splice(index, 1);
        draw();
        flash(`Команду !${command.name || '…'} прибрано. Збережіть, щоб це діяло.`, false, () => { list = before; draw(); });
      },
    }));
    root.replaceChildren(
      card('Команди бота',
        el('p', { class: 'note', text: 'Хтось пише в чат, наприклад, «!гра», і бот відповідає в тому самому чаті: тут, на Twitch чи на YouTube. Саму команду й відповідь в інші чати бот не пересилає. Відповідь проходить фільтр слів, а з тексту глядача посилання й згадки прибираються.' }),
        el('p', { class: 'note', text: 'Пауза не дає одній команді засипати чат, а на всі чати разом бот відповідає щонайбільше 20 разів за хвилину, щоб платформи не обмежили його акаунт.' })),
      ...cards,
      el('div', { class: 'row wrap sticky-save' },
        el('button', { class: 'primary', type: 'button', text: 'Зберегти команди', onclick: async () => {
          const saved = await run(async () => api('/api/v1/admin/commands', { method: 'PUT', body: mergeList(base, list, (await api('/api/v1/admin/commands')).commands, (command) => command.name) }), 'Команди збережено. Бот уже відповідає на них.');
          if (saved) { list = saved.commands; base = structuredClone(list); stored = new Set(list.map((command) => command.name)); draw(); }
        } }),
        el('button', { type: 'button', text: 'Додати команду', onclick: () => { list.push(blank()); draw(); root.querySelector('.command-card:last-of-type input')?.focus(); } }),
        el('button', { type: 'button', text: 'Повернути початкові', onclick: () => {
          const before = structuredClone(list);
          list = structuredClone(answer.defaults);
          draw();
          flash('Повернуто початковий список. Збережіть, щоб він діяв.', false, () => { list = before; draw(); });
        } })));
  }
  draw();
  return [root];
}
