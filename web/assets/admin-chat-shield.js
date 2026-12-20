// The card «Захист від навали» in the site settings (В-772). Every switch starts off (В-773);
// the server checks every post. The button in the Studio lives in chat-shield.js, which loads no
// code of the settings page.
import { el } from './common.js';
import { card, check, field, input } from './admin-ui.js';
import { t } from './i18n.js';

/** Most stickers a minute and longest threshold the server keeps; larger values are cut. */
const MAX_STICKERS_PER_MINUTE = 60;
const MAX_MINUTES = 30 * 24 * 60;

const number = (value, max) => input(value, { type: 'number', min: 0, max, step: 1, inputMode: 'numeric' });

/** The card in «Сайт». `save` changes a copy of the settings, stores it and reloads the page. */
export function chatShieldCard(settings, save) {
  const shield = settings.chat_shield;
  const stickers = number(shield.stickers_per_minute, MAX_STICKERS_PER_MINUTE);
  const textOnly = check(t('shieldTextOnly'), shield.text_and_emoji_only);
  const newcomer = number(shield.newcomer_minutes, MAX_MINUTES);
  const raidMinutes = number(shield.raid_minutes, MAX_MINUTES);
  raidMinutes.min = 1;
  const raid = check(t('shieldRaidOn'), shield.raid_guard);
  const store = () => save((next) => Object.assign(next, { chat_shield: {
    stickers_per_minute: Number(stickers.value) || 0,
    text_and_emoji_only: textOnly.box.checked,
    newcomer_minutes: Number(newcomer.value) || 0,
    raid_guard: raid.box.checked,
    raid_minutes: Number(raidMinutes.value) || 1,
  } }));
  return card(t('shieldTitle'),
    el('p', { class: 'note', text: t('shieldIntro') }),
    field(t('shieldStickers'), stickers, t('shieldStickersHint')),
    textOnly,
    field(t('shieldNewcomer'), newcomer, t('shieldNewcomerHint')),
    raid,
    field(t('shieldRaidMinutes'), raidMinutes, t('shieldRaidMinutesHint')),
    el('button', { class: 'primary', type: 'button', text: t('shieldSave'), onclick: store }));
}
