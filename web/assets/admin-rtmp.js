// «Старий спосіб: RTMP»: a second door for OBS set up the old way, older OBS versions and other
// programs without WHIP. Off until the streamer opens it, because it is one more open port.
import { api, el, fillBox } from './common.js';
import { card, check, copyRow, field, input, run } from './admin-ui.js';

const PHASES = {
  off: 'Вимкнено.',
  listening: 'Чекає на OBS.',
  receiving: 'OBS надсилає етер.',
  failed: 'Не відкрилося',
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

/** RTMP or RTMPS: what each gives, with what was measured (25 December 2026). */
const CHOICE = [
  'RTMP: OBS під\'єднується трохи швидше, але з\'єднання не зашифроване, тож ключ трансляції йде мережею відкритим текстом. Годиться, коли OBS і сервер в одній домашній мережі.',
  'RTMPS: те саме, зашифроване, як на Twitch і YouTube; ключ ніхто дорогою не підгляне. З\'єднання встановлюється на один обмін довше (на тому самому комп\'ютері 1,6 мс замість 0,2 мс, через інтернет зазвичай +30–80 мс, лише раз на початку етеру); кожен кадр далі затримується на кілька мікросекунд, а процесор сервера у вимірі 720p 2,5 Мбіт/с той самий: 7,9 % ядра проти 7,8 %. Потрібен сертифікат вашого сайту.',
];

export function rtmpIngestCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  const show = ({ settings, status, tls_status: tlsStatus, certificate_folder: folder, container }) => {
    const enabled = check('Приймати етер по RTMP', settings.enabled);
    const port = input(settings.port, { type: 'number', min: 1024, max: 65535 });
    const tls = check('Приймати етер по RTMPS (шифровано)', settings.tls);
    const tlsPort = input(settings.tls_port, { type: 'number', min: 1024, max: 65535 });
    const state = (current) => el('p', { class: current.phase === 'failed' ? 'err' : 'note', role: 'status', text: statusText(current) });
    const host = location.hostname;
    fillBox(box,
      el('p', { class: 'note', text: 'Для OBS, налаштованого по-старому, старіших версій OBS і програм без WHIP. Глядачі отримують звук і картинку так само, як через WHIP. Якщо ваш OBS уміє WHIP, краще лишити обидва вимкненими. Можна відкрити одне з двох або обидва.' }),
      el('ul', {}, ...CHOICE.map((text) => el('li', { text }))),
      container ? el('p', { class: 'note warn', text: 'Сервер працює в контейнері: порт, який ви тут відкриєте, треба ще опублікувати у файлі контейнера. Рядки для 1935 і 1936 там уже є, лише приберіть знак # на їхньому початку й запустіть контейнер знову.' }) : null,
      enabled,
      field('Порт TCP для RTMP', port, 'Звичний для RTMP — 1935. Його треба відкрити у фаєрволі й переадресувати на роутері, як порт сайту.'),
      state(status),
      settings.enabled ? copyRow('Сервер RTMP для OBS', `rtmp://${host}:${settings.port}/live`).node : null,
      tls,
      field('Порт TCP для RTMPS', tlsPort, 'Типово 1936: порт 443 зайнятий сайтом, а порти до 1024 сервер без прав адміністратора не відкриває. Відкрийте його у фаєрволі й на роутері.'),
      el('p', { class: 'note', text: `Сертифікат: покладіть fullchain.pem і privkey.pem (сертифікат вашого домену й ключ, як їх дає Let's Encrypt) у теку ${folder}. Оновлений сертифікат сервер підхопить сам на наступному з'єднанні. OBS перевіряє сертифікат, тож самопідписаний не підійде.` }),
      state(tlsStatus),
      settings.tls ? copyRow('Сервер RTMPS для OBS', `rtmps://${host}:${settings.tls_port}/live`).node : null,
      settings.enabled || settings.tls ? el('ol', {}, ...['OBS → Налаштування → Трансляція → Сервіс: Власний.', 'Сервер — адреса зверху, ключ трансляції — той самий, що для WHIP.',
        'Вивід → Розширений: кодувальник H.264, звук AAC, інтервал ключових кадрів 1 с, B-кадри: 0.'].map((text) => el('li', { text }))) : null,
      el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: async () => {
        const result = await run(() => api('/api/v1/admin/rtmp-ingest', { method: 'PUT', body: {
          enabled: enabled.box.checked, port: Number(port.value) || 1935, tls: tls.box.checked, tls_port: Number(tlsPort.value) || 1936,
        } }));
        if (result) show(result);
      } }));
  };
  api('/api/v1/admin/rtmp-ingest').then(show).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  return card('Старий спосіб: RTMP і RTMPS', box);
}
