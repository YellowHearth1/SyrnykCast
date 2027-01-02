// Going back in a live broadcast (requirement В-733) through the real path: FFmpeg publishes over
// WHIP, the server records the broadcast in parts of 10 s with its live window, and the viewer's
// page goes back into a complete part, then into the minutes still being written (the browser's
// media source), pauses, and returns with «Live» to the broadcast's own connection. The badge says
// what quality plays. Clips (В-733) are cut from a complete part and, made taller (В-734), from the
// window; the player's sharper enlargement (В-734) draws a paused frame close to the browser's own.
// The clip buffer (В-119, В-122) keeps the last seconds in memory at the broadcast's own quality
// while the recording is smaller: they play and clip at 720p, with or without recordings.
// On the recordings page a signed-in viewer saves a clip through the panel and the browser
// downloads it; the enlargement button shows only where the recording is drawn bigger than it is.
// With recordings off, «Back» explains where to turn them on. Kept clips (В-121, В-142): no clip on a
// nearly full disk, the owner is not held to the daily limit, a moderator or the author deletes a
// clip with its card, and a card whose clip is gone says so. A kept clip is an alert on the OBS
// page once the streamer switches the kind on, and a `channel_event` of the kind `clip` for programs
// such as RustTheater. Phone and desktop width. One engine
// per run: `FIREFOX=<path> node rewind.mjs` for Firefox, Chromium otherwise. Chromium needs
// Playwright's own build in CHROMIUM (check.sh sets it): Artix's Chromium keeps WebRTC off UDP,
// so the live picture never arrives in it.
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { networkInterfaces, tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, firefox } from 'playwright-core';
import { check, until, startProcess, watchConsole, publishTestVideo, removeFolder, livePicture, skip, withoutDecoder } from './support.mjs';

const engineName = process.env.FIREFOX ? 'firefox' : 'chromium';
const root = fileURLToPath(new URL('..', import.meta.url));
const results = join(root, 'web-tests', 'test-results');
const port = Number(process.env.PORT || (engineName === 'firefox' ? 18810 : 18800));
const base = `http://localhost:${port}`;
const password = 'довгий пароль для перевірки';
// Parts of 10 s leave room between the newest complete part and the live edge.
const PART_SECONDS = 10;

mkdirSync(results, { recursive: true });
// About 90 s of 2.5 Mbit/s video: some 30 MB, small enough for the memory-backed /tmp.
const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-rewind-'));
const configPath = join(dataDir, 'config.toml');
// The viewer watches the broadcast over WebRTC. Firefox never pairs its network address with a
// loopback one, so video is offered on this computer's local network address, as a real server
// does with `announce_local` (the same as browsers.mjs).
const lanAddress = Object.values(networkInterfaces()).flat().find((item) => item.family === 'IPv4' && !item.internal)?.address || '127.0.0.1';
const media = `${lanAddress}:${port + 109}`;
writeFileSync(configPath, `base_url = "${base}"\nbind = "127.0.0.1:${port}"\ndata_dir = "${join(dataDir, 'data')}"\ntrusted_proxy = false\n[media]\nudp_bind = "${media}"\nannounce = "${media}"\n`);

const children = [];
const problems = [];
let openBrowser = null;

async function createOwner() {
  const code = readFileSync(join(dataDir, 'data', 'setup-code'), 'utf8');
  const headers = { 'Content-Type': 'application/json', Origin: base };
  const setup = await fetch(`${base}/api/v1/setup`, { method: 'POST', headers, body: JSON.stringify({ code, display_name: 'Стример', password }) });
  check(setup.ok, `setup failed: ${setup.status}`);
  return setup.headers.get('set-cookie').split(';')[0];
}

async function call(cookie, method, path, body) {
  const response = await fetch(`${base}${path}`, {
    method, headers: { Cookie: cookie, Origin: base, 'Content-Type': 'application/json' }, body: body ? JSON.stringify(body) : undefined,
  });
  const text = await response.text();
  check(response.ok, `${method} ${path}: ${response.status} ${text}`);
  return text ? JSON.parse(text) : null;
}

const rewindState = async () => (await fetch(`${base}/api/v1/rewind`)).json();

/** The server's own answers: parts, the window, its pieces and the refusal of strange names. */
async function checkServer() {
  const state = await rewindState();
  check(state.reason === '' && state.recording > 0, `recording: ${JSON.stringify(state)}`);
  check(state.height === 720, `recorded height: ${state.height}`);
  check(state.window?.mime.startsWith('video/mp4; codecs="avc1.') && state.window.mime.endsWith(',opus"'), `window type: ${state.window?.mime}`);
  const pieces = state.window.pieces;
  for (let i = 1; i < pieces.length; i += 1) check(Math.abs(pieces[i].start - pieces[i - 1].end) < 0.01, 'pieces follow each other');
  const lastPart = state.parts[state.parts.length - 1];
  // No gap between the complete parts and the window. A part may close together with a piece, and the
  // parts count from the first sound while the pieces count from the first picture, on a busy computer
  // some tenths of a second later.
  check(pieces[0].start <= lastPart.end && pieces[pieces.length - 1].end >= lastPart.end - 1, `the window joins the complete parts: ${JSON.stringify({ parts: lastPart, first: pieces[0], last: pieces[pieces.length - 1] })}`);
  check(pieces[0].start <= lastPart.end, 'the window and the parts meet');
  const init = await fetch(`${base}/api/v1/rewind/window/init.mp4`);
  check(init.ok && init.headers.get('content-type') === 'video/mp4', `init piece: ${init.status}`);
  const piece = await fetch(`${base}/api/v1/rewind/window/${pieces[0].file}`, { headers: { Range: 'bytes=0-99' } });
  check(piece.status === 206, `a piece in ranges: ${piece.status}`);
  for (const bad of ['..%2Flive.m3u8', 'live.m3u8', '..%2Fparts.csv', 'seg-1.mp4']) {
    check((await fetch(`${base}/api/v1/rewind/window/${bad}`)).status === 404, `strange name refused: ${bad}`);
  }
  check((await fetch(`${base}/api/v1/rewind/parts/0`)).headers.get('content-type') === 'video/mp4', 'a complete part');
  check((await fetch(`${base}/api/v1/rewind/parts/999`)).status === 404, 'a missing part is 404');
  return state;
}

const playerState = (page) => page.evaluate(() => {
  const rewind = document.querySelector('#rewind-video');
  const live = document.querySelector('#video');
  return {
    rewound: document.querySelector('#player').classList.contains('rewound'),
    src: rewind.currentSrc || rewind.src || '',
    at: rewind.currentTime,
    paused: rewind.paused,
    ready: rewind.readyState,
    hidden: rewind.hidden,
    livePaused: live.paused,
    pill: document.querySelector('#rewind-pill').hidden ? '' : document.querySelector('#rewind-pill').textContent,
    toLive: !document.querySelector('#to-live').hidden,
    seekMax: Number(document.querySelector('#rewind-seek').max),
    source: rewind.dataset.source || '',
  };
});

/** Duration and height of a video file, by ffprobe. */
function probe(file) {
  const run = spawnSync('ffprobe', ['-v', 'error', '-select_streams', 'v:0', '-show_entries', 'stream=height:format=duration', '-of', 'json', file], { encoding: 'utf8' });
  const info = JSON.parse(run.stdout || '{}');
  return { height: info.streams?.[0]?.height, duration: Number(info.format?.duration) };
}

/** A clip made through the API and downloaded: its file name, duration and height. */
async function makeClip(cookie, body, label) {
  const { id } = await call(cookie, 'POST', '/api/v1/rewind/clip', body);
  let state;
  await until(`the clip ${label}`, async () => {
    state = await call(cookie, 'GET', `/api/v1/clips/${id}`);
    return state.state === 'ready' || state.state === 'failed';
  }, 90_000);
  check(state.state === 'ready', `the clip ${label}: ${JSON.stringify(state)}`);
  const response = await fetch(`${base}/api/v1/clips/${id}/file`, { headers: { Cookie: cookie } });
  check(response.ok && response.headers.get('content-type') === 'video/mp4', `the clip file ${label}: ${response.status}`);
  const name = /filename="([^"]+)"/.exec(response.headers.get('content-disposition') || '')?.[1] || '';
  const file = join(dataDir, `clip-${label}.mp4`);
  writeFileSync(file, Buffer.from(await response.arrayBuffer()));
  return { id, name, ...probe(file) };
}

async function checkClips(cookie) {
  const state = await rewindState();
  const guest = await fetch(`${base}/api/v1/rewind/clip`, { method: 'POST', headers: { Origin: base, 'Content-Type': 'application/json' }, body: JSON.stringify({ start: 0, end: 3 }) });
  check(guest.status === 401, `a guest makes no clip: ${guest.status}`);
  const wrong = await fetch(`${base}/api/v1/rewind/clip`, { method: 'POST', headers: { Cookie: cookie, Origin: base, 'Content-Type': 'application/json' }, body: JSON.stringify({ start: 0, end: 3, upscale: 900 }) });
  check(wrong.status === 400, `a height that is not offered: ${wrong.status}`);
  const long = await fetch(`${base}/api/v1/rewind/clip`, { method: 'POST', headers: { Cookie: cookie, Origin: base, 'Content-Type': 'application/json' }, body: JSON.stringify({ start: 0, end: 90 }) });
  check(long.status === 400, `a clip longer than a minute: ${long.status}`);
  // From complete parts, across the border between the first two.
  const plain = await makeClip(cookie, { start: PART_SECONDS - 2, end: PART_SECONDS + 1.5 }, 'parts');
  // Copied pictures start at the keyframe before the moment: up to a second more (keyframes every 1 s here).
  check(plain.height === 720 && plain.duration > 3.2 && plain.duration < 4.7, `the clip from parts: ${JSON.stringify(plain)}`);
  check(/^clip-[\w-]+-\d+\.mp4$/.test(plain.name), `the clip's file name: ${plain.name}`);
  await checkKeptClip(cookie, plain.id);
  // From the minutes still being written, made taller.
  const last = state.window.pieces[state.window.pieces.length - 1];
  const taller = await makeClip(cookie, { start: last.end - 3, end: last.end, upscale: 1080 }, 'window');
  check(taller.height === 1080 && Math.abs(taller.duration - 3) < 0.5, `the taller clip from the window: ${JSON.stringify(taller)}`);
  await checkClipLimits(cookie, taller.id);
}

/** Clip limits (docs/CLIPS.md): the owner is not held to the daily limit, and a moderator deleting a
 * card deletes its clip. */
async function checkClipLimits(cookie, job) {
  const { settings } = await call(cookie, 'GET', '/api/v1/admin/recordings');
  const post = (path, body) => fetch(`${base}${path}`, { method: 'POST', headers: { Cookie: cookie, Origin: base, 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
  await call(cookie, 'PUT', '/api/v1/admin/recordings', { ...settings, clips_per_day: 1 });
  // The owner showed a clip today already; the daily limit is for viewers.
  const second = await post(`/api/v1/clips/${job}/keep`, { title: 'Другий кліп' });
  check(second.ok, `the owner is not held to the daily limit: ${second.status}`);
  const { id } = await second.json();
  const view = await call(cookie, 'GET', '/api/v1/admin/recordings');
  check(view.kept_clips.count === 2 && view.kept_clips.bytes > 10_000, `the panel counts kept clips: ${JSON.stringify(view.kept_clips)}`);
  const message = (await call(cookie, 'GET', '/api/v1/chat/history')).find((item) => item.clip?.id === id);
  check(message, 'the second card in the chat');
  // The clips section (В-540) lists both, newest first, to anybody.
  const section = await (await fetch(`${base}/api/v1/kept-clips`)).json();
  check(section.clips.length === 2 && section.clips[0].id === id && section.clips[0].title === 'Другий кліп', `the clips section: ${JSON.stringify(section)}`);
  await call(cookie, 'DELETE', `/api/v1/mod/messages/${encodeURIComponent(message.id)}`);
  check((await fetch(`${base}/api/v1/kept-clips/${id}/video`)).status === 404, 'a moderator deleting the card deletes the video');
  check((await fetch(`${base}/api/v1/kept-clips/${id}/frame`)).status === 404, 'and its frame');
  check(!(await call(cookie, 'GET', '/api/v1/chat/history')).some((item) => item.clip?.id === id), 'the card left the chat');
  check(!(await (await fetch(`${base}/api/v1/kept-clips`)).json()).clips.some((clip) => clip.id === id), 'and the clips section');
  const remove = (clip, withCookie = true) => fetch(`${base}/api/v1/kept-clips/${clip}`, { method: 'DELETE', headers: { ...(withCookie ? { Cookie: cookie } : {}), Origin: base } });
  check((await remove(id - 1, false)).status === 401, 'a guest deletes no clip');
  check((await remove(id)).status === 404, 'a deleted clip is gone');
  await call(cookie, 'PUT', '/api/v1/admin/recordings', settings);
}

/** No clip is made or kept on a nearly full disk (В-142). Run last: the same floor stops recording. */
async function checkNoSpace(cookie) {
  const { settings } = await call(cookie, 'GET', '/api/v1/admin/recordings');
  const post = (path, body) => fetch(`${base}${path}`, { method: 'POST', headers: { Cookie: cookie, Origin: base, 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
  const refusal = async (response) => (response.status === 400 ? (await response.json()).error : `${response.status}`);
  // A floor above the free space of any real disk; the space is checked before the clip is looked up.
  await call(cookie, 'PUT', '/api/v1/admin/recordings', { ...settings, min_free_gb: 100000 });
  const kept = await refusal(await post('/api/v1/clips/1/keep', { title: 'Кліп' }));
  check(kept.includes('вільного місця'), `no clip is kept on a nearly full disk: ${kept}`);
  const fresh = await refusal(await post('/api/v1/rewind/clip', { start: 0, end: 3 }));
  check(fresh.includes('вільного місця'), `no clip is made on a nearly full disk: ${fresh}`);
  await call(cookie, 'PUT', '/api/v1/admin/recordings', settings);
}

/** A card whose clip was removed to make room says so instead of showing a broken player. */
async function checkGoneCard(browser) {
  const context = await browser.newContext({ viewport: { width: 1366, height: 900 } });
  const page = await context.newPage();
  // The refused video is the point here: the browser's own note about it is expected.
  page.on('pageerror', (error) => problems.push(`gone card: ${error.message}`));
  await page.route('**/api/v1/kept-clips/*/video', (route) => route.fulfill({ status: 404, body: '' }));
  await page.goto(`${base}/`);
  const card = page.locator('#chat .clip-card').first();
  await card.scrollIntoViewIfNeeded();
  await card.click();
  await until('the card of a removed clip', async () => /уже не зберігається|no longer kept/.test(await page.locator('#chat .clip-card-gone').textContent({ timeout: 500 }).catch(() => '')), 20_000);
  check(await page.locator('#chat .clip-card-video').count() === 0, 'no broken player is left');
  await context.close();
}

/** The author deletes their clip with its message. */
async function checkAuthorDeletes(cookie) {
  const message = (await call(cookie, 'GET', '/api/v1/chat/history')).find((item) => item.clip?.title === 'Перший кліп');
  check(message, 'the first card in the chat');
  const kept = async () => (await call(cookie, 'GET', '/api/v1/admin/recordings')).kept_clips.count;
  const before = await kept();
  await call(cookie, 'DELETE', `/api/v1/kept-clips/${message.clip.id}`);
  check((await fetch(`${base}/api/v1/kept-clips/${message.clip.id}/video`)).status === 404, 'the author deleted the video');
  check(!(await call(cookie, 'GET', '/api/v1/chat/history')).some((item) => item.id === message.id), 'the message left the chat with its clip');
  // The clip of the alert check stays, when there was one.
  check(await kept() === before - 1, 'only one kept clip is gone');
}

/** A ready clip kept on the site and shown in the chat as a card (В-121), once, by its author. */
async function checkKeptClip(cookie, job) {
  const path = `${base}/api/v1/clips/${job}/keep`;
  const send = (title, withCookie = true) => fetch(path, { method: 'POST', headers: { ...(withCookie ? { Cookie: cookie } : {}), Origin: base, 'Content-Type': 'application/json' }, body: JSON.stringify({ title }) });
  check((await send('Кліп', false)).status === 401, 'a guest keeps no clip');
  check((await send('   ')).status === 400, 'a clip needs a title');
  check((await send('я'.repeat(101))).status === 400, 'a title of 100 characters at most');
  const answer = await send('Перший кліп');
  check(answer.ok, `the clip is kept: ${answer.status}`);
  const { id } = await answer.json();
  check((await send('Ще раз')).status === 404, 'a clip is kept once');
  const history = await call(cookie, 'GET', '/api/v1/chat/history');
  const card = history.find((message) => message.clip?.id === id);
  check(card && card.text === '🎬 Перший кліп' && card.clip.title === 'Перший кліп' && card.clip.duration_ms === 3500,
    `the card in the chat: ${JSON.stringify(card)}`);
  const frame = await fetch(`${base}/api/v1/kept-clips/${id}/frame`);
  const picture = Buffer.from(await frame.arrayBuffer());
  check(frame.ok && frame.headers.get('content-type') === 'image/jpeg' && picture[0] === 0xff && picture[1] === 0xd8, `the card's frame: ${frame.status}`);
  const video = await fetch(`${base}/api/v1/kept-clips/${id}/video`, { headers: { Range: 'bytes=0-99' } });
  check(video.status === 206 && video.headers.get('content-type') === 'video/mp4' && (await video.arrayBuffer()).byteLength === 100,
    `the kept video in byte ranges: ${video.status}`);
  check((await fetch(`${base}/api/v1/kept-clips/${id + 1000}/video`)).status === 404, 'no such kept clip');
}

/** The card plays the kept clip only when pressed, and nothing of the video loads before. */
async function checkClipCard(page) {
  const asked = [];
  page.on('request', (request) => { if (request.url().includes('/api/v1/kept-clips/') && request.url().endsWith('/video')) asked.push(request.url()); });
  const card = page.locator('#chat .clip-card').first();
  await card.scrollIntoViewIfNeeded();
  await until('the clip card with its frame', async () => card.evaluate((node) => {
    const frame = node.querySelector('.clip-card-frame');
    return Boolean(frame?.complete && frame.naturalWidth > 0 && node.querySelector('.clip-card-length')?.textContent === '0:04');
  }), 20_000);
  check(asked.length === 0, `no video before the press: ${asked.join(', ')}`);
  await card.click();
  await until('the clip to play in the chat', async () => page.evaluate(() => {
    const video = document.querySelector('#chat .clip-card.is-playing video');
    return Boolean(video && video.readyState >= 2 && video.currentTime > 0.2);
  }), 20_000);
  check(asked.length > 0, 'the video loads after the press');
  await page.locator('#chat .clip-card.is-playing').screenshot({ path: join(results, `rewind-${engineName}-clip-card.png`) });
}

/** The paused recording drawn by the sharper enlargement, against the browser's own scaling. */
async function checkUpscale(page) {
  const upscale = await page.evaluate(() => ({
    button: !document.querySelector('#upscale').hidden,
    active: document.querySelector('#upscale-canvas').dataset.active === '1',
    frames: Number(document.querySelector('#upscale-canvas').dataset.frames || 0),
    webgl2: Boolean(document.createElement('canvas').getContext('webgl2')),
  }));
  if (!upscale.webgl2) {
    console.log(`${engineName}: WebGL 2 is not available in this browser; the sharper enlargement was not checked.`);
    check(!upscale.button, 'no enlargement button without WebGL 2');
    return;
  }
  check(upscale.button && upscale.active && upscale.frames > 0, `the sharper enlargement draws: ${JSON.stringify(upscale)}`);
  // The same region of the page with the canvas shown and hidden.
  const clip = await page.locator('#upscale-canvas').boundingBox();
  const drawn = await page.screenshot({ clip });
  await page.evaluate(() => { document.querySelector('#upscale-canvas').style.visibility = 'hidden'; });
  const plain = await page.screenshot({ clip });
  await page.evaluate(() => { document.querySelector('#upscale-canvas').style.visibility = ''; });
  const compare = await page.evaluate(async ([a, b]) => {
    const load = (data) => new Promise((resolve) => { const image = new Image(); image.onload = () => resolve(image); image.src = `data:image/png;base64,${data}`; });
    const [one, two] = await Promise.all([load(a), load(b)]);
    const canvas = document.createElement('canvas');
    canvas.width = one.width; canvas.height = one.height;
    const context = canvas.getContext('2d');
    context.drawImage(one, 0, 0);
    const first = context.getImageData(0, 0, one.width, one.height).data;
    context.drawImage(two, 0, 0, one.width, one.height);
    const second = context.getImageData(0, 0, one.width, one.height).data;
    let difference = 0; let light = 0;
    for (let i = 0; i < first.length; i += 4) {
      difference += Math.abs(first[i] - second[i]) + Math.abs(first[i + 1] - second[i + 1]) + Math.abs(first[i + 2] - second[i + 2]);
      light += first[i] + first[i + 1] + first[i + 2];
    }
    const points = first.length / 4;
    return { difference: difference / points / 3, light: light / points / 3 };
  }, [drawn.toString('base64'), plain.toString('base64')]);
  // The same frame: close to the browser's own scaling, never black or scrambled.
  check(compare.light > 30 && compare.difference < 12, `the enlarged frame against the plain one: ${JSON.stringify(compare)}`);
  writeFileSync(join(results, `rewind-${engineName}-upscaled.png`), drawn);
  writeFileSync(join(results, `rewind-${engineName}-plain.png`), plain);
}

/** The clip panel at the paused moment: offered lengths and heights, the honest note, guests asked to sign in. */
async function checkClipPanel(page, label) {
  await page.locator('#clip').click();
  const panel = page.locator('#clip-panel');
  await panel.waitFor({ state: 'visible' });
  const offered = await panel.locator('select').nth(1).locator('option').allTextContents();
  check(offered[0] === 'Як у записі (720p)' && offered.includes('Збільшити до 1080p') && !offered.includes('Збільшити до 720p'), `the clip qualities: ${offered.join(', ')}`);
  check((await panel.textContent()).includes('справжніх деталей'), 'the clip panel says no real detail is added');
  await panel.getByRole('button', { name: 'Зберегти кліп' }).click();
  await until('the sign-in request', async () => (await panel.textContent()).includes('увійдіть'));
  await panel.scrollIntoViewIfNeeded();
  await page.screenshot({ path: join(results, `rewind-${engineName}-${label}-clip.png`) });
  const wide = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  check(wide <= 0, `the clip panel makes the page scroll sideways by ${wide} px`);
}

/** `until`, but a timeout says what was seen last. */
async function untilSeen(what, probe, timeoutMs) {
  let seen = null;
  try {
    await until(what, async () => { const [done, state] = await probe(); seen = state; return done; }, timeoutMs);
  } catch (error) {
    throw new Error(`${error.message}; last seen: ${JSON.stringify(seen)}`);
  }
}

async function seekTo(page, seconds) {
  await page.evaluate((value) => {
    const seek = document.querySelector('#rewind-seek');
    seek.value = String(value);
    seek.dispatchEvent(new Event('change'));
  }, seconds);
}

/** The complete parts of the recording: their addresses, and the number of one. */
const PARTS = '**/api/v1/rewind/parts/*';
const partNumber = (url) => Number(/\/rewind\/parts\/(\d+)$/.exec(url)?.[1] ?? -1);

async function goBack(browser, label, { checkExtras = false, ...options }) {
  const context = await browser.newContext({ locale: 'uk-UA', ...options });
  const page = await context.newPage();
  const taken = new Set();
  page.on('request', (request) => taken.add(partNumber(request.url())));
  watchConsole(page, `${engineName} ${label}`, problems);
  await page.goto(base);
  await untilSeen('the live picture', async () => {
    const seen = await page.evaluate(() => {
      const live = document.querySelector('#video');
      return { ready: live.readyState, paused: live.paused, bar: !document.querySelector('#rewind-bar').hidden,
        tracks: live.srcObject?.getTracks().map((track) => `${track.kind}:${track.muted ? 'no data' : 'data'}`) };
    });
    return [seen.ready >= 2 && !seen.paused && seen.bar, { ...seen, server: (await rewindState()).reason }];
  }, 30_000);
  // Into a complete part: an ordinary MP4 file.
  await seekTo(page, 1.5);
  await until('the complete part to play', async () => {
    const now = await playerState(page);
    return now.rewound && now.src.includes('/api/v1/rewind/parts/0') && now.ready >= 2 && !now.paused && now.at > 1.5;
  });
  let now = await playerState(page);
  check(now.livePaused, 'the live picture waits while the recording plays');
  check(now.pill === 'Запис: 720p', `the badge: ${now.pill}`);
  check(now.toLive, '«Live» is offered');
  check(await page.locator('.quality').isHidden(), 'no broadcast quality choice while the recording plays');
  if (!checkExtras) check(await page.locator('#upscale').isHidden(), 'no enlargement button where the recording is not enlarged');
  const overlaps = await page.evaluate(() => {
    const shown = [...document.querySelector('#to-live').parentElement.children]
      .filter((item) => item.getClientRects().length && getComputedStyle(item).visibility !== 'hidden')
      .map((item) => ({ id: item.id || item.className, rect: item.getBoundingClientRect() }))
      .filter(({ rect }) => rect.width > 0);
    const found = [];
    for (let i = 1; i < shown.length; i += 1) if (shown[i].rect.left < shown[i - 1].rect.right - 0.5) found.push(`${shown[i - 1].id} / ${shown[i].id}`);
    // A button squeezed narrower than its own text spills over its neighbour.
    for (const item of document.querySelector('#to-live').parentElement.querySelectorAll('button, label')) {
      if (item.getClientRects().length && item.scrollWidth > item.clientWidth + 1) found.push(`${item.id || item.className} spills over`);
    }
    return found;
  });
  check(overlaps.length === 0, `player buttons overlap: ${overlaps.join(', ')}`);
  // Pause while a complete part is still on its way, as over a slow network: it comes and stays paused.
  // The page has not asked for this part yet: what it once played the browser may still hold, and then
  // nothing is on its way. A new part is ready every ten seconds.
  let send = null, asked = false, wanted = -1;
  const held = new Promise((resolve) => { send = resolve; });
  await page.route(PARTS, async (route) => {
    if (partNumber(route.request().url()) === wanted) { asked = true; await held; }
    await route.continue();
  });
  await untilSeen('a part not played yet asked for', async () => {
    const { parts } = await rewindState();
    // On a busy computer a part may play although no request for it was seen here: then it is the next one's turn.
    const playing = await playerState(page);
    if (!asked && playing.ready >= 2) taken.add(partNumber(playing.src));
    if (!asked) wanted = parts.findIndex((_, number) => !taken.has(number));
    // The page learns of a new part a moment later than the server has it.
    if (wanted >= 0 && !asked) { await seekTo(page, parts[wanted].start + 2); await page.waitForTimeout(400); }
    return [asked, { wanted, taken: [...taken], now: await playerState(page) }];
  }, 40_000);
  await page.locator('#player').hover();
  const button = page.locator('#rewind-play');
  // The name also tells the key, «Пауза (K)».
  const named = async () => button.getAttribute('aria-label');
  check((await named()).startsWith('Пауза'), `the button while the part is on its way: ${await named()}`);
  await button.click();
  check(!(await named()).startsWith('Пауза'), 'the pause is seen at once');
  send();
  await untilSeen('the part that came paused', async () => { const seen = await playerState(page); return [partNumber(seen.src) === wanted && seen.ready >= 2 && Math.abs(seen.at - 2) < 0.5, { wanted, ...seen }]; });
  await page.waitForTimeout(500);
  check((await playerState(page)).paused, 'the part began to play though it was paused on its way');
  await page.unroute(PARTS);
  // Then move to minutes no complete part holds yet: the live window through the media source. A paused
  // recording stays paused where it is moved to.
  let target = 0;
  await untilSeen('minutes only the window holds', async () => {
    const fresh = await rewindState();
    const partsEnd = fresh.parts[fresh.parts.length - 1].end;
    const { seekMax } = await playerState(page);
    target = Math.ceil(partsEnd) + 1;
    const pieces = fresh.window?.pieces || [];
    // Clear of the next part, which closes 10 s after the last one.
    return [seekMax - target >= 1 && seekMax - partsEnd < 8, { seekMax, partsEnd, windowEnd: pieces[pieces.length - 1]?.end, parts: fresh.parts.length }];
  }, 40_000);
  await seekTo(page, target);
  await untilSeen('the newest minutes, paused', async () => {
    const current = await playerState(page);
    return [current.src.startsWith('blob:') && current.ready >= 2 && current.paused && Math.abs(current.at - target) < 1.5, current];
  }, 20_000);
  const paused = (await playerState(page)).at;
  await new Promise((resolve) => setTimeout(resolve, 800));
  check(Math.abs((await playerState(page)).at - paused) < 0.05, 'a paused recording stays put');
  if (checkExtras) await checkUpscale(page);
  await checkClipCard(page);
  await checkClipPanel(page, label);
  await page.locator('#rewind-play').click();
  await untilSeen('the newest minutes playing', async () => {
    const current = await playerState(page);
    return [current.src.startsWith('blob:') && !current.paused && current.at > paused + 0.3, current];
  }, 20_000);
  await page.locator('#player').hover();
  await page.screenshot({ path: join(results, `rewind-${engineName}-${label}.png`) });
  const wide = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  check(wide <= 0, `the page scrolls sideways by ${wide} px`);
  // Back to the broadcast.
  await page.locator('#to-live').click();
  let current;
  await until('the broadcast again', async () => {
    current = await playerState(page);
    return !current.rewound && current.hidden && !current.livePaused && !current.pill;
  });
  now = await playerState(page);
  check(!now.toLive, '«Live» goes away at the live edge');
  await context.close();
}

/**
 * The clip buffer (requirements В-119, В-122): the last 30 s in the server's memory at the
 * broadcast's own 720p while the recording is made smaller (360p). Going back into them plays the
 * buffer at 720p and further back the recording at 360p; a clip of the newest seconds keeps 720p.
 * Its pieces come from memory by number; other names are refused.
 */
async function checkBuffer(browser, cookie, options) {
  const view = await call(cookie, 'GET', '/api/v1/admin/recordings');
  const smaller = view.encoders.includes('libx264');
  if (!smaller) console.log(`${engineName}: FFmpeg has no libx264; the recording stays 720p and only the buffer's own path was checked.`);
  const recorded = smaller ? 360 : 720;
  await call(cookie, 'PUT', '/api/v1/admin/recordings', {
    ...view.settings, buffer_seconds: 30,
    quality: smaller ? { ...view.settings.quality, video_encoder: 'libx264', height: 360, video_kbps: 700 } : view.settings.quality,
  });
  await untilSeen('the buffer and a new recording', async () => {
    const state = await rewindState();
    const pieces = state.buffer?.pieces || [];
    return [state.reason === '' && state.parts?.length >= 4 && state.height === recorded && pieces.length && pieces.at(-1).end - pieces[0].start >= 25, state];
  }, 120_000);
  const state = await rewindState();
  const pieces = state.buffer.pieces;
  check(state.buffer.height === 720 && state.buffer.mime.startsWith('video/mp4; codecs="avc1.'), `the buffer: ${JSON.stringify({ ...state.buffer, pieces: pieces.length })}`);
  check(pieces.at(-1).end - pieces[0].start <= 32, `the buffer keeps about 30 s: ${pieces[0].start}..${pieces.at(-1).end}`);
  for (let i = 1; i < pieces.length; i += 1) check(Math.abs(pieces[i].start - pieces[i - 1].end) < 0.01 && pieces[i].seq === pieces[i - 1].seq + 1, 'buffer pieces follow each other');
  const init = await fetch(`${base}/api/v1/rewind/buffer/init.mp4`);
  check(init.ok && init.headers.get('content-type') === 'video/mp4' && init.headers.get('cache-control') === 'no-store', `the buffer's init piece: ${init.status}`);
  check((await fetch(`${base}/api/v1/rewind/buffer/${pieces.at(-1).seq}`)).ok, 'a buffer piece');
  for (const bad of ['999999', '-1', '1.m4s', 'abc', '..%2Finit.mp4', '99999999999999999999999']) {
    check((await fetch(`${base}/api/v1/rewind/buffer/${bad}`)).status === 404, `a buffer piece it does not hold: ${bad}`);
  }
  // The newest seconds as a clip: from memory, at the broadcast's own height.
  const last = pieces.at(-1);
  const newest = await makeClip(cookie, { start: last.end - 4, end: last.end - 1 }, 'buffer');
  check(newest.height === 720 && Math.abs(newest.duration - 3) < 0.6, `the clip from the buffer: ${JSON.stringify(newest)}`);
  const context = await browser.newContext({ locale: 'uk-UA', ...options });
  const page = await context.newPage();
  watchConsole(page, `${engineName} buffer`, problems);
  await page.goto(base);
  await until('the live picture', async () => page.evaluate(() => document.querySelector('#video').readyState >= 2), 30_000);
  // Nobody touches the player: the page asks nothing about rewinding. The controls ask at once.
  let asked = 0;
  page.on('request', (request) => { if (new URL(request.url()).pathname === '/api/v1/rewind') asked += 1; });
  await page.waitForTimeout(500);
  asked = 0;
  await page.waitForTimeout(8000);
  check(asked === 0, `a page nobody touches asked about rewinding ${asked} times in 8 s`);
  await page.locator('#player').hover();
  await until('the question about rewinding when the controls show', async () => asked > 0, 2000);
  await page.locator('#rewind-back').click();
  await untilSeen('the buffer at the broadcast\'s quality', async () => {
    const now = await playerState(page);
    return [now.source === 'buffer' && now.ready >= 2 && !now.paused && now.pill === 'Запис: 720p', now];
  }, 20_000);
  await page.screenshot({ path: join(results, `rewind-${engineName}-buffer.png`) });
  // Further back than the buffer: the recording.
  const earlier = (await rewindState()).buffer.pieces[0].start - 6;
  await seekTo(page, earlier);
  await untilSeen('the recording further back', async () => {
    const now = await playerState(page);
    return [now.source === 'parts' && now.ready >= 2 && now.pill === `Запис: ${recorded}p`, now];
  }, 20_000);
  await page.locator('#to-live').click();
  await until('the broadcast again', async () => !(await playerState(page)).rewound);
  await context.close();
  return newest.id;
}

/** A kept clip as an alert on the OBS page (off until switched on) and as a program's channel event. */
async function checkClipEvent(browser, cookie, job) {
  const alerts = await (await fetch(`${base}/api/v1/alerts/settings`)).json();
  check(alerts.kinds.clip && alerts.kinds.clip.enabled === false, `the clip alert starts off: ${JSON.stringify(alerts.kinds.clip)}`);
  await call(cookie, 'PUT', '/api/v1/admin/alerts', { ...alerts, kinds: { ...alerts.kinds, clip: { ...alerts.kinds.clip, enabled: true } } });
  const { secret } = await call(cookie, 'POST', '/api/v1/admin/app-tokens', { name: 'RustTheater' });
  const frames = [];
  const program = new WebSocket(`${base.replace('http', 'ws')}/api/v1/app/events`, { headers: { Authorization: `Bearer ${secret}` } });
  program.onmessage = (message) => frames.push(JSON.parse(message.data));
  await until('the program\'s hello', async () => frames.some((frame) => frame.t === 'hello'));
  check(frames.find((frame) => frame.t === 'hello').api_version >= 4, `the program API names the clip kind: ${JSON.stringify(frames[0])}`);
  const context = await browser.newContext({ viewport: { width: 1280, height: 720 } });
  const overlay = await context.newPage();
  watchConsole(overlay, `${engineName} alerts`, problems);
  const socket = overlay.waitForEvent('websocket');
  await overlay.goto(`${base}/alerts?duration=4`);
  await socket;
  await new Promise((resolve) => setTimeout(resolve, 1000));
  const { id } = await call(cookie, 'POST', `/api/v1/clips/${job}/keep`, { title: 'Кліп для сповіщення' });
  await until('the clip alert', async () => overlay.evaluate(() => [...document.querySelectorAll('.alert-card')]
    .some((card) => card.textContent.includes('показує кліп') && card.textContent.includes('Кліп для сповіщення'))), 20_000);
  await overlay.screenshot({ path: join(results, `rewind-${engineName}-clip-alert.png`) });
  await until('the program\'s clip event', async () => frames.some((frame) => frame.t === 'channel_event' && frame.event.kind === 'clip'));
  const { event } = frames.find((frame) => frame.t === 'channel_event' && frame.event.kind === 'clip');
  check(event.platform === 'syrnykcast' && event.name === 'Стример' && event.text === 'Кліп для сповіщення' && event.clip.id === id
    && event.clip.video === `/api/v1/kept-clips/${id}/video` && event.clip.duration_ms > 2000, `the program's clip event: ${JSON.stringify(event)}`);
  program.close();
  await context.close();
  await call(cookie, 'PUT', '/api/v1/admin/alerts', alerts);
}

/**
 * The recordings page (В-733, В-734): the sharper enlargement where the recording is drawn bigger
 * than it is, and a clip saved through the panel by a signed-in viewer — the file the browser
 * downloads, by ffprobe. The desktop saves it as recorded, the phone makes it taller.
 */
async function checkRecordingPage(browser, cookie, label, options) {
  // The first recording, made at the broadcast's own 720p.
  const { recordings } = await call(cookie, 'GET', '/api/v1/recordings');
  const recording = recordings[recordings.length - 1];
  const { parts } = await call(cookie, 'GET', `/api/v1/recordings/${recording.id}/parts`);
  const context = await browser.newContext({ locale: 'uk-UA', ...options });
  await context.addCookies([{ name: cookie.split('=')[0], value: cookie.split('=').slice(1).join('='), url: base }]);
  const page = await context.newPage();
  watchConsole(page, `${engineName} recordings ${label}`, problems);
  await page.goto(`${base}/recordings?id=${recording.id}`);
  const position = () => page.evaluate((starts) => {
    const video = document.querySelector('#video');
    const part = Number((video.currentSrc || video.src).split('/').pop());
    return { ready: video.readyState, at: (starts[part] ?? NaN) + video.currentTime };
  }, parts.map((part) => part.start));
  await until('the recording', async () => (await position()).ready >= 2, 30_000);
  // A moment in the second part: the clip crosses the border between the first two.
  const end = PART_SECONDS + 2;
  await page.evaluate((seconds) => {
    const seek = document.querySelector('#seek');
    seek.value = String(seconds);
    seek.dispatchEvent(new Event('change'));
  }, end);
  await untilSeen('the moment', async () => { const now = await position(); return [now.ready >= 2 && Math.abs(now.at - end) < 0.5, now]; }, 15_000);
  const webgl2 = await page.evaluate(() => Boolean(document.createElement('canvas').getContext('webgl2')));
  const upscale = () => page.evaluate(() => ({
    button: !document.querySelector('#upscale').hidden,
    pressed: document.querySelector('#upscale').getAttribute('aria-pressed'),
    active: document.querySelector('#upscale-canvas').dataset.active === '1',
    frames: Number(document.querySelector('#upscale-canvas').dataset.frames || 0),
    saved: localStorage.getItem('syrnyk-upscale'),
  }));
  if (label === 'desktop' && webgl2) {
    // 720p in a frame twice as dense as the page: enlarged, so the sharper enlargement draws.
    await untilSeen('the sharper enlargement', async () => { const now = await upscale(); return [now.button && now.active && now.frames > 0, now]; }, 15_000);
    await page.locator('#upscale').click();
    await untilSeen('the plain enlargement', async () => { const now = await upscale(); return [now.pressed === 'false' && !now.active && now.saved === '0', now]; }, 5000);
    await page.locator('#upscale').click();
    await untilSeen('the sharper enlargement again', async () => { const now = await upscale(); return [now.pressed === 'true' && now.active && now.saved === '1', now]; }, 5000);
  } else {
    // A phone shows the 720p recording smaller: nothing to enlarge, no button.
    const now = await upscale();
    check(!now.button && !now.active && await page.locator('#upscale-note').isHidden(), `no enlargement on a ${label} screen: ${JSON.stringify(now)}`);
  }
  await page.locator('#clip').click();
  const panel = page.locator('#clip-panel');
  await panel.waitFor({ state: 'visible' });
  await panel.locator('#clip-length').selectOption('15');
  const offered = await panel.locator('#clip-height option').allTextContents();
  check(offered[0] === 'Як у записі (720p)' && offered.includes('Збільшити до 1440p') && !offered.includes('Збільшити до 720p'), `the clip qualities: ${offered.join(', ')}`);
  const range = await panel.locator('.clip-range').textContent();
  check(/^Від 0:00 до 0:1[12]$/.test(range), `the clip range: ${range}`);
  const taller = label === 'desktop' ? null : 1080;
  if (taller) await panel.locator('#clip-height').selectOption(String(taller));
  check((await panel.locator('.note').isVisible()) === Boolean(taller), 'the honest note shows only for a taller clip');
  const [download] = await Promise.all([
    page.waitForEvent('download', { timeout: 120_000 }),
    panel.getByRole('button', { name: 'Зберегти кліп' }).click(),
  ]);
  const name = download.suggestedFilename();
  check(/^clip-[\w-]+-\d+\.mp4$/.test(name), `the downloaded clip's name: ${name}`);
  const file = join(dataDir, `clip-page-${label}.mp4`);
  await download.saveAs(file);
  const made = probe(file);
  // 0:00 to 0:12 of the recording; copied pictures may add up to a second before the start.
  check(made.height === (taller || 720) && made.duration > 11.5 && made.duration < 13.3, `the downloaded clip: ${JSON.stringify(made)}`);
  const status = await panel.locator('.clip-status').textContent();
  check(status.startsWith('Кліп готовий') && await panel.getByRole('link', { name: 'Завантажити ще раз' }).isVisible(), `the clip status: ${status}`);
  await panel.scrollIntoViewIfNeeded();
  await page.screenshot({ path: join(results, `rewind-${engineName}-recordings-${label}.png`) });
  const wide = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  check(wide <= 0, `the recordings page scrolls sideways by ${wide} px`);
  await context.close();
}

async function explainWithoutRecordings(browser, cookie) {
  const view = await call(cookie, 'GET', '/api/v1/admin/recordings');
  // Recordings off, the buffer on: going back within its last seconds still works.
  await call(cookie, 'PUT', '/api/v1/admin/recordings', { ...view.settings, enabled: false });
  await untilSeen('the buffer alone', async () => {
    const state = await rewindState();
    const pieces = state.buffer?.pieces || [];
    return [state.reason === '' && !state.parts.length && !state.window && pieces.length && pieces.at(-1).end - pieces[0].start >= 14, state];
  }, 60_000);
  {
    const context = await browser.newContext({ locale: 'uk-UA', viewport: { width: 390, height: 844 } });
    const page = await context.newPage();
    watchConsole(page, `${engineName} buffer alone`, problems);
    await page.goto(base);
    await until('the live picture', async () => page.evaluate(() => document.querySelector('#video').readyState >= 2), 30_000);
    await page.locator('#rewind-back').click();
    await untilSeen('the buffer without a recording', async () => {
      const now = await playerState(page);
      return [now.source === 'buffer' && now.ready >= 2 && now.pill === 'Запис: 720p' && now.seekMax <= 40, now];
    }, 20_000);
    await page.locator('#to-live').click();
    await until('the broadcast again', async () => !(await playerState(page)).rewound);
    await context.close();
  }
  await call(cookie, 'PUT', '/api/v1/admin/recordings', { ...view.settings, enabled: false, buffer_seconds: 0 });
  check((await rewindState()).reason === 'off', 'recordings and the buffer off: no going back');
  const context = await browser.newContext({ locale: 'uk-UA', viewport: { width: 390, height: 844 } });
  const page = await context.newPage();
  watchConsole(page, `${engineName} off`, problems);
  await page.goto(base);
  await until('the live picture', async () => page.evaluate(() => document.querySelector('#video').readyState >= 2), 30_000);
  check(await page.locator('#rewind-bar').isHidden(), 'no timeline without recordings');
  await page.locator('#rewind-back').click();
  const note = page.locator('#rewind-note');
  await note.waitFor({ state: 'visible' });
  const text = await note.textContent();
  check(text.includes('«Записи етерів»') && text.includes('«Етер»'), `the explanation: ${text}`);
  check(!(await playerState(page)).rewound, 'nothing to go back to');
  await page.screenshot({ path: join(results, `rewind-${engineName}-off.png`) });
  await context.close();
}

/**
 * A browser that receives the video and has no decoder for it, as Firefox in its first minutes: the
 * sound plays, no picture comes, and the page takes the backup way.
 */
async function checkNoDecoder(browser, withBackup, how) {
  const context = await browser.newContext({ locale: 'uk-UA', viewport: { width: 1280, height: 800 } });
  const page = await context.newPage();
  watchConsole(page, 'no decoder', problems);
  await withoutDecoder(page, how);
  if (!withBackup) await page.addInitScript(() => { window.MediaSource.isTypeSupported = () => false; });
  await page.goto(base);
  const seen = () => page.evaluate(() => {
    const backup = document.getElementById('rewind-video');
    return { time: backup?.currentTime || 0, width: backup?.videoWidth || 0, note: document.getElementById('rewind-note')?.textContent || '',
      message: document.querySelector('#player-message:not([hidden])')?.textContent || '' };
  });
  if (withBackup) {
    await until('the picture by the backup way', async () => { const { time, width, note } = await seen(); return time > 1 && width === 1280 && /H\.264.*запасним шляхом/.test(note); }, 40_000)
      .catch(async (error) => { throw new Error(`${error.message}: ${JSON.stringify(await seen())}`); });
  } else {
    await until('the words about the missing decoder', async () => (await seen()).message.includes('H.264'), 40_000)
      .catch(async (error) => { throw new Error(`${error.message}: ${JSON.stringify(await seen())}`); });
  }
  await page.screenshot({ path: join(results, `rewind-${engineName}-no-${how || 'decoder'}-${withBackup ? 'backup' : 'words'}.png`) });
  await context.close();
}

/**
 * A format this browser does not take over WebRTC (a Firefox viewer and H.264 High): the page says so,
 * goes the backup way, and returns when the server's own qualities, which everybody plays, are there. B-frames
 * send it the same way, although the browser does show a picture of them now and then.
 */
async function checkWayBack(browser) {
  const context = await browser.newContext({ locale: 'uk-UA' });
  const page = await context.newPage();
  await page.goto(base);
  const { words, note, hidden, calls, jerky } = await page.evaluate(async () => {
    const { Player } = await import('/assets/player.js');
    const seen = [];
    const parts = Object.fromEntries(['video', 'message', 'latency'].map((name) => [name, document.createElement(name === 'video' ? 'video' : 'p')]));
    const player = new Player({ ...parts, onFallback: () => seen.push('backup'), onDirect: () => seen.push('direct') });
    player.connect = () => seen.push('connect');
    Object.assign(player, { wanted: true, pc: { close() {} } });
    player.setUnplayable({ codec: 'H.264 High', lacking: false });
    const said = player.message.textContent;
    for (let look = 0; look < 6; look += 1) await player.readStats();
    const during = { note: player.fallbackWords(), hidden: player.message.hidden };
    player.setUnplayable({ codec: 'H.264 High', lacking: false });
    player.setUnplayable(null);
    const calls = [...seen];
    Object.defineProperty(parts.video, 'videoWidth', { value: 1280 });
    Object.assign(player, { pc: { close() {} } });
    player.setUnplayable({ codec: 'H.264', lacking: false, jerky: true });
    const jerky = [player.message.textContent];
    for (let look = 0; look < 3; look += 1) await player.readStats();
    jerky.push(player.fallbackWords(), seen.at(-1));
    return { words: said, ...during, calls, jerky };
  });
  check(/не відтворює.*H\.264 High/.test(words) && /H\.264 High.*запасним шляхом/.test(note) && hidden, `the words about a format: ${JSON.stringify([words, note, hidden])}`);
  check(calls.join() === 'backup,direct,connect', `the way there and back: ${calls}`);
  check(/B-кадри.*в OBS/.test(jerky[0]) && /B-кадри.*запасним шляхом/.test(jerky[1]) && jerky[2] === 'backup', `the way of B-frames: ${JSON.stringify(jerky)}`);
  await context.close();
}

/** Whether this browser shows the broadcast itself; one without H.264 for WebRTC takes the backup way. */
async function showsDirectly(browser) {
  const context = await browser.newContext({ locale: 'uk-UA' });
  if (process.env.NO_DECODER) await withoutDecoder(context);
  const page = await context.newPage();
  await page.goto(base);
  const way = await livePicture(page);
  await context.close();
  if (way === 'backup') skip(`перемотування прямого етеру в ${engineName}: браузер не має H.264 для WebRTC, картинка йде запасним шляхом`);
  return way === 'direct';
}

async function main() {
  startProcess(children, process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast'), ['serve', '--config', configPath], { env: { ...process.env, RUST_LOG: 'warn' } });
  await until('the server', async () => (await fetch(`${base}/healthz`)).ok);
  const cookie = await createOwner();
  const view = await call(cookie, 'GET', '/api/v1/admin/recordings');
  // Recordings start off; the last minutes in memory start on and wait for a broadcast.
  check(!view.settings.enabled && view.settings.buffer_seconds === 90 && view.settings.clips_gb === 20 && view.settings.clips_per_day === 5
    && view.kept_clips.count === 0, `the defaults: ${JSON.stringify(view)}`);
  check((await rewindState()).reason === 'waiting', 'no broadcast yet: nothing to go back to');
  // The owner's own disk may have less than the default 50 GB free; the test asks for 1 GB. The
  // buffer is off at first: going back then uses the recording's own live window.
  await call(cookie, 'PUT', '/api/v1/admin/recordings', { ...view.settings, enabled: true, min_free_gb: 1, part_seconds: PART_SECONDS, buffer_seconds: 0 });
  const { stream_key: key } = await call(cookie, 'GET', '/api/v1/admin/overview');
  publishTestVideo((program, args) => startProcess(children, program, args), base, key);
  await until('two complete parts and the window', async () => {
    const state = await rewindState();
    return state.parts?.length >= 2 && state.window?.pieces?.length >= 3;
  }, 60_000);
  await checkServer();
  await checkClips(cookie);
  const engine = process.env.FIREFOX ? firefox : chromium;
  // Playwright's Chromium sends WebRTC through proxies only; a viewer at home uses plain UDP.
  const browser = openBrowser = await engine.launch(process.env.FIREFOX
    ? { executablePath: process.env.FIREFOX, firefoxUserPrefs: { 'media.autoplay.default': 0 } }
    : { executablePath: process.env.CHROMIUM || '/usr/bin/chromium', ignoreDefaultArgs: ['--force-webrtc-ip-handling-policy=disable_non_proxied_udp'],
      args: ['--autoplay-policy=no-user-gesture-required', '--force-webrtc-ip-handling-policy=default'] });
  const phone = engineName === 'firefox' ? { viewport: { width: 390, height: 844 } } : { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true };
  const direct = await showsDirectly(browser);
  if (direct) {
    await goBack(browser, 'phone', phone);
    // Twice the pixels: the 720p recording is enlarged on this screen.
    await goBack(browser, 'desktop', { viewport: { width: 1366, height: 900 }, deviceScaleFactor: 2, checkExtras: true });
    await checkClipEvent(browser, cookie, await checkBuffer(browser, cookie, phone));
  }
  if (engineName !== 'firefox' && direct) await Promise.all([checkNoDecoder(browser, true), checkNoDecoder(browser, false), checkNoDecoder(browser, true, 'codec'), checkNoDecoder(browser, false, 'codec'), checkWayBack(browser)]);
  if (direct) await explainWithoutRecordings(browser, cookie);
  else await call(cookie, 'PUT', '/api/v1/admin/recordings', { ...view.settings, min_free_gb: 1, enabled: false, buffer_seconds: 0 });
  // Switching the buffer on and recordings off completed two recordings: they are now on the
  // recordings page.
  await until('the completed recordings', async () => (await call(cookie, 'GET', '/api/v1/recordings')).recordings.length === (direct ? 2 : 1), 30_000);
  await checkRecordingPage(browser, cookie, 'desktop', { viewport: { width: 1366, height: 900 }, deviceScaleFactor: 2 });
  await checkRecordingPage(browser, cookie, 'phone', phone);
  await checkGoneCard(browser);
  await checkAuthorDeletes(cookie);
  await checkNoSpace(cookie);
  await browser.close();
  check(problems.length === 0, `browser errors:\n${problems.join('\n')}`);
  console.log(`Перемотування етеру в ${engineName}: усе гаразд.`);
}

try {
  await main();
} catch (error) {
  console.error(`rewind (${engineName}): ${error.message}`);
  if (problems.length) console.error(problems.join('\n'));
  for (const child of children) if (child.log) console.error(child.log.slice(-1500));
  process.exitCode = 1;
} finally {
  await openBrowser?.close().catch(() => {});
  for (const child of children) child.kill('SIGKILL');
  await removeFolder(dataDir);
}
