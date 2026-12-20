// The sticker and media menu of the chat (requirements В-182, В-435, В-450 and В-460): big pictures from the
// channel's own set and, for subscribers, from their own packs and the packs they added.
// A sticker costs a little of the channel's currency unless the streamer made them
// free or the viewer's subscription tier includes them; the menu says which before a press.
// The streamer may keep the channel's set for subscribers (В-745) until a fundraising goal opens
// it to everybody (В-746): the menu then shows the set greyed out with the goal's progress.
// Order: «Обране», then up to eight stickers the signed-in person sends most (В-638), then the
// channel's set and the packs. Loaded on the first press of the sticker button.
import { api, el, icon, loadSafeSites } from './common.js';
import { t, money } from './i18n.js';
import { goalBlock } from './fund-goal.js';
import { frequent, refreshFrequent } from './frequent.js';
import { guardPicture, markedTitle, shownMarks } from './set-marks.js';

let open = null;

/** Opens the menu above the chat's message box, or closes it when it is open. */
export function toggleStickerMenu(chat) {
  if (open) { open.close(); return; }
  open = buildMenu(chat);
}

/** The line under the title: what one sticker costs this viewer. */
function priceLine(offer) {
  if (offer.locked) return t('stickersForSubscribers');
  if (offer.goal?.reached) return t('stickersFreeByGoal');
  if (offer.cost === 0) return offer.price === 0 ? t('stickersFree') : t('stickersIncluded');
  return t('stickerPrice').replace('{cost}', money(offer.cost, offer.currency));
}

/** `marks` are the set's (В-768, В-769); the sticker's own add to them. */
function stickerButton(sticker, onPick, locked, marks) {
  const shown = shownMarks(sticker.marks, marks);
  const button = el('button', { type: 'button', title: markedTitle(sticker.name, shown), 'aria-label': sticker.name, disabled: locked },
    guardPicture(el('img', { src: `/avatars/${sticker.hash}`, alt: '', loading: 'lazy', decoding: 'async', width: 72, height: 72 }), shown));
  button.addEventListener('click', () => onPick(sticker, button));
  return button;
}

/**
 * One titled group of stickers; `pack` is the subscriber pack they come from, if any, and `marks`
 * the author's marks on the whole set.
 */
function section(title, stickers, pack, send, locked = false, marks = null) {
  return el('section', { class: locked ? 'sticker-section locked' : 'sticker-section' }, el('h4', { text: title }),
    el('div', { class: 'sticker-grid' }, ...stickers.map((sticker) => stickerButton(sticker, (item, button) => send(item, pack, button), locked, marks))));
}

/**
 * The stickers the person sends most, as the server names them: `c:name` of the channel,
 * `p:pack:name` of a pack, `s:hash` saved. Each comes with where it is sent from.
 */
function usedMost(offer, keys) {
  const byKey = new Map();
  if (!offer.locked) for (const sticker of offer.stickers) byKey.set(`c:${sticker.name}`, [sticker, null]);
  for (const pack of offer.packs || []) for (const sticker of pack.items) byKey.set(`p:${pack.id}:${sticker.name}`, [sticker, pack.id]);
  const saved = new Set((offer.saved || []).map((sticker) => sticker.hash));
  // «Обране» is already on top, so its stickers (`s:` keys among them) are not shown twice.
  return (keys || []).map((key) => byKey.get(key)).filter((found) => found && !saved.has(found[0].hash));
}

function buildMenu(chat) {
  const composer = chat.form.closest('.composer');
  const note = el('small', { class: 'sticker-price', text: t('stickersLoading') });
  const body = el('div', { class: 'sticker-body' });
  const foot = el('div', { class: 'sticker-foot' });
  const tabs = el('div', { class: 'rewards-tabs sticker-tabs', role: 'tablist' });
  const menu = el('div', { class: 'emote-menu sticker-menu', role: 'dialog', 'aria-label': t('stickersAndMedia') },
    el('div', { class: 'emote-menu-head' }, el('div', {}, el('b', { text: t('stickersAndMedia') }), note),
      el('button', { type: 'button', class: 'icon-button', title: t('closeMenu'), 'aria-label': t('closeMenu'), onclick: () => close() }, icon('close'))),
    tabs, body, foot);
  let tab = 'stickers';
  let offer = null;
  const drawTabs = () => {
    const button = (id, label) => el('button', { type: 'button', role: 'tab', class: 'rewards-tab', 'aria-selected': String(tab === id), text: label,
      onclick: () => { tab = id; drawTabs(); show(); } });
    tabs.replaceChildren(button('stickers', t('stickers')), button('media', t('media')));
  };
  const show = () => (tab === 'media' ? showMedia() : showStickers());

  /** «Медіа»: links the viewer keeps, sent with one press; free, nothing is uploaded. */
  async function showMedia() {
    note.textContent = t('mediaHint').replace('{sites}', '…');
    loadSafeSites().then(({ names }) => { note.textContent = t('mediaHint').replace('{sites}', names || '—'); });
    foot.replaceChildren();
    const link = el('input', { type: 'url', placeholder: t('mediaPlaceholder'), 'aria-label': t('mediaPlaceholder') });
    const status = el('p', { class: 'note', role: 'status' });
    const grid = el('div', { class: 'media-grid' });
    const save = el('button', { type: 'submit', text: t('mediaSave') });
    const form = el('form', { class: 'media-form' }, link, save);
    form.addEventListener('submit', async (event) => {
      event.preventDefault();
      save.disabled = true;
      try {
        await api('/api/v1/me/media', { method: 'POST', body: { url: link.value } });
        link.value = '';
        status.textContent = t('mediaSaved');
        // The preview is read in the background and usually arrives within a couple of seconds.
        setTimeout(() => { if (tab === 'media' && menu.isConnected) load(); }, 2000);
        await load();
      } catch (error) { status.textContent = error.message; }
      save.disabled = false;
    });
    const load = async () => {
      const data = await api('/api/v1/me/media').catch((error) => { status.textContent = error.message; return null; });
      if (!data) return;
      grid.replaceChildren(...(data.media.length ? data.media.map((item) => {
        const preview = item.preview;
        const look = preview?.image
          ? el('img', { src: `/avatars/${preview.image}`, alt: '', loading: 'lazy', decoding: 'async' })
          : el('span', { class: 'media-text', text: preview?.title || item.url.replace(/^https?:\/\//, '') });
        const send = el('button', { type: 'button', class: 'media-send', title: preview?.title || item.url }, look);
        send.addEventListener('click', () => { if (chat.sendText(item.url)) close(); });
        const remove = el('button', { type: 'button', class: 'icon-button media-remove', title: t('packRemoveItem'), 'aria-label': `${t('packRemoveItem')}: ${item.url}`, onclick: async () => {
          try { await api('/api/v1/me/media', { method: 'DELETE', body: { url: item.url } }); await load(); } catch (error) { status.textContent = error.message; }
        } }, icon('close'));
        return el('div', { class: 'media-tile' }, send, remove);
      }) : [el('p', { class: 'note', text: t('mediaEmpty') })]));
    };
    body.replaceChildren(form, status, grid);
    await load();
  }

  // `from` is a subscriber pack id, `{ saved: true }` for a sticker saved from the chat, or null.
  const send = async (sticker, from, button) => {
    button.disabled = true;
    const body = from?.saved ? { name: sticker.name, saved: sticker.hash } : from ? { name: sticker.name, pack: from } : { name: sticker.name };
    try {
      await api('/api/v1/me/stickers', { method: 'POST', body });
      close();
    } catch (error) {
      chat.showError(error.message);
      button.disabled = false;
    }
  };

  function showStickers() {
    if (!offer) return;
    if (!offer.enabled) { note.textContent = t('stickersOff'); body.replaceChildren(el('p', { class: 'note', text: t('stickersOff') })); foot.replaceChildren(); return; }
    note.textContent = priceLine(offer);
    const groups = [];
    // A running goal is shown to everybody who cannot use the set yet; a reached one, to all.
    if (offer.goal && (offer.locked || offer.goal.reached)) groups.push(goalBlock(offer.goal, offer.currency));
    if (offer.saved?.length) groups.push(section(t('stickersSaved'), offer.saved, { saved: true }, send));
    const used = usedMost(offer, often?.sticker);
    if (used.length) {
      groups.push(el('section', { class: 'sticker-section' }, el('h4', { text: t('frequent') }),
        el('div', { class: 'sticker-grid' }, ...used.map(([sticker, from]) => stickerButton(sticker, (item, button) => send(item, from, button))))));
    }
    if (offer.stickers.length) groups.push(section(t('stickersOfChannel'), offer.stickers, null, send, offer.locked, offer.terms?.marks));
    for (const pack of offer.packs || []) {
      if (pack.items.length) groups.push(section(pack.name, pack.items, pack.id, send, false, pack.marks));
    }
    body.replaceChildren(...(groups.length ? groups : [el('p', { class: 'note', text: offer.packs ? t('packsEmptyMenu') : t('stickersEmpty') })]));
    foot.replaceChildren(...(offer.packs ? [el('button', { type: 'button', text: t('packsMine'), onclick: () => {
      close();
      import('./packs-dialog.js').then((module) => module.openPacks()).catch((error) => chat.showError(error.message));
    } })] : []));
  }

  let often = null;
  Promise.all([api('/api/v1/stickers'), frequent(chat)]).then(([loaded, lists]) => {
    offer = loaded;
    often = lists;
    // Without stickers the menu opens on «Медіа», which every signed-in viewer has.
    if (!offer.enabled) tab = 'media';
    drawTabs();
    show();
  }).catch((error) => { note.textContent = error.message; });

  const onOutside = (event) => { if (!menu.contains(event.target) && !chat.stickerToggle.contains(event.target)) close(); };
  const onKey = (event) => { if (event.key === 'Escape') { event.stopPropagation(); close(); chat.input.focus(); } };
  function close() {
    menu.remove();
    document.removeEventListener('pointerdown', onOutside, true);
    document.removeEventListener('keydown', onKey, true);
    chat.stickerToggle.setAttribute('aria-expanded', 'false');
    open = null;
    refreshFrequent(chat);
  }
  composer.append(menu);
  chat.stickerToggle.setAttribute('aria-expanded', 'true');
  document.addEventListener('pointerdown', onOutside, true);
  document.addEventListener('keydown', onKey, true);
  return { close };
}
