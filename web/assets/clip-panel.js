// A clip from the recording (requirements В-733, В-734): the moment the viewer went back to, up to
// a minute long or as long as the owner allows (up to five minutes, В-119), saved as an MP4 file on their device. The server copies the pictures without
// re-encoding; on request it makes a clip from a recording of lower quality taller with Lanczos
// scaling and sharpening, which looks better than a plain enlargement but adds no real detail —
// the panel says so. A ready clip can also be kept on the site and shown in its chat as a card
// with a title (В-121). Loaded on the first click on «Clip».
import { el } from './common.js';
import { t } from './i18n.js';
import { clock } from './recording-player.js';

const LENGTHS = [15, 30, 60, 120, 180, 240, 300];
/** Lengths up to a minute, until the site says it allows more. */
let limits = { max_seconds: 60, upscale_up_to_seconds: 60 };
let limitsRead = null;
const UPSCALE_HEIGHTS = [720, 1080, 1440];
const POLL_MS = 1000;

let panel = null;

/**
 * Opens the panel under `after` for a clip ending at `end` seconds of the recording.
 * `source` is `{ live: true }` or `{ recording: id }`; `height` is the recorded height.
 */
export function openClipPanel({ after, end, height, source }) {
  panel?.remove();
  const length = el('select', { id: 'clip-length' });
  const fillLengths = () => {
    const chosen = Number(length.value) || 30;
    length.replaceChildren(...LENGTHS.filter((seconds) => seconds <= limits.max_seconds).map((seconds) => el('option', { value: String(seconds), text: lengthText(seconds), selected: seconds === chosen })));
  };
  fillLengths();
  const taller = UPSCALE_HEIGHTS.filter((value) => !height || value > height);
  const quality = el('select', { id: 'clip-height' },
    el('option', { value: '', text: height ? t('clipAsRecorded').replace('{h}', String(height)) : t('clipAsRecordedUnknown') }),
    ...taller.map((value) => el('option', { value: String(value), text: t('clipUpscale').replace('{h}', String(value)) })));
  const range = el('p', { class: 'clip-range' });
  const note = el('p', { class: 'note', text: t('clipUpscaleNote'), hidden: true });
  const status = el('p', { class: 'clip-status', role: 'status' });
  const save = el('button', { class: 'share-button clip-save', type: 'button', text: t('clipSave') });
  const close = el('button', { class: 'share-button', type: 'button', text: t('clipClose'), onclick: () => panel?.remove() });
  const bounds = () => {
    const seconds = Number(length.value);
    const start = Math.max(0, end - seconds);
    return { start, end: Math.max(start + 1, end) };
  };
  const drawRange = () => {
    const { start, end: stop } = bounds();
    range.textContent = t('clipRange').replace('{from}', clock(start)).replace('{to}', clock(stop));
    const long = Number(length.value) > limits.upscale_up_to_seconds;
    if (long) quality.value = '';
    quality.disabled = long || !taller.length;
    note.hidden = !quality.value;
  };
  length.addEventListener('change', drawRange);
  quality.addEventListener('change', drawRange);
  save.addEventListener('click', () => makeClip({ ...bounds(), upscale: quality.value ? Number(quality.value) : null, source, status, save }));
  panel = el('section', { class: 'clip-panel', id: 'clip-panel', 'aria-label': t('clipTitle') },
    el('h2', { text: t('clipTitle') }), range,
    el('div', { class: 'clip-fields' },
      el('label', {}, el('span', { text: t('clipLength') }), length),
      el('label', {}, el('span', { text: taller.length ? t('clipQuality') : t('clipQualityOnly') }), quality)),
    note, el('div', { class: 'clip-actions' }, save, close), status);
  quality.disabled = !taller.length;
  after.after(panel);
  drawRange();
  save.focus();
  limitsRead ??= fetch('/api/v1/clips/limits').then((answer) => (answer.ok ? answer.json() : limits)).catch(() => limits);
  limitsRead.then((read) => {
    limits = read;
    fillLengths();
    drawRange();
  });
}

/** «30 с» up to a minute, «2 хв» above it. */
function lengthText(seconds) {
  return seconds > 60 ? t('clipMinutes').replace('{n}', String(seconds / 60)) : t('clipSeconds').replace('{n}', String(seconds));
}

async function makeClip({ start, end, upscale, source, status, save }) {
  save.disabled = true;
  status.textContent = t('clipMaking');
  const path = source.recording ? `/api/v1/recordings/${source.recording}/clip` : '/api/v1/rewind/clip';
  try {
    // A clip belongs to a signed-in person: a guest is asked to sign in before anything is sent.
    const me = await fetch('/api/v1/me', { credentials: 'same-origin' }).then((answer) => answer.json()).catch(() => null);
    if (me && !me.viewer) throw new Error(t('clipSignIn'));
    const response = await fetch(path, {
      method: 'POST', credentials: 'same-origin', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ start, end, upscale }),
    });
    if (!response.ok) {
      const words = { 401: 'clipSignIn', 429: 'clipBusy', 404: 'clipGone' }[response.status];
      const data = await response.json().catch(() => null);
      throw new Error(words ? t(words) : data?.error || t('clipFailed'));
    }
    const { id } = await response.json();
    await followClip(id, status, { download: true });
  } catch (error) {
    status.textContent = error.message;
  } finally {
    save.disabled = false;
  }
}

/**
 * Waits for clip `id` and then puts its download link into `status` and the form to keep it on
 * the site after it. The panel starts the download itself; the chat's «!кліп» (В-126) only shows
 * the link, since by then the viewer's click is long gone. Throws with the reason when it fails.
 */
export async function followClip(id, status, { download = false } = {}) {
  for (;;) {
    await new Promise((resolve) => setTimeout(resolve, POLL_MS));
    const state = await (await fetch(`/api/v1/clips/${id}`, { credentials: 'same-origin' })).json();
    if (state.state === 'failed') throw new Error(state.words || t('clipFailed'));
    if (state.state !== 'ready') continue;
    const link = el('a', { href: `/api/v1/clips/${id}/file`, download: '', text: t(download ? 'clipDownloadAgain' : 'clipDownload') });
    status.replaceChildren(t('clipReady').replace('{mb}', (state.bytes / 1e6).toLocaleString(undefined, { maximumFractionDigits: 1 })), ' ', link);
    if (download) link.click();
    status.parentElement?.querySelector('.clip-share')?.remove();
    status.after(shareForm(id));
    return;
  }
}

/** Keeps the ready clip `id` on the site under a title and shows it in the chat. */
function shareForm(id) {
  const title = el('input', { type: 'text', maxLength: 100, required: true, value: t('clipTitleDefault'), id: 'clip-share-title' });
  const share = el('button', { class: 'share-button clip-share-button', type: 'button', text: t('clipShare') });
  const said = el('p', { class: 'clip-share-status', role: 'status' });
  title.addEventListener('input', () => { share.disabled = !title.value.trim(); });
  share.addEventListener('click', async () => {
    share.disabled = true;
    said.textContent = '';
    try {
      const response = await fetch(`/api/v1/clips/${id}/keep`, {
        method: 'POST', credentials: 'same-origin', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ title: title.value.trim() }),
      });
      if (!response.ok) {
        const data = await response.json().catch(() => null);
        throw new Error(response.status === 404 ? t('clipShareGone') : data?.error || t('clipShareFailed'));
      }
      said.textContent = t('clipShared');
      title.disabled = true;
    } catch (error) {
      said.textContent = error.message;
      share.disabled = !title.value.trim();
    }
  });
  return el('div', { class: 'clip-share' }, el('label', { for: 'clip-share-title' }, el('span', { text: t('clipShareTitle') }), title), share, said);
}
