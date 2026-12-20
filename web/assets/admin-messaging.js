// The relay for private messages (docs/MESSENGER-PROTOCOL.md, slice 3): the owner switches it on
// and sets how long the site keeps sealed envelopes and how much one device may hold. The site
// never sees what is inside an envelope or who sent it. Nothing changes until «Зберегти».
import { api, el } from './common.js';
import { card, check, field, input, run } from './admin-ui.js';

function number(value, [min, max]) {
  return input(String(value), { type: 'number', min, max, step: 1, inputmode: 'numeric' });
}

/** The panel. */
export async function messagingPanel() {
  const { settings, limits } = await api('/api/v1/admin/messaging');
  const enabled = check('Дозволити людям сайту листуватися', settings.enabled);
  const days = number(settings.retention_days, limits.retention_days);
  const mib = number(settings.quota_mib, limits.quota_mib);
  const envelopes = number(settings.quota_envelopes, limits.quota_envelopes);
  const save = el('button', { class: 'primary', type: 'button', text: 'Зберегти', onclick: async () => {
    const saved = await run(() => api('/api/v1/admin/messaging', { method: 'PUT', body: {
      enabled: enabled.box.checked,
      retention_days: Number(days.value),
      quota_mib: Number(mib.value),
      quota_envelopes: Number(envelopes.value),
    } }), 'Налаштування листування збережено.');
    if (saved) {
      days.value = saved.settings.retention_days;
      mib.value = saved.settings.quota_mib;
      envelopes.value = saved.settings.quota_envelopes;
    }
  } });
  return [card('Особисті повідомлення',
    el('p', { class: 'note', text: 'Сайт лише зберігає запечатані листи, доки пристрій людини їх не забере. Прочитати лист чи дізнатися, хто його надіслав, сайт не може. Поки вимкнено, сайт поводиться так, ніби листування немає.' }),
    el('p', { class: 'note', text: 'Це ще випробування: застосунку для листування поки немає.' }),
    enabled,
    el('div', { class: 'grid-2' },
      field('Скільки днів тримати незабраний лист', days, `Від ${limits.retention_days[0]} до ${limits.retention_days[1]}. Потім лист видаляється.`),
      field('Місця на один пристрій, МіБ', mib, `До ${limits.quota_mib[1]}.`)),
    field('Листів на один пристрій', envelopes, `До ${limits.quota_envelopes[1]}.`),
    el('div', { class: 'row wrap' }, save))];
}
