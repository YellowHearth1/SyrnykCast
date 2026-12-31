// «Сайт переїхав» on the home page of the creator's panel (В-753): after a change of the domain it lists
// the services this site uses that still know the old address, with the new one ready to copy. The owner
// ticks them off; the server only remembers the ticks (`address_change.rs`).
import { api, el } from './common.js';
import { aiReportButton } from './ai-report.js';
import { card, copyRow, flash, run } from './admin-ui.js';

const PATH = '/api/v1/admin/address-change';
/** Where the services keep the address, for those whose page has an address of its own. */
const SIGN_IN_PAGES = {
  github: 'https://github.com/settings/developers', gitlab: 'https://gitlab.com/-/user_settings/applications',
  codeberg: 'https://codeberg.org/user/settings/applications', twitch: 'https://dev.twitch.tv/console/apps',
  google: 'https://console.cloud.google.com/auth/clients', youtube: 'https://console.cloud.google.com/auth/clients',
  patreon: 'https://www.patreon.com/portal/registration/register-clients',
};
/** The sections of the panel that explain each donation service. */
const WEBHOOK_PANELS = { donatello: 'donatello', kofi: 'kofi', 'buy-me-a-coffee': 'buy_me_a_coffee', patreon: 'patreon' };

const outside = (href, text) => el('a', { href, target: '_blank', rel: 'noopener noreferrer', text });

/** What the place is called, why it matters and where to change it. */
function words(item) {
  const service = item.id.replace(/^(?:sign-in|webhook)-/, '');
  if (item.kind === 'sign_in') {
    const page = SIGN_IN_PAGES[service];
    return [`Вхід через ${item.title}`, ['Без цього ніхто не ввійде через цю службу. У ',
      page ? outside(page, 'налаштуваннях застосунку') : 'налаштуваннях застосунку',
      ' замініть адресу повернення (Redirect URI чи Callback URL).']];
  }
  if (item.kind === 'webhook') {
    return [`Донати ${item.title}`, ['Служба повідомляє про платежі на стару адресу. Вставте нову там, де вставляли першу; де саме, пише розділ ',
      el('a', { href: `#${WEBHOOK_PANELS[service]}`, text: item.title }), '.']];
  }
  return {
    obs: ['OBS: трансляція', ['Налаштування → Трансляція → Сервер. Якщо там localhost, нічого не міняйте.']],
    overlays: ['OBS: джерела «Браузер»', ['У кожному джерелі замініть початок адреси, решта лишається. Якщо там localhost, нічого не міняйте.']],
    programs: ['RustTheater та інші програми з токеном', ['Впишіть нову адресу сайту. Токен лишається той самий.']],
    embeds: ['Програвач на інших сайтах', ['Замініть адресу в коді вставлення на сторінках, де стоїть ваш етер.']],
  }[item.kind];
}

function row(item, redraw) {
  const [title, how] = words(item);
  const box = el('input', { type: 'checkbox', checked: item.done, onchange: async () => {
    const answer = await run(() => api(PATH, { method: 'POST', body: { id: item.id, done: box.checked } }), '');
    if (answer) redraw(answer.change); else box.checked = item.done;
  } });
  return el('div', { class: 'stack-tight', role: 'listitem' },
    el('label', { class: 'check' }, box, el('b', { text: title })),
    item.done ? null : el('p', { class: 'note' }, ...how),
    item.done ? null : copyRow('Нова адреса', item.address).node);
}

/** The card, or `null` when there is nothing to finish. */
export async function addressChangeCard() {
  const { change } = await api(PATH);
  if (!change) return null;
  const body = el('div', { class: 'stack' });
  const node = card('Сайт переїхав: де замінити адресу', body);
  const redraw = (now) => {
    if (!now) { node.remove(); return; }
    const left = now.items.filter((item) => !item.done).length;
    body.replaceChildren(
      el('p', { text: `Було ${now.from}, стало ${now.to}. Ці служби й програми пам'ятають стару адресу, а сайт сам її там змінити не може.` }),
      el('div', { class: 'stack', role: 'list' }, ...now.items.map((item) => row(item, redraw))),
      el('p', { class: 'note', text: 'Адресу для банки monobank і посилання в стрічках та картках сайт уже змінив сам. Глядачам треба ввійти ще раз і знову дозволити сповіщення: браузер прив\'язує їх до адреси.' }),
      el('p', { class: 'note', text: 'Старий домен варто тримати, доки ним ходять люди: майстер «syrnykcast setup», «Додатково», «Старий домен» веде їх на новий.' }),
      el('div', { class: 'row' },
        el('button', { type: 'button', class: left ? '' : 'primary', text: left ? `Сховати, лишилося ${left}` : 'Готово', onclick: async () => {
          if (await run(() => api(PATH, { method: 'DELETE' }), '')) { node.remove(); flash('Перелік прибрано.'); }
        } }),
        aiReportButton({ problem: () => ({
          place: 'Панель → Головна → Сайт переїхав', doing: 'Замінюю стару адресу сайту в службах після зміни домену',
          expected: 'Вхід, донати й OBS працюють на новому домені', happened: `Лишилося: ${now.items.filter((item) => !item.done).map((item) => words(item)[0]).join(', ')}`,
        }) })));
  };
  redraw(change);
  return node;
}
