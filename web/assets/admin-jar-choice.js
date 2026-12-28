// «Вибір глядача за кодом» in the section «monobank» (В-578, В-629): which GIFs, sounds, votes and
// videos a viewer may choose for a top-up of the jar, from what sum, and what became of the last
// codes. A real top-up is not needed to see whether a comment works: the card reads one as the
// server would and starts nothing.
import { api, el, formatTime } from './common.js';
import { card, check, field, flash, input, run } from './admin-ui.js';
import { checkList, manualPanel } from './manual-setup.js';

const URL_SETTINGS = '/api/v1/admin/jar/choices';
const KINDS = [
  ['gif', 'GIF і картинки з наліпок каналу'],
  ['sound', 'Звуки зі списку нижче'],
  ['vote', 'Голос у голосуванні, що триває'],
  ['video', 'Уривок відео з YouTube'],
];
const KIND_NAMES = { gif: 'GIF', sound: 'звук', vote: 'голос', video: 'відео' };

/** What a code did, as one line of a list. */
function outcomeRow(outcome) {
  const name = outcome.kind ? `${KIND_NAMES[outcome.kind]} «${outcome.title}»` : 'код';
  return el('div', { class: 'list-row' },
    el('span', { class: `pill ${outcome.ok ? 'ok' : 'bad'}`, text: outcome.ok ? 'спрацював' : 'не спрацював' }),
    el('span', { class: 'grow', text: outcome.ok ? name : `${outcome.kind ? `${name}: ` : ''}${outcome.reason}` }),
    outcome.at ? el('span', { class: 'note', text: formatTime(outcome.at) }) : null);
}

/** What keeps the button from viewers, or a kind from the window, each with the way to fix it. */
function problems(state) {
  const { settings, jar } = state;
  const found = [];
  const add = (level, title, detail = '') => found.push({ level, title, detail });
  if (!settings.enabled) return found;
  if (state.free_site) add('error', 'Сайт безплатний, тому грошей не бере.', 'Вимкніть безплатний режим у розділі «Підписки», якщо хочете приймати донати.');
  if (!jar.connected) add('error', 'Банку ще не підключено.', 'Вставте токен або вкажіть файл із донатами в цьому ж розділі.');
  else if (!jar.hryvnias) add('error', 'Банка не в гривнях.', 'Найменші суми тут у гривнях, тож вибір працює лише з гривневою банкою.');
  else if (!jar.url && !settings.jar_url) add('error', 'Сайт не знає посилання на банку.', 'Вставте його в поле «Посилання на банку» і збережіть.');
  if (settings.gif.on && !state.gifs.some((gif) => gif.shown)) add('warn', 'Немає жодного GIF для вибору.', 'Додайте наліпки в розділі «Емоджі» або поверніть сховані нижче.');
  if (settings.sound.on && !state.sounds.length) add('warn', 'Список звуків порожній.', 'Додайте звук нижче: із бібліотеки або свій файл.');
  const shown = [['gif', 'GIF'], ['sound', 'звук']].filter(([kind]) => settings[kind].on);
  if (shown.length && state.alert && !state.alert.on) add('warn', 'Сповіщення «Підтримка» вимкнено, тому GIF і звук не з\'являться на етері.', 'Увімкніть його в розділі «Сповіщення».');
  const quiet = shown.filter(([kind]) => settings[kind].least < (state.alert?.least || 0));
  if (state.alert?.on && quiet.length) add('warn', `Сповіщення «Підтримка» з'являється від ${state.alert.least}, а ${quiet.map(([kind, name]) => `${name} від ${settings[kind].least} ₴`).join(' і ')}.`, 'Підніміть найменшу суму тут або зменште поріг у розділі «Сповіщення».');
  if (settings.sound.on && state.alert?.on && state.alert.volume === 0) add('warn', 'Гучність сповіщення «Підтримка» нульова, тому звуків не буде чути.', 'Збільште її в розділі «Сповіщення».');
  if (settings.video.on && !state.requests_enabled) add('warn', 'Замовлення відео вимкнено, тому відео вибрати не можна.', 'Увімкніть їх у розділі «Замовлення відео»: відео з донатів іде в ту саму чергу.');
  if (!found.length) add('ok', 'Глядачі бачать кнопку «Поповнити банку» з вікном вибору.');
  return found;
}

function settingsCard(state, reload) {
  const { settings, jar } = state;
  const enabled = check('Глядач може вибрати, що станеться на етері за його донат', settings.enabled);
  const rows = KINDS.map(([kind, label]) => {
    const on = check(label, settings[kind].on);
    on.classList.add('grow');
    const least = input(settings[kind].least, { type: 'number', min: 1, max: 100000, step: 1, 'aria-label': `${label}: найменша сума, гривень` });
    return { kind, on, least, node: el('div', { class: 'row jar-rule' }, on, el('span', { class: 'note', text: 'від' }), least, el('span', { class: 'note', text: '₴' })) };
  });
  const longest = input(settings.video_max_s, { type: 'number', min: 5, max: 600, step: 1 });
  const url = input(settings.jar_url, { type: 'url', placeholder: 'https://send.monobank.ua/jar/…', autocomplete: 'off', spellcheck: false });
  const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: async () => {
    const body = { ...settings, enabled: enabled.box.checked, jar_url: url.value, video_max_s: Math.round(Number(longest.value)) || 0 };
    for (const { kind, on, least } of rows) body[kind] = { on: on.box.checked, least: Math.round(Number(least.value)) || 0 };
    if (await run(() => api(URL_SETTINGS, { method: 'PUT', body }), body.enabled ? 'Збережено. Вікно вибору відкривається кнопкою «Поповнити банку» під етером.' : 'Збережено. Вибір вимкнено, донати приходять як звичайні.')) reload();
  } });
  return card('Вибір глядача за кодом',
    el('p', { class: 'note', text: 'Глядач вибирає GIF, звук, відповідь у голосуванні чи уривок відео на сайті й отримує коментар із коротким кодом, наприклад zmgwkwyq. Коли він поповнить банку з цим коментарем, сервер за кодом знайде вибір. Код не видно ні в чаті, ні на екрані. Якщо код із помилкою або сума замала, донат зараховується як звичайний.' }),
    enabled,
    ...rows.map((row) => row.node),
    field('Найдовший уривок відео, секунд', longest, 'Від 5 до 600. Відео можуть вибрати лише ті, хто увійшов на сайт.'),
    jar.url ? null : field('Посилання на банку', url, 'Те саме посилання, яким ви ділитеся з донатерами. Коли донати приходять із файлу, сайт його сам не знає.'),
    ...checkList(problems(state)),
    el('div', { class: 'row' }, save));
}

/** Which stickers viewers see in the window; a press hides or shows one at once. */
function gifsCard(state, reload) {
  const { settings, gifs } = state;
  if (!gifs.length) return null;
  const toggle = (gif) => {
    const hidden = gif.shown ? [...settings.hidden_gifs, gif.name] : settings.hidden_gifs.filter((name) => name !== gif.name);
    return run(() => api(URL_SETTINGS, { method: 'PUT', body: { ...settings, hidden_gifs: hidden } }), gif.shown ? `«${gif.name}» сховано від глядачів.` : `«${gif.name}» знову можна вибрати.`).then((done) => { if (done) reload(); });
  };
  return card('GIF для вибору',
    el('p', { class: 'note', text: 'Тут усі наліпки каналу з розділу «Емоджі». Натисніть, щоб сховати наліпку від вибору або повернути. Код належить назві наліпки й не змінюється, навіть якщо ви заміните картинку.' }),
    el('div', { class: 'jar-gifs' }, ...gifs.map((gif) => el('div', { class: 'stack-tight jar-gif-item' },
      el('button', { type: 'button', class: 'jar-gif', 'aria-pressed': String(gif.shown), title: gif.name, 'aria-label': `${gif.name}: ${gif.shown ? 'можна вибрати' : 'сховано'}`, onclick: () => toggle(gif) },
        el('img', { src: `/avatars/${gif.hash}`, alt: '', loading: 'lazy', decoding: 'async' })),
      el('small', { class: 'note', text: gif.name }),
      gif.code && gif.shown ? el('code', { class: 'code', text: gif.code }) : null))));
}

/** The list of sounds and the form that adds one, with the picker the alerts use. */
function soundsCard(state, reload) {
  const { sounds, max_sounds: most } = state;
  const list = sounds.map((item) => el('div', { class: 'list-row' },
    el('b', { class: 'grow', text: item.title }), el('code', { class: 'code', text: item.code }),
    el('button', { type: 'button', text: 'Послухати', 'aria-label': `Послухати: ${item.title}`, onclick: () => import('./alert-render.js').then((module) => module.playSound(item.sound, 70)) }),
    el('button', { type: 'button', class: 'danger', text: 'Прибрати', 'aria-label': `Прибрати: ${item.title}`, onclick: async () => {
      if (!confirm(`Прибрати «${item.title}»? Його код ${item.code} перестане працювати, і той самий код уже не повернеться.`)) return;
      if (await run(() => api(`/api/v1/admin/jar/sounds/${encodeURIComponent(item.code)}`, { method: 'DELETE' }), 'Звук прибрано.')) reload();
    } })));
  const form = el('div', { class: 'stack' });
  const open = el('button', { type: 'button', text: 'Додати звук', disabled: sounds.length >= most, onclick: async () => {
    open.hidden = true;
    const { soundChoice } = await import('./admin-alerts.js');
    const draft = { sound: { type: 'library', id: 'steel-01' } };
    const title = input('', { maxLength: 40, placeholder: 'Наприклад, Оплески' });
    form.replaceChildren(
      field('Назва для глядачів', title),
      ...soundChoice(draft, 'sound', () => {}, null),
      el('div', { class: 'row' },
        el('button', { class: 'primary', type: 'button', text: 'Додати до списку', onclick: async () => {
          if (await run(() => api('/api/v1/admin/jar/sounds', { method: 'POST', body: { title: title.value, sound: draft.sound } }), 'Звук додано.')) reload();
        } }),
        el('button', { type: 'button', text: 'Скасувати', onclick: () => { form.replaceChildren(); open.hidden = false; } })));
    title.focus();
  } });
  return card('Звуки для вибору',
    el('p', { class: 'note', text: 'Глядач вибирає лише з цього списку, своїх файлів він додати не може. Гучність така сама, як у сповіщенні «Підтримка».' }),
    ...(list.length ? list : [el('p', { class: 'note', text: 'Поки порожньо.' })]),
    el('div', { class: 'row' }, open), form);
}

/** The codes that never change, as text to paste under the stream on another platform. */
function codesText({ settings, gifs, sounds }) {
  const lines = [];
  if (settings.gif.on) lines.push(...gifs.filter((gif) => gif.shown && gif.code).map((gif) => `${gif.code} GIF «${gif.name}», від ${settings.gif.least} грн`));
  if (settings.sound.on) lines.push(...sounds.map((sound) => `${sound.code} звук «${sound.title}», від ${settings.sound.least} грн`));
  return lines.join('\n');
}

function listCard(state) {
  const text = codesText(state);
  if (!state.settings.enabled || !text) return null;
  const box = el('textarea', { readOnly: true, rows: Math.min(8, text.split('\n').length + 1), 'aria-label': 'Список кодів' });
  box.value = text;
  return card('Список кодів',
    el('p', { class: 'note', text: 'Коди GIF і звуків однакові для всіх і не змінюються, тож список можна повісити, наприклад, під етером на Twitch. Тоді глядачеві не треба заходити на сайт: досить вписати код у коментар до банки. Коди голосувань і відео тимчасові, їх видно лише у вікні на сайті.' }),
    box,
    el('div', { class: 'row' }, el('button', { type: 'button', text: 'Скопіювати список', onclick: () => navigator.clipboard?.writeText(text).then(() => flash('Скопійовано.')) })));
}

/** Reads a comment the way the server does with a real donation. */
function tryCard(state) {
  const comment = input('', { placeholder: 'zmgwkwyq гарного етеру', autocomplete: 'off', spellcheck: false });
  const sum = input(20, { type: 'number', min: 0, max: 1000000, step: 1 });
  const answer = el('div', { class: 'stack-tight', role: 'status' });
  const press = el('button', { type: 'button', text: 'Перевірити коментар', onclick: async () => {
    const result = await api('/api/v1/admin/jar/check', { method: 'POST', body: { comment: comment.value, sum: Math.max(0, Math.round(Number(sum.value)) || 0) } }).catch((error) => { flash(error.message, true); return null; });
    if (!result) return;
    answer.replaceChildren(
      ...(result.outcomes.length ? result.outcomes.map((outcome) => outcomeRow({ ...outcome, at: 0 })) : [el('p', { class: 'note', text: 'Кодів у коментарі немає: це звичайний донат.' })]),
      el('p', { class: 'note', text: result.text ? `Текст сповіщення: ${result.text}` : 'Сповіщення буде без тексту.' }));
  } });
  return state.settings.enabled ? card('Перевірити коментар',
    el('p', { class: 'note', text: 'Покаже, що запустить донат із таким коментарем і сумою. Нічого насправді не запускається, і гроші не потрібні.' }),
    field('Коментар', comment), field('Сума, гривень', sum),
    el('div', { class: 'row' }, press), answer) : null;
}

function lastCard({ last, settings, comment_chars: chars }) {
  if (!last.length && !settings.enabled) return null;
  return card('Останні коди з донатів',
    ...(last.length ? last.map(outcomeRow) : [el('p', { class: 'note', text: 'Донатів із кодами ще не було.' })]),
    manualPanel({
      did: [['Де зберігаються коди', 'у базі сайту, поруч із наліпками'], ['Скільки діють', 'GIF і звуки постійно, відповіді, поки триває голосування, відео добу й один раз']],
      change: [
        `Код має 8 знаків: zm, п'ять знаків номера й один контрольний. Літер i, l, o та цифр 0 і 1 у ньому немає. Весь коментар до банки має до ${chars} знаків.`,
        'Код можна вписати рукою: великі літери й однакові на вигляд українські сервер читає так само. Одрук контрольний знак помічає, тому помилковий код ніколи не запустить чужого вибору.',
        'Щоб код GIF перестав діяти, сховайте або видаліть наліпку, щоб код звуку перестав діяти, приберіть звук зі списку.',
      ],
    }));
}

/** The cards of the section; `reload` draws the section again after a change. */
export async function jarChoiceCards(reload) {
  const state = await api(URL_SETTINGS);
  const more = state.settings.enabled || state.sounds.length;
  return [
    settingsCard(state, reload),
    ...(more ? [gifsCard(state, reload), soundsCard(state, reload), listCard(state), tryCard(state)] : []),
    lastCard(state),
  ].filter(Boolean);
}
