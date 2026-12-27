// What a Ko-fi or Buy Me a Coffee payment gives on the site (owner's decision of 25 December 2026):
// the streamer's rate of hryvnias for each currency, shared by both services, and which membership
// level of the service gives which tier of the site.
import { api, el } from './common.js';
import { card, field, input, run } from './admin-ui.js';

const LEVELS = { kofi: 'kofi_tiers', bmc: 'bmc_tiers', patreon: 'patreon_tiers' };
const LEVEL_WORDS = { kofi: 'Назва рівня на Ko-fi (tier_name)', bmc: 'Назва рівня на Buy Me a Coffee', patreon: 'Назва рівня на Patreon або його номер' };

/**
 * The card for `service`: 'kofi', 'bmc' or 'patreon'. Patreon tops up no wallet, so its card has
 * no rates; `seen` lists the tiers its last charges named, which the streamer can match.
 */
export async function foreignSupportCard(service, seen = []) {
  const data = await api('/api/v1/admin/foreign-support');
  const settings = data.settings;
  const levelsKey = LEVELS[service];
  const levelWord = LEVEL_WORDS[service];
  const patreon = service === 'patreon';
  const rates = el('div', { class: 'stack' });
  const levels = el('div', { class: 'stack' });
  const rateRow = (rate = { currency: 'USD', hryvnias: '' }) => {
    const currency = input(rate.currency, { maxLength: 3, size: 4, 'aria-label': 'Валюта' });
    const hryvnias = input(rate.hryvnias, { type: 'number', min: 0.01, max: 10000, step: 0.01, 'aria-label': 'Гривень за одиницю' });
    const row = el('div', { class: 'row' }, currency, el('span', { text: '=' }), hryvnias, el('span', { text: 'грн' }),
      el('button', { type: 'button', class: 'ghost', text: 'Прибрати', onclick: () => row.remove() }));
    row.read = () => ({ currency: currency.value, hryvnias: Number(hryvnias.value) });
    rates.append(row);
  };
  const levelRow = (level = { name: '', tier: 1 }) => {
    const name = input(level.name, { maxLength: 100, 'aria-label': levelWord });
    const tier = el('select', { 'aria-label': 'Рівень сайту' }, ...data.tiers.map((title, index) => el('option', { value: String(index + 1), text: title, selected: index + 1 === level.tier })));
    const row = el('div', { class: 'row' }, name, el('span', { text: '→' }), tier,
      el('button', { type: 'button', class: 'ghost', text: 'Прибрати', onclick: () => row.remove() }));
    row.read = () => ({ name: name.value, tier: Number(tier.value) });
    levels.append(row);
  };
  if (!patreon) settings.rates.forEach(rateRow);
  settings[levelsKey].forEach(levelRow);
  const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => run(async () => {
    const fresh = (await api('/api/v1/admin/foreign-support')).settings;
    if (!patreon) fresh.rates = [...rates.children].map((row) => row.read());
    fresh[levelsKey] = [...levels.children].map((row) => row.read());
    return api('/api/v1/admin/foreign-support', { method: 'PUT', body: fresh });
  }, 'Збережено.') });
  if (patreon) {
    return card('Що дає платіж на сайті',
      data.free_site ? el('p', { class: 'note warn', text: 'Сайт повністю безплатний, тож платежі Patreon лишаються рядками в чаті.' }) : null,
      el('p', { class: 'note', text: 'Оплачений платіж патрона дає рівень сайту на місяць тому, хто ввійшов на сайт через Patreon тим самим акаунтом. Якщо патрон ще не входив, платіж чекає на нього 45 днів. Кожен платіж дає місяць лише раз.' }),
      seen.length
        ? el('p', { class: 'note', text: `Рівні з останніх платежів: ${seen.map((tier) => tier.title ? `${tier.title} (№ ${tier.id})` : `№ ${tier.id}`).join(', ')}.` })
        : el('p', { class: 'note', text: 'Платежів ще не було. Коли прийде перший, тут з\'являться назви й номери ваших рівнів на Patreon.' }),
      data.tiers.length
        ? field('Рівні Patreon і рівні сайту', levels, 'Пишіть назву рівня так само, як на Patreon, або його номер зі списку вище; великі й малі літери не важать.')
        : el('p', { class: 'note', text: 'На сайті ще немає рівнів підписки: додайте їх у розділі «Підписки», тоді тут можна буде зіставити рівні Patreon.' }),
      data.tiers.length ? el('button', { type: 'button', text: 'Додати рівень', onclick: () => levelRow() }) : null,
      save);
  }
  return card('Що дає платіж на сайті',
    data.free_site ? el('p', { class: 'note warn', text: 'Сайт повністю безплатний, тож платежі лишаються звичайними донатами в чаті.' }) : null,
    el('p', { class: 'note', text: 'Глядач вписує у повідомлення до платежу свій код підписки (SC-…) зі сторінки «Підписка». Платіж за членство, рівень якого ви зіставили нижче, дає цей рівень сайту на місяць. Будь-який інший платіж із кодом поповнює гаманець глядача за вашим курсом і йде в збір, як донат Donatello. Без коду платіж лише з\'являється в чаті.' }),
    field('Курс: гривень за одиницю валюти', rates, 'Спільний для Ko-fi і Buy Me a Coffee. Без курсу для валюти платіж у ній гаманець не поповнює.'),
    el('button', { type: 'button', text: 'Додати валюту', onclick: () => rateRow() }),
    data.tiers.length
      ? field('Рівні членства й рівні сайту', levels, 'Назву пишіть так само, як на сервісі; великі й малі літери не важать.')
      : el('p', { class: 'note', text: 'На сайті ще немає рівнів підписки: додайте їх у розділі «Підписки», тоді тут можна буде зіставити рівні членства.' }),
    data.tiers.length ? el('button', { type: 'button', text: 'Додати рівень', onclick: () => levelRow() }) : null,
    save);
}
