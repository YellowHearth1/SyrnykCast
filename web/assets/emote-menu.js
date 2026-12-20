// The emoji menu of the chat: search on top, a rail of sections, favourites and recently used first,
// the streamer's categories after them, and a preview line. Favourites stay in this browser and, for a signed-in viewer, also go to
// the account (favourites-sync.js, В-196). A signed-in person gets the emoji they use most from the
// server (В-638), the same on every device; a guest, the recent ones of this browser.
// Besides the streamer's own emoji the menu always offers the standard Unicode emoji, so a channel
// without uploaded emoji still has them.
import { el, icon } from './common.js';
import { t } from './i18n.js';
import { goalBlock } from './fund-goal.js';
import { EMOJI_GROUPS } from './emoji-data.js';
import { OWN_EMOJI, ownEmojiName, ownEmojiSrc } from './own-emoji.js';
import { countEmote, frequent, refreshFrequent } from './frequent.js';
import { downloadLink, guardPicture, markedTitle } from './set-marks.js';
import { favouritesChanged } from './favourites-sync.js';

const KEY = 'syrnyk-emotes-v1';
const MAX_RECENT = 24;
const MAX_FAVOURITES = 200;

function readSaved() {
  try {
    const stored = JSON.parse(localStorage.getItem(KEY) || 'null');
    const names = (list) => (Array.isArray(list) ? list.filter((name) => typeof name === 'string').slice(0, MAX_FAVOURITES) : []);
    return { favourites: names(stored?.favourites), recent: names(stored?.recent).slice(0, MAX_RECENT) };
  } catch { return { favourites: [], recent: [] }; }
}

function save(saved) {
  try { localStorage.setItem(KEY, JSON.stringify(saved)); } catch { /* remembering is only a convenience */ }
}

let open = null;
/** True while the menu waits for the frequent emoji, so a second press does not open two. */
let opening = false;

/** Favourites and recent lists keep the streamer's emoji by name and standard ones with this prefix. */
const UNICODE_KEY = 'u:';
/** Most standard emoji shown for one search, so a short query does not draw the whole set. */
const MAX_FOUND = 240;
/** Rough height of one row of tiles, used to reserve room for a group drawn only when scrolled to. */
const ROW_PX = 44;
/** Tiles in a row at the menu's usual width. */
const ROW_TILES = 7;
let unicode = null;

/** The picture of a menu item that is not a font character. */
const pictureOf = (item) => (item.own ? ownEmojiSrc(item.own) : `/avatars/${item.hash}`);

/** Standard emoji as menu items, built once when the menu is first opened. */
function unicodeEmoji() {
  if (unicode) return unicode;
  const list = [];
  const byKey = new Map();
  const add = (item) => { list.push(item); byKey.set(item.key, item); };
  for (const [group, entries] of EMOJI_GROUPS) {
    for (const [char, name, english, words] of entries) {
      add({ key: UNICODE_KEY + char, char, name, group, search: `${name} ${english} ${words}`.toLowerCase() });
      // The site's own flags (own-emoji.js) take the places of the two flags left out of the data.
      for (const own of OWN_EMOJI) {
        if (own.after === char) {
          add({ key: UNICODE_KEY + own.id, own, name: ownEmojiName(own), group, search: `${own.uk} ${own.en} ${own.id} ${own.words}`.toLowerCase() });
        }
      }
    }
  }
  unicode = { list, byKey };
  return unicode;
}

/** Opens the menu above the chat's message box, or closes it when it is open. */
export function toggleEmoteMenu(chat) {
  if (open) { open.close(); return; }
  if (opening) return;
  opening = true;
  frequent(chat).then((lists) => {
    opening = false;
    open = buildMenu(chat, lists?.emote ?? null);
  });
}

/** `often`: the keys the signed-in person uses most, or null for a guest. */
function buildMenu(chat, often) {
  const saved = readSaved();
  const composer = chat.form.closest('.composer');
  const byName = chat.emotes;
  const standard = unicodeEmoji();
  const keyOf = (item) => item.key || item.name;
  const find = (key) => (key.startsWith(UNICODE_KEY) ? standard.byKey.get(key) : byName.get(key));
  const search = el('input', { type: 'search', placeholder: t('emoteSearch'), 'aria-label': t('emoteSearch'), autocomplete: 'off', spellcheck: false });
  const sections = el('div', { class: 'emote-sections' });
  const rail = el('nav', { class: 'emote-rail', 'aria-label': t('emotes') });
  const preview = el('div', { class: 'emote-preview-bar' });
  // The channel's emoji kept for subscribers (В-745): shown greyed out, with the goal if any (В-746).
  const locked = Boolean(chat.emotesLocked && chat.emoteList.length);
  const lockNote = locked ? el('div', { class: 'emote-locked', role: 'note' }, el('small', { text: t('emotesForSubscribers') }),
    goalBlock(chat.emoteGoal, chat.emoteGoal?.currency)) : null;
  const menu = el('div', { class: locked ? 'emote-menu has-lock' : 'emote-menu', role: 'dialog', 'aria-label': t('emotes') },
    el('div', { class: 'emote-menu-head' }, search,
      el('button', { type: 'button', class: 'icon-button', title: t('closeMenu'), 'aria-label': t('closeMenu'), onclick: () => close() }, icon('close'))),
    lockNote, el('div', { class: 'emote-menu-body' }, rail, sections), preview);

  const isFavourite = (key) => saved.favourites.includes(key);
  const toggleFavourite = (key) => {
    saved.favourites = isFavourite(key) ? saved.favourites.filter((item) => item !== key) : [key, ...saved.favourites].slice(0, MAX_FAVOURITES);
    save(saved);
    favouritesChanged();
    draw();
    showPreview(find(key));
  };
  const use = (item) => {
    if (item.char) chat.insertText(item.char); else chat.insertEmote(item.own ? item.own.id : item.name);
    const key = keyOf(item);
    saved.recent = [key, ...saved.recent.filter((name) => name !== key)].slice(0, MAX_RECENT);
    save(saved);
    countEmote(chat, key);
  };

  function showPreview(item) {
    if (!item) { preview.replaceChildren(el('small', { text: t('emotes') })); return; }
    const key = keyOf(item);
    const star = el('button', { type: 'button', class: 'icon-button star-button', 'aria-pressed': String(isFavourite(key)),
      title: isFavourite(key) ? t('removeFavourite') : t('addFavourite'), 'aria-label': isFavourite(key) ? t('removeFavourite') : t('addFavourite'),
      onclick: () => toggleFavourite(key) }, icon(isFavourite(key) ? 'star' : 'star-outline'));
    const picture = item.char ? el('span', { class: 'emoji-char emoji-preview-char', text: item.char }) : guardPicture(el('img', { src: pictureOf(item), alt: '' }), item.own ? { free_download: true } : item.marks);
    const label = item.char || item.own ? el('b', { text: item.name }) : el('code', { text: `:${item.name}:` });
    const where = item.char || item.own ? t(`emojiGroup_${item.group}`) : item.category || t('otherEmotes');
    // The author's marks (В-768, В-769): a free picture can be downloaded from here.
    const aiMade = item.marks?.ai_made ? el('small', { class: 'mark-ai', text: t('markAiMade') }) : null;
    const download = item.hash && item.marks?.free_download ? downloadLink(item.hash, item.name) : null;
    preview.replaceChildren(picture, el('div', {}, label, el('small', { text: where }), aiMade), download, star);
  }

  function tile(item) {
    const label = item.char || item.own ? item.name : `:${item.name}:`;
    const kept = locked && !item.char && !item.own;
    const button = el('button', { type: 'button', title: kept ? `${label} — ${t('emotesForSubscribers')}` : markedTitle(label, item.marks), 'aria-label': item.name, disabled: kept,
      onclick: () => use(item), onmouseenter: () => showPreview(item), onfocus: () => showPreview(item) },
    item.char ? el('span', { class: 'emoji-char', text: item.char })
      : el('img', { src: pictureOf(item), alt: '', loading: 'lazy', decoding: 'async', width: 32, height: 32 }));
    // A right click, or a long press on a phone, marks a favourite.
    button.addEventListener('contextmenu', (event) => { event.preventDefault(); toggleFavourite(keyOf(item)); });
    return button;
  }

  // Drawing about two thousand emoji at once takes over a second on a weak computer, so the
  // standard groups get their tiles only when they come near the visible part of the menu.
  const waiting = new Map();
  const observer = 'IntersectionObserver' in window ? new IntersectionObserver((entries) => {
    for (const entry of entries) if (entry.isIntersecting) fill(entry.target);
  }, { root: sections, rootMargin: '400px 0px' }) : null;

  function fill(grid) {
    const items = waiting.get(grid);
    if (!items) return;
    waiting.delete(grid);
    observer?.unobserve(grid);
    grid.style.minHeight = '';
    grid.append(...items.map(tile));
  }

  function section(id, title, emotes, empty, later = false) {
    const node = el('section', { class: 'emote-section', id: `emote-section-${id}` }, el('h4', { text: title }));
    if (!emotes.length) {
      node.append(el('p', { class: 'emote-empty', text: empty }));
    } else if (later && observer) {
      const grid = el('div', { class: 'emote-grid' });
      grid.style.minHeight = `${Math.ceil(emotes.length / ROW_TILES) * ROW_PX}px`;
      waiting.set(grid, emotes);
      observer.observe(grid);
      node.append(grid);
    } else {
      node.append(el('div', { class: 'emote-grid' }, ...emotes.map(tile)));
    }
    return node;
  }

  /**
   * Sections in order: favourites, the most used (or, for a guest, recent), the streamer's
   * categories, their other emoji, standard emoji.
   */
  function groups() {
    const pick = (keys) => keys.map(find).filter(Boolean);
    const list = [
      { id: 'fav', title: t('favourites'), icon: 'star', emotes: pick(saved.favourites), empty: t('noFavourites') },
    ];
    if (often) {
      const used = pick(often).filter((item) => !isFavourite(keyOf(item)));
      if (used.length) list.push({ id: 'frequent', title: t('frequent'), icon: 'history', emotes: used });
    } else {
      const recent = pick(saved.recent);
      if (recent.length) list.push({ id: 'recent', title: t('recent'), icon: 'history', emotes: recent });
    }
    const known = new Set(chat.emoteCategories);
    chat.emoteCategories.forEach((name, index) => {
      const emotes = chat.emoteList.filter((emote) => emote.category === name);
      if (emotes.length) list.push({ id: `c${index}`, title: name, picture: emotes[0], emotes });
    });
    const other = chat.emoteList.filter((emote) => !known.has(emote.category));
    if (other.length) list.push({ id: 'other', title: chat.emoteCategories.length ? t('otherEmotes') : t('emotes'), picture: other[0], emotes: other });
    for (const [group] of EMOJI_GROUPS) {
      const emotes = standard.list.filter((item) => item.group === group);
      if (emotes.length) list.push({ id: `u-${group}`, title: t(`emojiGroup_${group}`), char: emotes[0].char, emotes, later: true });
    }
    return list;
  }

  function draw() {
    observer?.disconnect();
    waiting.clear();
    const query = search.value.trim().toLowerCase();
    if (query) {
      const own = chat.emoteList.filter((emote) => emote.name.toLowerCase().includes(query));
      const found = [...own, ...standard.list.filter((item) => item.search.includes(query)).slice(0, MAX_FOUND)];
      sections.replaceChildren(section('found', t('emoteSearch'), found, t('noEmotes')));
      rail.hidden = true;
      return;
    }
    rail.hidden = false;
    const list = groups();
    sections.replaceChildren(...list.map((group) => section(group.id, group.title, group.emotes, group.empty || t('noEmotes'), group.later)));
    // The first standard group is usually on screen at once, so it does not wait for the observer.
    const first = waiting.keys().next().value;
    if (first) fill(first);
    rail.replaceChildren(...list.map((group) => el('button', { type: 'button', title: group.title, 'aria-label': group.title,
      onclick: () => {
        const target = sections.querySelector(`#emote-section-${group.id}`);
        const grid = target?.querySelector('.emote-grid');
        if (grid) fill(grid);
        target?.scrollIntoView({ block: 'start' });
      } },
    group.picture ? el('img', { src: `/avatars/${group.picture.hash}`, alt: '', loading: 'lazy' })
      : group.char ? el('span', { class: 'emoji-char', text: group.char }) : icon(group.icon))));
  }

  const onKey = (event) => { if (event.key === 'Escape') { event.stopPropagation(); close(); chat.input.focus(); } };
  const onOutside = (event) => { if (!menu.contains(event.target) && !chat.emoteToggle.contains(event.target)) close(); };

  function close() {
    observer?.disconnect();
    menu.remove();
    document.removeEventListener('keydown', onKey, true);
    document.removeEventListener('pointerdown', onOutside, true);
    chat.emoteToggle.setAttribute('aria-expanded', 'false');
    open = null;
    refreshFrequent(chat);
  }

  search.addEventListener('input', draw);
  document.addEventListener('keydown', onKey, true);
  document.addEventListener('pointerdown', onOutside, true);
  chat.emoteToggle.setAttribute('aria-expanded', 'true');
  draw();
  showPreview(null);
  composer.append(menu);
  // Phones would open the keyboard over the menu, so the search box takes focus only with a mouse.
  if (matchMedia('(pointer: fine)').matches) search.focus();
  return { close };
}
