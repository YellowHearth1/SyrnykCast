// «Перенесення сайту» in the creator's panel (В-471): download an archive of the
// whole site, or bring one from another computer; it replaces the data on the next start.
import { api, el } from './common.js';
import { card, commandRow, flash } from './admin-ui.js';
import { aiReportButton } from './ai-report.js';
import { codeLine, manualPanel } from './manual-setup.js';

const megabytes = (bytes) => `${(bytes / (1024 * 1024)).toLocaleString('uk', { maximumFractionDigits: 1 })} МБ`;
/** «1 файл», «3 файли», «5 файлів». */
const fileCount = (count) => {
  const form = new Intl.PluralRules('uk').select(count);
  return `${count} ${form === 'one' ? 'файл' : form === 'few' ? 'файли' : 'файлів'}`;
};

/** Sends the chosen archive as it is; the server checks it byte for byte before keeping it. */
async function sendArchive(file) {
  const response = await fetch('/api/v1/admin/move/import', { method: 'POST', body: file, credentials: 'same-origin', headers: { 'Content-Type': 'application/x-tar' } });
  const data = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(data.error || 'Не вдалося завантажити архів.');
  return data;
}

/** «Диск з даними сайту» (requirement В-506): where the data lives, how much room is left and how
 * fast that disk writes, so a slow USB stick or network share is noticed. */
function diskCard(disk) {
  const gigabytes = (bytes) => `${(bytes / 1e9).toLocaleString('uk', { maximumFractionDigits: 1 })} ГБ`;
  const room = disk.free_bytes != null && disk.total_bytes
    ? `Вільно ${gigabytes(disk.free_bytes)} з ${gigabytes(disk.total_bytes)}.`
    : 'Скільки місця вільно, система не повідомила.';
  const status = el('p', { class: 'note', role: 'status' });
  const check = el('button', { type: 'button', text: 'Перевірити швидкість запису', onclick: async () => {
    check.disabled = true;
    status.className = 'note';
    status.textContent = 'Записую пробний файл 32 МБ і видаляю його. Це до кількох секунд.';
    try {
      const result = await api('/api/v1/admin/move/disk-speed', { method: 'POST' });
      const speed = result.mb_per_s.toLocaleString('uk', { maximumFractionDigits: 1 });
      status.className = result.slow ? 'err' : 'good';
      status.textContent = result.slow
        ? `Диск записує ${speed} МБ/с — це повільно (менше за ${result.slow_below} МБ/с). Емоджі, наліпки, кліпи й база гальмуватимуть. Для теки даних краще SSD, жорсткий диск або флешка USB 3.`
        : `Диск записує ${speed} МБ/с — цього досить для сайту.`;
    } catch (error) {
      status.className = 'err';
      status.textContent = error.message;
    }
    check.disabled = false;
  } });
  return card('Диск з даними сайту',
    el('p', { text: `Тека даних: ${disk.data_dir}. ${room}` }),
    el('p', { class: 'note', text: 'Якщо тека даних лежить на окремому диску і його не підключено, сервер не запускається й пише, який диск підключити (посібник «Встановлення», розділ «Тека даних на окремому диску»).' }),
    check, status);
}

/** «Вручну» (В-757): what an archive holds, where the data lies and how to move a site without
 * this panel, with the same commands the server runs. */
function movingManual(state) {
  const dir = state.disk?.data_dir || '';
  const path = (name) => (dir ? `${dir.replace(/\/$/, '')}/${name}` : name);
  return manualPanel({
    did: [
      ['Що переноситься', state.carried.join(', ')],
      ['База', 'знімок через VACUUM INTO, тож архів можна робити, поки сайт працює'],
      ['Перевірка', 'MANIFEST.json першим у архіві: розмір і SHA-256 кожного файлу'],
      ['Що лишається', 'записи етерів, якщо їх не позначено, програма Piper (вона своя для кожного процесора), код першого налаштування, тимчасові завантаження й службові файли бази: вони належать одному комп\'ютеру'],
    ],
    files: [dir, path('secret.key'), path(state.pending_file)].filter(Boolean),
    commands: ['tar -tvf syrnykcast-move.tar', 'tar -xOf syrnykcast-move.tar MANIFEST.json', 'syrnykcast check-archive syrnykcast-move.tar'],
    services: ['syrnykcast'],
    state: [
      ['Архів чекає перезапуску', state.pending ? `з сайту ${state.pending.site}, ${fileCount(state.pending.files)}` : 'ні'],
      ['Попередні дані', state.kept.length ? state.kept.join(', ') : 'немає'],
    ],
    change: [
      'Без панелі: на старому комп\'ютері зробіть архів командою export, перенесіть файл (scp, rsync або флешка), на новому зупиніть сервер, виконайте import і запустіть сервер знову.',
      'Перевірити архів своїми руками: розпакуйте його в порожню теку й порівняйте суми з MANIFEST.json.',
      codeLine('mkdir check && tar -xf syrnykcast-move.tar -C check && sha256sum check/syrnykcast.db check/secret.key'),
      'Повернутися до даних до перенесення: зупиніть сервер, перемістіть уміст теки before-import-… назад у теку даних замість нових файлів і запустіть сервер.',
      'Перенесення через панель: архів лягає у файл, який чекає перезапуску; щоб скасувати його вручну, зупиніть сервер і видаліть цей файл:',
      codeLine(path(state.pending_file)),
    ],
  });
}

/** «Скопіювати опис для ШІ» (В-758) after an upload the server refused. */
function uploadAiReport(error, file) {
  return aiReportButton({
    problem: () => ({
      place: 'Панель автора → Перенесення сайту → Перенести сюди з іншого комп\'ютера',
      doing: `Завантажую архів ${file ? megabytes(file.size) : ''}`.trim(),
      expected: 'Сайт перевіряє кожен файл архіву й чекає перезапуску сервера',
      happened: error,
      checks: [{ level: 'error', title: error, detail: '' }],
      log: '',
    }),
    send: (body) => api('/api/v1/admin/ai-report', { method: 'POST', body }),
  });
}

export async function movingPanel() {
  const state = await api('/api/v1/admin/move');
  const download = el('a', { class: 'button primary', href: '/api/v1/admin/move/export', download: '', text: 'Завантажити архів' });
  const recordings = el('input', { type: 'checkbox', onchange: () => { download.href = `/api/v1/admin/move/export${recordings.checked ? '?recordings=true' : ''}`; } });
  const withRecordings = state.recordings_bytes
    ? el('label', { class: 'check' }, recordings, el('span', { text: `Разом із записами етерів (${megabytes(state.recordings_bytes)}). На диску сервера на час створення має бути стільки ж вільного місця.` }))
    : null;
  const status = el('p', { class: 'note', role: 'status' });
  const aiBox = el('div');
  const file = el('input', { type: 'file', accept: '.tar,application/x-tar', 'aria-label': 'Архів переїзду' });
  const send = el('button', { type: 'button', class: 'primary', text: 'Завантажити й перевірити', onclick: async () => {
    if (!file.files[0]) { flash('Виберіть файл архіву.', true); return; }
    if (!confirm('Після наступного запуску сервера дані цього сайту заміняться даними з архіву. Поточні дані не зникнуть: вони перейдуть у теку before-import-… поруч. Продовжити?')) return;
    send.disabled = true;
    aiBox.replaceChildren();
    status.textContent = `Завантажую ${megabytes(file.files[0].size)} і перевіряю кожен файл…`;
    try {
      const result = await sendArchive(file.files[0]);
      status.className = 'good';
      status.textContent = `Архів цілий: ${fileCount(result.files)}, ${megabytes(result.bytes)}, з сайту ${result.site}. Перезапустіть сервер, щоб завершити перенесення.`;
    } catch (error) {
      status.className = 'err';
      status.textContent = error.message;
      aiBox.replaceChildren(uploadAiReport(error.message, file.files[0]));
    }
    send.disabled = false;
  } });
  const pending = state.pending
    ? card('Архів чекає перезапуску',
      el('p', { class: 'good', text: `Архів з сайту ${state.pending.site} (${fileCount(state.pending.files)}, ${megabytes(state.pending.bytes)}) перевірено. Під час наступного запуску він займе місце поточних даних.` }),
      el('p', { text: 'Перезапустіть сервер однією з команд на його комп\'ютері:' }),
      commandRow('docker compose restart syrnykcast'), commandRow('sudo dinitctl restart syrnykcast'),
      el('button', { type: 'button', class: 'danger', text: 'Скасувати перенесення', onclick: async () => {
        if (!confirm('Скасувати? Архів буде видалено, дані сайту лишаться як є.')) return;
        try { await api('/api/v1/admin/move', { method: 'DELETE' }); flash('Скасовано.'); location.reload(); } catch (error) { flash(error.message, true); }
      } }))
    : null;
  const kept = state.kept.length
    ? card('Дані до попереднього перенесення',
      el('p', { text: `У теці даних лежать попередні дані: ${state.kept.join(', ')}. Коли переконаєтеся, що все працює, видаліть цю теку, щоб звільнити місце.` }))
    : null;
  return [
    pending,
    card('Як перенести сайт',
      el('p', { text: 'Так переїжджають з комп\'ютера на VPS, з VPS на домашній сервер, з Docker на звичайну програму й навпаки. Переносяться люди, чат, налаштування, вигляд, емоджі, наліпки, нагороди, бали, гаманці, підписки, показані кліпи, голоси Piper, сертифікат RTMPS і зашифровані ключі сервісів, а записи етерів — якщо позначити.' }),
      el('ol', { class: 'plain-steps' },
        el('li', { text: 'Тут, на старому сайті, натисніть «Завантажити архів». Файл перевіряється одразу після запису.' }),
        el('li', { text: 'Встановіть SyrnykCast на новому комп\'ютері й пройдіть перше налаштування (див. посібник «Встановлення»).' }),
        el('li', { text: 'На новому сайті відкрийте цей самий розділ і завантажте архів у «Перенести сюди». Сайт перевірить кожен файл байт у байт.' }),
        el('li', { text: 'Перезапустіть новий сервер. Попередні дані нового сайту не зникнуть, а перейдуть у теку before-import-….' }),
        el('li', { text: 'Якщо змінилася адреса сайту, оновіть адреси повернення в застосунках Twitch, Google та інших сервісів входу.' })),
      el('p', { class: 'note' }, 'Докладно, з окремими порадами для Docker, звичайної програми й зміни домену, — у посібнику docs/guide/moving.md.')),
    card('Архів цього сайту',
      el('p', { text: `Сайт ${state.site}. Архів — звичайний tar-файл з описом MANIFEST.json, де для кожного файлу записано розмір і контрольну суму SHA-256.` }),
      el('p', { class: 'err', text: 'В архіві ключ шифрування й усі дані сайту. Зберігайте його так само обережно, як пароль, і нікому не пересилайте.' }),
      withRecordings, download,
      el('p', { class: 'note', text: 'Або на комп\'ютері сервера (сайт може працювати):' }),
      commandRow('syrnykcast export --config /etc/syrnykcast/config.toml --out syrnykcast-move.tar'),
      state.recordings_bytes ? el('p', { class: 'note', text: 'Щоб узяти й записи, додайте до команди --recordings; архів можна класти на інший диск.' }) : null,
      commandRow('docker exec syrnykcast syrnykcast export --env --out /data/syrnykcast-move.tar'),
      movingManual(state)),
    card('Перенести сюди з іншого комп\'ютера', el('div', { class: 'row' }, file, send), status, aiBox,
      el('p', { class: 'note', text: 'Або командою на комп\'ютері сервера, коли його зупинено:' }),
      commandRow('syrnykcast import --config /etc/syrnykcast/config.toml syrnykcast-move.tar'),
      el('p', { class: 'note', text: 'Перевірити архів, нічого не змінюючи:' }),
      commandRow('syrnykcast check-archive syrnykcast-move.tar')),
    kept, state.disk ? diskCard(state.disk) : null,
  ].filter(Boolean);
}
