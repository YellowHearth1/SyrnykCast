// «Етер на Twitch і YouTube» in the creator's panel (requirement В-483): the
// server forwards the broadcast it gets from OBS, so OBS needs no plugin for several outputs and
// «Зупинити трансляцію» in OBS ends the broadcast everywhere. Stream keys only go to the server;
// the panel shows their last four characters.
// A failure comes with «Скопіювати опис для ШІ» (В-758), and each platform has «Вручну» (В-757):
// what the server does for it and how to do the same by hand in OBS.
import { api, el } from './common.js';
import { card, check, field, input, run } from './admin-ui.js';
import { aiReportButton } from './ai-report.js';
import { codeLine, manualPanel } from './manual-setup.js';

const NAMES = { twitch: 'Twitch', youtube: 'YouTube' };
const AUDIO = [128, 160, 192, 256, 320];
/** Twitch's advice for H.264 without Enhanced Broadcasting; YouTube takes far more. */
const TWITCH_KBPS = 6000;
/** Both platforms want a keyframe at least every 2 s and refuse more than 4 s. */
const KEYFRAME_MS = 2100;

/** Plain words for every reason a forwarder stops (`Problem` in `syrnyk_media::restream`). */
const PROBLEMS = {
  no_ffmpeg: 'Не вдалося запустити FFmpeg, який перетворює звук для платформи. Установіть FFmpeg на сервері (у контейнері він уже є) і перевірте шлях у налаштуваннях сервера.',
  ffmpeg: 'FFmpeg зупинився під час перетворення звуку.',
  not_h264: 'OBS надсилає відео не в H.264, а Twitch і YouTube через RTMP приймають H.264. В OBS виберіть кодувальник H.264 або увімкніть якості сервера й надсилайте платформі одну з них.',
  bad_url: 'Невідома адреса сервера платформи. Виберіть сервер зі списку й збережіть.',
  no_address: 'Сервер не знайшов адресу платформи: на комп\'ютері з SyrnykCast немає інтернету або не працює DNS.',
  private_address: 'Адреса веде в приватну мережу. Якщо це ваш власний сервер у локальній мережі, поставте позначку «Сервіс у моїй локальній мережі».',
  no_connection: 'Сервер платформи не відповідає. Перевірте інтернет на комп\'ютері з SyrnykCast і чи брандмауер дозволяє вихідні з\'єднання на порт 443.',
  tls: 'Не вдалося встановити захищене з\'єднання з платформою. Найчастіше на комп\'ютері з SyrnykCast неправильний час або застарілі сертифікати системи (пакет ca-certificates).',
  not_rtmp: 'За цією адресою відповідає не сервер етерів. Виберіть сервер зі списку.',
  key_refused: 'Платформа відхилила ключ етеру. Візьміть ключ ще раз кнопкою нижче або скопіюйте новий на платформі.',
  closed_at_key: 'Платформа закрила з\'єднання, щойно отримала ключ етеру. Найчастіше ключ неправильний або його змінили на платформі. Візьміть ключ ще раз.',
  refused: 'Платформа відхилила з\'єднання.',
  timeout: 'Платформа не відповіла вчасно. Сервер сам пробує знову: спершу за секунду, далі щонайбільше за 10 секунд.',
  network: 'З\'єднання з платформою обірвалося під час етеру. Сервер під\'єднається знову з наступного ключового кадру.',
  no_video: 'Картинка вибраної якості перестала надходити, хоча звук іде: щоб платформа не показувала застиглий кадр, пересилання зупинено. Воно почнеться знову з першим ключовим кадром. Якщо вибрано якість сервера, перевірте картку «Хто робить якості для глядачів».',
};

const kbpsText = (kbps) => (kbps >= 1000 ? `${(kbps / 1000).toLocaleString('uk-UA', { maximumFractionDigits: 1 })} Мбіт/с` : `${kbps} кбіт/с`);

/** The layer a choice of height sends: the original is the strongest one. */
function chosenLayer(layers, height) {
  if (!layers.length) return null;
  if (!height) return layers[0];
  return layers.find((layer) => layer.height === height) || layers.find((layer) => layer.height && layer.height <= height) || layers[layers.length - 1];
}

/** What the forwarder does now, with warnings about what the platform will not like: `{style, text}` lines. */
function stateLines(view, item) {
  const { state } = item;
  const name = NAMES[item.destination] || item.name;
  const lines = [];
  if (!item.route.enabled) {
    lines.push({ style: 'note', text: `Пересилання на ${name} вимкнено.` });
  } else if (!item.key_hint) {
    lines.push({ style: 'err', text: `Немає ключа етеру ${name}: без нього сервер не знає, на який канал надсилати.` });
  } else if (state.state === 'live') {
    const since = new Date(state.since_ms).toLocaleTimeString('uk-UA', { hour: '2-digit', minute: '2-digit' });
    lines.push({ style: 'good', text: item.bandwidth_test
      ? `Перевірка з'єднання: потік доходить до ${name} з ${since}, ${state.width}×${state.height}, ${kbpsText(state.kbps)}. На каналі нічого не показано.`
      : `Етер іде на ${name} з ${since}: ${state.width}×${state.height}, ${kbpsText(state.kbps)}.` });
    if (state.keyframe_ms > KEYFRAME_MS) lines.push({ style: 'err', text: `Ключовий кадр приходить раз на ${(state.keyframe_ms / 1000).toFixed(1)} с. ${name} радить 2 с і не приймає понад 4 с. В OBS: Налаштування → Вивід → Інтервал ключових кадрів: 1 або 2 с.` });
    if (state.behind) lines.push({ style: 'err', text: `Сервер не встигав надсилати етер разів: ${state.behind}. Швидкості відправлення в інтернет на сервері не вистачає: виберіть меншу якість для платформи.` });
    if (item.destination === 'twitch' && state.kbps > TWITCH_KBPS + 500) lines.push({ style: 'note', text: `Twitch радить до ${kbpsText(TWITCH_KBPS)}; більший бітрейт глядачі Twitch можуть не втягнути. Виберіть для Twitch якість сервера 1080p або 720p.` });
  } else if (state.state === 'connecting') {
    lines.push({ style: 'note', text: `З'єднуюся з ${name}…` });
  } else if (state.state === 'failed') {
    lines.push({ style: 'err', text: PROBLEMS[state.problem] || 'Пересилання зупинилося.' });
    if (state.words) lines.push({ style: 'note', text: `Слова ${state.problem === 'ffmpeg' || state.problem === 'no_ffmpeg' ? 'FFmpeg' : 'платформи'}: ${state.words}` });
  } else {
    lines.push({ style: 'note', text: `Чекаю на етер. Щойно OBS почне трансляцію, сервер перешле її на ${name}.` });
  }
  // Before the broadcast reaches the platform: what the chosen quality would be.
  const layer = chosenLayer(view.layers, item.route.height);
  if (item.route.enabled && layer && state.state !== 'live') {
    if (layer.codec && layer.codec !== 'h264') lines.push({ style: 'err', text: PROBLEMS.not_h264 });
    else if (item.destination === 'twitch' && layer.kbps > TWITCH_KBPS + 500) lines.push({ style: 'note', text: `Вибрана якість має ${kbpsText(layer.kbps)}, а Twitch радить до ${kbpsText(TWITCH_KBPS)}. Виберіть для Twitch легшу якість сервера.` });
  }
  return lines;
}

function stateView(view, item) {
  return stateLines(view, item).map(({ style, text }) => el('p', { class: style, text }));
}

const CHECK_LEVEL = { good: 'ok', err: 'error', note: 'info' };

/** «Скопіювати опис для ШІ» for one platform, shown while something there is wrong. */
function aiPart(name, current) {
  const box = aiReportButton({
    problem: () => {
      const { view, item } = current();
      const lines = stateLines(view, item);
      return {
        place: `Панель автора → Трансляція → Етер на Twitch, YouTube й інші сервіси → ${name}`,
        doing: `Сервер SyrnykCast пересилає етер, який отримує з OBS, на ${name} (RTMPS; звук перетворює FFmpeg з Opus на AAC).`,
        expected: `Етер іде на ${name} без попереджень.`,
        happened: lines.filter((line) => line.style === 'err').map((line) => line.text).join(' '),
        checks: lines.map((line) => ({ level: CHECK_LEVEL[line.style] || 'info', title: line.text })),
        log: item.state.words || '',
      };
    },
    send: (body) => api('/api/v1/admin/ai-report', { method: 'POST', body }),
  });
  const update = (view, item) => { box.hidden = !stateLines(view, item).some((line) => line.style === 'err'); };
  return { box, update };
}

/** «Вручну»: what the server does for this platform, and the same by hand in OBS. */
function manualPart(view, item) {
  const name = NAMES[item.destination];
  const server = item.servers.find(([value]) => value === item.route.server);
  const layer = chosenLayer(view.layers, item.route.height);
  return manualPanel({
    did: [
      ['Пересилання', item.route.enabled ? 'увімкнено' : 'вимкнено'],
      ['Сервер прийому', server ? `${server[1]} (${server[0]})` : item.route.server],
      ['Якість', item.route.height ? `${item.route.height}p` : 'оригінал з OBS'],
      ['Зараз ця якість', layer ? `${layer.width}×${layer.height}, ${kbpsText(layer.kbps)}` : null],
      ['Звук', `AAC ${item.route.audio_kbps} кбіт/с`],
      ['Ключ етеру', item.key_hint ? `закінчується на ${item.key_hint.slice(1)}` : 'немає'],
    ],
    commands: [`${view.ffmpeg} -version`],
    services: ['syrnykcast', 'FFmpeg'],
    change: [
      `Те саме можна зробити без сервера: OBS сам надсилає етер на ${name}. Тоді вимкніть тут «Пересилати етер на ${name}», щоб платформа не отримала два етери.`,
      name === 'Twitch'
        ? 'Один вихід: OBS → Налаштування → Трансляція → Служба «Twitch» → ключ трансляції. Кілька виходів (сайт і Twitch) — плагін obs-multi-rtmp: новий вихід з адресою нижче й ключем трансляції.'
        : 'Один вихід: OBS → Налаштування → Трансляція → Служба «YouTube - RTMPS» → ключ трансляції. Кілька виходів (сайт і YouTube) — плагін obs-multi-rtmp: новий вихід з адресою нижче й ключем трансляції.',
      server ? codeLine(server[0]) : null,
      'Ключ етеру береться на платформі: його не видно ні тут, ні в журналах сервера. FFmpeg серверу потрібен лише для звуку; якщо команду вище не знайдено, установіть FFmpeg або вкажіть шлях до нього в налаштуваннях сервера ([media] ffmpeg).',
    ].filter(Boolean),
  });
}

/** One platform: on or off, the key, the server, the quality and the sound. */
function destinationPart(view, item, refresh) {
  const name = NAMES[item.destination];
  const enabled = check(`Пересилати етер на ${name}`, item.route.enabled);
  const server = el('select', {}, ...item.servers.map(([value, text]) => el('option', { value, text, selected: value === item.route.server })));
  const heights = el('select', {},
    el('option', { value: '0', text: 'Оригінал з OBS', selected: !item.route.height }),
    ...view.heights.map((height) => el('option', { value: String(height), text: `${height}p (якість сервера або OBS)`, selected: item.route.height === height })));
  const audio = el('select', {}, ...AUDIO.map((kbps) => el('option', { value: String(kbps), text: `${kbps} кбіт/с`, selected: item.route.audio_kbps === kbps })));
  const keyBox = input('', { type: 'password', autocomplete: 'off', placeholder: 'Вставте ключ етеру', 'aria-label': `Ключ етеру ${name}` });
  const where = item.destination === 'twitch'
    ? 'Twitch: Панель автора → Налаштування → Трансляція → Основний ключ трансляції → «Копіювати».'
    : 'YouTube Studio → «Створити» → «Почати трансляцію» → вкладка «Трансляція» → «Ключ трансляції» → «Копіювати».';
  const keyLine = item.key_hint
    ? el('p', { class: 'good', text: `Ключ етеру збережено (закінчується на ${item.key_hint.slice(1)})${item.bandwidth_test ? '; увімкнено перевірку з\'єднання без етеру (bandwidthtest)' : ''}.` })
    : el('p', { class: 'note', text: 'Ключа етеру ще немає.' });
  const status = el('div', { class: 'stack-tight', 'data-restream': item.destination }, ...stateView(view, item));
  // The AI button reads the newest state when pressed, so polling never closes its panel.
  let latest = { view, item };
  const ai = aiPart(name, () => latest);
  ai.update(view, item);
  // Twitch only: the stream reaches Twitch and shows nothing on the channel, a safe first try.
  const test = item.destination === 'twitch' && item.key_hint ? check('Перевірка з\'єднання без етеру (Twitch нічого не показує на каналі)', item.bandwidth_test) : null;
  if (test) test.box.addEventListener('change', async () => {
    const result = await run(() => api('/api/v1/admin/restream/bandwidth-test', { method: 'PUT', body: { on: test.box.checked } }),
      test.box.checked ? 'Перевірку ввімкнено: почніть трансляцію в OBS, картка покаже, чи йде потік на Twitch. Потім вимкніть перевірку.' : 'Перевірку вимкнено: наступний етер піде на канал Twitch.');
    if (result) refresh(result);
  });
  return {
    collect: () => ({ enabled: enabled.box.checked, server: server.value, height: Number(heights.value), audio_kbps: Number(audio.value) }),
    refresh: (nextView, nextItem) => {
      latest = { view: nextView, item: nextItem };
      status.replaceChildren(...stateView(nextView, nextItem));
      ai.update(nextView, nextItem);
    },
    node: el('fieldset', { class: 'alert-section stack' },
      el('legend', { text: name }),
      enabled,
      keyLine,
      test,
      el('div', { class: 'row' },
        el('button', { type: 'button', class: 'primary', text: `Взяти ключ з ${name}`, onclick: async () => {
          const result = await run(() => api('/api/v1/admin/restream/fetch-key', { method: 'POST', body: { destination: item.destination } }), `Ключ етеру взято з ${name}.`);
          if (result) refresh(result.view);
        } }),
        item.key_hint ? el('button', { type: 'button', class: 'danger', text: 'Забути ключ', onclick: async () => {
          if (!confirm(`Забути ключ етеру ${name}? Пересилання на ${name} зупиниться.`)) return;
          const result = await run(() => api('/api/v1/admin/restream/key', { method: 'PUT', body: { destination: item.destination, key: '' } }), 'Ключ забуто.');
          if (result) refresh(result);
        } }) : null),
      item.fetch_note ? el('p', { class: 'note', text: item.fetch_note }) : null,
      el('details', {},
        el('summary', { text: 'Вставити ключ вручну' }),
        el('div', { class: 'stack-tight' },
          el('p', { class: 'note', text: where }),
          keyBox,
          el('button', { type: 'button', text: 'Зберегти ключ', onclick: async () => {
            const result = await run(() => api('/api/v1/admin/restream/key', { method: 'PUT', body: { destination: item.destination, key: keyBox.value } }), 'Ключ етеру збережено.');
            if (result) refresh(result);
          } }))),
      field('Сервер прийому', server, item.destination === 'twitch' ? 'Найближчий сервер Twitch вибирає сам; інший — коли з найближчим погане з\'єднання.' : null),
      field('Якість для платформи', heights, 'Оригінал — те, що надсилає OBS. Легша якість потрібна, коли оригінал більший, ніж приймає платформа (Twitch радить до 6 Мбіт/с), і є лише тоді, коли її робить OBS або сервер («Хто робить якості для глядачів»).'),
      field('Звук для платформи', audio, 'Twitch і YouTube радять 128 або 160 кбіт/с.'),
      status,
      ai.box,
      manualPart(view, item)),
  };
}

/** Another service that takes RTMP: its address and key, the quality and the sound. `item` is null for a new one. */
function otherPart(view, item, refresh) {
  const now = item || { id: 0, name: '', url: '', enabled: true, height: 0, audio_kbps: 160, local: false, key_hint: null };
  const enabled = check('Пересилати етер сюди', now.enabled);
  const name = input(now.name, { maxLength: 40, placeholder: 'Kick' });
  const url = input(now.url, { spellcheck: false, autocomplete: 'off', placeholder: 'rtmps://сервер/app' });
  const key = input('', { type: 'password', autocomplete: 'off', placeholder: now.key_hint ? `Збережено, закінчується на ${now.key_hint.slice(1)}` : 'Вставте ключ етеру' });
  const height = el('select', {}, el('option', { value: '0', text: 'Оригінал з OBS', selected: !now.height }),
    ...view.heights.map((value) => el('option', { value: String(value), text: `${value}p`, selected: now.height === value })));
  const audio = el('select', {}, ...AUDIO.map((kbps) => el('option', { value: String(kbps), text: `${kbps} кбіт/с`, selected: now.audio_kbps === kbps })));
  const local = check('Сервіс у моїй локальній мережі', now.local);
  const lines = (nextView, next) => stateView(nextView, { ...next, route: next, destination: 'other' });
  const status = el('div', { class: 'stack-tight' }, ...(item ? lines(view, item) : []));
  const save = el('button', { type: 'button', class: 'primary', text: item ? 'Зберегти сервіс' : 'Додати сервіс', onclick: async () => {
    const result = await run(() => api('/api/v1/admin/restream/others', { method: 'POST', body: {
      id: now.id, name: name.value, url: url.value, key: key.value, enabled: enabled.box.checked,
      height: Number(height.value), audio_kbps: Number(audio.value), local: local.box.checked,
    } }), 'Збережено. Якщо етер уже йде, сервіс почне отримувати його з наступного ключового кадру.');
    if (result) refresh(result);
  } });
  const remove = item ? el('button', { type: 'button', class: 'danger', text: 'Видалити', 'aria-label': `Видалити ${item.name}`, onclick: async () => {
    if (!confirm(`Видалити «${item.name}» разом із ключем? Пересилання туди зупиниться.`)) return;
    const result = await run(() => api(`/api/v1/admin/restream/others/${item.id}`, { method: 'DELETE' }), 'Сервіс видалено.');
    if (result) refresh(result);
  } }) : null;
  const fields = el('div', { class: 'stack' }, enabled, field('Назва', name),
    field('Адреса сервера', url, 'Її показує сам сервіс поруч із ключем: «Stream URL» або «Server». Kick: Налаштування каналу → «Stream URL and Key». Краще rtmps://: тоді ключ іде зашифровано.'),
    field('Ключ етеру', key), field('Якість', height), field('Звук', audio), local, el('div', { class: 'row' }, save, remove));
  return {
    id: now.id,
    refresh: (nextView, next) => status.replaceChildren(...lines(nextView, next)),
    node: item
      ? el('fieldset', { class: 'alert-section stack' }, el('legend', { text: item.name }), status, el('details', {}, el('summary', { text: 'Змінити' }), fields))
      : el('details', {}, el('summary', { text: 'Додати інший сервіс (Kick, власний сервер…)' }), fields),
  };
}

/** The card in «Трансляція». */
export function restreamCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  let parts = [];
  let others = [];
  let timer = null;
  const show = (view) => {
    const refresh = (next) => show(next);
    parts = view.destinations.map((item) => destinationPart(view, item, refresh));
    others = view.others.map((item) => otherPart(view, item, refresh));
    const upload = view.destinations.filter((item) => item.route.enabled && item.key_hint).length
      + view.others.filter((item) => item.enabled && item.key_hint).length;
    const strongest = view.layers[0];
    // `replaceChildren` would write an empty part as the word «null», so empty parts are left out.
    box.replaceChildren(...[
      el('p', { class: 'note', text: 'OBS надсилає етер лише на цей сайт, а сервер пересилає його на Twitch і YouTube. Плагін obs-multi-rtmp не потрібен, і коли в OBS натиснути «Зупинити трансляцію», етер закінчується на всіх платформах одразу.' }),
      el('p', { class: 'note', text: 'Якщо в OBS уже налаштовано obs-multi-rtmp або окремий вихід на Twitch чи YouTube, вимкніть його для тих платформ, куди пересилає сервер, інакше платформа отримає два етери.' }),
      upload && strongest ? el('p', { class: 'note', text: `Кожна платформа отримує окремий потік: разом із глядачами сайту сервер відправляє в інтернет ще приблизно ${kbpsText(strongest.kbps * upload)}. Перевірте, що швидкість відправлення вашого інтернету це витримує.` }) : null,
      ...parts.map((part) => part.node),
      el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: async () => {
        const [twitch, youtube] = parts.map((part) => part.collect());
        const result = await run(() => api('/api/v1/admin/restream', { method: 'PUT', body: { twitch, youtube } }), 'Збережено. Якщо етер уже йде, платформи почнуть отримувати його з наступного ключового кадру.');
        if (result) show(result);
      } }),
      el('h3', { text: 'Інші сервіси' }),
      el('p', { class: 'note', text: 'Будь-який сервіс, який дає адресу RTMP або RTMPS і ключ етеру: Kick, другий власний сервер та інші, до п\'яти одразу. Вони отримують той самий етер, а їхній чат сюди не йде.' }),
      ...others.map((part) => part.node),
      view.others.length < 5 ? otherPart(view, null, refresh).node : null,
    ].filter(Boolean));
  };
  const poll = async () => {
    if (!box.isConnected) {
      clearInterval(timer);
      return;
    }
    try {
      const view = await api('/api/v1/admin/restream');
      // Only the state lines change, so a half-typed key is not lost.
      view.destinations.forEach((item, index) => {
        const part = parts[index];
        if (part) part.refresh(view, item);
      });
      for (const item of view.others) others.find((part) => part.id === item.id)?.refresh(view, item);
    } catch {
      // The next round tries again; the panel shows its own error when the server is gone.
    }
  };
  api('/api/v1/admin/restream').then((view) => {
    show(view);
    timer = setInterval(poll, 4000);
  }).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  return card('Етер на Twitch, YouTube й інші сервіси', box);
}
