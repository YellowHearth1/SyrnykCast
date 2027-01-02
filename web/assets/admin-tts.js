// «Озвучення чату» (В-640): which chat messages the streamer's own page reads aloud, and whether
// viewers' pages read them too. The page is /tts-overlay, opened in the streamer's browser or in
// OBS set to monitor only.
import { api, el, fillBox } from './common.js';
import { obsPageLine } from './admin-obs-pages.js';
import { card, check, copyRow, field, input, run } from './admin-ui.js';

export function ttsCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  Promise.all([api('/api/v1/admin/tts'), api('/api/v1/admin/rewards').catch(() => []), api('/api/v1/tts/voices').catch(() => ({ voices: [] }))]).then(([settings, rewards, server]) => {
    const enabled = check('Читати повідомлення чату вголос', settings.enabled);
    const mode = el('select', {},
      el('option', { value: 'prefix', text: 'Лише ті, що починаються зі знака', selected: settings.mode === 'prefix' }),
      el('option', { value: 'all', text: 'Усі повідомлення', selected: settings.mode === 'all' }));
    const prefix = input(settings.prefix, { maxLength: 3, spellcheck: false });
    const length = input(settings.max_chars, { type: 'number', min: 20, max: 500 });
    const reward = el('select', {}, el('option', { value: '', text: 'Жодна', selected: !settings.reward_id }),
      ...rewards.map((item) => el('option', { value: item.id, text: item.title, selected: item.id === settings.reward_id })));
    const donations = check('Читати й слова донатів, без знака, спершу суму', settings.donations);
    const viewers = el('select', {},
      el('option', { value: 'off', text: 'Ні, лише ваша сторінка', selected: settings.viewers === 'off' }),
      el('option', { value: 'choice', text: 'Так, якщо глядач увімкне в програвачі', selected: settings.viewers === 'choice' }),
      el('option', { value: 'on', text: 'Так, одразу ввімкнено; глядач може вимкнути', selected: settings.viewers === 'on' }));
    // The server's own voices (Piper) for viewers: the same voice for everybody, but each reading
    // goes to each listening viewer as a sound file (about 350 kbit/s while it plays).
    const viewerVoice = el('select', {}, el('option', { value: '', text: 'Голос пристрою кожного глядача', selected: !settings.viewer_voice }),
      ...server.voices.map((voice) => el('option', { value: voice.id, text: `${voice.name} (${voice.language}, голос сервера)`, selected: voice.id === settings.viewer_voice })));
    fillBox(box,
      el('p', { class: 'note', text: 'Сторінка нижче читає вибрані повідомлення голосом вашого комп\'ютера. Її чуєте лише ви: відкрийте її в браузері або додайте в OBS як «Браузер» і в «Розширених властивостях звуку» поставте «Лише моніторинг». Звук, що потрапив в етер, глядач уже не вимкне.' }),
      copyRow('Адреса сторінки озвучення', `${location.origin}/tts-overlay`).node,
      obsPageLine('tts', { name: 'Озвучення чату', address: `${location.origin}/tts-overlay`, sound: true, browser: true }),
      enabled,
      field('Що читати', mode),
      field('Знак на початку повідомлення', prefix, 'Знак не читається. Від 1 до 3 символів.'),
      field('Найдовший текст, символів', length, 'Від 20 до 500. Довше повідомлення обрізається.'),
      donations,
      field('Нагорода за бали, чий текст читається', reward, 'Текст, який глядач пише до цієї нагороди, читається без знака.'),
      field('Читати й глядачам на сторінці етеру', viewers, 'Кожен глядач чує те саме голосом свого пристрою, з окремою гучністю, і будь-коли вимикає. Браузер починає читати після першого дотику до сторінки.'),
      server.voices.length ? field('Голос для глядачів', viewerVoice, 'Голос сервера однаковий у всіх, але кожне прочитане повідомлення йде кожному глядачеві, що слухає, звуковим файлом: близько 350 кбіт/с, поки звучить. На слабкому інтернеті лишайте голос пристрою.') : null,
      el('p', { class: 'note', text: 'Читається той самий текст, що показує чат після фільтра слів. Посилання читаються як «посилання», емоджі каналу пропускаються. Модератор зупиняє поточне читання в меню повідомлення.' }),
      el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => run(() => api('/api/v1/admin/tts', { method: 'PUT', body: { enabled: enabled.box.checked, mode: mode.value, prefix: prefix.value.trim(), max_chars: Number(length.value) || 200, donations: donations.box.checked, reward_id: reward.value || null, viewers: viewers.value, viewer_voice: viewerVoice.value } })) }));
  }).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  return card('Озвучення чату', box);
}

const megabytes = (bytes) => `${(bytes / 1048576).toFixed(bytes < 10485760 ? 1 : 0)} МБ`;

/**
 * «Голоси сервера (Piper)»: the voices of Piper's official collection, downloaded with one button
 * into the voices folder and checked against the collection's own list of sizes and digests. The
 * collection is asked only when the owner opens the list; the program itself is the owner's to
 * install.
 */
export function piperCard() {
  const status = el('p', { class: 'note', text: 'Завантаження…' });
  const progress = el('p', { class: 'note', role: 'status' });
  const list = el('div', { class: 'stack' });
  let timer = null;
  const show = (download) => {
    if (download.state === 'running') {
      progress.textContent = `Завантажується ${download.key}: ${megabytes(download.received)} з ${megabytes(download.total)}.`;
    } else if (download.state === 'done') {
      progress.textContent = `Голос ${download.key} встановлено й перевірено. Оновіть сторінку озвучення, щоб він з'явився в списку.`;
    } else if (download.state === 'failed') {
      progress.textContent = `Голос ${download.key} не встановлено: ${download.error}`;
    } else {
      progress.textContent = '';
    }
  };
  const follow = async () => {
    clearTimeout(timer);
    try {
      const state = await api('/api/v1/admin/piper');
      show(state.download);
      if (state.download.state === 'running') timer = setTimeout(follow, 1000);
      else if (list.childElementCount) open.click();
    } catch (error) {
      progress.textContent = error.message;
    }
  };
  const open = el('button', { type: 'button', text: 'Показати голоси Piper', onclick: async () => {
    open.disabled = true;
    try {
      const { voices } = await api('/api/v1/admin/piper/voices');
      list.replaceChildren(...voices.map((voice) => {
        const button = el('button', { type: 'button', text: voice.installed ? 'Встановлено' : 'Завантажити', disabled: voice.installed, onclick: async () => {
          button.disabled = true;
          if (await run(() => api('/api/v1/admin/piper/voices', { method: 'POST', body: { key: voice.key } }))) follow();
          else button.disabled = false;
        } });
        const speakers = voice.speakers > 1 ? `, голосів: ${voice.speakers}` : '';
        return el('div', { class: 'row' },
          el('span', { text: `${voice.key} (${voice.language}, якість ${voice.quality}${speakers}, ${megabytes(voice.size_bytes)})` }),
          button);
      }));
      if (!voices.length) list.replaceChildren(el('p', { class: 'note', text: 'У списку Piper немає українських чи англійських голосів.' }));
    } catch (error) {
      list.replaceChildren(el('p', { class: 'err', text: error.message }));
    } finally {
      open.disabled = false;
    }
  } });
  api('/api/v1/admin/piper').then((state) => {
    status.textContent = state.program
      ? 'Програму Piper знайдено. Голоси нижче стануть у списку сторінки озвучення одразу після завантаження.'
      : 'Програму Piper не знайдено: голоси можна завантажити й зараз, а читатимуть вони, коли ви встановите програму (як — в інструкції «Озвучення чату»).';
    show(state.download);
    if (state.download.state === 'running') follow();
  }).catch((error) => { status.textContent = error.message; });
  return card('Голоси сервера (Piper)',
    status,
    el('p', { class: 'note', text: 'Кнопка нижче питає офіційну збірку голосів Piper (huggingface.co) і показує українські й англійські голоси. Сервер завантажує лише файли, названі в списку збірки, і зберігає їх, тільки коли розмір і контрольна сума збігаються зі списком. Кожен голос має свою ліцензію: її текст ляже поруч, у файл .MODEL_CARD.txt.' }),
    open, progress, list);
}
