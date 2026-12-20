// Links in chat (В-712, В-735, В-736). The server checks every link of a message and says what the
// page may do with it; a link the server said nothing about stays plain text. An ordinary outside
// link opens through the big warning page /go, unless the person trusts its domain on this device
// (trusted-domains.js); a domain the owner allows opens directly; and a suspicious or blocked
// link, including one to a site on the program's list of blocked sites, is never clickable: the
// viewer sees the real domain and, on a tap, why. The texts are in locales/ under keys that start
// with «link» (В-744).
import { el } from './common.js';
import { fill, language, t } from './i18n.js';


/** Concerns the server names by kind, each with its locale key. */
const CONCERNS = {
  mixed_scripts: 'linkMixedScripts', punycode: 'linkPunycode', ip_address: 'linkIpAddress', credentials: 'linkCredentials',
  disguised: 'linkDisguised', shortener: 'linkShortener',
};

/** Texts in the page's language. */
export function linkText() {
  return {
    suspicious: t('linkSuspicious'),
    blocked: t('linkBlocked'),
    why: t('linkWhy'),
    looks_like: (domain) => fill('linkLooksLike', { domain }),
    scheme: (scheme) => fill('linkScheme', { scheme }),
    blocked_domain: t('linkBlockedDomain'),
    listed: (reason) => (reason ? fill('linkListedReason', { reason }) : t('linkListedPlain')),
    queueReason: t('linkQueueReason'),
    allowDomain: (domain) => fill('linkAllowDomain', { domain }),
    blockDomain: (domain) => fill('linkBlockDomain', { domain }),
    domainAdded: t('linkDomainAdded'),
    listsTitle: t('linkListsTitle'),
    listsHint: t('linkListsHint'),
    allowed: t('linkAllowed'),
    blockedList: t('linkBlockedList'),
    save: t('linkSave'),
    builtIn: (known, shorteners) => fill('linkBuiltIn', { known, shorteners }),
    projectTitle: (count) => fill('linkProjectTitle', { count }),
    projectHint: t('linkProjectHint'),
    projectEmpty: t('linkProjectEmpty'),
    projectKey: (key) => fill('linkProjectKey', { key: key.slice(0, 12) }),
    projectDate: (date) => (language === 'en' ? date : date.split('-').reverse().join('.')),
  };
}

/** One concern from the server (`{ kind, domain?, scheme? }`) in plain words. */
export function concernText(concern) {
  const text = linkText();
  if (concern.kind === 'looks_like') return text.looks_like(concern.domain);
  if (concern.kind === 'scheme') return text.scheme(concern.scheme);
  if (concern.kind === 'blocked') return text.blocked_domain;
  if (concern.kind === 'listed') return text.listed(language === 'en' ? concern.reason_en : concern.reason_uk);
  return CONCERNS[concern.kind] ? t(CONCERNS[concern.kind]) : concern.kind;
}

/** A queue code such as `looks_like:reddit.com` in plain words; a bare domain stays as it is. */
export function concernCodeText(code) {
  const [kind, value] = String(code).split(/:(.*)/s);
  if (kind === 'looks_like') return concernText({ kind, domain: value });
  if (kind === 'scheme') return concernText({ kind, scheme: value });
  return (CONCERNS[kind] || kind === 'blocked' || kind === 'listed') ? concernText({ kind }) : code;
}

let styled = false;
function ensureStyles() {
  if (styled || document.querySelector('link[data-link-safety]')) return;
  styled = true;
  document.head.append(el('link', { rel: 'stylesheet', href: '/assets/link-safety.css', 'data-link-safety': '' }));
}

/**
 * The node for one link written in a message. `links` is the message's list from the server;
 * without it (the OBS overlay, old pages) the link stays plain text.
 */
export function linkNode(url, links) {
  const info = links?.find((item) => item.url === url);
  if (!info) return url;
  ensureStyles();
  if (info.verdict === 'allowed') {
    return el('a', { class: 'chat-link', href: url, text: url, target: '_blank', rel: 'noopener noreferrer nofollow ugc' });
  }
  if (info.verdict === 'outside' && info.go) {
    // Every outside link leads through the warning page, which forwards a domain the person trusts
    // at once. The app sees the step away from that page and opens the address in the system
    // browser, also on Android, where a link for a new tab loads in the same window.
    return el('a', { class: 'chat-link', href: info.go, text: url, title: info.host, target: '_blank', rel: 'noopener noreferrer nofollow ugc' });
  }
  const text = linkText();
  const label = info.verdict === 'blocked' ? text.blocked : text.suspicious;
  const why = el('span', { class: 'link-warning-why', hidden: true },
    el('span', { text: text.why }),
    el('span', { class: 'link-warning-address', text: url }),
    ...(info.concerns || []).map((concern) => el('span', { class: 'link-warning-reason', text: concernText(concern) })));
  const button = el('button', { type: 'button', class: 'link-warning', 'aria-expanded': 'false', text: `⚠ ${label}: ${info.host || url.split(':')[0]}` });
  button.addEventListener('click', () => {
    why.hidden = !why.hidden;
    button.setAttribute('aria-expanded', String(!why.hidden));
  });
  return el('span', { class: 'link-warning-wrap' }, button, why);
}
