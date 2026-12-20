// «Приховати набір для мене» (В-772): a viewer hides a sticker pack from their own chat.
//
// The list lives only in this browser: nobody else, the site included, learns which packs a viewer
// hid, and a guest can hide packs too. A hidden pack's stickers show as a short note with a button
// that shows the pack again. Nothing here touches the page itself, so tests run it in Node.

const KEY = 'syrnyk-hidden-packs-v1';
/** Most packs one browser keeps hidden; the oldest one drops out first. */
export const MAX_HIDDEN = 500;

const ids = (list) => (Array.isArray(list) ? list.filter((id) => typeof id === 'string' && id) : []);

/** The packs this browser hides, oldest first. */
export function hiddenPacks(storage = globalThis.localStorage) {
  try { return ids(JSON.parse(storage.getItem(KEY) || '[]')); } catch { return []; }
}

function save(storage, list) {
  try { storage.setItem(KEY, JSON.stringify(list)); } catch { /* storage may be blocked; hiding then lasts for this page only */ }
}

/** Hides a pack; it moves to the end, so the most recently hidden ones are kept longest. */
export function hidePack(id, storage = globalThis.localStorage) {
  const list = [...hiddenPacks(storage).filter((pack) => pack !== id), id].slice(-MAX_HIDDEN);
  save(storage, list);
  return list;
}

/** Shows a pack again. */
export function showPack(id, storage = globalThis.localStorage) {
  const list = hiddenPacks(storage).filter((pack) => pack !== id);
  save(storage, list);
  return list;
}
