// «Місце на диску» in the creator's panel: what takes the room, what to do about it, and the
// warning on the home page when it runs out.
import { api, el } from './common.js';
import { card, flash } from './admin-ui.js';

const size = (bytes) => (bytes >= 1e9
  ? `${(bytes / 1e9).toLocaleString('uk', { maximumFractionDigits: 1 })} ГБ`
  : `${(bytes / 1e6).toLocaleString('uk', { maximumFractionDigits: 1 })} МБ`);
/** Below this the unused part of the database is not worth a pause of the site. */
const WORTH_COMPACTING = 50e6;

/** Each kind of data: its name and where its size is decided. */
const KINDS = {
  recordings: ['Записи етерів', 'Скільки їм можна займати, ви вирішуєте в «Трансляція» → «Записи етерів». Там само їх можна видалити.', 'stream'],
  clips: ['Кліпи', 'Межа для кліпів у чаті — теж у «Трансляція» → «Записи етерів».', 'stream'],
  database: ['База: люди, чат, картинки', 'Найбільше тут картинок і повідомлень. Скільки днів зберігати чат, ви вирішуєте в «Налаштування».', 'site'],
  backups: ['Резервні копії', 'Скільки копій зберігати й чи брати в них записи, ви вирішуєте в «Резервні копії».', 'backups'],
  voices: ['Голоси Piper', 'Зайві голоси можна видалити в «Сповіщення».', 'alerts'],
  before_import: ['Дані до перенесення', 'Тека before-import-… з попередніми даними. Коли переконаєтеся, що все працює, видаліть її на комп\'ютері сервера.', 'moving'],
  other: ['Решта', 'Ключі, сертифікати, словники й моделі.', null],
};

/** The warning on the home page; nothing while there is enough room. */
export function spaceWarning(space) {
  if (!space || space.level === 'ok') return null;
  const text = space.level === 'critical'
    ? `На диску лишилося ${size(space.free)}. Скоро сайт перестане приймати файли, а потім зупиняться чат і вхід.`
    : `На диску лишилося ${size(space.free)}. Варто звільнити місце, поки все працює.`;
  return card('Мало місця на диску', el('p', { class: 'err', role: 'alert', text }), el('a', { class: 'button primary', href: '#space', text: 'Подивитися, що займає місце' }));
}

function view(space, show) {
  const used = space.total && space.free != null ? space.total - space.free : null;
  const largest = Math.max(1, ...space.parts.map((part) => part.bytes));
  const rows = space.parts.map((part) => {
    const [name, hint, panel] = KINDS[part.kind] || KINDS.other;
    return el('li', { class: 'stack-tight' },
      el('div', { class: 'row' }, el('strong', { class: 'grow', text: name }), el('span', { text: size(part.bytes) })),
      el('meter', { min: 0, max: largest, value: part.bytes, 'aria-label': `${name}: ${size(part.bytes)}` }),
      el('p', { class: 'note' }, hint, panel ? ' ' : null, panel ? el('a', { href: `#${panel}`, text: 'Відкрити' }) : null));
  });
  const compact = el('button', { type: 'button', text: 'Стиснути базу', onclick: async () => {
    if (!confirm('Стиснути базу зараз? На цей час, зазвичай до хвилини, сайт завмре.')) return;
    compact.disabled = true;
    compact.textContent = 'Стискаю…';
    try {
      const result = await api('/api/v1/admin/space', { method: 'POST' });
      flash(`Звільнено ${size(result.freed)}.`);
      show(result.space);
    } catch (error) {
      flash(error.message, true);
      compact.disabled = false;
      compact.textContent = 'Стиснути базу';
    }
  } });
  return [
    space.free == null
      ? el('p', { class: 'note', text: 'Скільки місця вільно, система не повідомила.' })
      : el('p', { class: space.level === 'ok' ? 'good' : 'err', role: 'status', text: `Вільно ${size(space.free)}${used == null ? '' : ` з ${size(space.total)}`}.` }),
    el('p', { class: 'note', text: 'Коли місця мало, панель попереджає на головній сторінці, а вебхук із подією «Нагадування безпеки» надсилає повідомлення. На останніх гігабайтах сервер сам лишає тільки найновішу резервну копію, далі перестає приймати нові файли, щоб чат і вхід працювали.' }),
    el('ul', { class: 'plain-list stack' }, ...rows),
    el('p', { class: 'note', text: `У базі картинки займають ${size(space.pictures)}. Те, що видалено, база використовує знову, але сам файл від цього не меншає.` }),
    space.database_unused >= WORTH_COMPACTING
      ? el('div', { class: 'stack-tight' }, el('p', { text: `У файлі бази ${size(space.database_unused)} зараз порожні. Їх можна повернути диску.` }), compact)
      : null,
  ];
}

export function spacePanel() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Рахую…' }));
  const show = (space) => box.replaceChildren(...view(space, show).filter(Boolean));
  api('/api/v1/admin/space').then(show).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  return [card('Місце на диску', box)];
}
