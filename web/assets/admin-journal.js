// «Журнал дій» in the panel: who did what on the site, in words. The server keeps the names of
// actions; what they mean to people is written here, and a test checks that none is missing.
import { api, el, formatTime } from './common.js';
import { card } from './admin-ui.js';

const ROWS = 50;

const GROUPS = [['', 'Усе'], ['moderation', 'Чат і модерація'], ['people', 'Люди й ролі'], ['security', 'Входи, ключі, копії'], ['money', 'Гроші, бали, підписки'], ['settings', 'Налаштування']];

/** What each action means. What it was done to stands after it. */
export const TITLES = {
  ban: 'Бан', timeout: 'Таймаут', lift: 'Знято покарання', unban: 'Знято бан', warn: 'Попередження', shoutout: 'Порекомендовано канал',
  delete_message: 'Видалено повідомлення', delete_all_messages: 'Видалено всі повідомлення людини', language_allow: 'Дозволено мову', language_disallow: 'Скасовано дозвіл на мову',
  clear_chat: 'Очищено чат', chat_modes: 'Змінено режими чату', raid_guard_on: 'Увімкнено захист від навали', raid_guard_off: 'Вимкнено захист від навали', announcement: 'Оголошення в чаті',
  moment_marked: 'Позначено момент етеру', tts_skipped: 'Пропущено озвучення', request_removed: 'Прибрано замовлене відео', request_skipped: 'Пропущено замовлене відео', chat_admission: 'Рішення про допуск у чат',
  filter_ban: 'Черга фільтра: бан', filter_timeout: 'Черга фільтра: таймаут', filter_immunity: 'Черга фільтра: не чіпати цю людину', filter_dismiss: 'Черга фільтра: відхилено', filter_immunity_revoke: 'Фільтр знову діє для людини',
  ban_evasion_keep: 'Обхід бана: бан лишено', ban_evasion_release: 'Обхід бана: людину розблоковано', 'sticker_bans.added': 'Заборонено наліпку чи пакунок', 'sticker_bans.lifted': 'Знову дозволено наліпку чи пакунок',
  add_moderator: 'Зроблено модератором', remove_moderator: 'Забрано модератора', add_vip: 'Дано VIP', remove_vip: 'Забрано VIP', add_site_moderator: 'Зроблено модератором сайту', remove_site_moderator: 'Забрано модератора сайту', add_site_vip: 'Дано VIP сайту', remove_site_vip: 'Забрано VIP сайту',
  person_updated: 'Змінено ролі людини', person_signed_out: 'Завершено всі входи людини', account_deleted: 'Видалено обліковий запис', chat_account_linked: 'Прив\'язано чат до профілю',
  role_given: 'Дано роль', role_taken: 'Забрано роль', role_saved: 'Збережено роль', role_deleted: 'Видалено роль',
  achievement_created: 'Створено досягнення', achievement_changed: 'Змінено досягнення', achievement_removed: 'Видалено досягнення', achievement_granted: 'Видано досягнення', achievement_revoked: 'Забрано досягнення',
  owner_created: 'Створено власника', owner_login: 'Вхід власника', owner_session_ended: 'Завершено інший сеанс власника', owner_networks_changed: 'Змінено адреси, з яких входить власник', owner_remote_on: 'Дозволено вхід власника через інтернет', owner_remote_off: 'Закрито вхід власника через інтернет',
  password_changed: 'Змінено пароль власника', '2fa_enabled': 'Увімкнено двофакторний вхід', '2fa_disabled': 'Вимкнено двофакторний вхід', github_token_checked: 'Перевірено токен GitHub',
  stream_key_rotated: 'Новий ключ трансляції', 'requests.player_key': 'Нова адреса програвача замовлень', account_unlinked: 'Від\'єднано акаунт платформи', account_linked_with_code: 'Підключено акаунт платформи',
  'app_token.create': 'Створено токен програми', 'app_token.pair_window': 'Дозволено підключити програму', 'app_token.pair': 'Підключено програму', 'app_token.revoke': 'Відкликано токен програми', 'app_token.stream_setup': 'Програма прочитала ключ трансляції',
  provider_saved: 'Збережено ключі входу', provider_removed: 'Прибрано ключі входу', provider_created: 'Створено застосунок для входу', webhook_created: 'Додано вебхук', webhook_deleted: 'Видалено вебхук',
  backups_changed: 'Змінено розклад копій', 'backup.made': 'Зроблено копію', 'backup.downloaded': 'Завантажено копію', 'backup.deleted': 'Видалено копію', 'backup.restore': 'Відновлення з копії', 'site.exported': 'Завантажено архів сайту', 'site.import_staged': 'Завантажено архів для перенесення',
  restream_key_saved: 'Збережено ключ пересилання', restream_key_removed: 'Прибрано ключ пересилання', restream_key_fetched: 'Ключ пересилання взято з платформи',
  'wallet.adjusted': 'Змінено гаманець', 'wallet.missed_donation': 'Зараховано пропущений донат', 'currency.saved': 'Змінено валюту каналу', 'points.grant': 'Змінено бали людини', 'points.settings': 'Змінено правила балів',
  'subscriptions.saved': 'Змінено підписки', 'subscription.note': 'Нотатка про підписку', 'subscription.trial': 'Дано пробну підписку', 'subscription.granted': 'Дано підписку', 'subscription.revoked': 'Забрано підписку',
  'goal.reached': 'Ціль збору досягнуто', 'goal.forgotten': 'Прибрано минулу ціль збору', 'goal.started': 'Почато ціль збору', 'goal.ended': 'Завершено ціль збору', 'goal.adjusted': 'Виправлено суму збору',
  monobank_connected: 'Підключено monobank', monobank_disconnected: 'Від\'єднано monobank', monobank_token_removed: 'Прибрано токен monobank', privatbank_connected: 'Підключено ПриватБанк', privatbank_disconnected: 'Від\'єднано ПриватБанк', privat_envelope_saved: 'Збережено конверт ПриватБанку', privat_envelope_removed: 'Прибрано конверт ПриватБанку',
  donatello_connected: 'Підключено Donatello', donatello_disconnected: 'Від\'єднано Donatello', donatello_hidden: 'Змінено приховані донати Donatello', donatello_callback_on: 'Увімкнено миттєві донати Donatello', donatello_callback_off: 'Вимкнено миттєві донати Donatello',
  donatello_media_saved: 'Відео з донатів Donatello', donation_choice_saved: 'Коди в коментарі донату', donation_sound_added: 'Додано звук для донатів', donation_sound_removed: 'Прибрано звук для донатів',
  kofi_connect: 'Підключено Ko-fi', kofi_disconnect: 'Від\'єднано Ko-fi', buy_me_a_coffee_connect: 'Підключено Buy Me a Coffee', buy_me_a_coffee_disconnect: 'Від\'єднано Buy Me a Coffee', patreon_connect: 'Підключено Patreon', patreon_disconnect: 'Від\'єднано Patreon', foreign_support_saved: 'Змінено зарахування закордонних донатів',
  settings: 'Збережено налаштування сайту', stream_info: 'Змінено назву чи гру етеру', word_rules: 'Змінено заборонені слова', about_order_saved: 'Змінено порядок «Про канал»', channel_image: 'Змінено картинку каналу', emote_categories: 'Змінено категорії емоджі', emote_category: 'Переставлено емоджі', emote_saved: 'Збережено емоджі', emote_deleted: 'Видалено емоджі', 'emoji.access': 'Змінено, кому доступні емоджі',
  'alerts.settings': 'Змінено сповіщення', 'scene.settings': 'Змінено сцену для OBS', address_change: 'Перехід на нову адресу сайту', 'auto_replies.saved': 'Змінено авто-відповіді', 'database.compacted': 'Стиснено базу', 'channel_friends.saved': 'Змінено друзів каналу', 'channel_goals.saved': 'Змінено цілі каналу', chat_admission_reset: 'Усіх попрошено пройти допуск знову', 'chat_overlay.settings': 'Змінено чат на екрані',
  'cinema.film_mode': 'Режим фільму', 'cinema.settings': 'Змінено «Кінозал»', 'cinema.order': 'Замовлення фільму', own_site: 'Змінено сайт поруч із каналом', minute_of_silence: 'Змінено хвилину мовчання', site_language: 'Змінено мову сайту', support_banner: 'Змінено картку підтримки України',
  'commands.saved': 'Змінено команди бота', 'commands.counter': 'Змінено лічильник команди', design_added: 'Прийнято пропозицію дизайну', design_turned_down: 'Відхилено пропозицію дизайну', fluxer_community_connected: 'Підключено спільноту Fluxer', fluxer_community_disconnected: 'Від\'єднано спільноту Fluxer',
  latest_saved: 'Змінено картку «Останнє»', 'requests.settings': 'Змінено замовлення відео', 'messaging.saved': 'Змінено особисті повідомлення', nudity_filter: 'Змінено фільтр оголеного тіла', nudity_model: 'Завантажено модель фільтра', 'packs.enabled': 'Пакунки глядачів', 'packs.saved': 'Змінено пакунки глядачів', 'packs.shown': 'Показано картинку з пакунка', 'packs.removed': 'Прибрано картинку з пакунка', packs_unused_removed: 'Прибрано пакунки, якими ніхто не користується',
  piper_voice_download: 'Завантажено голос', push_settings: 'Змінено сповіщення браузера', 'quotes.added': 'Додано цитату', 'quotes.removed': 'Видалено цитату', recordings_on: 'Увімкнено записи', recordings_off: 'Вимкнено записи', recording_removed: 'Видалено запис', ratings_shown: 'Рейтинги на сайті',
  restream_settings: 'Змінено пересилання', restream_bandwidth_test_on: 'Увімкнено перевірку швидкості до Twitch', restream_bandwidth_test_off: 'Вимкнено перевірку швидкості до Twitch', restream_other_saved: 'Збережено ще один сервіс пересилання', restream_other_removed: 'Прибрано сервіс пересилання', rtmp_ingest_saved: 'Змінено прийом RTMP',
  'reward.create': 'Створено нагороду', 'reward.update': 'Змінено нагороду', 'reward.delete': 'Видалено нагороду', 'streaks.settings': 'Змінено серію переглядів', 'set.marks': 'Змінено значки', 'picture.marks': 'Змінено картинку значка', spelling_saved: 'Змінено перевірку правопису', 'sticker_access.preset': 'Змінено, кому доступні наліпки', sticker_settings: 'Змінено наліпки', sticker_access: 'Змінено, кому доступна наліпка', sticker_saved: 'Збережено наліпку', sticker_deleted: 'Видалено наліпку',
  'timers.saved': 'Змінено таймери', 'timers.sent': 'Таймер надіслано вручну', tomatoes_saved: 'Змінено помідори', video_processing: 'Змінено обробку відео', tts_saved: 'Змінено озвучення', votes_place_saved: 'Змінено місце голосувань',
};
const ACTORS = { owner: 'Власник', setup: 'Перше налаштування', system: 'Сайт', '': 'Сама людина' };
/** What the log writes down in a word of its own. */
const WORDS = { on: 'увімкнено', off: 'вимкнено', local: 'з комп\'ютера сервера', internet: 'через інтернет', moderator: 'модератор', vip: 'VIP', keep: 'лишити', finished: 'завершено', rtmp: 'RTMP', rtmps: 'RTMPS' };
/** Targets that only repeat what the title says. */
const SAID = new Set(['site', 'stream', 'chat', 'owner', 'rules', 'command']);

/** Counts and switches written down for a closer look say nothing by themselves; sums do. */
const WITH_NUMBER = /^(wallet|points|goal|currency|commands\.counter)/;

/** The note beside an action, made readable. */
export function noteOf({ action, note }) {
  if (action === 'subscription.granted' || action === 'subscription.trial') {
    const [tier, length] = note.split(':');
    return `рівень ${tier}, ${action === 'subscription.trial' ? `до ${formatTime(Number(length))}` : `${length} міс.`}`;
  }
  if (!WITH_NUMBER.test(action) && /^(?:[\d\s]+|(?:true|false)\b.*|\w+=.*)$/.test(note)) return '';
  return note;
}

function row(entry) {
  const about = [entry.about, noteOf(entry)].filter((text) => text && !SAID.has(text)).map((text) => WORDS[text] || text).join(' · ');
  return el('div', { class: 'list-row' }, el('div', { class: 'grow' },
    el('b', { text: TITLES[entry.action] || entry.action }), about ? el('span', { text: `: ${about}` }) : null,
    el('div', { class: 'note', text: `${formatTime(entry.at)} · ${ACTORS[entry.actor] || entry.actor}` })));
}

export async function journalPanel(isOwner) {
  const rows = el('div', { class: 'stack-tight', id: 'journal-rows' });
  const status = el('p', { class: 'note', role: 'status' });
  const older = el('button', { type: 'button', text: 'Показати давніші', onclick: () => load() });
  const group = el('select', { 'aria-label': 'Що показувати', onchange: () => load(true) }, ...GROUPS.map(([value, text]) => el('option', { value, text })));
  let before = null;
  let latest = 0;
  const load = async (afresh = false) => {
    // An answer for a group chosen earlier is no longer wanted.
    const request = ++latest;
    if (afresh) before = null;
    older.disabled = true;
    try {
      const entries = await api(`/api/v1/mod/audit?${new URLSearchParams({ limit: ROWS, ...(group.value ? { group: group.value } : {}), ...(before ? { before } : {}) })}`);
      if (request !== latest) return;
      if (afresh) rows.replaceChildren();
      rows.append(...entries.map(row));
      before = entries.at(-1)?.id ?? before;
      older.hidden = entries.length < ROWS;
      status.textContent = rows.childElementCount ? '' : 'Тут ще нічого немає.';
    } catch (failure) { if (request === latest) status.textContent = failure.message; }
    older.disabled = false;
  };
  await load(true);
  return [card('Журнал дій',
    el('p', { class: 'note', text: isOwner ? 'Хто й коли що зробив на сайті: ви, модератори, помічники й підключені програми. Модератори бачать тут лише чат і модерацію.' : 'Хто й коли що зробив у чаті.' }),
    isOwner ? el('label', { class: 'field' }, 'Що показувати', group) : null, rows, status, older)];
}
