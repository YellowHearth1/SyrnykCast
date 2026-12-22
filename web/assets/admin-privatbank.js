// «ПриватБанк» in the creator's panel (В-628): the owner pastes an «Автоклієнт» token of their
// sole-trader (ФОП) account, and incoming transfers marked as donations show in chat, top up
// wallets by code and count towards the goal.
import { api, el, formatTime } from './common.js';
import { card, check, field, flash, input, outsideLink, run } from './admin-ui.js';

/** «Конверт»: any card holder's envelope, with the sums the streamer enters by hand (В-628). */
function envelopeCard(envelope, reload) {
  const title = input(envelope?.title || '', { maxLength: 60, placeholder: 'На новий мікрофон' });
  const url = input(envelope?.url || '', { type: 'url', spellcheck: false, placeholder: 'https://…privat24.ua/…' });
  const raised = input(envelope?.raised ?? '', { type: 'number', min: 0, max: 100000000, step: 1 });
  const goal = input(envelope?.goal ?? '', { type: 'number', min: 1, max: 100000000, step: 1 });
  const number = (field) => (field.value.trim() === '' ? null : Number(field.value));
  const save = el('button', { class: 'primary', type: 'button', text: envelope ? 'Зберегти' : 'Показати конверт', onclick: async () => {
    const body = { title: title.value, url: url.value, raised: number(raised), goal: number(goal) };
    if (await run(() => api('/api/v1/admin/privat-envelope', { method: 'PUT', body }), 'Конверт збережено.')) reload();
  } });
  const remove = envelope ? el('button', { class: 'danger', type: 'button', text: 'Прибрати', onclick: async () => {
    if (!confirm('Прибрати конверт із сайту? Сам конверт у Приват24 лишиться.')) return;
    if (await run(() => api('/api/v1/admin/privat-envelope', { method: 'DELETE' }), 'Конверт прибрано.')) reload();
  } }) : null;
  return card('Конверт ПриватБанку',
    el('p', { class: 'note', text: 'Конверт може відкрити будь-хто з карткою ПриватБанку. Під етером з\'явиться картка з кнопкою «Поповнити конверт» і QR-кодом для телефона. ПриватБанк не дає API для конвертів, тож сайт не бачить поповнень: суму ви за бажання оновлюєте тут вручну, а донати з конверта не з\'являються в чаті.' }),
    el('ol', {},
      el('li', { text: 'У застосунку Приват24 відкрийте «Конверти», виберіть конверт і натисніть «Поділитися» → «Посилання для поповнення».' }),
      el('li', { text: 'Вставте посилання сюди. Підходять лише посилання на privat24.ua чи privatbank.ua.' }),
      el('li', { text: `Щоб показати поступ на екрані етеру, додайте в OBS як «Браузер» смужку сайту ${location.origin}/goals-overlay?kind=envelope (коли вписано суму й ціль) або віджет із самих Конвертів, який оновлюється сам.` })),
    field('Назва', title, 'Порожня показує «Конверт ПриватБанку».'),
    field('Посилання для поповнення', url, ''),
    el('div', { class: 'grid-2' }, field('Зібрано, грн (за бажанням)', raised, 'Порожнє поле ховає суму.'), field('Ціль, грн (за бажанням)', goal, 'Разом із сумою показує смужку.')),
    envelope?.updated_at ? el('p', { class: 'note', text: `Оновлено: ${formatTime(envelope.updated_at)}.` }) : null,
    el('div', { class: 'row' }, save, remove));
}

/** The section; `reload` draws it again after a change. */
export async function privatbankPanel(reload) {
  const [status, envelope] = await Promise.all([api('/api/v1/admin/privatbank'), api('/api/v1/admin/privat-envelope')]);
  const li = (...parts) => el('li', {}, ...parts);
  const token = input('', { type: 'password', autocomplete: 'off', spellcheck: false, placeholder: status ? 'Збережено. Вставте новий, щоб замінити' : '' });
  const account = input('', { spellcheck: false, placeholder: status ? `Рахунок, що закінчується на ${status.account_end}` : 'UA…' });
  const every = check('Кожне надходження на рахунок — донат', Boolean(status?.every_transfer));
  const purpose = check('Показувати призначення платежу в чаті', Boolean(status?.show_purpose));
  const save = el('button', { class: 'primary', type: 'button', text: status ? 'Зберегти' : 'Підключити', onclick: async () => {
    if (!status && !token.value.trim()) { flash('Вставте токен Автоклієнта.', true); return; }
    if (!account.value.trim()) { flash('Вкажіть рахунок ФОП ще раз, щоб зберегти.', true); return; }
    const body = { token: token.value, account: account.value, every_transfer: every.box.checked, show_purpose: purpose.box.checked };
    if (await run(() => api('/api/v1/admin/privatbank', { method: 'PUT', body }), 'ПриватБанк підключено.')) reload();
  } });
  const remove = status ? el('button', { class: 'danger', type: 'button', text: 'Відключити', onclick: async () => {
    if (!confirm('Відключити ПриватБанк? Нові перекази перестануть з\'являтися в чаті.')) return;
    if (await run(() => api('/api/v1/admin/privatbank', { method: 'DELETE' }), 'ПриватБанк відключено.')) reload();
  } }) : null;
  const state = status
    ? el('div', { class: 'list-row' }, el('b', { class: 'grow', text: `Рахунок …${status.account_end}` }),
      el('span', { class: `pill ${status.connected ? 'ok' : status.error ? 'bad' : ''}`, text: status.connected ? 'працює' : status.error ? 'помилка' : 'перевіряю…' }))
    : el('p', { class: 'note', text: 'Ще не підключено.' });
  return [
    envelopeCard(envelope, reload),
    card('Рахунок ФОП у ПриватБанку',
      el('p', { class: 'note', text: 'Для звичайних карток ПриватБанк не дає API, а для рахунку ФОП є Автоклієнт: токен лише для читання балансів і виписок. Сервер читає виписку раз на хвилину. Переказ із кодом гаманця SC-… або словом «донат» у призначенні з\'являється в чаті рядком «Підтримка», поповнює гаманець глядача й іде в ціль збору.' }),
      el('p', { class: 'note', text: 'На рахунок ФОП приходять і оплати клієнтів, тому інші надходження сервер пропускає, якщо ви не позначите, що кожне надходження — донат. Ім\'я платника в чат не потрапляє, а призначення — лише якщо ви це ввімкнете: банк платника часто дописує туди ПІБ або номер договору.' }),
      state, status?.error ? el('p', { class: 'err', text: status.error }) : null,
      status?.checked_at ? el('p', { class: 'note', text: `Остання вдала перевірка: ${formatTime(status.checked_at)}.` }) : null),
    card('Токен і рахунок',
      el('ol', {},
        li('Відкрийте ', outsideLink('https://acp.privatbank.ua/', 'Приват24 для бізнесу'), ' → «Облік та звіти» → «Інтеграція (Автоклієнт)» → «Підключити додаток» → API, заповніть поля, збережіть і натисніть «Встановити»: банк покаже токен.'),
        li('Якщо банк пропонує вибрати права токена, залиште лише баланси й виписки: платежів сайтові робити не треба.'),
        li('Вставте токен і IBAN рахунку ФОП сюди. Перекази, які вже є у виписці, поповнять гаманці й ціль, але в чаті не з\'являться.'),
        li('Щоб глядачі знали, куди переказувати, впишіть IBAN у розділі «Підписки» → «Валюта каналу» → «Переказ на картку чи IBAN». Тоді глядачі зможуть купувати підписки з гаманця й без Donatello.')),
      field('Токен Автоклієнта', token, 'Сервер зберігає його зашифрованим і більше ніде не показує. Не показуйте його на етері.'),
      field('IBAN рахунку ФОП', account, 'Номер картки не підходить: Автоклієнт бачить лише рахунки ФОП.'),
      every, purpose,
      el('div', { class: 'row' }, save, remove)),
  ];
}
