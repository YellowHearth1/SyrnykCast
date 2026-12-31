// Long and heavy chat messages in a real browser (requirements В-700, В-701, В-710). The owner
// sets the longest message in the settings (over 1000 is warned about); the message box counts
// the characters left and refuses a longer text; «Zalgo», 2000 emoji, a word without spaces and
// text that flips direction reach the chat through the real server, which tames them, and every
// message is shown whole without widening the page, at phone and at computer width; a flood of
// hundreds of huge messages keeps the page and the OBS chat responsive, also on a slow processor.
// Run after `cargo build -p syrnykcast`: node long-messages.mjs (FIREFOX=<path> for Firefox).
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, firefox } from 'playwright-core';
import { check, until, startProcess, watchConsole } from './support.mjs';

const engineName = process.env.FIREFOX ? 'firefox' : 'chromium';
const root = fileURLToPath(new URL('..', import.meta.url));
const results = join(root, 'web-tests', 'test-results');
const port = Number(process.env.PORT || (engineName === 'firefox' ? 18630 : 18620));
const base = `http://localhost:${port}`;
const password = 'довгий пароль для перевірки';
/** The server keeps at most two marks per letter (`syrnyk_core::chat_guard`). */
const MARKS_PER_LETTER = 2;
/** Messages the page keeps (`MAX_RENDERED` in chat.js). */
const MAX_RENDERED = 300;

mkdirSync(results, { recursive: true });
const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-long-'));
const configPath = join(dataDir, 'config.toml');
writeFileSync(configPath, `base_url = "${base}"\nbind = "127.0.0.1:${port}"\ndata_dir = "${join(dataDir, 'data')}"\ntrusted_proxy = false\n[media]\nudp_bind = "127.0.0.1:${port + 109}"\n`);

const children = [];
const problems = [];
let openBrowser = null;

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

async function ownerContext(browser, cookie, options) {
  const context = await browser.newContext({ locale: 'uk-UA', ...options });
  await context.addCookies([{ name: cookie.split('=')[0], value: cookie.split('=').slice(1).join('='), url: base }]);
  return context;
}

const limit = async () => (await (await fetch(`${base}/api/v1/chat/limits`)).json()).max_message_chars;

/** The field in the «Чат» card of the settings stores the limit. */
async function testSettingsField(browser, cookie) {
  const context = await ownerContext(browser, cookie, { viewport: { width: 1366, height: 900 } });
  const page = await context.newPage();
  watchConsole(page, 'settings', problems);
  await page.goto(`${base}/admin#site`);
  const field = page.locator('label.field:has-text("Найдовше повідомлення, знаків") input');
  await field.waitFor();
  check(await field.inputValue() === '1000', `a new site allows ${await field.inputValue()} characters`);
  const warning = page.locator('text=Понад 1000 знаків не рекомендовано');
  check(await warning.isHidden(), 'the warning shows for 1000 characters');
  await field.fill('1500');
  await warning.waitFor();
  await page.screenshot({ path: join(results, `long-${engineName}-settings.png`) });
  await field.fill('300');
  check(await warning.isHidden(), 'the warning stays for 300 characters');
  const chatCard = page.locator('section.card', { has: field });
  await chatCard.locator('button:has-text("Зберегти")').click();
  await until('the saved limit', async () => (await limit()) === 300);
  await context.close();
}

/** «Лишилося знаків» appears near the limit, counts an emoji as one and refuses a longer text. */
async function testCounter(page, label) {
  const input = page.locator('.composer input');
  const counter = page.locator('.composer .char-count');
  await until(`${label}: the site's limit in the page`, async () => {
    await input.fill('ж'.repeat(250));
    return (await counter.textContent()) === 'Лишилося знаків: 50';
  });
  await input.fill('ж'.repeat(200));
  check(await counter.isHidden(), `${label}: the counter shows far from the limit`);
  await input.fill('😀'.repeat(250));
  check(await counter.textContent() === 'Лишилося знаків: 50', `${label}: an emoji is not counted as one: ${await counter.textContent()}`);
  await input.fill('ж'.repeat(310));
  check(await counter.textContent() === 'Зайвих знаків: 10', `${label}: ${await counter.textContent()}`);
  check(await counter.evaluate((node) => node.classList.contains('over')), `${label}: the counter over the limit is not marked`);
  await page.screenshot({ path: join(results, `long-${engineName}-${label}-counter.png`) });
  await input.press('Enter');
  await page.locator('.chat-error:has-text("Найбільше знаків: 300")').waitFor();
  check((await input.inputValue()).length === 310, `${label}: the refused text left the box`);
  await input.fill('');
}

/** Sends frames over a second chat connection of the same browser, five at a time (the pace limit). */
async function sendThroughServer(page, texts) {
  await page.evaluate(async (all) => {
    const socket = new WebSocket(`${location.origin.replace(/^http/, 'ws')}/api/v1/ws`);
    await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
    for (const [index, text] of all.entries()) {
      if (index && index % 5 === 0) await new Promise((resolve) => setTimeout(resolve, 5200));
      socket.send(JSON.stringify({ t: 'send', text }));
    }
    await new Promise((resolve) => setTimeout(resolve, 300));
    socket.close();
  }, texts);
}

const isMark = (c) => /\p{M}/u.test(c);

/** Heavy messages through the real server, then how the chat shows them at this width. */
async function testHeavyMessages(browser, cookie, label, viewport) {
  const context = await ownerContext(browser, cookie, viewport);
  const page = await context.newPage();
  watchConsole(page, label, problems);
  await page.goto(base);
  await page.waitForSelector('[data-connected=true] .composer input:not([disabled])');
  await testCounter(page, label);

  const zalgo = [...`Zalgo ${label}`].map((c) => c + '̍̎̄̅̿̑').join('');
  const solid = `${label}${'ж'.repeat(1500)}`;
  const words = `${label} ${Array.from({ length: 200 }, (_, n) => `слово${n}`).join(' ')}`.slice(0, 1900);
  const smiles = `${label} ${'😀'.repeat(1990)}`;
  const flipped = `${label} оплата ‮txt.exe‬ і ⁧שלום⁩`;
  await ownerApi(cookie, '/api/v1/admin/settings', 'PUT', { ...(await ownerApi(cookie, '/api/v1/admin/overview')).settings, max_message_chars: 2000 });
  await sendThroughServer(page, [zalgo, solid, words, smiles, flipped, `${label} коротке`]);
  const line = (start) => page.locator('.messages .msg').filter({ hasText: start }).last();
  await line(`${label} коротке`).waitFor();

  const shown = await page.$$eval('.messages .msg', (nodes) => nodes.map((node) => node.textContent));
  const zalgoShown = shown.find((text) => /\p{M}/u.test(text) && text.replace(/\p{M}/gu, '').includes(`Zalgo ${label}`));
  check(zalgoShown, `${label}: the «Zalgo» line is missing`);
  const letters = [...zalgoShown].filter((c) => !isMark(c) && /\p{L}/u.test(c)).length;
  const marks = [...zalgoShown].filter(isMark).length;
  check(marks <= letters * MARKS_PER_LETTER, `${label}: ${marks} marks on ${letters} letters`);
  const emoji = (shown.find((text) => text.includes('😀')) || '').match(/😀/g)?.length;
  check(emoji === 1990, `${label}: ${emoji} of 1990 emoji shown`);
  const flippedShown = shown.find((text) => text.includes('txt.exe')) || '';
  check(!/[‪-‮⁦-⁩]/.test(flippedShown) && flippedShown.includes('оплата txt.exe і שלום'), `${label}: direction controls reached the page: ${JSON.stringify(flippedShown)}`);

  // Every message is shown whole (В-710), and nothing is wider than the column.
  check(await page.locator('.show-all, .folded').count() === 0, `${label}: a message is folded`);
  const solidLine = line(`${label}ж`);
  check((await solidLine.textContent()).includes('ж'.repeat(1500)), `${label}: the word without spaces is not shown whole`);
  // Messages out of view are measured by the browser as placeholders (`content-visibility`).
  await solidLine.scrollIntoViewIfNeeded();
  await page.waitForTimeout(100);
  const lineHeight = await solidLine.evaluate((msg) => parseFloat(getComputedStyle(msg).lineHeight));
  check((await solidLine.boundingBox()).height > 8 * lineHeight, `${label}: the long message is cut`);
  const overflow = await page.$eval('.messages', (list) => {
    const right = list.getBoundingClientRect().right;
    const wide = [...list.querySelectorAll('.msg')].filter((msg) => msg.getBoundingClientRect().right > right + 1).length;
    return { wide, scroll: list.scrollWidth - list.clientWidth };
  });
  check(overflow.wide === 0 && overflow.scroll <= 1, `${label}: messages are wider than the chat: ${JSON.stringify(overflow)}`);
  await solidLine.scrollIntoViewIfNeeded();
  await page.screenshot({ path: join(results, `long-${engineName}-${label}-whole.png`) });
  const sample = (await ownerApi(cookie, '/api/v1/chat/history?limit=100')).find((message) => message.text === solid);
  await context.close();
  return sample;
}

/** Copies of a real message with other texts, as the server would send them. */
function floodMessages(sample, count, prefix) {
  const texts = [
    (n) => `${n} ${'😀'.repeat(1000)}`,
    (n) => `${n} ${'ш'.repeat(1990)}`,
    (n) => `${n} ${Array.from({ length: 300 }, (_, k) => `слово${k}`).join(' ')}`.slice(0, 2000),
    (n) => `${n} ${[...'Zalgo текст'].map((c) => `${c}\u030D\u030E`).join('').repeat(40)}`,
  ];
  return Array.from({ length: count }, (_, n) => ({ ...sample, id: `${prefix}-${n}`, text: texts[n % texts.length](n) }));
}

/**
 * Hundreds of huge messages in a few seconds (В-710): the page draws them in batches, keeps the
 * last MAX_RENDERED, stays responsive and shows the newest. Chromium runs with a processor four
 * times slower, as on a cheap phone.
 */
async function testFlood(browser, cookie, sample) {
  const context = await ownerContext(browser, cookie, engineName === 'firefox'
    ? { viewport: { width: 390, height: 844 } }
    : { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
  const page = await context.newPage();
  watchConsole(page, 'flood', problems);
  const sockets = [];
  await page.routeWebSocket(/\/api\/v1\/ws$/, (ws) => { ws.connectToServer(); sockets.push(ws); });
  if (engineName === 'chromium') {
    const cdp = await context.newCDPSession(page);
    await cdp.send('Emulation.setCPUThrottlingRate', { rate: 4 });
  }
  await page.goto(base);
  await page.waitForSelector('[data-connected=true] .composer input:not([disabled])');
  await until('the chat socket', () => sockets.length > 0);
  await page.evaluate(() => {
    window.frameGaps = [];
    let last = performance.now();
    const tick = (now) => { window.frameGaps.push(now - last); last = now; if (!window.stopFrames) requestAnimationFrame(tick); };
    requestAnimationFrame(tick);
  });
  const messages = floodMessages(sample, 800, 'flood');
  const started = Date.now();
  // 800 messages of up to 2000 characters in four seconds: 200 a second.
  for (let at = 0; at < messages.length; at += 20) {
    for (const message of messages.slice(at, at + 20)) sockets.at(-1).send(JSON.stringify({ t: 'message', message }));
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  await page.locator(`#m-flood-${messages.length - 1}`).waitFor({ state: 'attached', timeout: 30_000 });
  const settled = Date.now() - started;
  await page.waitForTimeout(300);
  const stats = await page.evaluate(() => {
    window.stopFrames = true;
    const gaps = window.frameGaps.slice(1).sort((a, b) => a - b);
    const list = document.querySelector('.messages');
    return { worst: gaps.at(-1), median: gaps[Math.floor(gaps.length / 2)], rendered: list.children.length, folded: list.querySelectorAll('.folded').length };
  });
  check(stats.rendered <= MAX_RENDERED, `the page keeps ${stats.rendered} messages`);
  check(stats.folded === 0, 'a message is folded');
  const box = await page.locator(`#m-flood-${messages.length - 1}`).boundingBox();
  const list = await page.locator('.messages').boundingBox();
  const scroll = await page.$eval('.messages', (node) => ({ height: node.scrollHeight, top: node.scrollTop, client: node.clientHeight, below: !document.querySelector('.new-below').hidden }));
  check(box && box.y < list.y + list.height, `the newest message is not in view: ${JSON.stringify({ box, list, scroll })}`);
  // The field still takes text at once after the flood.
  const typed = Date.now();
  await page.fill('.composer input', 'ще працює');
  check(Date.now() - typed < 2000, `typing after the flood took ${Date.now() - typed} ms`);
  check(stats.worst < 2500, `the page froze for ${Math.round(stats.worst)} ms during the flood`);
  check(settled < 20_000, `800 messages took ${settled} ms to settle`);
  console.log(`${engineName}${engineName === 'chromium' ? ' (processor ×4 slower)' : ''}: 800 huge messages — settled in ${settled} ms, longest frame ${Math.round(stats.worst)} ms, median ${Math.round(stats.median)} ms, ${stats.rendered} kept.`);
  await page.screenshot({ path: join(results, `long-${engineName}-flood-phone.png`) });
  await context.close();
}

/**
 * A busy channel (В-706): twenty ordinary messages a second from three platforms. A slow processor
 * draws several at once, in order, the newest is in view in every frame, and the logos in the
 * messages ask the server for nothing.
 */
async function testQuickChat(browser, cookie, sample) {
  const context = await ownerContext(browser, cookie, { viewport: { width: 1366, height: 900 } });
  const page = await context.newPage();
  watchConsole(page, 'quick chat', problems);
  const sockets = [];
  await page.routeWebSocket(/\/api\/v1\/ws$/, (ws) => { ws.connectToServer(); sockets.push(ws); });
  await page.goto(base);
  await page.waitForSelector('[data-connected=true] .composer input:not([disabled])');
  await until('the chat socket', () => sockets.length > 0);
  const platforms = ['syrnykcast', 'twitch', 'youtube'];
  const send = (n) => sockets.at(-1).send(JSON.stringify({ t: 'message', message: { ...sample, id: `quick-${n}`, platform: platforms[n % 3], text: `швидке повідомлення ${n} ${'і ще трохи слів '.repeat(n % 12)}` } }));
  // The first ones fetch the logos.
  for (let n = 0; n < 6; n += 1) send(n);
  await page.locator('#m-quick-5').waitFor();
  await page.waitForTimeout(500);
  if (engineName === 'chromium') await (await context.newCDPSession(page)).send('Emulation.setCPUThrottlingRate', { rate: 6 });
  const pictures = [];
  page.on('request', (request) => { if (new URL(request.url()).pathname.endsWith('.svg')) pictures.push(request.url()); });
  await page.evaluate(() => {
    const list = document.querySelector('.messages');
    window.quick = { draws: 0, away: 0, stop: false };
    new MutationObserver((changes) => { if (changes.some((change) => change.addedNodes.length)) window.quick.draws += 1; }).observe(list, { childList: true });
    // After the frame's own work, when the messages are laid out: how far the bottom is.
    const look = () => { setTimeout(() => { if (list.scrollHeight - list.scrollTop - list.clientHeight > 2) window.quick.away += 1; }); if (!window.quick.stop) requestAnimationFrame(look); };
    requestAnimationFrame(look);
  });
  const said = 100;
  for (let n = 6; n < 6 + said; n += 1) { send(n); await new Promise((resolve) => setTimeout(resolve, 50)); }
  await page.locator(`#m-quick-${5 + said}`).waitFor({ state: 'attached' });
  await page.waitForTimeout(500);
  const seen = await page.evaluate(() => { window.quick.stop = true; return { ...window.quick, ids: [...document.querySelectorAll('.messages [id^="m-quick-"]')].map((node) => Number(node.id.slice(8))) }; });
  check(seen.ids.length === 6 + said && seen.ids.every((id, at) => id === at), `the messages of a quick chat: ${seen.ids}`);
  check(seen.away === 0, `the newest message was out of view in ${seen.away} frames`);
  check(pictures.length === 0, `the logos in ${said} messages asked the server ${pictures.length} times: ${pictures[0]}`);
  if (engineName === 'chromium') check(seen.draws < said * 0.8, `a slow processor drew ${said} messages in ${seen.draws} turns`);
  console.log(`${engineName}${engineName === 'chromium' ? ' (processor ×6 slower)' : ''}: ${said} messages at 20 a second drawn in ${seen.draws} turns.`);
  // The history may bring a message before the chat's own connection does: it is shown once.
  send(5 + said);
  await page.waitForTimeout(700);
  const twice = await page.locator(`[id="m-quick-${5 + said}"]`).count();
  check(twice === 1, `a message that came twice is shown ${twice} times`);
  // Less room, as when a phone's keyboard opens: the newest message stays in view.
  await page.setViewportSize({ width: 1366, height: 560 });
  await page.waitForTimeout(500);
  const away = await page.$eval('.messages', (list) => list.scrollHeight - list.scrollTop - list.clientHeight);
  check(away <= 2, `the newest message went ${away} px out of view with the smaller window`);
  await context.close();
}

/** The OBS chat shows a long message whole and stays quick in a flood. */
async function testOverlay(browser, cookie, sample) {
  const context = await browser.newContext({ viewport: { width: 440, height: 1000 } });
  const obs = await context.newPage();
  watchConsole(obs, 'obs', problems);
  const sockets = [];
  await obs.routeWebSocket(/\/api\/v1\/ws$/, (ws) => { ws.connectToServer(); sockets.push(ws); });
  await obs.goto(`${base}/chat-overlay`);
  await obs.waitForSelector('#chat-overlay[data-ready]');
  const owner = await ownerContext(browser, cookie, { viewport: { width: 1366, height: 900 } });
  const page = await owner.newPage();
  await page.goto(base);
  await page.waitForSelector('[data-connected=true] .composer input:not([disabled])');
  await sendThroughServer(page, [`obs ${'щ'.repeat(600)}`, 'obs коротке']);
  await obs.locator('.co-msg', { hasText: 'obs коротке' }).waitFor();
  const long = obs.locator('.co-msg', { hasText: 'obs щ' });
  check((await long.textContent()).includes('щ'.repeat(600)), 'the OBS chat does not show the long message whole');
  const box = await long.evaluate((node) => ({ height: node.scrollHeight - node.clientHeight, right: node.getBoundingClientRect().right }));
  check(box.height <= 1 && box.right <= 441, `the long message is cut or leaves the OBS source: ${JSON.stringify(box)}`);
  await obs.screenshot({ path: join(results, `long-${engineName}-obs.png`) });
  const messages = floodMessages(sample, 400, 'obs-flood');
  let entering = 0;
  for (let at = 0; at < messages.length; at += 40) {
    entering = Math.max(entering, await obs.$$eval('.co-msg.co-new', (nodes) => nodes.length));
    for (const message of messages.slice(at, at + 40)) sockets.at(-1).send(JSON.stringify({ t: 'message', message }));
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  await obs.locator(`#co-obs-flood-${messages.length - 1}`).waitFor({ timeout: 20_000 });
  check(entering <= 5, `${entering} messages come in with an entrance at once`);
  const shown = await obs.$$eval('.co-msg:not(.co-leaving)', (nodes) => nodes.length);
  const limitOnScreen = (await (await fetch(`${base}/api/v1/chat-overlay/settings`)).json()).max_messages;
  check(shown <= limitOnScreen, `the OBS chat keeps ${shown} messages, more than ${limitOnScreen}`);
  await owner.close();
  await context.close();
}

async function main() {
  startProcess(children, process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast'), ['serve', '--config', configPath], { env: { ...process.env, RUST_LOG: 'warn' } });
  await until('the server', async () => (await fetch(`${base}/healthz`)).ok);
  const cookie = await createOwner();
  const engine = process.env.FIREFOX ? firefox : chromium;
  const browser = openBrowser = await engine.launch(process.env.FIREFOX ? { executablePath: process.env.FIREFOX } : { executablePath: process.env.CHROMIUM || '/usr/bin/chromium' });
  check(await limit() === 1000, `a new site allows ${await limit()} characters`);
  await testSettingsField(browser, cookie);
  // Firefox has no mobile emulation in Playwright; the phone there is only the width.
  const phone = engineName === 'firefox' ? { viewport: { width: 390, height: 844 } } : { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true };
  const sample = await testHeavyMessages(browser, cookie, 'phone', phone);
  await ownerApi(cookie, '/api/v1/admin/settings', 'PUT', { ...(await ownerApi(cookie, '/api/v1/admin/overview')).settings, max_message_chars: 300 });
  await testHeavyMessages(browser, cookie, 'desktop', { viewport: { width: 1366, height: 900 } });
  check(sample, 'the long message is missing from the history');
  await testFlood(browser, cookie, sample);
  await testQuickChat(browser, cookie, sample);
  await testOverlay(browser, cookie, sample);
  await browser.close();
  check(problems.length === 0, `browser errors:\n${problems.join('\n')}`);
  console.log(`Довгі повідомлення в ${engineName}: усе гаразд.`);
}

try {
  await main();
} catch (error) {
  console.error(`long messages (${engineName}): ${error.message}`);
  if (problems.length) console.error(problems.join('\n'));
  process.exitCode = 1;
} finally {
  await openBrowser?.close().catch(() => {});
  for (const child of children) child.kill('SIGKILL');
  rmSync(dataDir, { recursive: true, force: true });
}
