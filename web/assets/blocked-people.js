// Blocking a person for oneself (В-772): their messages disappear from this viewer's chat.
//
// Like hidden packs (hidden-packs.js), the list lives only in this browser: the person is not told,
// the site does not learn it, and moderation stays with the moderators. A person signed in on the
// site is blocked by their permanent id, so a new name changes nothing; a Twitch or YouTube author
// without a site account is blocked by that platform's account id. Nothing here touches the page
// itself, so tests run it in Node.

const KEY = 'syrnyk-blocked-people-v1';
/** Tells other parts of the page (the chat, the account window) that the list changed. */
export const CHANGED_EVENT = 'syrnyk-blocked-people-changed';
/** Most people one browser keeps blocked; the oldest one drops out first. */
export const MAX_BLOCKED = 500;
const MAX_NAME = 64;

/** The key a message's author is blocked by: the site person, or else the platform account. */
export function personKey({ person_id: person, platform, author_id: author } = {}) {
  if (person) return `person:${person}`;
  return platform && author ? `${platform}:${author}` : null;
}

const entries = (list) => (Array.isArray(list) ? list.filter((item) => typeof item?.key === 'string' && item.key)
  .map((item) => ({ key: item.key, name: typeof item.name === 'string' ? item.name.slice(0, MAX_NAME) : '' })) : []);

/** The people this browser blocks, oldest first, each with the name they had when blocked. */
export function blockedPeople(storage = globalThis.localStorage) {
  try { return entries(JSON.parse(storage.getItem(KEY) || '[]')); } catch { return []; }
}

function save(storage, list) {
  try { storage.setItem(KEY, JSON.stringify(list)); } catch { /* storage may be blocked; blocking then lasts for this page only */ }
  return list;
}

/** Blocks a person; blocking again only refreshes the remembered name. */
export function blockPerson(key, name, storage = globalThis.localStorage) {
  const list = [...blockedPeople(storage).filter((item) => item.key !== key), { key, name: String(name || '').slice(0, MAX_NAME) }];
  return save(storage, list.slice(-MAX_BLOCKED));
}

/** Unblocks a person. */
export function unblockPerson(key, storage = globalThis.localStorage) {
  return save(storage, blockedPeople(storage).filter((item) => item.key !== key));
}
