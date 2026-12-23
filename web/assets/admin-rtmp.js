// «Старий спосіб: RTMP»: a second door for OBS set up the old way, older OBS versions and other
// programs without WHIP. Off until the streamer opens it, because it is one more open port.
import { api, el } from './common.js';
import { card, check, copyRow, field, input, run } from './admin-ui.js';

const PHASES = {
  off: 'Вимкнено.',
  listening: 'Чекає на OBS.',
  receiving: 'OBS надсилає етер.',
  failed: 'Порт не відкрився',
};

/** What the door is doing, in words, with what the last broadcast showed. */
function statusText(status) {
  const parts = [PHASES[status.phase] || status.phase];
  if (status.phase === 'failed' && status.detail) parts[0] += `: ${status.detail}`;
  else if (status.detail) parts.push(`Останній етер завершився з помилкою: ${status.detail}`);
  if (status.b_frames) parts.push(status.phase === 'receiving'
    ? 'Етер має B-кадри, а браузери їх погано показують. Зупиніть трансляцію, в OBS у «Вивід» поставте B-кадри: 0 і почніть знову.'
    : 'Останній етер мав B-кадри, а браузери їх погано показують. В OBS у «Вивід» поставте B-кадри: 0.');
  return parts.join(' ');
}

export function rtmpIngestCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  const show = ({ settings, status }) => {
    const enabled = check('Приймати етер по RTMP', settings.enabled);
    const port = input(settings.port, { type: 'number', min: 1024, max: 65535 });
    const state = el('p', { class: status.phase === 'failed' ? 'err' : 'note', role: 'status', text: statusText(status) });
    const address = `rtmp://${location.hostname}:${settings.port}/live`;
    box.replaceChildren(
      el('p', { class: 'note', text: 'Для OBS, налаштованого по-старому, старіших версій OBS і програм без WHIP. Глядачі отримують звук і картинку так само, як через WHIP. RTMP не шифрує з\'єднання, тож ключ іде мережею відкритим текстом. Якщо ваш OBS уміє WHIP, краще лишити це вимкненим.' }),
      enabled,
      field('Порт TCP', port, 'Звичний для RTMP — 1935. Його треба відкрити у фаєрволі й переадресувати на роутері, як порт сайту.'),
      state,
      settings.enabled ? copyRow('Сервер для OBS', address).node : null,
      settings.enabled ? el('ol', {}, ...['OBS → Налаштування → Трансляція → Сервіс: Власний.', 'Сервер — адреса зверху, ключ трансляції — той самий, що для WHIP.',
        'Вивід → Розширений: кодувальник H.264, звук AAC, інтервал ключових кадрів 1 с, B-кадри: 0.'].map((text) => el('li', { text }))) : null,
      el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: async () => {
        const result = await run(() => api('/api/v1/admin/rtmp-ingest', { method: 'PUT', body: { enabled: enabled.box.checked, port: Number(port.value) || 1935 } }));
        if (result) show(result);
      } }));
  };
  api('/api/v1/admin/rtmp-ingest').then(show).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  return card('Старий спосіб: RTMP', box);
}
