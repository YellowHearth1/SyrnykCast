// «Озвучення чату» (В-640): which chat messages the streamer's own page reads aloud, and whether
// viewers' pages read them too. The page is /tts-overlay, opened in the streamer's browser or in
// OBS set to monitor only.
import { api, el } from './common.js';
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
    box.replaceChildren(
      el('p', { class: 'note', text: 'Сторінка нижче читає вибрані повідомлення голосом вашого комп\'ютера. Її чуєте лише ви: відкрийте її в браузері або додайте в OBS як «Браузер» і в «Розширених властивостях звуку» поставте «Лише моніторинг». Звук, що потрапив в етер, глядач уже не вимкне.' }),
      copyRow('Адреса сторінки озвучення', `${location.origin}/tts-overlay`).node,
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
