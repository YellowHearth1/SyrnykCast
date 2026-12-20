// Domains a person trusts (В-735). Every outside link leads to the big warning page /go, which has
// the box «Довіряти … і відкривати його посилання одразу»; for a trusted domain the page forwards
// at once, so the person sees no warning. The list lives in this browser only and is sent nowhere; the «Вигляд» window
// shows it and removes entries. Suspicious and blocked links never reach this list: the server
// marks them, and the page never makes them clickable.

const KEY = 'syrnyk-trusted-domains';
/** More domains than anyone trusts by hand; it keeps the stored list small. */
const MAX_DOMAINS = 500;

/** A host as the server writes it: lowercase, no scheme, path, name, password or port. */
function valid(host) {
  return typeof host === 'string' && host.length >= 3 && host.length <= 253 && host.includes('.')
    && !/[\s/\\?#@:%]/u.test(host) && host === host.toLowerCase();
}

function read() {
  try {
    const list = JSON.parse(localStorage.getItem(KEY) || '[]');
    return Array.isArray(list) ? list.filter(valid) : [];
  } catch {
    return [];
  }
}

function write(list) {
  try {
    localStorage.setItem(KEY, JSON.stringify(list));
    return true;
  } catch {
    return false;
  }
}

/** Whether this browser lets the page remember anything (private windows may not). */
export function canRemember() {
  try {
    localStorage.setItem(`${KEY}-probe`, '1');
    localStorage.removeItem(`${KEY}-probe`);
    return true;
  } catch {
    return false;
  }
}

/** Every trusted domain, in alphabetical order. */
export function trustedDomains() {
  return [...new Set(read())].sort();
}

/** Whether links to exactly this host open at once. Subdomains are trusted one by one. */
export function isTrusted(host) {
  return valid(host) && read().includes(host);
}

/** Remembers a host; returns whether it was stored. */
export function trustDomain(host) {
  if (!valid(host)) return false;
  const list = read().filter((item) => item !== host);
  if (list.length >= MAX_DOMAINS) list.splice(0, list.length - MAX_DOMAINS + 1);
  return write([...list, host]);
}

/** Forgets a host. */
export function forgetDomain(host) {
  write(read().filter((item) => item !== host));
}

/**
 * The host of an address the way the server reads it (`host_of` in syrnyk-core): the name in
 * front of the path, without a name and password or the port, lowercase.
 */
export function hostOf(address) {
  const after = String(address).split('://')[1] ?? '';
  const authority = after.split(/[/?#\\]/)[0];
  const host = authority.slice(authority.lastIndexOf('@') + 1);
  const name = host.startsWith('[') ? host.slice(0, host.indexOf(']') + 1) : host.split(':')[0];
  return name.replace(/\.+$/, '').toLowerCase();
}

/**
 * Where a link from the channel's own texts (description, panels, social links, rules) should
 * point: the address itself for this site, the warning page otherwise. The warning page forwards
 * trusted domains at once and the server the owner's «Дозволені» domains; a trusted link also goes
 * through it so that the app can open the address in the system browser on every system.
 */
export function outsideHref(address) {
  try {
    if (new URL(address).origin === location.origin) return address;
  } catch {
    return address;
  }
  return `/go?u=${encodeURIComponent(address)}`;
}
