// «Мої пакунки»: a subscriber's own packs of stickers and emoji, the packs they added from others,
// and the packs other subscribers share. The site compresses every
// picture the same careful way as the channel's own set. Loaded from the sticker menu.
import { api, el, icon } from './common.js';
import { t } from './i18n.js';
import { shownMarks } from './set-marks.js';

// On a free site everybody may have packs, so the texts say «viewers», not «subscribers» (В-588).
let freeSite = false;

function dialogFor() {
  let dialog = document.getElementById('packs-dialog');
  if (!dialog) {
    dialog = el('dialog', { id: 'packs-dialog', class: 'wide', 'aria-label': t('packsTitle') });
    document.body.append(dialog);
  }
  return dialog;
}

const megabytes = (bytes) => (bytes / (1024 * 1024)).toLocaleString(document.documentElement.lang, { maximumFractionDigits: 1 });

/** A picture name from a file name: letters, digits and `_`, 2–32 of them, not taken in the pack. */
function nameFor(file, taken) {
  const base = file.name.replace(/\.[^.]*$/, '').normalize('NFC').replace(/[^\p{L}\p{N}_]+/gu, '_').replace(/^_+|_+$/g, '').slice(0, 28) || 'kartynka';
  const start = base.length < 2 ? `${base}_1` : base;
  let name = start;
  for (let number = 2; taken.has(name); number += 1) name = `${start}_${number}`;
  taken.add(name);
  return name;
}

async function upload(packId, name, file) {
  const response = await fetch(`/api/v1/me/packs/${encodeURIComponent(packId)}/items/${encodeURIComponent(name)}?mode=auto`,
    { method: 'POST', body: file, credentials: 'same-origin', headers: { 'Content-Type': 'application/octet-stream' } });
  const data = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(data.error || t('packUploadFailed'));
  return data;
}

function itemTile(pack, item, reload, status) {
  const remove = el('button', { type: 'button', class: 'icon-button', title: t('packRemoveItem'), 'aria-label': `${t('packRemoveItem')}: ${item.name}`, onclick: async () => {
    try { await api(`/api/v1/me/packs/${encodeURIComponent(pack.id)}/items/${encodeURIComponent(item.name)}`, { method: 'DELETE' }); await reload(); } catch (error) { status.textContent = error.message; }
  } }, icon('delete-outline'));
  return el('li', { class: `pack-item${item.state === 'ready' ? '' : ' is-waiting'}` },
    el('img', { src: `/avatars/${item.hash}`, alt: '', loading: 'lazy', width: pack.kind === 'emoji' ? 40 : 72, height: pack.kind === 'emoji' ? 40 : 72 }),
    el('span', { class: 'pack-item-name', text: pack.kind === 'emoji' ? `:${item.name}:` : item.name }),
    item.state === 'ready' ? null : el('small', { class: 'pack-waiting', text: t('packWaiting') }),
    remove);
}

/**
 * «Копіювати посилання» for a shared pack (В-463): the site's own link, which shows the pack's card
 * with «Додати собі» in chat and opens the pack on the site.
 */
function copyLink(pack, status) {
  return el('button', { type: 'button', text: t('packCopyLink'), onclick: async () => {
    const link = `${location.origin}/?pack=${encodeURIComponent(pack.id)}`;
    try { await navigator.clipboard.writeText(link); status.textContent = t('packLinkCopied'); } catch { status.textContent = link; }
  } });
}

/** One of the person's own packs: its pictures, sharing, adding and removing. */
function ownPack(pack, reload) {
  const status = el('p', { class: 'note', role: 'status' });
  const share = el('input', { type: 'checkbox', checked: pack.shared });
  // The author's marks on the whole pack (В-768, В-769) are sent with every change, so a change of
  // sharing keeps them.
  const free = el('input', { type: 'checkbox', checked: Boolean(pack.marks?.free_download) });
  const aiMade = el('input', { type: 'checkbox', checked: Boolean(pack.marks?.ai_made) });
  const save = async (box, done) => {
    try {
      await api(`/api/v1/me/packs/${encodeURIComponent(pack.id)}`, { method: 'PUT', body: { name: pack.name, shared: share.checked, marks: { free_download: free.checked, ai_made: aiMade.checked } } });
      status.textContent = done();
    } catch (error) { box.checked = !box.checked; status.textContent = error.message; }
  };
  share.addEventListener('change', () => save(share, () => (share.checked ? t(freeSite ? 'packSharedFree' : 'packShared') : t('packUnshared'))));
  free.addEventListener('change', () => save(free, () => (free.checked ? t('packFreeOn') : t('packFreeOff'))));
  aiMade.addEventListener('change', () => save(aiMade, () => t('saved')));
  const files = el('input', { type: 'file', multiple: true, accept: 'image/png,image/jpeg,image/gif,image/webp' });
  files.addEventListener('change', async () => {
    const chosen = [...files.files];
    files.value = '';
    const taken = new Set(pack.items.map((item) => item.name));
    let added = 0;
    let waiting = 0;
    for (const [index, file] of chosen.entries()) {
      status.textContent = t('packUploading').replace('{n}', String(index + 1)).replace('{total}', String(chosen.length));
      try {
        const result = await upload(pack.id, nameFor(file, taken), file);
        added += 1;
        if (!result.shown) waiting += 1;
      } catch (error) {
        status.textContent = `${file.name}: ${error.message}`;
        await reload();
        return;
      }
    }
    await reload();
    const done = dialogFor().querySelector(`[data-pack="${pack.id}"] [role="status"]`);
    if (done) done.textContent = `${t('packUploaded').replace('{n}', String(added))}${waiting ? ` ${t('packUploadWaits')}` : ''}`;
  });
  const remove = el('button', { type: 'button', class: 'danger', text: t('packDelete'), onclick: async () => {
    if (!confirm(t('packDeleteConfirm').replace('{name}', pack.name))) return;
    try { await api(`/api/v1/me/packs/${encodeURIComponent(pack.id)}`, { method: 'DELETE' }); await reload(); } catch (error) { status.textContent = error.message; }
  } });
  return el('section', { class: 'pack-card', 'data-pack': pack.id },
    el('header', { class: 'pack-head' }, el('h3', { text: pack.name }),
      el('span', { class: 'pill', text: pack.kind === 'emoji' ? t('packKindEmoji') : t('packKindStickers') }),
      pack.adds ? el('span', { class: 'note', text: t('packAdds').replace('{n}', String(pack.adds)) }) : null),
    pack.items.length
      ? el('ul', { class: `pack-items pack-${pack.kind}` }, ...pack.items.map((item) => itemTile(pack, item, reload, status)))
      : el('p', { class: 'note', text: t('packEmpty') }),
    pack.kind === 'emoji' ? el('p', { class: 'note', text: t('packEmojiHint') }) : null,
    el('div', { class: 'row' }, el('label', { class: 'button-like' }, t('packAdd'), files),
      el('label', { class: 'check' }, share, el('span', { text: t(freeSite ? 'packShareFree' : 'packShare') })),
      pack.shared ? copyLink(pack, status) : null, remove),
    el('div', { class: 'row' }, el('label', { class: 'check' }, free, el('span', { text: t('markFreeDownload') })),
      el('label', { class: 'check' }, aiMade, el('span', { text: t('markAiMade') }))),
    status);
}

/** A pack of someone else: in the person's menu already, or offered from the shared list. */
function otherPack(pack, inMenu, reload, status) {
  const action = inMenu
    ? el('button', { type: 'button', text: t('packRemoveFromMine'), onclick: async () => {
      try { await api(`/api/v1/me/library/${encodeURIComponent(pack.id)}`, { method: 'DELETE' }); await reload(); } catch (error) { status.textContent = error.message; }
    } })
    : el('button', { type: 'button', class: 'primary', text: t('packAddToMine'), onclick: async () => {
      try { await api(`/api/v1/me/library/${encodeURIComponent(pack.id)}`, { method: 'POST' }); await reload(); } catch (error) { status.textContent = error.message; }
    } });
  return el('li', { class: 'pack-row' },
    el('div', { class: 'pack-preview' }, ...pack.items.slice(0, 4).map((item) => el('img', { src: `/avatars/${item.hash}`, alt: '', loading: 'lazy', width: 40, height: 40 }))),
    el('div', { class: 'stack-tight grow' }, el('strong', { text: pack.name }),
      el('span', { class: 'note', text: [pack.kind === 'emoji' ? t('packKindEmoji') : t('packKindStickers'), t('packBy').replace('{author}', pack.author), pack.marks?.ai_made ? t('markAiMade') : null].filter(Boolean).join(' · ') })),
    // The pictures as an archive for one's own use elsewhere: only those the author let go (В-768).
    pack.items.some((item) => shownMarks(item.marks, pack.marks).free_download)
      ? el('a', { class: 'button', href: `/api/v1/packs/${encodeURIComponent(pack.id)}/archive`, download: '', text: t('packDownload') }) : null,
    action);
}

/** Opens the window. */
export async function openPacks() {
  const dialog = dialogFor();
  const draw = async () => {
    const [data, shared, saved, offer] = await Promise.all([api('/api/v1/me/packs'), api('/api/v1/packs').catch(() => []), api('/api/v1/me/saved').catch(() => []), api('/api/v1/subscriptions').catch(() => ({}))]);
    freeSite = Boolean(offer.free_site);
    const close = el('button', { type: 'button', text: t('close'), onclick: () => dialog.close() });
    const head = el('div', { class: 'row' }, el('h2', { class: 'grow', text: t('packsTitle') }), close);
    if (!data.allowed) {
      dialog.replaceChildren(el('div', { class: 'stack' }, head, el('p', { class: 'note', text: data.reason || '' })));
      return;
    }
    const { usage, limits } = data;
    const status = el('p', { class: 'note', role: 'status' });
    const name = el('input', { maxLength: 40, placeholder: t('packNamePlaceholder'), 'aria-label': t('packName') });
    const kind = el('select', { 'aria-label': t('packKind') }, el('option', { value: 'stickers', text: t('packKindStickers') }), el('option', { value: 'emoji', text: t('packKindEmoji') }));
    const create = el('button', { class: 'primary', type: 'button', text: t('packCreate'), onclick: async () => {
      try { await api('/api/v1/me/packs', { method: 'POST', body: { name: name.value, kind: kind.value } }); await draw(); } catch (error) { status.textContent = error.message; }
    } });
    const addedIds = new Set(data.added.map((pack) => pack.id));
    const ownIds = new Set(data.own.map((pack) => pack.id));
    const others = shared.filter((pack) => !ownIds.has(pack.id) && !addedIds.has(pack.id));
    dialog.replaceChildren(el('div', { class: 'stack' }, head,
      el('p', { class: 'note', text: t('packsHowTo') }),
      el('p', { class: 'pack-usage', text: t('packsUsage').replace('{stickers}', String(usage.stickers)).replace('{maxStickers}', String(limits.stickers))
        .replace('{emoji}', String(usage.emoji)).replace('{maxEmoji}', String(limits.emoji)).replace('{used}', megabytes(usage.bytes)).replace('{max}', megabytes(limits.bytes)) }),
      ...data.own.map((pack) => ownPack(pack, draw)),
      data.own.length < limits.packs ? el('section', { class: 'pack-card' }, el('h3', { text: t('packNew') }), el('div', { class: 'row' }, name, kind, create)) : null,
      status,
      el('h3', { text: t('savedTitle').replace('{n}', String(saved.length)).replace('{max}', String(limits.saved)) }),
      saved.length
        ? el('ul', { class: 'pack-items pack-stickers' }, ...saved.map((item) => el('li', { class: 'pack-item' },
          el('img', { src: `/avatars/${item.hash}`, alt: '', loading: 'lazy', width: 72, height: 72 }),
          el('span', { class: 'pack-item-name', text: item.name }),
          el('button', { type: 'button', class: 'icon-button', title: t('packRemoveItem'), 'aria-label': `${t('packRemoveItem')}: ${item.name}`, onclick: async () => {
            try { await api(`/api/v1/me/saved/${encodeURIComponent(item.hash)}`, { method: 'DELETE' }); await draw(); } catch (error) { status.textContent = error.message; }
          } }, icon('delete-outline')))))
        : el('p', { class: 'note', text: t('savedHowTo') }),
      el('h3', { text: t('packsAdded') }),
      data.added.length ? el('ul', { class: 'pack-list' }, ...data.added.map((pack) => otherPack(pack, true, draw, status))) : el('p', { class: 'note', text: t('packsNone') }),
      el('h3', { text: t(freeSite ? 'packsCommunityFree' : 'packsCommunity') }),
      others.length ? el('ul', { class: 'pack-list' }, ...others.map((pack) => otherPack(pack, false, draw, status))) : el('p', { class: 'note', text: t('packsNone') })));
  };
  await draw();
  if (!dialog.open) dialog.showModal();
}

/** A pack someone shared a link to (`/?pack=<id>`, В-463): its pictures and «Додати собі». */
export async function openSharedPack(id) {
  const pack = await api(`/api/v1/packs/${encodeURIComponent(id)}`);
  const dialog = el('dialog', { 'aria-label': pack.name });
  const status = el('p', { class: 'note', role: 'status' });
  const add = el('button', { type: 'button', class: 'primary', text: t('packAddToMine') });
  add.addEventListener('click', async () => {
    add.disabled = true;
    try {
      await api(`/api/v1/me/library/${encodeURIComponent(pack.id)}`, { method: 'POST' });
      status.textContent = t('packAddedFromLink');
    } catch (error) {
      add.disabled = false;
      status.textContent = error.message;
    }
  });
  const close = el('button', { type: 'button', text: t('close'), onclick: () => dialog.close() });
  dialog.addEventListener('close', () => dialog.remove());
  dialog.append(el('div', { class: 'stack' },
    el('h2', { text: pack.name }),
    el('span', { class: 'note', text: `${pack.kind === 'emoji' ? t('packKindEmoji') : t('packKindStickers')} · ${t('packBy').replace('{author}', pack.author)}` }),
    el('ul', { class: `pack-items pack-${pack.kind}` }, ...pack.items.map((item) => el('li', { class: 'pack-item' },
      el('img', { src: `/avatars/${item.hash}`, alt: '', loading: 'lazy', width: pack.kind === 'emoji' ? 40 : 72, height: pack.kind === 'emoji' ? 40 : 72 }),
      el('span', { class: 'pack-item-name', text: pack.kind === 'emoji' ? `:${item.name}:` : item.name })))),
    status,
    el('div', { class: 'row' }, add, close)));
  document.body.append(dialog);
  dialog.showModal();
}
