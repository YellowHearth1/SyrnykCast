// The viewer page in one browser engine: video, appearance, chat positions, shared designs, phone
// layout and loading speed. Run after `cargo build -p syrnykcast`:
//   node browsers.mjs chromium
//   FIREFOX=/path/to/firefox node browsers.mjs firefox
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { networkInterfaces, tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, firefox } from 'playwright-core';
import { check, until, startProcess, watchConsole, publishTestVideo, measureLatency, median, webrtcWorks, livePicture, skip, withoutDecoder } from './support.mjs';

const engine = process.argv[2] === 'firefox' ? 'firefox' : 'chromium';
const root = fileURLToPath(new URL('..', import.meta.url));
const results = join(root, 'web-tests', 'test-results');
const port = engine === 'firefox' ? 18190 : 18290;
const base = `http://localhost:${port}`;
const password = 'довгий пароль для перевірки';
const LATENCY_SAMPLES = 5;
/** Messages the phone sends; enough to fill the screen and scroll. */
const PHONE_MESSAGES = 10;

mkdirSync(results, { recursive: true });
const dataDir = mkdtempSync(join(tmpdir(), `syrnyk-${engine}-`));
const configPath = join(dataDir, 'config.toml');
// Firefox never pairs its network address with a loopback one, so video is offered on this
// computer's local network address, as a real server does with `announce_local`.
const lanAddress = Object.values(networkInterfaces()).flat().find((item) => item.family === 'IPv4' && !item.internal)?.address || '127.0.0.1';
const media = `${lanAddress}:${port + 109}`;
writeFileSync(configPath, `base_url = "${base}"\nbind = "127.0.0.1:${port}"\ndata_dir = "${join(dataDir, 'data')}"\ntrusted_proxy = false\n[media]\nudp_bind = "${media}"\nannounce = "${media}"\n`);

const children = [];
const problems = [];
const report = { engine };
const start = (program, args, options) => startProcess(children, program, args, options);

function launch() {
  if (engine === 'firefox') {
    check(process.env.FIREFOX, 'set FIREFOX to the Firefox build made for Playwright');
    return firefox.launch({ executablePath: process.env.FIREFOX, firefoxUserPrefs: { 'media.autoplay.default': 0 } });
  }
  return chromium.launch({ executablePath: process.env.CHROMIUM || '/usr/bin/chromium',
    ignoreDefaultArgs: ['--force-webrtc-ip-handling-policy=disable_non_proxied_udp'],
    args: ['--autoplay-policy=no-user-gesture-required', '--force-webrtc-ip-handling-policy=default'] });
}

/** Creates the owner over HTTP, as the setup page would, and returns the stream key. */
async function createOwner() {
  const code = readFileSync(join(dataDir, 'data', 'setup-code'), 'utf8');
  const headers = { 'Content-Type': 'application/json', Origin: base };
  const setup = await fetch(`${base}/api/v1/setup`, { method: 'POST', headers, body: JSON.stringify({ code, display_name: 'Олена', password }) });
  check(setup.ok, `setup failed: ${setup.status}`);
  const cookie = setup.headers.get('set-cookie').split(';')[0];
  const overview = await (await fetch(`${base}/api/v1/admin/overview`, { headers: { Cookie: cookie } })).json();
  await fetch(`${base}/api/v1/admin/stream`, { method: 'PUT', headers: { ...headers, Cookie: cookie },
    body: JSON.stringify({ title: 'Перевірка браузера', game: 'No Man\'s Sky', game_url: 'https://example.org/ua/g/s275850' }) });
  return overview.stream_key;
}

const signIn = (page) => page.evaluate((secret) => fetch('/api/v1/login', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ password: secret }) }).then((r) => r.status), password);

/** How fast the page became usable and how much code it loaded. */
function loadingFacts(page) {
  return page.evaluate(() => {
    const [navigation] = performance.getEntriesByType('navigation');
    const resources = performance.getEntriesByType('resource');
    const scripts = resources.filter((entry) => entry.initiatorType === 'script' || entry.name.endsWith('.js'));
    const bytes = (list) => list.reduce((sum, entry) => sum + (entry.decodedBodySize || 0), 0);
    return {
      domContentLoadedMs: Math.round(navigation.domContentLoadedEventEnd),
      loadMs: Math.round(navigation.loadEventEnd),
      scripts: scripts.length,
      scriptKiB: Math.round(bytes(scripts) / 1024),
      dialogsLoadedEarly: scripts.filter((entry) => /look-panel|account-dialog|emote-menu/.test(entry.name)).length,
      allKiB: Math.round(bytes(resources) / 1024),
    };
  });
}

const box = (page, selector) => page.evaluate((target) => {
  const rect = document.querySelector(target).getBoundingClientRect();
  return { top: rect.top, bottom: rect.bottom, left: rect.left, right: rect.right, width: rect.width, height: rect.height };
}, selector);

/** Puts the chat in every position a viewer can choose and checks where it ended up. */
async function testChatPlaces(page) {
  const place = async (chatSide) => {
    await page.evaluate((side) => { const look = window.syrnykLook; const prefs = { ...look.read(), chatSide: side }; look.save(prefs); look.apply(prefs); }, chatSide);
    await page.waitForTimeout(100);
    return { player: await box(page, '.player'), side: await box(page, '.side') };
  };
  const right = await place('right');
  check(right.side.left >= right.player.right - 1, `chat is not right of the video: ${JSON.stringify(right)}`);
  const left = await place('left');
  check(left.side.right <= left.player.left + 1, `chat is not left of the video: ${JSON.stringify(left)}`);
  const below = await place('below');
  check(below.side.top >= below.player.bottom - 1 && below.side.height > 150, `chat is not under the video: ${JSON.stringify(below)}`);
  const overlay = await place('overlay');
  check(overlay.side.left < overlay.player.right && overlay.side.right <= overlay.player.right + 1 && overlay.player.width > 1000,
    `chat is not over the video: ${JSON.stringify(overlay)}`);
  await page.screenshot({ path: join(results, `${engine}-chat-overlay.png`) });
  await place(null);
  report.chatPlaces = 'right, left, below, overlay';
}

/** A design made here travels as a link, is confirmed, applied, and its own CSS works. */
async function testSharedDesign(page) {
  const link = await page.evaluate(() => {
    const look = window.syrnykLook;
    const design = look.exportDesign({ ...look.read(), name: 'Лісова', theme: 'lis', zebra: true, css: '.brand { letter-spacing: 3px; }' });
    return `/#design=${look.encodeLink(design)}`;
  });
  await page.evaluate(() => window.syrnykLook.reset());
  await page.goto(`${base}${link}`);
  await page.waitForSelector('#look >> text=«Лісова»');
  check(await page.isVisible('#look >> text=власний CSS'), 'the CSS warning is missing');
  await page.click('#look >> text="Застосувати"');
  const applied = await page.evaluate(() => ({
    theme: document.documentElement.dataset.theme, zebra: document.documentElement.classList.contains('chat-zebra'),
    spacing: getComputedStyle(document.querySelector('.brand')).letterSpacing, hash: location.hash,
  }));
  check(applied.theme === 'lis' && applied.zebra && applied.spacing === '3px' && applied.hash === '', `the shared design was not applied: ${JSON.stringify(applied)}`);
  await page.evaluate(() => { const look = window.syrnykLook; look.apply(look.reset()); });
  report.sharedDesign = 'link, confirmation, theme, own CSS';
}

async function testAppearanceWindow(page) {
  await page.click('.look-button');
  await page.waitForSelector('#look .swatch');
  const tiles = await page.$$eval('#look .swatch', (nodes) => nodes.length);
  check(tiles >= 24, `only ${tiles} themes`);
  await page.click('#look .swatch >> text="Папір"');
  const background = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
  check(background === 'rgb(247, 247, 248)', `the theme was not applied: ${background}`);
  await page.screenshot({ path: join(results, `${engine}-look.png`) });
  await page.click('#look >> text="Готово"');
  await page.reload();
  await page.waitForSelector('.msg');
  check(await page.evaluate(() => document.documentElement.dataset.theme) === 'papir', 'the theme was forgotten after a reload');
  await page.keyboard.press('Alt+KeyT');
  check(await page.evaluate(() => document.documentElement.classList.contains('theatre')), 'Alt+T did not open theatre mode');
  await page.keyboard.press('Escape');
  check(await page.evaluate(() => !document.documentElement.classList.contains('theatre')), 'Escape did not leave theatre mode');
  await page.evaluate(() => { const look = window.syrnykLook; look.apply(look.reset()); });
}

/** Emoji written in chat fly across the OBS emote wall, Ukrainian flag included. */
async function testEmojiWall(context, page) {
  const wall = await context.newPage();
  watchConsole(wall, `${engine} emote wall`, problems);
  await wall.goto(`${base}/emotes?style=zoom&life=8`);
  await wall.waitForTimeout(1500);
  await page.waitForTimeout(1050);
  await page.fill('.composer input', 'Стіна емоджі 🧀🇺🇦');
  await page.press('.composer input', 'Enter');
  await until('emoji on the wall', () => wall.evaluate(() => document.querySelectorAll('.flyer').length >= 2), 8000);
  const flown = await wall.evaluate(() => [...document.querySelectorAll('.flyer')].map((node) => node.textContent));
  check(flown.includes('🧀') && flown.includes('🇺🇦'), `the wall showed ${flown.join(' ')}`);
  report.emoteWall = flown;
  await wall.close();
}

/** The alerts overlay shows events one at a time on a see-through page. */
async function testAlerts(context) {
  const overlay = await context.newPage();
  watchConsole(overlay, `${engine} alerts`, problems);
  await overlay.goto(`${base}/alerts?demo=1&duration=3`);
  await overlay.waitForSelector('.alert-card');
  const facts = await overlay.evaluate(() => ({
    text: document.querySelector('.alert-card').textContent,
    highlighted: document.querySelector('.alert-card .alert-var')?.textContent || '',
    background: getComputedStyle(document.documentElement).backgroundColor,
    scheme: getComputedStyle(document.documentElement).colorScheme,
    // A follow throws hearts by default.
    particles: document.querySelectorAll('.particle').length,
  }));
  // The first sample is a follow with the made-up name of «Перевірити»; the name is highlighted.
  check(facts.text.includes('Перевірка стежить за каналом') && facts.highlighted === 'Перевірка' && !facts.text.includes('{'), `the alert reads ${facts.text}`);
  check(facts.background === 'rgba(0, 0, 0, 0)' && facts.scheme === 'normal', `the overlay is not see-through: ${JSON.stringify(facts)}`);
  check(facts.particles > 0, `the alert threw no particles: ${JSON.stringify(facts)}`);
  report.alert = facts.text;
  await overlay.close();
}

/** A visitor sees each sign-in service with its logo, Forgejo and Gitea as separate buttons. */
async function testLoginLogos(browser) {
  const context = await browser.newContext({ viewport: { width: 1366, height: 800 }, locale: 'uk-UA' });
  const page = await context.newPage();
  watchConsole(page, `${engine} login`, problems);
  await page.goto(base);
  await page.click('text=Увійти');
  await page.waitForSelector('.login-option');
  const facts = await page.evaluate(async () => {
    const logos = [...document.querySelectorAll('.login-option')].map((option) => ({
      text: option.textContent.trim(),
      logo: option.querySelector('use')?.getAttribute('href') || '',
      width: option.querySelector('svg').getBoundingClientRect().width,
    }));
    const sprite = await (await fetch('/assets/brands.svg')).text();
    const missing = logos.map((item) => item.logo.split('#')[1]).filter((id) => id?.startsWith('brand-') && !sprite.includes(`id="${id}"`));
    return { logos, missing };
  });
  report.loginLogos = facts.logos.map((item) => item.text);
  const forgejo = facts.logos.find((item) => item.text === 'Forgejo');
  const gitea = facts.logos.find((item) => item.text === 'Gitea');
  check(forgejo?.logo.endsWith('#brand-forgejo') && gitea?.logo.endsWith('#brand-gitea'), 'Forgejo and Gitea are not separate buttons with their own logos');
  check(facts.missing.length === 0, `logos missing from brands.svg: ${facts.missing.join(', ')}`);
  check(facts.logos.every((item) => item.width >= 16), 'a sign-in logo has no size');
  await page.screenshot({ path: join(results, `${engine}-login.png`) });
  await context.close();
}

async function testPhone(browser) {
  const options = { viewport: { width: 390, height: 844 }, locale: 'uk-UA' };
  if (engine === 'chromium') Object.assign(options, { isMobile: true, hasTouch: true, deviceScaleFactor: 2 });
  const context = await browser.newContext(options);
  const page = await context.newPage();
  watchConsole(page, `${engine} phone`, problems);
  await page.goto(base);
  check(await signIn(page) === 200, 'owner sign-in failed on the phone');
  await page.reload();
  await page.waitForSelector('#chat[data-connected]');
  for (let index = 1; index <= PHONE_MESSAGES; index += 1) {
    await page.fill('.composer input', `Повідомлення з телефона ${index}`);
    await page.press('.composer input', 'Enter');
    await page.waitForSelector(`text=Повідомлення з телефона ${index}`);
    await page.waitForTimeout(1050);
  }
  const layout = await page.evaluate(() => {
    const rect = (selector) => document.querySelector(selector).getBoundingClientRect();
    return { player: rect('.player').bottom, messages: rect('.messages').top, composer: rect('.composer').bottom, viewport: innerHeight, width: innerWidth, scrollWidth: document.documentElement.scrollWidth };
  });
  report.phone = layout;
  check(layout.player <= layout.messages + 1, 'the chat overlaps the video on the phone');
  check(layout.composer <= layout.viewport + 1, 'the message box is below the phone screen');
  check(layout.scrollWidth <= layout.width, 'the phone page scrolls sideways');
  await page.screenshot({ path: join(results, `${engine}-phone.png`) });
  await context.close();
}

/** The picture waits neither for the account nor for the chat: here the account's answer does not come. */
async function testPictureFirst(browser) {
  const context = await browser.newContext({ locale: 'uk-UA' });
  if (process.env.NO_DECODER) await withoutDecoder(context);
  const page = await context.newPage();
  watchConsole(page, `${engine} first picture`, problems);
  let answer = null;
  const held = new Promise((resolve) => { answer = resolve; });
  await page.route('**/api/v1/me', async (route) => { await held; await route.continue(); });
  await page.goto(base);
  await page.waitForSelector('#live-pill:not([hidden])');
  if (report.picture) await livePicture(page);
  check(await page.locator('#chat .composer').count() === 0, 'the account answered too early for this check');
  answer();
  await page.waitForSelector('#chat[data-connected]');
  await context.close();
}

async function main() {
  const server = start((process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast')), ['serve', '--config', configPath], { env: { ...process.env, RUST_LOG: 'warn' } });
  await until('the server', async () => (await fetch(`${base}/healthz`)).ok);
  const key = await createOwner();
  const ffmpeg = publishTestVideo(start, base, key, process.env.ENCODER || 'libx264');
  await until('the live status', async () => (await (await fetch(`${base}/api/v1/status`)).json()).live, 15000)
    .catch((error) => { throw new Error(`${error.message}\nffmpeg: ${ffmpeg.log}`); });

  const browser = openBrowser = await launch();
  report.version = browser.version();
  const context = await browser.newContext({ viewport: { width: 1366, height: 800 }, locale: 'uk-UA' });
  if (process.env.NO_DECODER) await withoutDecoder(context);
  const page = await context.newPage();
  watchConsole(page, engine, problems);
  await page.goto(base);
  await page.waitForSelector('.channel-row');
  report.loading = await loadingFacts(page);
  check(report.loading.dialogsLoadedEarly === 0, 'dialog code loaded before anybody opened a dialog');
  check(await signIn(page) === 200, 'owner sign-in failed');
  await page.reload();
  await page.waitForSelector('#chat[data-connected]');
  await page.fill('.composer input', `Привіт із ${engine}`);
  await page.press('.composer input', 'Enter');
  await page.waitForSelector(`text=Привіт із ${engine}`);

  report.videoTested = await webrtcWorks(page);
  if (report.videoTested) {
    report.picture = await livePicture(page)
      .catch(async (error) => { await page.screenshot({ path: join(results, `${engine}-video-failed.png`) }); throw new Error(`${error.message}\nserver: ${server.log}`); });
    if (report.picture === 'direct') {
      const latency = await measureLatency(page, LATENCY_SAMPLES);
      report.latencyMs = { median: Math.round(median(latency)), samples: latency.map(Math.round) };
    } else skip(`затримка прямого етеру в ${engine}: браузер не має H.264 для WebRTC, картинка йде запасним шляхом`);
  }
  await page.screenshot({ path: join(results, `${engine}-desktop.png`) });

  await testPictureFirst(browser);
  await testEmojiWall(context, page);
  await testAlerts(context);
  await testAppearanceWindow(page);
  await testChatPlaces(page);
  await testSharedDesign(page);

  await page.goto(`${base}/admin#look`);
  await page.waitForSelector('text=Усі кольори читаються добре.');
  await page.screenshot({ path: join(results, `${engine}-admin-look.png`), fullPage: true });

  // The alerts editor draws a live preview of the shared look and of every kind.
  await page.goto(`${base}/admin#alerts`);
  await page.waitForSelector('.alert-preview .alert-card .alert-title');
  const previews = await page.locator('.alert-preview .alert-card').count();
  // Ten kinds of alerts and the shared look.
  check(previews === 11, `the alerts editor shows ${previews} previews instead of 11`);
  await page.screenshot({ path: join(results, `${engine}-admin-alerts.png`) });
  await context.close();

  await testLoginLogos(browser);
  await testPhone(browser);
  await browser.close();
  ffmpeg.kill('SIGTERM');
  check(problems.length === 0, `browser errors:\n${problems.join('\n')}`);
  writeFileSync(join(results, `browsers-${engine}.json`), JSON.stringify(report, null, 2));
  console.log(JSON.stringify(report, null, 2));
}

/** Closed in `finally` too: an open browser keeps Node running forever after a failed check. */
let openBrowser = null;

try {
  await main();
} catch (error) {
  console.error(`${engine}: ${error.message}`);
  if (problems.length) console.error(problems.join('\n'));
  process.exitCode = 1;
} finally {
  await openBrowser?.close().catch(() => {});
  for (const child of children) child.kill('SIGKILL');
  rmSync(dataDir, { recursive: true, force: true });
}
