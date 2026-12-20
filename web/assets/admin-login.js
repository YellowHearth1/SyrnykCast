// The sign-in section of the settings page: one guided card per service.
import { api, el } from './common.js';
import { card, commandRow, copyRow, field, input, outsideLink } from './admin-ui.js';
import { GUIDES, WITHOUT_KEYS } from './login-guides.js';
import { aiReportButton } from './ai-report.js';
import { codeLine, manualPanel } from './manual-setup.js';

const GOOD_VERDICT = 'accepted';
const UNSURE_VERDICT = 'unclear';

function statusLine() {
  const line = el('p', { role: 'status', hidden: true });
  line.show = (text, kind = 'note') => { line.className = kind; line.textContent = text; line.hidden = !text; };
  line.showCheck = (check) => line.show(check.message, check.verdict === GOOD_VERDICT ? 'good' : check.verdict === UNSURE_VERDICT ? 'note' : 'err');
  return line;
}

/** Runs a request for one card and shows a failure in that card. */
async function attempt(line, action) {
  try {
    return await action();
  } catch (error) {
    line.show(error.message, 'err');
    return null;
  }
}

/** The numbered instructions; links follow the server address while it is being typed. */
function stepList(guide, values, addressOf) {
  const pageLinks = [];
  const items = guide.steps.map((step) => {
    let link = null;
    if (step.link) link = outsideLink(step.link[0], step.link[1]);
    else if (step.page) {
      link = outsideLink('#', guide.pageText);
      pageLinks.push(link);
    }
    const rows = (step.values || []).filter(([, key]) => values[key]).map(([label, key]) => copyRow(label, values[key]).node);
    return el('li', {}, el('div', { class: 'stack' }, el('span', { text: step.text }), link, ...rows));
  });
  const update = () => {
    const base = addressOf();
    for (const link of pageLinks) {
      link.hidden = base === null;
      if (base !== null) link.href = guide.page(base);
    }
  };
  update();
  return { node: el('ol', { class: 'guide-steps' }, ...items), update };
}

function quickBlock(guide, provider, addressOf, typedAddress, finished) {
  const { quick } = guide;
  const token = input('', { type: 'password', autocomplete: 'off', spellcheck: false });
  const line = statusLine();
  const pageLink = outsideLink('#', 'Відкрити сторінку токенів');
  const missing = el('p', { class: 'note', text: 'Спершу вкажіть адресу свого сервера вгорі.' });
  const create = el('button', { type: 'button', class: 'primary', text: 'Створити застосунок', onclick: async () => {
    if (!token.value.trim()) { line.show('Вставте токен.', 'err'); return; }
    const replace = provider.configured;
    if (replace && !confirm(`Ключі ${provider.title} уже збережено. Створити новий застосунок і замінити їх?`)) return;
    create.disabled = true;
    line.show('Створюю застосунок…');
    const body = { token: token.value, base_url: typedAddress(), replace };
    const answer = await attempt(line, () => api(`/api/v1/admin/providers/${provider.id}/create`, { method: 'POST', body }));
    create.disabled = false;
    if (!answer) return;
    token.value = '';
    finished(answer.check);
    line.show('Застосунок створено, ключі збережено. Токен більше не потрібен, його можна видалити.', 'good');
  } });
  const update = () => {
    const base = addressOf();
    const usable = base !== null && (!quick.needsOwnServer || Boolean(typedAddress()));
    create.disabled = !usable;
    missing.hidden = usable;
    pageLink.hidden = !usable;
    if (usable) pageLink.href = quick.tokenPage(base);
  };
  update();
  return {
    update,
    node: el('div', { class: 'stack guide-quick' }, el('h3', { text: 'Швидкий спосіб' }),
      el('p', { class: 'note', text: quick.intro || 'Сайт створить застосунок сам. Токен потрібен для одного запиту й ніде не зберігається.' }),
      missing, pageLink, el('ol', {}, ...quick.steps.map((text) => el('li', { text }))),
      field('Токен', token), el('div', { class: 'row' }, create), line),
  };
}

/** «Вручну» (В-757): what the card or the script saved, where it lies and how to do every step by hand. */
function loginManual(guide, provider, values) {
  const key = `provider:${provider.id}`;
  return manualPanel({
    did: [
      ['Client ID', provider.client_id || 'ще немає'],
      ['Адреса сервера', provider.base_url],
      ['Адреса повернення (Redirect URI)', values.redirect],
      ['Друга адреса повернення, для бота з цього комп\'ютера', values.local],
      ['Де лежать ключі', `таблиця secrets у базі, запис ${key}, зашифрований ключем secret.key з теки даних`],
    ],
    commands: [`scripts/login/${guide.id}.sh`, `sqlite3 syrnykcast.db "SELECT key FROM secrets WHERE key = '${key}'"`],
    services: [provider.title, 'syrnykcast'],
    state: [['Ключі', provider.configured ? 'збережено' : 'не збережено']],
    change: [
      'Створіть застосунок на сервісі руками за кроками вище. Адреса повернення має збігатися до символу: з https і без скісної риски в кінці.',
      values.redirect ? codeLine(values.redirect) : null,
      'Якщо адреса сайту змінилася, впишіть нову адресу повернення в застосунку на сервісі, інакше вхід поверне помилку redirect_uri.',
      'Новий секрет: створіть його на сервісі, вставте в поле Client Secret і натисніть «Зберегти й перевірити». Старий секрет на сервісі після цього можна відкликати.',
      'Вимкнути вхід через сервіс: «Видалити ключі» тут, а на сервісі видаліть застосунок, щоб старі ключі більше ніде не працювали.',
      'Сам секрет ніде не показується й не потрапляє в журнали: прочитати його назад не можна, лише замінити.',
    ].filter(Boolean),
  });
}

/** «Скопіювати опис для ШІ» (В-758) when the service refused the keys or saving failed. */
function loginAiReport(provider, doing, problem) {
  return aiReportButton({
    problem: () => ({
      place: `Панель автора → Вхід → ${provider.title}`,
      doing,
      expected: `${provider.title} приймає Client ID і секрет`,
      happened: problem,
      checks: [{ level: 'error', title: problem, detail: '' }],
      log: '',
    }),
    send: (body) => api('/api/v1/admin/ai-report', { method: 'POST', body }),
  });
}

function guideCard(guide, provider, data, refresh) {
  const pill = el('span', { class: 'pill' });
  const showState = () => {
    pill.className = provider.configured ? 'pill ok' : 'pill';
    pill.textContent = provider.configured ? 'ключі збережено' : 'не підключено';
  };
  showState();
  const server = input(provider.base_url, { type: 'url', inputMode: 'url', placeholder: guide.server || 'https://', autocomplete: 'off' });
  const usesServer = guide.server !== undefined;
  const typedAddress = () => (usesServer ? server.value.trim() : '');
  /** The address links lead to, or null while a required address is missing. */
  const addressOf = () => (typedAddress() || guide.server || (usesServer ? null : '')) ?.replace(/\/+$/, '') ?? null;
  const values = { name: data.settings.site_name, home: data.site_url, redirect: provider.redirect_uri, local: provider.local_redirect_uri };
  const steps = stepList(guide, values, addressOf);
  const manualBox = el('div');
  // Built again after a save, so «Стан» and Client ID follow; an open panel stays open.
  const showManual = () => {
    const open = manualBox.firstChild?.open ?? false;
    const panel = loginManual(guide, provider, values);
    panel.open = open;
    manualBox.replaceChildren(panel);
  };
  showManual();

  const id = input(provider.client_id, { autocomplete: 'off', spellcheck: false });
  const secret = input('', { type: 'password', autocomplete: 'new-password', placeholder: provider.configured ? 'Збережено. Заповніть, щоб замінити' : '' });
  const line = statusLine();
  const aiBox = el('div');
  const showProblem = (doing, problem) => aiBox.replaceChildren(...(problem ? [loginAiReport(provider, doing, problem)] : []));
  const showCheck = (check) => {
    provider.configured = true;
    showState();
    verify.hidden = false;
    remove.hidden = false;
    secret.placeholder = 'Збережено. Заповніть, щоб замінити';
    showManual();
    if (check) {
      line.showCheck(check);
      showProblem('Перевіряю ключі на сервісі', check.verdict === GOOD_VERDICT ? '' : check.message);
    }
  };
  const quick = guide.quick ? quickBlock(guide, provider, addressOf, typedAddress, (check) => { id.value = ''; showCheck(check); refreshClientId(); }) : null;
  async function refreshClientId() {
    const overview = await api('/api/v1/admin/overview').catch(() => null);
    const saved = overview?.providers.find((item) => item.id === provider.id);
    if (saved) {
      id.value = saved.client_id;
      provider.client_id = saved.client_id;
      showManual();
    }
  }
  server.addEventListener('input', () => { steps.update(); quick?.update(); });

  const runCheck = async () => {
    showProblem('', '');
    line.show('Перевіряю ключі на сервісі…');
    let failure = '';
    const check = await attempt(line, () => api(`/api/v1/admin/providers/${provider.id}/check`, { method: 'POST' }).catch((error) => { failure = error.message; throw error; }));
    if (check) {
      line.showCheck(check);
      showProblem('Перевіряю ключі на сервісі', check.verdict === GOOD_VERDICT ? '' : check.message);
    } else if (failure) showProblem('Перевіряю ключі на сервісі', failure);
  };
  const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти й перевірити', onclick: async () => {
    if (!id.value.trim() || (!provider.configured && !secret.value.trim())) { line.show('Заповніть Client ID і секрет.', 'err'); return; }
    if (usesServer && addressOf() === null) { line.show('Вкажіть адресу сервера.', 'err'); return; }
    const body = { client_id: id.value, client_secret: secret.value, base_url: typedAddress() };
    showProblem('', '');
    let failure = '';
    if (!await attempt(line, () => api(`/api/v1/admin/providers/${provider.id}`, { method: 'PUT', body }).then(() => true, (error) => { failure = error.message; throw error; }))) {
      showProblem('Зберігаю ключі', failure);
      return;
    }
    secret.value = '';
    showCheck(null);
    await runCheck();
  } });
  const verify = el('button', { type: 'button', text: 'Перевірити ключі', hidden: !provider.configured, onclick: runCheck });
  const remove = el('button', { class: 'danger', type: 'button', text: 'Видалити ключі', hidden: !provider.configured, onclick: async () => {
    if (!confirm(`Видалити ключі ${provider.title}? Вхід через цей сервіс перестане працювати.`)) return;
    if (await attempt(line, () => api(`/api/v1/admin/providers/${provider.id}`, { method: 'DELETE' }).then(() => true))) refresh();
  } });

  // The words and the chevron say that the card opens into step-by-step instructions.
  const details = el('details', { class: 'card guide' }, el('summary', {}, el('span', { class: 'guide-title', text: provider.title }), pill,
    el('span', { class: 'guide-open', text: 'Покрокова інструкція' })),
    el('div', { class: 'stack' }, el('p', { class: 'note', text: guide.purpose }),
      el('p', { class: 'note', text: 'Найпростіше — скриптом: відкрийте термінал на комп\'ютері сервера в теці SyrnykCast і запустіть цю команду. Скрипт відкриє сторінку сервісу, підкаже кожну кнопку, сам збереже ключі й перевірить їх.' }),
      commandRow(`scripts/login/${guide.id}.sh`), el('h3', { text: 'Або тут, на сторінці' }),
      usesServer ? field('Адреса сервера', server, guide.serverHint || 'Наприклад https://git.example.ua') : null,
      quick?.node, quick ? el('h3', { text: 'Або покроково на сервісі' }) : null, steps.node,
      field('Client ID', id), field('Client Secret', secret),
      el('div', { class: 'row' }, save, verify, remove), line, aiBox, manualBox));
  details.dataset.provider = provider.id;
  return details;
}

export function loginPanel(data, refresh) {
  const byId = new Map(data.providers.map((provider) => [provider.id, provider]));
  const noKeys = card('Працює без ключів', el('p', { class: 'note', text: 'Ці способи входу вже ввімкнені, налаштовувати нічого не треба.' }),
    ...WITHOUT_KEYS.map(([title, text]) => el('div', { class: 'list-row' }, el('b', { class: 'grow', text: title }), el('span', { class: 'note', text }))));
  const intro = el('div', { class: 'stack section-intro' }, el('h2', { text: 'Сервіси з ключами' }),
    el('p', { class: 'note', text: 'Відкрийте потрібний сервіс і пройдіть кроки. Кнопка внизу збереже ключі й одразу спитає сервіс, чи вони правильні. Секрети зберігаються зашифрованими й більше ніде не показуються.' }),
    el('p', { class: 'note' }, 'Для кожного сервісу є скрипт, який проведе через усе в терміналі. Пояснення — у ', el('a', { href: '/help#scripts', text: 'довідці' }), '.'));
  return [noKeys, intro, ...GUIDES.filter((guide) => byId.has(guide.id)).map((guide) => guideCard(guide, byId.get(guide.id), data, refresh))];
}
