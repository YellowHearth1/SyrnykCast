// «Замовити відео»: a viewer orders a fragment of a YouTube video or song to play on stream.
// The fragment is chosen from one moment to another, so a long
// intro does not eat the minutes; minutes come from the subscription first, then from bought ones.
// Loaded on the first press of the button.
import { api, el } from './common.js';
import { t } from './i18n.js';

/** Writes seconds as people read them: 1:23, 1:02:03. */
export function clock(seconds) {
  const s = Math.max(0, Math.floor(seconds));
  const hours = Math.floor(s / 3600);
  const minutes = Math.floor(s / 60) % 60;
  const rest = String(s % 60).padStart(2, '0');
  return hours ? `${hours}:${String(minutes).padStart(2, '0')}:${rest}` : `${minutes}:${rest}`;
}

/** Reads «83», «1:23» or «1:02:03»; null when it is not a moment. */
export function readClock(text) {
  const parts = text.trim().split(':');
  if (!text.trim() || parts.length > 3 || parts.some((part) => !/^\d+$/.test(part))) return null;
  if (parts.slice(1).some((part) => Number(part) >= 60)) return null;
  return parts.reduce((total, part) => total * 60 + Number(part), 0);
}

function dialogFor() {
  let dialog = document.getElementById('request-dialog');
  if (!dialog) {
    dialog = el('dialog', { id: 'request-dialog', class: 'wide', 'aria-label': t('requestTitle') });
    document.body.append(dialog);
  }
  return dialog;
}

function queueList(queue) {
  if (!queue.length) return el('p', { class: 'note', text: t('requestQueueEmpty') });
  return el('ol', { class: 'request-queue' }, ...queue.map((item) => el('li', { class: item.state === 'playing' ? 'is-playing' : '' },
    el('span', { class: 'grow', text: item.title || item.video_id }),
    el('span', { class: 'note', text: `${clock(item.end_s - item.start_s)} · ${t('requestBy').replace('{name}', item.person_name)}${item.instant ? ` · ${t('requestInstant')}` : ''}` }),
    item.state === 'playing' ? el('strong', { class: 'request-now', text: t('requestPlaying') }) : null)));
}

/** Opens the window; `mine` is /api/v1/me/requests. */
export async function openRequests(mine) {
  const dialog = dialogFor();
  const line = el('p', { class: 'note', role: 'status' });
  const show = (text, kind = 'note') => { line.className = kind; line.textContent = text; };
  let state = mine;
  let found = null;

  const link = el('input', { type: 'url', inputMode: 'url', placeholder: 'https://www.youtube.com/watch?v=…', autocomplete: 'off', spellcheck: false });
  const from = el('input', { value: '0:00', inputMode: 'numeric', size: 8, 'aria-label': t('requestFrom') });
  const to = el('input', { value: '3:00', inputMode: 'numeric', size: 8, 'aria-label': t('requestTo') });
  const titleLine = el('p', { class: 'request-found' });
  const length = el('p', { class: 'note' });
  const watchAt = el('a', { target: '_blank', rel: 'noreferrer', text: t('requestOpenAt'), hidden: true });
  const time = el('p', { class: 'request-time' });

  const drawTime = () => {
    // A free site counts no minutes (requirement В-588).
    if (state.free) { time.textContent = t('requestFree'); return; }
    const { subscription_s: sub, bought_s: bought } = state.time;
    time.textContent = t('requestTimeLeft').replace('{time}', clock(sub + bought)).replace('{sub}', clock(sub)).replace('{bought}', clock(bought));
  };
  const drawLength = () => {
    const start = readClock(from.value);
    const end = readClock(to.value);
    length.textContent = start !== null && end !== null && end > start ? t('requestLength').replace('{time}', clock(end - start)) : '';
    if (found && start !== null) {
      watchAt.href = `https://www.youtube.com/watch?v=${encodeURIComponent(found.video_id)}&t=${start}`;
      watchAt.hidden = false;
    }
  };
  from.addEventListener('input', drawLength);
  to.addEventListener('input', drawLength);

  const check = el('button', { type: 'button', text: t('requestCheck'), onclick: async () => {
    show('');
    try {
      found = await api('/api/v1/requests/preview', { method: 'POST', body: { url: link.value } });
      titleLine.textContent = [found.title, found.author].filter(Boolean).join(' · ');
      if (found.start_hint) {
        from.value = clock(found.start_hint);
        to.value = clock(found.start_hint + 180);
      }
      drawLength();
    } catch (error) { found = null; titleLine.textContent = ''; show(error.message, 'err'); }
  } });

  const send = el('button', { class: 'primary', type: 'button', text: t('requestSend'), onclick: async () => {
    const start = readClock(from.value);
    const end = readClock(to.value);
    if (start === null || end === null) { show(t('requestBadTime'), 'err'); return; }
    send.disabled = true;
    try {
      await api('/api/v1/me/requests', { method: 'POST', body: { url: link.value, start_s: start, end_s: end } });
      show(t('requestSent'), 'good');
      link.value = '';
      found = null;
      titleLine.textContent = '';
      watchAt.hidden = true;
      await reload();
    } catch (error) { show(error.message, 'err'); } finally { send.disabled = false; }
  } });

  const blocks = el('input', { type: 'number', min: 1, max: mine.max_blocks, value: 1, 'aria-label': t('requestBlocks') });
  const buyNote = el('p', { class: 'note' });
  const drawBuy = () => {
    buyNote.textContent = t('requestBuyNote').replace('{minutes}', String(state.block_minutes)).replace('{price}', state.block_price).replace('{balance}', state.balance);
  };
  const buy = el('button', { type: 'button', text: t('requestBuy'), onclick: async () => {
    try {
      await api('/api/v1/me/requests/time', { method: 'POST', body: { blocks: Number(blocks.value) || 1 } });
      show(t('requestBought'), 'good');
      await reload();
    } catch (error) { show(error.message, 'err'); }
  } });

  const queueBox = el('div', {});
  async function reload() {
    const [fresh, open] = await Promise.all([api('/api/v1/me/requests'), api('/api/v1/requests')]);
    state = fresh;
    drawTime();
    drawBuy();
    queueBox.replaceChildren(queueList(open.queue));
  }

  dialog.replaceChildren(
    el('div', { class: 'stack' },
      el('div', { class: 'row' }, el('h2', { class: 'grow', text: t('requestTitle') }), el('button', { type: 'button', text: t('close'), onclick: () => dialog.close() })),
      !mine.live && mine.only_live ? el('p', { class: 'err', text: t('requestNotLive') }) : null,
      time,
      el('label', { class: 'field' }, t('requestLink'), el('div', { class: 'row' }, el('div', { class: 'grow' }, link), check)),
      titleLine,
      el('p', { class: 'note', text: t('requestFragmentHint') }),
      el('div', { class: 'row request-fragment' },
        el('label', { class: 'field' }, t('requestFrom'), from), el('label', { class: 'field' }, t('requestTo'), to), watchAt),
      length,
      el('div', { class: 'row' }, send),
      line,
      mine.free ? null : el('details', { class: 'request-buy' }, el('summary', { text: t('requestBuyTitle') }),
        el('div', { class: 'stack' }, buyNote, el('div', { class: 'row' }, el('label', { class: 'field' }, t('requestBlocks'), blocks), buy))),
      el('h3', { text: t('requestQueue') }),
      queueBox));
  drawTime();
  drawBuy();
  drawLength();
  if (!dialog.open) dialog.showModal();
  reload().catch(() => {});
}
