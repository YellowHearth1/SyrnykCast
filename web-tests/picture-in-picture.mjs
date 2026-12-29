// Picture in picture and listening with the screen off (requirement В-583), on the real path:
// FFmpeg publishes over WHIP, the browser plays over WHEP. While the small window is open the
// picture keeps coming; when nobody can see the page the server sends only the sound; when the page
// is seen again the picture comes back. A browser without the picture-in-picture API for pages
// must keep the site's button hidden.
//
// Run after `cargo build -p syrnykcast`: node picture-in-picture.mjs [chromium|firefox]
// (Firefox: FIREFOX=/path/to/the Playwright build of Firefox). With REAL_WINDOWS=1 inside a Wayland
// desktop (a headless compositor works too) the browser opens real windows, the page is hidden
// by switching tabs and the desktop is photographed with grim; otherwise the browser runs without
// windows. In both cases the test sets the page's visibility (see `visibility`).
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, firefox } from 'playwright-core';
import { check, until, startProcess, watchConsole, publishTestVideo, livePicture, skip, withoutDecoder } from './support.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const results = join(root, 'web-tests', 'test-results');
const port = Number(process.env.PORT || (process.argv[2] === 'firefox' ? 18680 : 18580));
const base = `http://localhost:${port}`;
const password = 'довгий пароль для перевірки';
const TITLE = 'Вечірнє проходження';
const realWindows = process.env.REAL_WINDOWS === '1';
const engine = process.argv[2] === 'firefox' ? 'firefox' : 'chromium';
// The player waits 15 s before dropping the picture; a little more covers the timers of a hidden tab.
const HIDDEN_WAIT_MS = 19000;
// Over 2.5 s a 2.5 Mbit/s picture brings about 780 KB; without the picture only stray packets come.
const FLOW_MS = 2500;
const PICTURE_BYTES = 150_000;
const NO_PICTURE_BYTES = 30_000;

if (realWindows) check(Boolean(process.env.WAYLAND_DISPLAY), 'REAL_WINDOWS=1 needs a Wayland desktop');
mkdirSync(results, { recursive: true });
const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-pip-'));
const configPath = join(dataDir, 'config.toml');
writeFileSync(configPath, `base_url = "${base}"\nbind = "127.0.0.1:${port}"\ndata_dir = "${join(dataDir, 'data')}"\ntrusted_proxy = false\n[media]\nudp_bind = "0.0.0.0:${port + 109}"\n`);

const children = [];
const problems = [];
let openBrowser = null;
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const start = (program, args) => startProcess(children, program, args, { env: { ...process.env, RUST_LOG: 'warn' } });

async function createOwner() {
  const code = readFileSync(join(dataDir, 'data', 'setup-code'), 'utf8');
  const headers = { 'Content-Type': 'application/json', Origin: base };
  const setup = await fetch(`${base}/api/v1/setup`, { method: 'POST', headers, body: JSON.stringify({ code, display_name: 'Олена', password }) });
  check(setup.ok, `setup failed: ${setup.status}`);
  return setup.headers.get('set-cookie').split(';')[0];
}

const ownerApi = (cookie, path, method = 'GET', body) => fetch(`${base}${path}`, {
  method, headers: { Cookie: cookie, Origin: base, ...(body ? { 'Content-Type': 'application/json' } : {}) }, body: body ? JSON.stringify(body) : undefined,
}).then(async (response) => { check(response.ok, `${method} ${path}: ${response.status} ${await response.clone().text()}`); return response.json(); });

/** Bytes of one kind that came in over FLOW_MS, summed over the page's open connections. */
async function flow(page, kind) {
  const bytes = () => page.evaluate(async (wanted) => {
    let total = 0;
    for (const peer of window.testPeers) {
      if (peer.connectionState === 'closed') continue;
      for (const entry of (await peer.getStats()).values()) if (entry.type === 'inbound-rtp' && entry.kind === wanted) total += entry.bytesReceived;
    }
    return total;
  }, kind);
  const before = await bytes();
  await sleep(FLOW_MS);
  return (await bytes()) - before;
}

/**
 * Hides the page and shows it again. Playwright keeps every tab of its browsers active, so the
 * page's visibility is always set by the test; with real windows another tab is opened and brought
 * to the front as well, so the photographs show what a viewer would see.
 */
function visibility(context, page) {
  let other = null;
  const set = (hidden) => page.evaluate((value) => { window.testHidden = value; document.dispatchEvent(new Event('visibilitychange')); }, hidden);
  return {
    async hide() {
      if (realWindows && other) {
        await other.bringToFront();
      } else if (realWindows) {
        // A link opened by a click becomes a tab in the same window, as when a viewer opens another
        // site; a new page from Playwright would be a separate window.
        const opened = context.waitForEvent('page');
        await page.evaluate(() => document.body.append(Object.assign(document.createElement('a'),
          { id: 'test-tab', href: 'about:blank', target: '_blank', textContent: '·', style: 'position:fixed;top:0;left:0;z-index:99999' })));
        await page.click('#test-tab');
        other = await opened;
        await page.evaluate(() => document.querySelector('#test-tab').remove());
      }
      await set(true);
    },
    async show() {
      if (realWindows) await page.bringToFront();
      await set(false);
    },
  };
}

function photograph(name) {
  if (realWindows) execFileSync('grim', [join(results, name)]);
}

async function testViewer(browser) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'uk-UA' });
  await context.addInitScript(() => {
    // The test reads the player's connections; the player itself is not changed.
    window.testPeers = [];
    const Native = window.RTCPeerConnection;
    window.RTCPeerConnection = function TestPeer(...args) { const peer = new Native(...args); window.testPeers.push(peer); return peer; };
    window.RTCPeerConnection.prototype = Native.prototype;
    Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => (window.testHidden ? 'hidden' : 'visible') });
  });
  if (process.env.NO_DECODER) await withoutDecoder(context);
  const page = await context.newPage();
  watchConsole(page, 'viewer', problems);
  const qualities = [];
  page.on('request', (request) => {
    if (request.method() === 'POST' && /\/whep\/[^/]+\/quality$/.test(new URL(request.url()).pathname)) qualities.push(JSON.stringify(request.postDataJSON().quality));
  });
  await page.goto(base);
  const way = await livePicture(page)
    .catch(async (error) => {
      const state = await page.evaluate(() => { const video = document.querySelector('#video'); return { width: video.videoWidth, ready: video.readyState, time: video.currentTime, peers: window.testPeers.map((peer) => peer.connectionState) }; });
      throw new Error(`${error.message}: ${JSON.stringify(state)}`);
    });
  // The backup way has a player of its own: no small window, and the sound of a hidden page goes on.
  if (way === 'backup') return null;
  check(await page.evaluate(() => navigator.mediaSession?.metadata?.title) === TITLE, 'the lock screen does not get the stream title');
  check((await flow(page, 'video')) > PICTURE_BYTES, 'the picture does not come in at the start');
  const view = visibility(context, page);

  const pipWorks = await page.evaluate(() => document.pictureInPictureEnabled);
  if (realWindows) check(pipWorks, 'Chromium with windows says it cannot do picture in picture');
  check(await page.isVisible('#pip') === pipWorks, 'the picture-in-picture button is shown where the browser cannot do it, or hidden where it can');
  if (pipWorks) {
    await page.hover('#player');
    await page.screenshot({ path: join(results, `pip-button-${engine}.png`) });
    await page.click('#pip');
    await until('the small window', () => page.evaluate(() => document.pictureInPictureElement?.id === 'video'), 10000);
    check(await page.getAttribute('#pip', 'aria-pressed') === 'true', 'the button does not show that the small window is open');
    await sleep(1000);
    photograph(`pip-wayland-${engine}.png`);
    const asked = qualities.length;
    await view.hide();
    await sleep(HIDDEN_WAIT_MS);
    check(!qualities.slice(asked).includes('"audio"'), 'the picture was dropped while the small window was open');
    check((await flow(page, 'video')) > PICTURE_BYTES, 'the small window gets no picture while the page is hidden');
    photograph(`pip-wayland-hidden-${engine}.png`);
    await page.evaluate(() => document.exitPictureInPicture());
    await until('the small window closed', () => page.evaluate(() => !document.pictureInPictureElement), 10000);
    // The page stays behind the other tab: with the small window closed nobody sees the picture.
  } else {
    await view.hide();
  }

  // Nobody sees the page: after the pause only the sound comes.
  const hiddenAt = Date.now();
  const asked = qualities.length;
  await until('sound only', () => qualities.slice(asked).includes('"audio"'), HIDDEN_WAIT_MS + 6000);
  check(Date.now() - hiddenAt > 13000, 'the picture was dropped without the pause');
  await sleep(1500);
  const hiddenVideo = await flow(page, 'video');
  check(hiddenVideo < NO_PICTURE_BYTES, `the server kept sending the picture to a hidden page: ${hiddenVideo} bytes`);
  check((await flow(page, 'audio')) > 5000, 'the sound stopped on the hidden page');

  // Seen again: the picture comes back.
  const shownFrom = qualities.length;
  await view.show();
  await until('the picture asked again', () => qualities.slice(shownFrom).some((quality) => quality !== '"audio"'), 5000);
  await sleep(1500);
  check((await flow(page, 'video')) > PICTURE_BYTES, 'the picture did not come back');
  photograph(`pip-wayland-back-${engine}.png`);

  // Firefox in Playwright cannot pretend to be a phone; the narrow window is the same layout.
  const touch = engine === 'chromium' ? { deviceScaleFactor: 2, isMobile: true, hasTouch: true } : {};
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, ...touch, locale: 'uk-UA' });
  const phonePage = await phone.newPage();
  watchConsole(phonePage, 'phone', problems);
  await phonePage.goto(base);
  await until('the picture on the phone', () => phonePage.evaluate(() => document.querySelector('#video').videoWidth > 0), 20000);
  if (touch.hasTouch) await phonePage.tap('#player');
  else await phonePage.hover('#player');
  await phonePage.screenshot({ path: join(results, `pip-phone-${engine}.png`) });
  await phone.close();
  await context.close();
  return { pipWorks, hiddenVideo };
}

function launch() {
  if (engine === 'firefox') {
    check(process.env.FIREFOX, 'set FIREFOX to the Firefox build made for Playwright');
    const env = realWindows ? { ...process.env, MOZ_ENABLE_WAYLAND: '1' } : process.env;
    return firefox.launch({ executablePath: process.env.FIREFOX, headless: !realWindows, env, firefoxUserPrefs: { 'media.autoplay.default': 0 } });
  }
  // Playwright turns off direct WebRTC by default; this test needs it.
  const args = ['--autoplay-policy=no-user-gesture-required', '--force-webrtc-ip-handling-policy=default', ...(realWindows ? ['--ozone-platform=wayland'] : [])];
  return chromium.launch({ executablePath: process.env.CHROMIUM || '/usr/bin/chromium', headless: !realWindows, args,
    ignoreDefaultArgs: ['--force-webrtc-ip-handling-policy=disable_non_proxied_udp'] });
}

async function main() {
  start(process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast'), ['serve', '--config', configPath]);
  await until('the server', async () => (await fetch(`${base}/healthz`)).ok);
  const cookie = await createOwner();
  await ownerApi(cookie, '/api/v1/admin/stream', 'PUT', { title: TITLE, game: '', game_url: '' });
  const key = (await ownerApi(cookie, '/api/v1/admin/overview')).stream_key;
  const ffmpeg = publishTestVideo(start, base, key);
  await until('the live status', async () => (await (await fetch(`${base}/api/v1/status`)).json()).live, 15000)
    .catch((error) => { throw new Error(`${error.message}\nffmpeg: ${ffmpeg.log}`); });
  const browser = openBrowser = await launch();
  const outcome = await testViewer(browser);
  await browser.close();
  check(problems.length === 0, `browser errors:\n${problems.join('\n')}`);
  if (!outcome) { skip(`картинка в картинці в ${engine}: браузер не має H.264 для WebRTC, картинка йде запасним шляхом`); return; }
  console.log(`Картинка в картинці й фонове слухання: усе гаразд (${engine}, ${realWindows ? 'справжні вікна' : 'без вікон'}, картинка в картинці ${outcome.pipWorks ? 'перевірена' : 'браузер не вміє'}, без картинки прийшло ${outcome.hiddenVideo} байтів відео).`);
}

try {
  await main();
} catch (error) {
  console.error(`picture in picture: ${error.message}`);
  if (problems.length) console.error(problems.join('\n'));
  process.exitCode = 1;
} finally {
  await openBrowser?.close().catch(() => {});
  for (const child of children) child.kill('SIGKILL');
  rmSync(dataDir, { recursive: true, force: true });
}
