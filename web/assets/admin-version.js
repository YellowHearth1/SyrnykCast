// «Версія»: which SyrnykCast runs, whether a newer one is out and whether to look for it.
import { api, el, formatTime } from './common.js';
import { card, check, run } from './admin-ui.js';

const PATH = '/api/v1/admin/version';
const link = (href, text) => el('a', { href, text, target: '_blank', rel: 'noreferrer' });

/** The note on the home page; nothing while the newest version runs. */
export function versionNote(version) {
  if (!version?.newer) return null;
  return card(`Вийшла версія ${version.newer}`,
    el('p', { text: `На сервері зараз ${version.current}. У новій версії бувають і виправлення безпеки, тож варто оновитися, коли немає етеру.` }),
    el('div', { class: 'row wrap' }, link(version.page, 'Що змінилося'), el('a', { href: '#site', text: 'Налаштувати перевірку' })));
}

/** The card in «Налаштування». */
export function versionCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: 'Завантаження…' }));
  const draw = (version) => {
    const daily = check('Щодня перевіряти, чи вийшла нова версія', version.enabled);
    daily.box.addEventListener('change', async () => {
      const saved = await run(() => api(PATH, { method: 'PUT', body: { enabled: daily.box.checked } }));
      if (saved) draw(saved);
    });
    const state = version.newer ? el('p', { role: 'status' }, `Вийшла версія ${version.newer}. `, link(version.page, 'Що змінилося'))
      : version.checked_at ? el('p', { class: 'good', role: 'status', text: `Новішої версії немає. Перевірено ${formatTime(version.checked_at)}.` }) : null;
    box.replaceChildren(...[
      el('p', { text: `На сервері працює SyrnykCast ${version.current}.` }), state, daily,
      el('p', { class: 'note', text: 'Сервер питає про це GitHub і не передає нічого про сайт чи людей: GitHub бачить лише адресу сервера й назву програми. Про нову версію скаже головна сторінка панелі, а вебхук із подією «Нагадування безпеки» надішле повідомлення. Сам сервер нічого не оновлює.' }),
      el('button', { type: 'button', text: 'Перевірити зараз', disabled: !version.enabled, onclick: async () => {
        const found = await run(() => api(PATH, { method: 'POST' }), 'Перевірено.');
        if (found) draw(found);
      } }),
    ].filter(Boolean));
  };
  api(PATH).then(draw).catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  return card('Версія', box);
}
