// What a Ko-fi or Buy Me a Coffee payment gives on the site (owner's decision of 25 December 2026):
// the streamer's rate of hryvnias for each currency, shared by both services, and which membership
// level of the service gives which tier of the site.
import { api, el } from './common.js';
import { card, field, input, run } from './admin-ui.js';

/** The card for `service`: 'kofi' or 'bmc'. */
export async function foreignSupportCard(service) {
  const data = await api('/api/v1/admin/foreign-support');
  const settings = data.settings;
  const levelsKey = service === 'kofi' ? 'kofi_tiers' : 'bmc_tiers';
  const levelWord = service === 'kofi' ? 'Назва рівня на Ko-fi (tier_name)' : 'Назва рівня на Buy Me a Coffee';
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
  settings.rates.forEach(rateRow);
  settings[levelsKey].forEach(levelRow);
  const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: () => run(async () => {
    const fresh = (await api('/api/v1/admin/foreign-support')).settings;
    fresh.rates = [...rates.children].map((row) => row.read());
    fresh[levelsKey] = [...levels.children].map((row) => row.read());
    return api('/api/v1/admin/foreign-support', { method: 'PUT', body: fresh });
  }, 'Збережено.') });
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
