// «Підписатися»: the viewer's wallet of the channel's currency and the subscription bought from it.
// The wallet is topped up with a Donatello donation that carries the
// viewer's personal code; a subscription of any tier and length is then bought here.
// Loaded on the first press of the button.
import { api, el, icon } from './common.js';
import { t, count, money } from './i18n.js';

const MONTHS = [1, 2, 3, 6, 12];

function dialogFor() {
  let dialog = document.getElementById('subscribe-dialog');
  if (!dialog) {
    dialog = el('dialog', { id: 'subscribe-dialog', class: 'wide', 'aria-label': t('subscribe') });
    document.body.append(dialog);
  }
  return dialog;
}

/** What one tier gives, as short lines. */
function perks(tier) {
  const lines = [];
  if (tier.stickers) lines.push(t('perkStickers'));
  if (tier.request_minutes > 0) lines.push(t('perkRequests').replace('{minutes}', count(tier.request_minutes, 'minutes')));
  if (tier.film) lines.push(t('perkFilm'));
  // Shown as on Twitch, «×1,2», not as a percent that confused people.
  if (tier.points_percent > 100) lines.push(t('perkPoints').replace('{multiplier}', `×${(tier.points_percent / 100).toLocaleString(document.documentElement.lang)}`));
  lines.push(t('perkBadge'));
  return lines;
}

function tierCard(tier, index, status, currency) {
  const mine = status?.tier === index + 1;
  const lower = Boolean(status) && status.tier > index + 1;
  return el('article', { class: `tier-card${mine ? ' is-mine' : ''}`, 'aria-disabled': String(lower) },
    el('header', { class: 'tier-head' }, el('h3', { text: tier.name }), el('strong', { class: 'tier-price', text: money(tier.price, currency) })),
    el('p', { class: 'note tier-period', text: t('perMonth') }),
    el('ul', { class: 'tier-perks' }, ...perks(tier).map((line) => el('li', {}, icon('check'), el('span', { text: line })))),
    mine ? el('p', { class: 'tier-mine', text: t('tierMine') }) : null,
    lower ? el('p', { class: 'note', text: t('lowerTier') }) : null);
}

/** One line of the wallet's history. */
function historyLine(entry, currency) {
  const labels = { donation: 'entryDonation', subscription: 'entrySubscription', owner: 'entryOwner', gift: 'entryGift', requests: 'entryRequests', film: 'entryFilm', sticker: 'entrySticker', tomato: 'entryTomato' };
  const sign = entry.amount > 0 ? '+' : '−';
  const when = new Intl.DateTimeFormat(document.documentElement.lang, { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(entry.at));
  return el('li', { class: 'wallet-entry' },
    el('span', { class: 'grow', text: `${t(labels[entry.kind] || 'entryOwner').replace('{to}', entry.detail?.to || '')} · ${when}` }),
    el('strong', { class: entry.amount > 0 ? 'good' : '', text: `${sign}${money(Math.abs(entry.amount), currency)}` }));
}

/** The wallet: what it holds, how to top it up, and what happened to it. */
function walletSection(offer, mine, reload) {
  const currency = offer.currency;
  const code = el('span', { class: 'code subscribe-code', text: mine.code });
  const copy = el('button', { type: 'button', text: t('copy'), onclick: () => navigator.clipboard?.writeText(mine.code).then(() => { copy.textContent = t('copied'); }) });
  const rate = money(currency.per_hryvnia, currency);
  return el('section', { class: 'wallet-card' },
    el('div', { class: 'wallet-head' },
      el('span', { class: 'wallet-icon', 'aria-hidden': 'true' }, icon(currency.icon)),
      el('div', { class: 'stack-tight grow' }, el('span', { class: 'note', text: t('walletBalance') }), el('strong', { class: 'wallet-amount', text: money(mine.balance, currency) })),
      el('button', { type: 'button', text: t('refreshWallet'), onclick: reload })),
    el('h3', { text: t('topUpTitle') }),
    el('ol', { class: 'plain-steps' },
      el('li', {}, t('topUpStep1'), ' ', code, ' ', copy),
      el('li', { text: offer.donatello_url ? t('topUpStep2') : offer.monobank_url ? t('topUpStep2Jar') : t('topUpStep2Transfer') }),
      el('li', { text: t('topUpStep3').replace('{rate}', rate) })),
    el('p', { class: 'note', text: t('subscribeNote') }),
    offer.donatello_url ? el('a', { class: 'button primary support-button', href: offer.donatello_url, rel: 'noopener noreferrer', target: '_blank', text: t('openDonatello') }) : null,
    // The streamer's monobank jar takes the same code in the comment (В-626, В-654).
    offer.monobank_url && offer.donatello_url ? el('p', { class: 'note', text: t('topUpJarToo') }) : null,
    offer.monobank_url ? el('a', { class: 'button support-button', href: offer.monobank_url, rel: 'noopener noreferrer', target: '_blank', text: t('jarButton') }) : null,
    // A bank transfer the streamer credits by hand (В-470), when they wrote where to send it.
    // With the streamer's ПриватБанк sole-trader account connected, the server credits it itself (В-628).
    currency.transfer_details ? el('p', { class: 'note transfer-details' }, t(offer.transfer_auto ? 'topUpTransferAuto' : 'topUpTransfer').replace('{details}', currency.transfer_details).replace('{code}', mine.code)) : null,
    mine.history?.length
      ? el('details', { class: 'plain-question' }, el('summary', { text: t('walletHistory') }), el('ul', { class: 'wallet-history' }, ...mine.history.map((entry) => historyLine(entry, currency))))
      : null);
}

/** Tier cards, months and the price, with the button that buys from the wallet. */
function buySection(offer, mine, reload) {
  const currency = offer.currency;
  const status = mine.status;
  const firstOpen = offer.tiers.findIndex((_, index) => !status || status.tier <= index + 1);
  let tier = status ? status.tier - 1 : Math.max(0, firstOpen);
  let months = 1;
  const price = el('p', { class: 'quote-line', 'aria-live': 'polite' });
  const problem = el('p', { class: 'note', 'aria-live': 'polite' });
  const buy = el('button', { class: 'primary', type: 'button', text: t('buy') });
  const cards = offer.tiers.map((item, index) => {
    const node = tierCard(item, index, status, currency);
    const lower = node.getAttribute('aria-disabled') === 'true';
    node.tabIndex = lower ? -1 : 0;
    node.setAttribute('role', 'radio');
    const pick = () => { if (lower) return; tier = index; if (months === 0 && !upgrading()) months = 1; update(); };
    node.addEventListener('click', pick);
    node.addEventListener('keydown', (event) => { if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); pick(); } });
    return node;
  });
  const upgrading = () => Boolean(status) && status.tier < tier + 1;
  const choices = [0, ...MONTHS];
  const monthButtons = choices.map((value) => el('button', { type: 'button', class: 'month-choice', text: value === 0 ? t('onlyUpgrade') : t('monthsChoice').replace('{n}', String(value)), onclick: () => { months = value; update(); } }));
  let asked = 0;
  async function update() {
    cards.forEach((node, index) => node.setAttribute('aria-checked', String(index === tier)));
    monthButtons.forEach((button, index) => {
      button.hidden = choices[index] === 0 && !upgrading();
      button.setAttribute('aria-pressed', String(choices[index] === months));
    });
    buy.disabled = true;
    const ticket = ++asked;
    const quote = await api(`/api/v1/me/subscription/quote?tier=${tier + 1}&months=${months}`).catch((error) => ({ error: error.data?.free_site ? t('freeSiteNow') : error.message }));
    if (ticket !== asked) return;
    if (quote.error) { price.textContent = ''; problem.textContent = quote.error; return; }
    price.replaceChildren(t('toPay').replace('{cost}', money(quote.cost, currency)),
      quote.upgrade_cost > 0 && quote.cost > quote.upgrade_cost ? el('span', { class: 'note', text: ` ${t('upgradePart').replace('{cost}', money(quote.upgrade_cost, currency))}` }) : '');
    problem.textContent = quote.enough ? '' : t('notEnough').replace('{missing}', money(quote.cost - quote.balance, currency));
    buy.disabled = !quote.enough;
  }
  buy.addEventListener('click', async () => {
    buy.disabled = true;
    try {
      await api('/api/v1/me/subscription', { method: 'POST', body: { tier: tier + 1, months } });
      await reload(t('bought'));
    } catch (error) {
      problem.textContent = error.data?.free_site ? t('freeSiteNow') : error.message;
      buy.disabled = false;
    }
  });
  update();
  return el('section', { class: 'stack' },
    el('h3', { text: status ? t('extendTitle') : t('tiersTitle') }),
    el('div', { class: 'tier-grid', role: 'radiogroup', 'aria-label': t('chooseTier') }, ...cards),
    el('div', { class: 'row month-row' }, el('span', { text: t('payFor') }), ...monthButtons),
    el('p', { class: 'note', text: t('monthlyLimits') }),
    el('div', { class: 'row buy-row' }, price, buy),
    problem);
}

/**
 * The subscribers' Fluxer community (В-632): a one-time invite, and «I joined», which asks the
 * server to give the role now. Shown only when the streamer connected a community.
 */
function fluxerSection() {
  const box = el('section', { class: 'stack-tight fluxer-community', hidden: true });
  const status = el('p', { class: 'note', role: 'status' });
  const joined = el('button', { type: 'button', text: t('fluxerJoined'), hidden: true, onclick: async () => {
    await api('/api/v1/me/fluxer-role', { method: 'POST', body: {} }).catch(() => null);
    status.className = 'note';
    status.textContent = t('fluxerJoinedDone');
  } });
  const get = el('button', { type: 'button', class: 'primary', text: t('fluxerInvite'), onclick: async () => {
    get.disabled = true;
    try {
      const invite = await api('/api/v1/me/fluxer-invite', { method: 'POST', body: {} });
      status.className = 'note';
      status.replaceChildren(el('a', { href: invite.url, target: '_blank', rel: 'noopener', text: t('fluxerOpen') }), ' ',
        invite.linked ? t('fluxerReady') : t('fluxerNotLinked'));
      joined.hidden = !invite.linked;
    } catch (error) {
      status.className = 'err';
      status.textContent = error.message;
    } finally {
      get.disabled = false;
    }
  } });
  box.append(el('h3', { text: t('fluxerTitle') }), el('p', { class: 'note', text: t('fluxerNote') }), el('div', { class: 'row' }, get, joined), status);
  api('/api/v1/fluxer-community').then((answer) => { box.hidden = !answer.offered; }).catch(() => null);
  return box;
}

/** Opens the window. `mine` is the viewer's code, wallet and subscription. */
export function openSubscribe(offer, mine) {
  const dialog = dialogFor();
  const render = (data, done = '') => {
    const status = data.status;
    const until = status ? new Intl.DateTimeFormat(document.documentElement.lang, { dateStyle: 'long' }).format(new Date(status.expires_at)) : '';
    const reload = async (message = '') => render(await api('/api/v1/me/subscription'), message);
    dialog.replaceChildren(el('div', { class: 'stack' },
      el('div', { class: 'row' }, el('h2', { class: 'grow', text: t('subscribeTitle') }), el('button', { type: 'button', text: t('close'), onclick: () => dialog.close() })),
      done ? el('p', { class: 'good', role: 'status', text: done }) : null,
      status ? el('p', { class: 'good', text: (status.trial ? t('trialUntil') : t('subscribedUntil')).replace('{tier}', status.tier_name).replace('{date}', until).replace('{months}', String(status.months)) }) : null,
      ...(status?.later || []).map((next) => el('p', { class: 'note', text: t('subscribedLater').replace('{tier}', next.tier_name).replace('{date}', new Intl.DateTimeFormat(document.documentElement.lang, { dateStyle: 'long' }).format(new Date(next.expires_at))) })),
      status ? fluxerSection() : null,
      walletSection(offer, data, () => reload()),
      buySection(offer, data, reload)));
  };
  render(mine);
  if (!dialog.open) dialog.showModal();
}

/**
 * «Подарувати підписку» in a person's profile (В-433, В-434): a month of the chosen tier from
 * the viewer's wallet, during a stream only. `null` when subscriptions are off.
 */
export async function giftSection(personId, name) {
  const offer = await api('/api/v1/subscriptions');
  if (!offer.enabled) return null;
  const title = el('h3', { text: t('giftTitle') });
  if (!offer.gifts_open) return el('section', { class: 'stack-tight' }, title, el('p', { class: 'note', text: t('giftOffline') }));
  const mine = await api('/api/v1/me/subscription');
  const currency = offer.currency;
  const balance = el('span', { class: 'note', text: t('giftBalance').replace('{balance}', money(mine.balance, currency)) });
  const status = el('p', { class: 'note', role: 'status' });
  const tier = el('select', { 'aria-label': t('chooseTier') }, ...offer.tiers.map((item, index) => el('option', { value: String(index + 1), text: `${item.name} · ${money(item.price, currency)}` })));
  const button = el('button', { class: 'primary', type: 'button', text: t('giftButton') });
  button.addEventListener('click', async () => {
    button.disabled = true;
    try {
      const done = await api('/api/v1/me/subscription/gift', { method: 'POST', body: { person_id: personId, tier: Number(tier.value) } });
      balance.textContent = t('giftBalance').replace('{balance}', money(done.balance, currency));
      status.className = 'good';
      status.textContent = t('giftDone');
    } catch (error) {
      status.className = 'err';
      status.textContent = error.message;
    }
    button.disabled = false;
  });
  return el('section', { class: 'stack-tight gift-section' }, title,
    el('p', { class: 'note', text: t('giftNote').replace('{name}', name) }),
    el('div', { class: 'row' }, tier, button), balance, status);
}
