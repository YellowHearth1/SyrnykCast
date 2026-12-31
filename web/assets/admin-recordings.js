// «Записи етерів» in the creator's panel (requirements В-708, В-711): switching recordings on,
// how long and how much to keep, the quality of the recording with an estimate of the space an
// hour takes, the last minutes kept in memory for clips (В-119, В-122), the space and daily limit
// of clips shown in the chat (В-121, В-142), and the list of recordings with «Keep» and «Delete».
import { api, el, $ } from './common.js';
import { card, check, commandRow, field, input, run } from './admin-ui.js';
import { fill, language, t } from './i18n.js';
import { aiReportButton } from './ai-report.js';
import { codeLine, manualPanel } from './manual-setup.js';

// Strings live in locales/ under keys that start with «recAdmin» (В-744).
const cap = (key) => key.split('_').map((part) => part[0].toUpperCase() + part.slice(1)).join('');
const tr = (key, values = {}) => fill(`recAdmin${cap(key)}`, values);
const locale = language === 'en' ? 'en-GB' : language;

/** Encoders the server may offer (`VIDEO_ENCODERS` in `syrnyk_media::record`): codec and hardware. */
const VIDEO_ENCODERS = {
  libx264: ['H.264', 'cpu'], h264_nvenc: ['H.264', 'nvidia'], h264_qsv: ['H.264', 'intel'], h264_vaapi: ['H.264', 'vaapi'],
  libx265: ['H.265', 'cpu'], hevc_nvenc: ['H.265', 'nvidia'], hevc_qsv: ['H.265', 'intel'], hevc_vaapi: ['H.265', 'vaapi'],
  libsvtav1: ['AV1', 'cpu'], av1_nvenc: ['AV1', 'nvidia'], av1_qsv: ['AV1', 'intel'], av1_vaapi: ['AV1', 'vaapi'],
};
const AUDIO_ENCODERS = { libopus: 'Opus', aac: 'AAC' };
const FRAME_RATES = [0, 24, 25, 30, 50, 60];
const AUDIO_KBPS = [96, 128, 160, 192, 256, 320];
/** Without a smaller picture, the bitrate a 1080p broadcast usually has. */
const SAME_HEIGHT_KBPS = 6000;
const GB = 1e9;

const number = (value, digits = 1) => value.toLocaleString(locale, { maximumFractionDigits: digits });
const select = (options, value) => el('select', {}, ...options.map(([key, label]) => el('option', { value: String(key), text: label, selected: String(key) === String(value) })));
const kbpsText = (kbps) => (kbps >= 1000 ? `${number(kbps / 1000)} ${t('mbps')}` : `${kbps} ${t('kbps')}`);

function stateText(view) {
  const state = view.state;
  if (!state) return tr('off');
  if (state.state === 'recording') {
    const line = tr('recording', { size: state.width ? `${state.width}×${state.height}` : '…' });
    return state.skipped ? `${line} ${tr('skipped', { count: state.skipped })}` : line;
  }
  if (state.state === 'stopped') {
    const key = state.problem === 'disk_limit' ? `stopped_${state.words}` : `stopped_${state.problem}`;
    return state.problem === 'failed' ? `${tr(key)} ${state.words}` : tr(key);
  }
  return tr('waiting');
}

function estimate(view) {
  const lines = [];
  lines.push(view.record_kbps ? tr('hour', { gb: number(view.bytes_per_hour / GB), kbps: kbpsText(view.record_kbps) }) : tr('hourCopy'));
  if (view.free_bytes != null) {
    lines.push(tr('room', { free: number(view.free_bytes / GB), used: number(view.used_bytes / GB), count: view.count }));
    const room = Math.min(view.free_bytes - view.settings.min_free_gb * GB, view.settings.max_gb * GB - view.used_bytes);
    if (view.bytes_per_hour && room > 0) lines.push(tr('fits', { hours: number(room / view.bytes_per_hour, 0) }));
  }
  return lines.map((text) => el('p', { class: 'note', text }));
}

/** The clip buffer (requirements В-119, В-122): its length, the memory it takes and what it holds. */
function bufferPart(view) {
  const choice = select([[0, tr('bufferOff')], [90, tr('bufferMinutes', { n: number(1.5) })], [120, tr('bufferMinutes', { n: 2 })], [180, tr('bufferMinutes', { n: 3 })], [300, tr('bufferMinutes', { n: 5 })]],
    [0, 90, 120, 180, 300].includes(view.settings.buffer_seconds) ? view.settings.buffer_seconds : 90);
  const memory = el('p', { class: 'note' });
  const drawMemory = () => {
    const seconds = Number(choice.value);
    const kbps = view.live_kbps || 6000;
    const mb = number((seconds * kbps) / 8 / 1000, 0);
    memory.textContent = view.live_kbps ? tr('bufferMemory', { mb, kbps: kbpsText(kbps) }) : tr('bufferMemoryTypical', { mb });
    memory.hidden = !seconds;
  };
  choice.addEventListener('change', drawMemory);
  drawMemory();
  const held = view.buffer
    ? el('p', { class: 'note', id: 'buffer-state', text: tr('bufferHeld', { seconds: number(view.buffer.seconds, 0), height: view.buffer.height, mb: number(view.buffer.bytes / 1e6) }) })
    : null;
  const problem = view.buffer_problem ? el('p', { class: 'err', text: tr('bufferProblem', { words: view.buffer_problem }) }) : null;
  return {
    node: el('div', { class: 'stack' }, field(tr('buffer'), choice, tr('bufferHint')), memory, held, problem),
    read: () => Number(choice.value),
  };
}

function qualityPart(view, quality) {
  const encoders = view.encoders || [];
  const videoChoices = [['', tr('copyVideo')], ...Object.entries(VIDEO_ENCODERS)
    .filter(([name]) => encoders.includes(name))
    .map(([name, [codec, hardware]]) => [name, `${codec} — ${tr(hardware)} (${name})`])];
  const video = select(videoChoices, quality.video_encoder);
  // The same steps as the broadcast's layers, with the bitrate each layer uses (В-733).
  const ladder = view.ladder || [];
  const suggested = Object.fromEntries([[0, SAME_HEIGHT_KBPS], ...ladder]);
  const height = select([[0, tr('heightSame')], ...ladder.map(([h]) => [h, `${h}p`])], quality.height);
  const fps = select(FRAME_RATES.map((f) => [f, f || tr('fpsSame')]), quality.fps);
  const videoKbps = input(quality.video_kbps, { type: 'number', min: 100, max: 60000, step: 100 });
  const audioChoices = [['', tr('copyAudio')], ...Object.entries(AUDIO_ENCODERS).filter(([name]) => encoders.includes(name))];
  const audio = select(audioChoices, quality.audio_encoder);
  const audioKbps = select(AUDIO_KBPS.map((k) => [k, String(k)]), quality.audio_kbps);
  const encodingFields = el('div', { class: 'stack' }, field(tr('height'), height), field(tr('fps'), fps), field(tr('videoKbps'), videoKbps, tr('videoKbpsHint')));
  const videoNote = el('p', { class: 'note' });
  const audioFields = el('div', { class: 'stack' }, field(tr('audioKbps'), audioKbps), el('p', { class: 'note', text: tr('audioNote') }));
  const update = () => {
    const [codec, hardware] = VIDEO_ENCODERS[video.value] || [];
    encodingFields.hidden = !video.value;
    videoNote.textContent = [hardware === 'cpu' ? tr('cpuNote') : '', codec === 'H.265' ? tr('h265Note') : '', codec === 'AV1' ? tr('av1Note') : ''].filter(Boolean).join(' ');
    videoNote.hidden = !videoNote.textContent;
    audioFields.hidden = !audio.value;
  };
  video.addEventListener('change', update);
  audio.addEventListener('change', update);
  height.addEventListener('change', () => { videoKbps.value = String(suggested[height.value] ?? 2500); });
  update();
  const node = el('div', { class: 'stack' }, el('h3', { text: tr('quality') }), field(tr('video'), video), videoNote, encodingFields, field(tr('audio'), audio), audioFields);
  const read = () => ({
    video_encoder: video.value, height: Number(height.value), fps: Number(fps.value), video_kbps: Number(videoKbps.value),
    audio_encoder: audio.value, audio_kbps: Number(audioKbps.value),
  });
  return { node, read };
}

const WHOLE_MS = 2000;

/** The recording as one file, for an editor or YouTube: made when asked, then waits a day for its owner. */
function wholePart(recording, title, first) {
  const box = el('div', { class: 'row' });
  const path = `/api/v1/admin/recordings/${recording.id}/whole`;
  const size = (bytes) => (bytes < GB ? `${number(bytes / 1e6, 0)} ${tr('megabytes')}` : `${number(bytes / GB)} ${tr('gigabytes')}`);
  const button = (text, method) => el('button', { type: 'button', text, onclick: async () => {
    const answer = await run(() => api(path, { method }), '');
    if (answer) show(answer);
  } });
  let shown = '';
  let timer = null;
  const show = (state) => {
    clearTimeout(timer);
    if (state.state === 'making') timer = setTimeout(look, WHOLE_MS);
    // Only the number changes while the file is made: the button stays under the pointer.
    if (state.state === 'making' && shown === 'making') { $('.note', box).textContent = tr('wholeMaking', { percent: state.percent }); return; }
    shown = state.state;
    // A name every system can save: the title and the day of the stream.
    const day = new Date(recording.started_at).toLocaleDateString('sv');
    const name = `${`${title} ${day}`.replace(/[\\/:*?"<>|\u0000-\u001f]+/g, '-')}.mp4`;
    const parts = {
      none: () => [button(tr('whole'), 'POST')],
      making: () => [el('span', { class: 'note', text: tr('wholeMaking', { percent: state.percent }) }), button(tr('wholeStop'), 'DELETE')],
      ready: () => [el('a', { href: `${path}/file`, download: name, text: tr('wholeReady', { size: size(state.bytes) }) }),
        el('span', { class: 'note', text: tr('wholeUntil', { time: new Date(state.until_ms).toLocaleString(locale, { dateStyle: 'short', timeStyle: 'short' }) }) }), button(tr('wholeRemove'), 'DELETE')],
      failed: () => [el('span', { class: 'err', text: state.words }), button(tr('whole'), 'POST')],
    };
    box.replaceChildren(...parts[state.state]());
  };
  const look = async () => {
    // Another section is open, or the list was drawn anew.
    if (!box.isConnected) return;
    try { show(await api(path)); } catch { timer = setTimeout(look, WHOLE_MS); }
  };
  show(first || { state: 'none' });
  return box;
}

function listPart(recordings, wholes, refresh) {
  if (!recordings.length) return el('p', { class: 'note', text: tr('empty') });
  return el('ul', { class: 'recording-admin-list' }, ...recordings.map((recording) => {
    const title = recording.title || tr('untitled');
    const when = new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(recording.started_at));
    const keep = check(tr('keep'), recording.keep);
    keep.title = tr('keepHint');
    keep.box.addEventListener('change', () => run(() => api(`/api/v1/admin/recordings/${recording.id}/keep`, { method: 'PUT', body: { keep: keep.box.checked } }), tr('saved')));
    return el('li', { class: 'row' },
      el('div', { class: 'grow' }, el('a', { href: `/recordings?id=${recording.id}`, text: title }), el('small', { text: ` ${when} · ${number(recording.bytes / GB)} ${tr('gigabytes')}` }), wholePart(recording, title, wholes[recording.id])),
      keep,
      el('button', { type: 'button', class: 'danger', text: tr('remove'), onclick: async () => {
        if (!confirm(tr('confirm', { title }))) return;
        if (await run(() => api(`/api/v1/admin/recordings/${recording.id}`, { method: 'DELETE' }), tr('removed'))) refresh();
      } }));
  }));
}

/** «Вручну» (В-757): where the recordings go, what the form chose, and how to check or change it by hand. */
function manualPart(view) {
  const { settings } = view;
  const quality = settings.quality || {};
  const gb = (bytes) => `${number(bytes / GB)} ${language === 'en' ? 'GB' : 'ГБ'}`;
  return manualPanel({
    did: [
      [tr('mFolder'), view.folder],
      [tr('mEnabled'), settings.enabled ? tr('mOn') : tr('mOff')],
      [tr('mVideo'), quality.video_encoder ? `${quality.video_encoder}, ${quality.height ? `${quality.height}p` : tr('heightSame')}, ${kbpsText(quality.video_kbps)}` : tr('mCopy')],
      [tr('mAudio'), quality.audio_encoder ? `${AUDIO_ENCODERS[quality.audio_encoder] || quality.audio_encoder}, ${kbpsText(quality.audio_kbps)}` : tr('mCopy')],
      [tr('mKeep'), settings.keep_days ? tr('mKeepDays', { n: settings.keep_days }) : tr('mKeepSpace')],
      [tr('mLimits'), tr('mLimitsText', { max: settings.max_gb, free: settings.min_free_gb })],
      [tr('mBuffer'), settings.buffer_seconds ? tr('bufferMinutes', { n: number(settings.buffer_seconds / 60) }) : tr('bufferOff')],
      [tr('mFfmpeg'), view.ffmpeg_path],
    ],
    commands: [`${view.ffmpeg_path} -hide_banner -encoders`, `du -sh '${view.folder}'`, `df -h '${view.folder}'`],
    services: ['syrnykcast', 'FFmpeg'],
    state: [[tr('mState'), stateText(view)], [tr('mFree'), view.free_bytes != null ? gb(view.free_bytes) : null], [tr('mUsed'), `${gb(view.used_bytes)} (${view.count})`]],
    checks: [view.ffmpeg ? { level: 'ok', title: tr('mFfmpegOk') } : { level: 'error', title: tr('mFfmpegBad') }],
    change: [tr('mChange1'), tr('mChange2'), tr('mChange3'), tr('mChange4'), codeLine(view.folder)],
  });
}

/** «Скопіювати опис для ШІ» (В-758) while FFmpeg is missing or the recording stopped. */
function aiPart(view) {
  const stopped = view.state?.state === 'stopped';
  if (view.ffmpeg && !stopped) return null;
  const happened = view.ffmpeg ? stateText(view) : tr('mFfmpegBad');
  return aiReportButton({
    problem: () => ({
      place: tr('aiPlace'),
      doing: tr('aiDoing'),
      expected: tr('aiExpected'),
      happened,
      checks: [{ level: 'error', title: happened, detail: '' }],
      log: stopped && view.state.problem === 'failed' ? view.state.words : '',
    }),
    send: (body) => api('/api/v1/admin/ai-report', { method: 'POST', body }),
  });
}

/** Lengths the owner may allow for one clip, in minutes (requirement В-119). */
const CLIP_MINUTES = [1, 2, 3, 4, 5];

/** The card; it loads its own data. */
export function recordingsCard() {
  const box = el('div', { class: 'stack' }, el('p', { class: 'note', text: tr('loading') }));
  const node = card(tr('title'), box);
  node.id = 'recordings';
  const show = async () => {
    const [view, { recordings }] = await Promise.all([api('/api/v1/admin/recordings'), api('/api/v1/recordings')]);
    const chosen = view.settings;
    const enabled = check(tr('enabled'), chosen.enabled);
    const showChat = check(tr('showChat'), chosen.show_chat);
    const days = input(chosen.keep_days, { type: 'number', min: 0, max: 3650 });
    const maxGb = input(chosen.max_gb, { type: 'number', min: 1, max: 100000 });
    const minFree = input(chosen.min_free_gb, { type: 'number', min: 1, max: 100000 });
    const clipsGb = input(chosen.clips_gb, { type: 'number', min: 1, max: 100000 });
    const clipsPerDay = input(chosen.clips_per_day, { type: 'number', min: 0, max: 1000 });
    const clipLength = select(CLIP_MINUTES.map((n) => [n * 60, tr('bufferMinutes', { n })]), CLIP_MINUTES.includes(chosen.max_clip_seconds / 60) ? chosen.max_clip_seconds : 60);
    const quality = qualityPart(view, chosen.quality);
    const buffer = bufferPart(view);
    const save = el('button', { type: 'button', class: 'primary', text: tr('save'), onclick: async () => {
      const body = { ...chosen, enabled: enabled.box.checked, keep_days: Number(days.value), max_gb: Number(maxGb.value), min_free_gb: Number(minFree.value), quality: quality.read(), buffer_seconds: buffer.read(), clips_gb: Number(clipsGb.value), clips_per_day: Number(clipsPerDay.value), max_clip_seconds: Number(clipLength.value), show_chat: showChat.box.checked };
      if (await run(() => api('/api/v1/admin/recordings', { method: 'PUT', body }), tr('saved'))) show();
    } });
    box.replaceChildren(...[
      el('p', { class: 'note', text: tr('intro') }),
      el('p', {}, el('a', { href: '/recordings', text: tr('open') })),
      view.ffmpeg ? null : el('div', { class: 'stack' }, el('p', { class: 'err', text: tr('noFfmpeg') }), commandRow('sudo pacman -S ffmpeg'), commandRow('sudo apt install ffmpeg')),
      el('p', { class: 'note', id: 'recordings-state', text: stateText(view) }),
      aiPart(view),
      manualPart(view),
      enabled,
      field(tr('days'), days, tr('daysHint')),
      field(tr('maxGb'), maxGb, tr('maxGbHint')),
      field(tr('minFree'), minFree, tr('minFreeHint')),
      showChat,
      el('p', { class: 'note', text: tr('showChatHint') }),
      quality.node,
      ...estimate(view),
      buffer.node,
      el('h3', { text: tr('clipsTitle') }),
      el('p', { class: 'note', id: 'recordings-clips', text: tr('clipsNow', { count: view.kept_clips.count, gb: number(view.kept_clips.bytes / GB, 2) }) }),
      field(tr('clipsGb'), clipsGb, tr('clipsGbHint')),
      field(tr('clipsPerDay'), clipsPerDay, tr('clipsPerDayHint')),
      field(tr('clipLength'), clipLength, tr('clipLengthHint')),
      save,
      el('h3', { text: tr('list') }),
      recordings.length ? el('p', { class: 'note', text: tr('wholeHint') }) : null,
      listPart(recordings, view.wholes, show),
    ].filter(Boolean));
  };
  show().catch((error) => box.replaceChildren(el('p', { class: 'err', text: error.message })));
  return node;
}
