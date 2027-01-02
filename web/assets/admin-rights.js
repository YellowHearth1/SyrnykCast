// What a role may allow and which sections of the panel each right opens. The server checks every
// request on its own; this list only decides what to show.

/** `[right, title, what it opens, sections of the panel]`, from the quietest to the strongest. */
export const RIGHTS = [
  ['bypass_slow_mode', 'Писати без повільного режиму', '', []],
  ['bypass_word_filter', 'Писати без фільтра слів', 'Фільтр не чіпає повідомлень на цьому сайті.', []],
  ['delete_messages', 'Студія й видалення повідомлень', 'Відкриває студію: чат, чергу фільтра, скарги й замовлення пісень.', []],
  ['timeout', 'Давати таймаут', '', []],
  ['ban', 'Блокувати людей і чистити чат', 'Також відкриває «Журнал дій» із тим, що зробили в чаті інші.', ['journal']],
  ['lift_sanctions', 'Знімати таймаути й блокування', '', []],
  ['manage_stream', 'Міняти назву й гру етеру', 'Також оголошення в чат. Форма стоїть у студії, тож потрібне й право «Студія».', []],
  ['manage_emotes', 'Емоджі й наліпки', 'Додавати, видаляти й розкладати за категоріями.', ['emotes']],
  ['manage_rewards', 'Нагороди, досягнення, голосування', 'Також бали глядачів і черга нагород.', ['rewards', 'achievements', 'votes']],
  ['manage_bot', 'Бот і заборонені слова', 'Команди, таймери, авто-відповіді, цитати, друзі каналу, режими чату.', ['commands', 'timers', 'auto_replies', 'quotes', 'friends', 'words', 'caught']],
  ['manage_site', 'Сповіщення й чат на екрані', 'Вигляд і звуки того, що бачать глядачі в етері.', ['alerts', 'chat_overlay', 'scene']],
  ['manage_roles', 'Роздавати ролі', 'Людина зможе дати собі й іншим будь-яку роль, крім власника. Давайте лише тим, кому довіряєте.', ['people']],
];

/** The sections a helper with these rights sees; the owner sees all of them. */
export const panelsFor = (permissions) => RIGHTS.filter(([id]) => permissions.includes(id)).flatMap(([, , , panels]) => panels);
