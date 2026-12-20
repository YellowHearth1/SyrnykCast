// «Подяка за фолов» in the settings (В-692, В-698): the bot thanks new followers in the Twitch and
// YouTube chats with the streamer's templates. A name that fails the slur check is never written;
// the server checks it, the page only edits the templates.
import { api, el } from './common.js';
import { card, check, field, input } from './admin-ui.js';
import { t } from './i18n.js';

/** Longest template; the server cuts longer ones the same way. */
const MAX_TEMPLATE_CHARS = 200;

/**
 * The card. `save` is the settings page's own saver: it gets a function that changes a copy of
 * the settings, stores it and reloads the page's data.
 */
export function followThanksCard(settings, save) {
  const current = settings.follow_thanks;
  const enabled = check(t('followThanksEnabled'), current.enabled);
  const template = input(current.template, { maxLength: MAX_TEMPLATE_CHARS });
  const hidden = input(current.hidden_template, { maxLength: MAX_TEMPLATE_CHARS });
  const wave = input(current.wave_template, { maxLength: MAX_TEMPLATE_CHARS });
  const others = input(current.others_template, { maxLength: MAX_TEMPLATE_CHARS });
  const store = (values) => save((next) => Object.assign(next, { follow_thanks: { enabled: enabled.box.checked, ...values } }));
  // An emptied template is restored to the default by the server, so a reset sends empty ones
  // and shows what came back.
  const reset = async () => {
    await store({ template: '', hidden_template: '', wave_template: '', others_template: '' });
    const fresh = await api('/api/v1/admin/overview').catch(() => null);
    const stored = fresh?.settings?.follow_thanks;
    if (!stored) return;
    template.value = stored.template;
    hidden.value = stored.hidden_template;
    wave.value = stored.wave_template;
    others.value = stored.others_template;
  };
  return card(t('followThanksTitle'),
    el('p', { class: 'note', text: t('followThanksIntro') }),
    enabled,
    field(t('followThanksTemplate'), template, t('followThanksTemplateHint')),
    field(t('followThanksHidden'), hidden, t('followThanksHiddenHint')),
    field(t('followThanksWave'), wave, t('followThanksWaveHint')),
    field(t('followThanksOthers'), others, t('followThanksOthersHint')),
    el('div', { class: 'row' },
      el('button', { class: 'primary', type: 'button', text: t('save'), onclick: () => store({ template: template.value, hidden_template: hidden.value, wave_template: wave.value, others_template: others.value }) }),
      el('button', { type: 'button', text: t('followThanksReset'), onclick: () => reset() })));
}
