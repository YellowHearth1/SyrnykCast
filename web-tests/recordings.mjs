// Stream recordings (requirements В-708, В-711) through the real path: FFmpeg publishes over WHIP
// for about 18 s, the server records the stream in parts of 4 s, and the recordings page plays
// the parts on one timeline, jumps across them and moves on to the next part by itself, at
// phone and desktop width. The owner's card shows the estimate and the list. One engine per run:
// `FIREFOX=<path> node recordings.mjs` for Firefox, Chromium otherwise.
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, firefox } from 'playwright-core';
import { check, until, startProcess, watchConsole, publishTestVideo, removeFolder } from './support.mjs';

const engineName = process.env.FIREFOX ? 'firefox' : 'chromium';
const root = fileURLToPath(new URL('..', import.meta.url));
const results = join(root, 'web-tests', 'test-results');
const port = Number(process.env.PORT || (engineName === 'firefox' ? 18790 : 18780));
const base = `http://localhost:${port}`;
const password = 'довгий пароль для перевірки';
const PART_SECONDS = 4;
// Not a whole number of parts: at 20 s the last one could hold a single picture, and the jump into it
// ended in the part before.
const PUBLISH_MS = 18_000;

mkdirSync(results, { recursive: true });
// An 18-second recording at 2.5 Mbit/s is about 6 MB, small enough for the memory-backed /tmp.
const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-recordings-'));
const configPath = join(dataDir, 'config.toml');
writeFileSync(configPath, `base_url = "${base}"\nbind = "127.0.0.1:${port}"\ndata_dir = "${join(dataDir, 'data')}"\ntrusted_proxy = false\n[media]\nudp_bind = "127.0.0.1:${port + 109}"\n`);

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

/** Records one stream of about 18 s and returns the recording and its parts. */
async function recordOneStream(cookie) {
  const view = await call(cookie, 'GET', '/api/v1/admin/recordings');
  check(view.settings.enabled === false, 'recordings must start switched off');
  // The owner's own disk may have less than the default 50 GB free; the test asks for 1 GB.
  await call(cookie, 'PUT', '/api/v1/admin/recordings', { ...view.settings, enabled: true, min_free_gb: 1, part_seconds: PART_SECONDS });
  const { stream_key: key } = await call(cookie, 'GET', '/api/v1/admin/overview');
  const ffmpeg = publishTestVideo((program, args) => startProcess(children, program, args), base, key);
  await until('the recording to start', async () => (await call(cookie, 'GET', '/api/v1/admin/recordings')).state?.state === 'recording', 20_000);
  await new Promise((resolve) => setTimeout(resolve, PUBLISH_MS));
  ffmpeg.kill('SIGINT');
  let recordings = [];
  await until('the recording in the list', async () => {
    ({ recordings } = await call(cookie, 'GET', '/api/v1/recordings'));
    return recordings.length === 1;
  }, 30_000);
  const recording = recordings[0];
  const { parts, duration } = await call(cookie, 'GET', `/api/v1/recordings/${recording.id}/parts`);
  check(parts.length >= 4, `parts of ${PART_SECONDS} s: ${JSON.stringify(parts)}`);
  check(duration > 13 && duration < 23, `the recording lasts ${duration} s`);
  for (let i = 1; i < parts.length; i += 1) check(Math.abs(parts[i].start - parts[i - 1].end) < 0.01, `a gap between parts ${i - 1} and ${i}`);
  return { recording, parts, duration };
}

/** One range of bytes, a range past the end, and the whole file. */
async function checkRanges(id) {
  const url = `${base}/api/v1/recordings/${id}/parts/0`;
  const whole = await fetch(url);
  check(whole.status === 200 && whole.headers.get('accept-ranges') === 'bytes', `whole part: ${whole.status}`);
  const length = Number(whole.headers.get('content-length'));
  check(whole.headers.get('content-encoding') === null, 'a video part is never compressed');
  check((await whole.arrayBuffer()).byteLength === length, 'the whole part arrives');
  const part = await fetch(url, { headers: { Range: 'bytes=100-199' } });
  check(part.status === 206 && part.headers.get('content-range') === `bytes 100-199/${length}`, `range: ${part.status} ${part.headers.get('content-range')}`);
  check((await part.arrayBuffer()).byteLength === 100, 'a hundred bytes arrive');
  const past = await fetch(url, { headers: { Range: `bytes=${length}-` } });
  check(past.status === 416 && past.headers.get('content-range') === `bytes */${length}`, `past the end: ${past.status}`);
  check((await fetch(`${base}/api/v1/recordings/${id}/parts/999`)).status === 404, 'a missing part is 404');
}

const state = (page) => page.evaluate(() => {
  const video = document.querySelector('#video');
  const src = video.currentSrc || video.src;
  return { part: Number(src.split('/').pop()), at: video.currentTime, ready: video.readyState, paused: video.paused, time: document.querySelector('#time').textContent };
});

async function watchAndJump(browser, { recording, parts, duration }, label, options) {
  const context = await browser.newContext({ locale: 'uk-UA', ...options });
  const page = await context.newPage();
  watchConsole(page, `${engineName} ${label}`, problems);
  await page.goto(`${base}/recordings?id=${recording.id}`);
  await page.locator('#watch').waitFor();
  await until('the first part to load', async () => (await state(page)).ready >= 1);
  check((await page.locator('.recording-item').count()) === 1, 'one recording in the list');
  // Jump into the last part from the first one.
  const target = Math.floor(parts[parts.length - 1].start + 1);
  await page.evaluate((seconds) => {
    const seek = document.querySelector('#seek');
    seek.value = String(seconds);
    seek.dispatchEvent(new Event('change'));
  }, target);
  await until('the jump into the last part', async () => {
    const now = await state(page);
    return now.part === parts.length - 1 && now.ready >= 2 && Math.abs(parts[now.part].start + now.at - target) < 1;
  });
  // Play the end of the second part and move on to the third by itself.
  await page.locator('#mute').click();
  const nearEnd = parts[1].end - 0.7;
  await page.evaluate((seconds) => {
    const seek = document.querySelector('#seek');
    seek.value = String(seconds);
    seek.dispatchEvent(new Event('change'));
  }, nearEnd);
  await page.locator('#play').click();
  await until('the next part to play by itself', async () => {
    const now = await state(page);
    return now.part === 2 && !now.paused && now.at > 0.2;
  }, 15_000);
  const shown = (await state(page)).time;
  check(shown.endsWith(`/ 0:${String(Math.floor(duration)).padStart(2, '0')}`), `the timeline shows the whole recording: ${shown}`);
  const wide = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  check(wide <= 0, `the page scrolls sideways by ${wide} px`);
  await page.screenshot({ path: join(results, `recordings-${engineName}-${label}.png`), fullPage: true });
  await context.close();
}

async function ownerCard(browser, cookie, label, options) {
  const context = await browser.newContext({ locale: 'uk-UA', ...options });
  await context.addCookies([{ name: cookie.split('=')[0], value: cookie.split('=').slice(1).join('='), url: base }]);
  const page = await context.newPage();
  watchConsole(page, `${engineName} card ${label}`, problems);
  await page.goto(`${base}/admin#stream`);
  const card = page.locator('#recordings');
  await card.getByText('Записувати кожен етер').waitFor();
  check(await card.locator('input[type=checkbox]').first().isChecked(), 'the switch shows recordings on');
  check((await card.locator('.recording-admin-list li').count()) === 1, 'the card lists the recording');
  // Choosing 360p with rich sound gives the estimate before any stream: 700 + 320 kbit/s, the
  // bitrate of the broadcast's own 360p layer (В-733: the recording offers the broadcast's steps).
  const video = card.locator('select').first();
  const encoders = await video.locator('option').evaluateAll((options) => options.map((option) => option.value));
  if (encoders.includes('libx264')) {
    await video.selectOption('libx264');
    await card.locator('label', { hasText: 'Роздільна здатність' }).locator('select').selectOption('360');
    check(await card.locator('label', { hasText: 'Бітрейт відео' }).locator('input').inputValue() === '700', 'the bitrate follows the height');
    await card.locator('label', { hasText: /^Звук/ }).locator('select').selectOption('aac');
    await card.locator('label', { hasText: 'Бітрейт звуку' }).locator('select').selectOption('320');
    await card.getByRole('button', { name: 'Зберегти', exact: true }).click();
    await card.getByText('Година запису ≈ 0,5 ГБ').waitFor();
    const saved = await call(cookie, 'GET', '/api/v1/admin/recordings');
    check(saved.settings.quality.height === 360 && saved.settings.quality.audio_kbps === 320, `saved quality: ${JSON.stringify(saved.settings.quality)}`);
  }
  const wide = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  check(wide <= 0, `the panel scrolls sideways by ${wide} px`);
  await card.screenshot({ path: join(results, `recordings-card-${engineName}-${label}.png`) });
  await context.close();
}

async function main() {
  startProcess(children, process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast'), ['serve', '--config', configPath], { env: { ...process.env, RUST_LOG: 'warn' } });
  await until('the server', async () => (await fetch(`${base}/healthz`)).ok);
  const cookie = await createOwner();
  const made = await recordOneStream(cookie);
  await checkRanges(made.recording.id);
  const engine = process.env.FIREFOX ? firefox : chromium;
  const browser = openBrowser = await engine.launch(process.env.FIREFOX ? { executablePath: process.env.FIREFOX } : { executablePath: process.env.CHROMIUM || '/usr/bin/chromium' });
  const phone = engineName === 'firefox' ? { viewport: { width: 390, height: 844 } } : { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true };
  const desktop = { viewport: { width: 1366, height: 900 } };
  await watchAndJump(browser, made, 'phone', phone);
  await watchAndJump(browser, made, 'desktop', desktop);
  await ownerCard(browser, cookie, 'phone', phone);
  await ownerCard(browser, cookie, 'desktop', desktop);
  await browser.close();
  check(problems.length === 0, `browser errors:\n${problems.join('\n')}`);
  console.log(`Записи етерів у ${engineName}: усе гаразд (${made.parts.length} частин, ${made.duration.toFixed(1)} с).`);
}

try {
  await main();
} catch (error) {
  console.error(`recordings (${engineName}): ${error.message}`);
  if (problems.length) console.error(problems.join('\n'));
  for (const child of children) if (child.log) console.error(child.log.slice(-1500));
  process.exitCode = 1;
} finally {
  await openBrowser?.close().catch(() => {});
  for (const child of children) child.kill('SIGKILL');
  await removeFolder(dataDir);
}
