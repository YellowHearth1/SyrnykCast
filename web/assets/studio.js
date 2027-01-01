// Streamer's workspace: one chat for all platforms and quick moderation.
import { api, el, $, formatTime, addLookButton, openLook } from './common.js';
import { Chat, chatMarkup } from './chat.js';
import { gameCard } from './game-card.js';
import { setupTools, showSyncResults } from './studio-tools.js';
import { guardRegion } from './region-gate.js';
import { watchHiddenNames } from './studio-hidden-names.js';
import { setupChatSearch } from './chat-search.js';
import { setupRecentStreams } from './studio-recent.js';
import { showHealth, watchRtmpDoor } from './studio-health.js';
import { panelsFor } from './admin-rights.js';
import { publicBroadcast, rehearsalStatus, setupRehearsal } from './studio-rehearsal.js';
import { t } from './i18n.js';

// A browser set to the muscovite language is refused first (В-648).
guardRegion();

const SANCTIONS_REFRESH_MS = 15000;
/** The request queue follows `requests_changed` at once; this slow reload only covers a broken connection (В-706). */
const REQUESTS_REFRESH_MS = 60_000;
const NAMES = { twitch: 'Twitch', youtube: 'YouTube', syrnykcast: 'Сайт' };
const connections = new Map();
/** Pause after typing before the catalog is searched. */
const SEARCH_DELAY_MS = 220;
const MIN_SEARCH_CHARS = 2;
let chosenGameId = null;
let shownCardVersion = null;
let descriptionEdited = false;

function showConnections() {
  const items = [...connections.entries()].map(([platform, state]) => el('div', { class: 'list-row' },
    el('b', { class: 'grow', text: NAMES[platform] || platform }),
    el('span', { class: `pill ${state.connected ? 'ok' : 'bad'}`, text: state.connected ? 'підключено' : 'немає зв\'язку' }),
    el('span', { class: 'note', text: state.detail })));
  $('#connections').replaceChildren(...(items.length ? items : [el('p', { class: 'note', text: 'Twitch і YouTube ще не підключали або вони чекають на трансляцію.' })]));
}

let lastStatus = null;

/** The sign above and «Що отримують глядачі»: of the broadcast, or of a rehearsal only the team sees. */
function showBroadcast() {
  if (!lastStatus) return;
  const rehearsal = rehearsalStatus();
  $('#live').textContent = rehearsal ? t('rehearsalSign') : lastStatus.returning ? 'ЧЕКАЄМО НА OBS' : lastStatus.live ? 'НАЖИВО' : 'НЕ В ЕТЕРІ';
  $('#live').classList.toggle('on', lastStatus.live && !lastStatus.returning);
  $('#viewers').textContent = lastStatus.live ? `${lastStatus.viewers} на сайті` : '';
  showHealth(rehearsal || lastStatus);
}

function showStatus(status) {
  for (const [id, key] of [['#title', 'title'], ['#game', 'game'], ['#game-url', 'game_url']]) {
    // The status comes again and again during a broadcast: only a new value replaces what is being typed.
    if (lastStatus?.[key] !== status[key] && document.activeElement !== $(id)) $(id).value = status[key];
  }
  if ((status.game_card?.updated_at_ms ?? null) !== shownCardVersion) loadGamePreview();
  lastStatus = status;
  publicBroadcast(status.live || status.returning);
  showBroadcast();
}

function showGamePreview(card) {
  shownCardVersion = card?.updated_at_ms ?? null;
  const box = $('#game-preview');
  box.hidden = !card;
  box.replaceChildren(...(card ? [gameCard(card)] : []));
  const own = card?.source === 'manual';
  if (!descriptionEdited && document.activeElement !== $('#game-description')) $('#game-description').value = own ? card.description : '';
}

async function loadGamePreview() {
  try { showGamePreview(await api('/api/v1/game')); } catch { /* The preview is only a convenience. */ }
}

function closeGameResults() {
  const box = $('#game-results');
  box.hidden = true;
  box.replaceChildren();
  $('#game').setAttribute('aria-expanded', 'false');
}

function showGameResults(found) {
  const box = $('#game-results');
  const rows = found.results.map((game) => {
    const row = el('button', { type: 'button', role: 'option', onclick: () => {
      chosenGameId = game.id;
      $('#game').value = game.title;
      closeGameResults();
      $('#stream').requestSubmit();
    } }, el('span', { text: game.title }), el('small', { text: game.status }));
    row.dataset.tone = game.tone;
    return row;
  });
  if (!found.available) rows.push(el('p', { class: 'note', text: `${found.message} Гру можна вказати вручну.` }));
  box.replaceChildren(...rows);
  box.hidden = !rows.length;
  $('#game').setAttribute('aria-expanded', String(!box.hidden));
}

function moveThroughResults(event) {
  const rows = [...$('#game-results').querySelectorAll('button')];
  if (event.key === 'Escape') { closeGameResults(); $('#game').focus(); return; }
  if (!rows.length || !['ArrowDown', 'ArrowUp'].includes(event.key)) return;
  event.preventDefault();
  const step = event.key === 'ArrowDown' ? 1 : -1;
  const next = rows.indexOf(document.activeElement) + step;
  if (next < 0) $('#game').focus(); else rows[Math.min(next, rows.length - 1)].focus();
}

function setupGamePicker() {
  api('/api/v1/admin/games/search?q=').then((found) => {
    if (!found.catalog) return;
    $('#game-catalog').href = found.catalog;
    $('#game-catalog').hidden = false;
  }).catch(() => {});
  const field = $('#game');
  let timer = null;
  let latest = 0;
  field.addEventListener('input', () => {
    chosenGameId = null;
    clearTimeout(timer);
    // Whatever was asked before is no longer wanted, also when nothing is asked now.
    const request = ++latest;
    const query = field.value.trim();
    if (query.length < MIN_SEARCH_CHARS || /^https?:/i.test(query)) { closeGameResults(); return; }
    timer = setTimeout(async () => {
      try {
        const found = await api(`/api/v1/admin/games/search?q=${encodeURIComponent(query)}`);
        // A game may have been chosen, or the form saved, while the answer was on its way.
        if (request === latest && field.value.trim() === query && document.activeElement === field) showGameResults(found);
      } catch { closeGameResults(); }
    }, SEARCH_DELAY_MS);
  });
  field.addEventListener('keydown', moveThroughResults);
  $('#game-results').addEventListener('keydown', moveThroughResults);
  $('#game-description').addEventListener('input', () => { descriptionEdited = true; });
}

async function uploadGameCover(file) {
  const response = await fetch('/api/v1/admin/game-cover', { method: 'POST', body: file, credentials: 'same-origin' });
  const answer = await response.json().catch(() => null);
  if (!response.ok) throw new Error(answer?.error || 'Не вдалося завантажити обкладинку.');
  return answer.hash;
}

function savedGameNote(card) {
  const notes = ['Збережено.'];
  if (card?.alert) notes.push('Глядачі бачать попередження про цю гру.');
  if (card?.unchecked) notes.push('Каталог зараз недоступний, гру перевіримо пізніше.');
  return notes.join(' ');
}

/** Platforms that should get the new title: chosen here and linked to this server. */
function connectedTargets() {
  return ['twitch', 'youtube'].filter((platform) => $(`#sync-${platform}`).checked && connections.has(platform));
}

async function saveStream() {
  const body = { title: $('#title').value, game: $('#game').value, game_url: $('#game-url').value };
  if (chosenGameId) body.game_id = chosenGameId;
  if (descriptionEdited) body.game_description = $('#game-description').value;
  const cover = $('#game-cover').files[0];
  if (cover) body.game_cover = await uploadGameCover(cover);
  body.sync = connectedTargets();
  const answer = await api('/api/v1/admin/stream', { method: 'PUT', body });
  showSyncResults(answer.platforms);
  chosenGameId = null;
  descriptionEdited = false;
  $('#game-cover').value = '';
  showGamePreview(answer.game);
  return savedGameNote(answer.game);
}

async function loadSanctions() {
  let rows;
  try { rows = await api('/api/v1/mod/sanctions'); } catch { return; }
  const items = rows.map((row) => el('div', { class: 'list-row' },
    el('div', { class: 'grow' }, el('b', { text: row.display_name }),
      el('div', { class: 'note', text: `${row.kind === 'ban' ? 'Бан' : `Таймаут до ${formatTime(row.expires_at)}`} · ${row.reason} · ${row.created_by}` })),
    el('button', { type: 'button', text: 'Зняти', onclick: async (event) => {
      const button = event.currentTarget;
      button.disabled = true;
      try { await api(`/api/v1/mod/sanctions/${row.id}/lift`, { method: 'POST' }); loadSanctions(); } catch (error) {
        button.disabled = false;
        button.after(el('span', { class: 'err', role: 'alert', text: error.message }));
      }
    } })));
  $('#sanctions').replaceChildren(...(items.length ? items : [el('p', { class: 'note', text: 'Активних покарань немає.' })]));
}

/** The video request queue with skip and remove for moderators, while requests are open. */
let shownQueue = '';

async function loadRequests() {
  let open;
  try { open = await api('/api/v1/requests'); } catch { return; }
  $('#requests-card').hidden = !open.enabled && !open.queue.length;
  // Redrawn only when the queue changed, so a button never vanishes under the pointer.
  const key = JSON.stringify(open.queue.map((item) => [item.id, item.state]));
  if (key === shownQueue) return;
  shownQueue = key;
  const length = (item) => { const s = item.end_s - item.start_s; return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; };
  const items = open.queue.map((item) => el('div', { class: 'list-row' },
    el('div', { class: 'grow' }, el('b', { text: item.title || item.video_id }),
      el('div', { class: 'note', text: `${item.person_name} · ${length(item)}${item.state === 'playing' ? ' · грає' : ''}` })),
    el('button', { type: 'button', text: item.state === 'playing' ? 'Пропустити' : 'Прибрати', onclick: async () => {
      const action = item.state === 'playing' ? 'skip' : 'remove';
      try { await api(`/api/v1/mod/requests/${encodeURIComponent(item.id)}/${action}`, { method: 'POST' }); } catch { /* the queue reloads anyway */ }
      loadRequests();
    } })));
  $('#requests').replaceChildren(...(items.length ? items : [el('p', { class: 'note', text: 'Черга порожня.' })]));
}

async function main() {
  addLookButton($('#look-slot'), $('#look'), 'Вигляд');
  const me = await api('/api/v1/me');
  if (!me.viewer?.permissions.includes('delete_messages')) { location.href = '/'; return; }
  $('#panel-link').hidden = !me.viewer.roles.includes('owner') && !panelsFor(me.viewer.permissions).length;
  const root = $('#chat');
  root.innerHTML = chatMarkup({ settings: true });
  $('.chat-settings', root).addEventListener('click', () => openLook($('#look')).catch(() => {}));
  const chat = new Chat({
    root,
    viewer: me.viewer,
    onStatus: showStatus,
    onConnection: (event) => { connections.set(event.platform, event); showConnections(); },
    onEvent: (event) => {
      if (event.t === 'requests_changed') loadRequests();
      else if (event.t === 'obs_door') import('./studio-obs.js').then((module) => module.showObsTrouble(event.trouble, me.viewer)).catch(() => {});
      // A tomato a viewer threw at the stream (В-581): the streamer sees who threw it here.
      else if (event.t === 'tomato') chat.showNotice(`\u{1F345} Помідор від ${event.throw.name}`);
    },
  });
  if (me.viewer.roles.includes('owner')) {
    watchRtmpDoor();
    const overview = await api('/api/v1/admin/overview').catch(() => null);
    for (const item of overview?.connections || []) connections.set(item.platform, item);
  }
  showConnections();
  $('#stream').addEventListener('submit', async (event) => {
    event.preventDefault();
    const note = $('#stream-note');
    note.textContent = 'Зберігаю…';
    closeGameResults();
    try { note.textContent = await saveStream(); } catch (failure) { note.textContent = failure.message; }
  });
  setupGamePicker();
  setupRecentStreams(me.viewer);
  setupTools(me.viewer);
  setupRehearsal(me.viewer, showBroadcast);
  await chat.start();
  loadSanctions();
  setInterval(loadSanctions, SANCTIONS_REFRESH_MS);
  loadRequests();
  setInterval(() => { if (!document.hidden) loadRequests(); }, REQUESTS_REFRESH_MS);
  watchHiddenNames();
  setupChatSearch((message) => chat.openCard(message));
}

main();
