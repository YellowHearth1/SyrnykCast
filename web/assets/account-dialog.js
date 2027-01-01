// Sign-in and account dialogs of the viewer page. Loaded only when somebody opens them.
import { api, el, $, icon, formatTime } from './common.js';
import { t } from './i18n.js';
import { panelsFor } from './admin-rights.js';

const dialog = $('#login');
/** Platforms the server offers for sign-in, as `/api/v1/me` reported them. */
let providers = [];
/** Whether the owner's password works from here: only on the server's own computer by default. */
let ownerLoginHere = false;

/** Remembers the platforms the server offers and whether the owner may sign in from here. */
export function setProviders(list, ownerLogin = false) {
  providers = list;
  ownerLoginHere = ownerLogin;
}

const PROOF_HINTS = { bluesky: 'blueskyHint', forgejo: 'forgejoHint', gitea: 'giteaHint', domain: 'domainHint' };
/** Services where any server may be used: people type `name@their.server`. */
const ANY_SERVER = new Set(['fediverse', 'peertube', 'forgejo', 'gitea']);

/**
 * Logos from Simple Icons (CC0, see THIRD-PARTY-NOTICES.md) with the brand's own colour.
 * Brands whose colour is black use the text colour, so they stay visible on a dark theme.
 */
const BRANDS = {
  github: ['github', null], gitlab: ['gitlab', '#FC6D26'], codeberg: ['codeberg', '#2185D0'], forgejo: ['forgejo', '#FB923C'],
  gitea: ['gitea', '#609926'], twitch: ['twitch', '#9146FF'], fluxer: ['fluxer', '#4641D9'], steam: ['steam', null],
  google: ['google', '#4285F4'], youtube: ['youtube', '#FF0000'], fediverse: ['activitypub', '#F1007E'],
  peertube: ['peertube', '#F1680D'], bluesky: ['bluesky', '#1185FE'],
};

const SVG = 'http://www.w3.org/2000/svg';

/** The service's logo, or a plain icon for services without one. */
function logo(id) {
  const brand = BRANDS[id];
  if (!brand) return icon(id === 'domain' ? 'web' : 'login');
  const svg = document.createElementNS(SVG, 'svg');
  svg.setAttribute('class', 'icon brand-logo');
  svg.setAttribute('aria-hidden', 'true');
  if (brand[1]) svg.style.color = brand[1];
  const use = document.createElementNS(SVG, 'use');
  use.setAttribute('href', `/assets/brands.svg#brand-${brand[0]}`);
  svg.append(use);
  return svg;
}

function proofForm(kind) {
  const error = el('p', { class: 'err', hidden: true });
  const account = el('input', { placeholder: t(PROOF_HINTS[kind] || 'accountHint'), autocomplete: 'off', spellcheck: false });
  const body = el('div', { class: 'stack' }, el('h2', { class: 'login-title' }, logo(kind), el('span', { text: t(kind) })),
    ANY_SERVER.has(kind) ? el('p', { class: 'note', text: t('anyServer') }) : null,
    el('label', { class: 'field' }, t('account'), account), error);
  const fail = (failure) => { error.textContent = failure.message; error.hidden = false; };
  body.append(el('button', { class: 'primary', type: 'button', text: t('next'), onclick: async () => {
    error.hidden = true;
    try {
      const proof = await api('/api/v1/auth/proof/start', { method: 'POST', body: { kind, account: account.value } });
      const verifyError = el('p', { class: 'err', hidden: true });
      dialog.replaceChildren(el('div', { class: 'stack' },
        el('h2', { text: proof.handle }), el('p', { class: 'note', text: t(kind === 'domain' ? 'proofDomain' : 'proofHelp') }), el('div', { class: 'code', text: proof.code }), verifyError,
        el('button', { class: 'primary', type: 'button', text: t('check'), onclick: async () => {
          verifyError.hidden = true;
          try { await api('/api/v1/auth/proof/verify', { method: 'POST', body: { proof_id: proof.proof_id } }); location.reload(); }
          catch (failure) { verifyError.textContent = failure.message; verifyError.hidden = false; }
        } }),
        el('button', { type: 'button', text: t('close'), onclick: () => dialog.close() })));
    } catch (failure) { fail(failure); }
  } }), el('button', { type: 'button', text: t('cancel'), onclick: () => openLogin() }));
  dialog.replaceChildren(body);
}

function ownerForm() {
  const password = el('input', { type: 'password', autocomplete: 'current-password' });
  const code = el('input', { inputMode: 'text', autocomplete: 'one-time-code', spellcheck: false });
  const codeField = el('label', { class: 'field', hidden: true }, t('authCode'), code);
  const error = el('p', { class: 'err', hidden: true });
  dialog.replaceChildren(el('form', { class: 'stack', onsubmit: async (event) => {
    event.preventDefault();
    error.hidden = true;
    try {
      await api('/api/v1/login', { method: 'POST', body: { password: password.value, code: code.value } });
      location.reload();
    } catch (failure) {
      if (failure.data?.need_code) { codeField.hidden = false; code.value = ''; code.focus(); }
      error.textContent = failure.message;
      error.hidden = false;
    }
  } }, el('h2', { text: t('ownerLogin') }), el('label', { class: 'field' }, t('password'), password), codeField, error,
  el('button', { class: 'primary', type: 'submit', text: t('signIn') }), el('button', { type: 'button', text: t('cancel'), onclick: () => openLogin() })));
}

/** The sign-in choices: platforms, profiles and the owner's password. */
export function openLogin() {
  const links = providers.map((provider) => el('a', { class: 'login-option', href: `/auth/start/${provider.id}` }, logo(provider.id), el('span', { text: provider.title })));
  const profiles = ['fediverse', 'peertube', 'bluesky', 'forgejo', 'gitea', 'domain'].map((kind) => el('button', { class: 'login-option', type: 'button', onclick: () => proofForm(kind) }, logo(kind), el('span', { text: t(kind) })));
  dialog.replaceChildren(el('div', { class: 'stack' }, el('h2', { text: t('chooseLogin') }),
    links.length ? el('div', { class: 'providers' }, ...links) : null,
    el('p', { class: 'note', text: t('profileLogin') }), el('div', { class: 'providers' }, ...profiles),
    el('a', { class: 'note', href: '/privacy', target: '_blank', text: t('privacyLink') }),
    ownerLoginHere ? el('button', { type: 'button', class: 'ghost', text: t('ownerLogin'), onclick: ownerForm }) : null,
    el('button', { type: 'button', text: t('close'), onclick: () => dialog.close() })));
  if (!dialog.open) dialog.showModal();
}

/** The signed-in person's name, linked accounts and links to the studio and settings. */
/**
 * «Заблоковані мною» (В-772): the people this viewer blocked in this browser, each with a button
 * that unblocks them; the chat on the page shows their messages again at once.
 */
function blockedSection({ CHANGED_EVENT, blockedPeople, unblockPerson }) {
  const people = blockedPeople();
  if (!people.length) return null;
  const section = el('div', { class: 'stack' }, el('h2', { text: t('blockedByMe') }), el('p', { class: 'note', text: t('blockedByMeHint') }));
  for (const person of people) {
    const row = el('div', { class: 'list-row' }, el('span', { class: 'grow', text: person.name || '—' }));
    row.append(el('button', { type: 'button', text: t('unblock'), onclick: () => {
      unblockPerson(person.key);
      window.dispatchEvent(new Event(CHANGED_EVENT));
      row.remove();
    } }));
    section.append(row);
  }
  return section;
}

/**
 * A Twitch or YouTube chat account tied to this profile with a code typed in that chat (stage
 * 5є): which chats are tied, with «Unlink», and the button that shows a fresh code.
 */
async function chatLinkSection(fail) {
  const { linked = [] } = await api('/api/v1/me/chat-link').catch(() => ({}));
  const names = { twitch: 'Twitch', youtube: 'YouTube' };
  const shown = el('p', { class: 'note', role: 'status', hidden: true });
  const rows = linked.map((item) => el('div', { class: 'list-row' },
    el('span', { class: 'grow', text: t('chatLinked').replace('{platform}', names[item.platform] || item.platform).replace('{count}', String(item.accounts)) }),
    el('button', { class: 'danger', type: 'button', text: t('unlink'), onclick: async () => {
      try { await api('/api/v1/me/chat-link', { method: 'DELETE', body: { platform: item.platform } }); location.reload(); } catch (failure) { fail(failure); }
    } })));
  const ask = el('button', { type: 'button', text: t('chatLinkButton'), onclick: async () => {
    try {
      const { command, minutes } = await api('/api/v1/me/chat-link', { method: 'POST' });
      shown.textContent = t('chatLinkCode').replace('{command}', command).replace('{minutes}', String(minutes));
      shown.hidden = false;
    } catch (failure) { fail(failure); }
  } });
  return el('section', { class: 'stack-tight link-chat-account' },
    el('h3', { text: t('chatLinkTitle') }), el('p', { class: 'note', text: t('chatLinkHint') }), ...rows, el('div', { class: 'row' }, ask), shown);
}

/**
 * Other browsers where this person is signed in, and the button that signs them all out: for a lost
 * phone or someone else's computer. The site keeps no device names or addresses, only the time.
 */
async function otherSignIns() {
  const { sessions } = await api('/api/v1/me/sessions').catch(() => ({}));
  if (!sessions) return null;
  const others = sessions.filter((session) => !session.current);
  const said = el('p', { class: 'note', id: 'other-sign-ins', role: 'status', text: others.length
    ? t('otherSignIns').replace('{count}', String(others.length)).replace('{time}', formatTime(others[0].created_at))
    : t('onlyThisBrowser') });
  if (!others.length) return said;
  const button = el('button', { type: 'button', id: 'end-other-sign-ins', text: t('endOtherSignIns'), onclick: async () => {
    button.disabled = true;
    try {
      await api('/api/v1/me/sessions', { method: 'DELETE' });
      said.textContent = t('otherSignInsEnded');
      button.remove();
    } catch (failure) {
      said.textContent = failure.message;
      button.disabled = false;
    }
  } });
  return el('div', { class: 'stack-tight' }, said, el('div', { class: 'row' }, button));
}

/** «Видалити обліковий запис»: folded, with what disappears and the person's name typed to confirm. */
function deletionPart(viewer) {
  const typed = el('input', { autocomplete: 'off', spellcheck: false });
  const error = el('p', { class: 'err', role: 'alert', hidden: true });
  const button = el('button', { type: 'button', class: 'danger', text: t('deleteAccountButton'), disabled: true, onclick: async () => {
    if (!confirm(t('deleteAccountConfirm'))) return;
    button.disabled = true;
    try {
      await api('/api/v1/me/account', { method: 'DELETE', body: { name: typed.value } });
      location.assign('/');
    } catch (failure) {
      error.textContent = failure.message;
      error.hidden = false;
      button.disabled = false;
    }
  } });
  typed.addEventListener('input', () => { button.disabled = typed.value.trim() !== viewer.display_name.trim(); });
  return el('details', {}, el('summary', { text: t('deleteAccount') }), el('div', { class: 'stack-tight' },
    el('p', { class: 'note', text: t('deleteAccountNote') }),
    el('label', { class: 'field' }, t('deleteAccountName').replace('{name}', viewer.display_name), typed), error, button));
}

export async function accountForm(viewer) {
  const name = el('input', { value: viewer.display_name, maxLength: 32 });
  const error = el('p', { class: 'err', hidden: true });
  const nameError = el('p', { class: 'err', hidden: true, role: 'status' });
  // A taken name comes with free numbered variants (В-702), right under the field: one press
  // puts one in it.
  const fail = (failure) => {
    const free = failure.data?.suggestions;
    if (!free) { error.textContent = failure.message; error.hidden = false; return; }
    const offers = free.map((variant) => el('button', { type: 'button', class: 'name-offer', text: variant, onclick: () => { name.value = variant; name.focus(); } }));
    nameError.replaceChildren(t('nameTaken'), ' ', ...(offers.length ? [t('nameTakenFree'), ' ', ...offers, ' '] : []), t('nameTakenHint'));
    nameError.hidden = false;
  };
  const act = (action) => async () => { try { await action(); location.reload(); } catch (failure) { fail(failure); } };
  const { accounts } = await api('/api/v1/me/accounts');
  const rows = accounts.map((account) => el('div', { class: 'list-row' }, el('span', { class: 'grow', text: `${account.provider}: ${account.handle}` }),
    account.has_avatar ? el('button', { type: 'button', text: t('useAvatar'), onclick: act(() => api('/api/v1/me/avatar', { method: 'POST', body: { provider: account.provider, subject: account.subject } })) }) : null,
    el('button', { class: 'danger', type: 'button', text: t('unlink'), onclick: act(() => api('/api/v1/me/accounts', { method: 'DELETE', body: { provider: account.provider, subject: account.subject } })) })));
  const chatLink = await chatLinkSection(fail);
  const look = await import('./profile-card.js').then((module) => module.lookSection(viewer)).catch(() => null);
  // Staying out of the public ratings (В-538) is the person's own choice.
  const { hidden: outOfRatings } = await api('/api/v1/me/ratings').catch(() => ({ hidden: false }));
  const ratingsBox = el('input', { type: 'checkbox', checked: outOfRatings, onchange: () => api('/api/v1/me/ratings', { method: 'PUT', body: { hidden: ratingsBox.checked } }).catch(fail) });
  const ratingsChoice = el('label', { class: 'check' }, ratingsBox, el('span', { text: t('hideFromRatings') }));
  const blocked = await import('./blocked-people.js').then((module) => blockedSection(module)).catch(() => null);
  const signIns = await otherSignIns();
  const links = [];
  if (viewer.permissions.includes('delete_messages')) links.push(el('a', { href: '/studio', text: t('studio') }));
  if (viewer.roles.includes('owner') || panelsFor(viewer.permissions).length) links.push(el('a', { href: '/admin', text: t('settings') }));
  dialog.replaceChildren(el('form', { class: 'stack', onsubmit: (event) => { event.preventDefault(); act(() => api('/api/v1/me/name', { method: 'POST', body: { name: name.value } }))(); } },
    el('h2', { text: t('myAccount') }), links.length ? el('div', { class: 'row' }, ...links) : null,
    el('label', { class: 'field' }, t('newName'), name), nameError, el('button', { class: 'primary', type: 'submit', text: t('save') }),
    look, ratingsChoice, blocked,
    el('h2', { text: t('linked') }), ...rows, chatLink, error,
    el('div', { class: 'row' }, el('button', { type: 'button', text: t('addAccount'), onclick: openLogin }), viewer.avatar ? el('button', { type: 'button', text: t('noAvatar'), onclick: act(() => api('/api/v1/me/avatar', { method: 'POST', body: null })) }) : null),
    // Everything the site keeps about the person, as one file they can read or take elsewhere.
    el('p', { class: 'note' }, el('a', { href: '/api/v1/me/data', download: 'syrnykcast-my-data.json', text: t('myDataDownload') }), ` ${t('myDataNote')}`),
    viewer.roles.includes('owner') ? null : deletionPart(viewer),
    signIns,
    el('button', { type: 'button', text: t('signOut'), onclick: act(() => api('/api/v1/logout', { method: 'POST' })) }),
    el('button', { type: 'button', text: t('close'), onclick: () => dialog.close() })));
  if (!dialog.open) dialog.showModal();
}
