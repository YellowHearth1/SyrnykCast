// Suspicious links in a real browser (requirements В-712, В-735). A message with a look-alike
// domain and an ordinary link goes through the real server: the look-alike one is never a link,
// only a warning with the real domain and the reasons; the ordinary one opens the big warning
// page, which links to the address itself and offers to trust the domain on this device. Once
// trusted, the warning page forwards at once (the chat still links to it, so that the app can open
// the address in the system browser), and «Вигляд» lists the domain and removes it.
// Staff find the message in the queue and block its domain there, and the chat follows. At phone
// and at computer width.
// Run after `cargo build -p syrnykcast`: node link-safety.mjs (FIREFOX=<path> for Firefox).
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, firefox } from 'playwright-core';
import { check, until, startProcess, watchConsole } from './support.mjs';

const engineName = process.env.FIREFOX ? 'firefox' : 'chromium';
const root = fileURLToPath(new URL('..', import.meta.url));
const results = join(root, 'web-tests', 'test-results');
const port = Number(process.env.PORT || (engineName === 'firefox' ? 18650 : 18640));
const base = `http://localhost:${port}`;
const password = 'довгий пароль для перевірки';
const LOOK_ALIKE = 'https://redditt.com/r/ukraine';
const ORDINARY = 'https://uk.wikipedia.org/wiki/Сирник';

mkdirSync(results, { recursive: true });
const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-links-'));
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

async function ownerContext(browser, cookie, options) {
  const context = await browser.newContext({ locale: 'uk-UA', ...options });
  await context.addCookies([{ name: cookie.split('=')[0], value: cookie.split('=').slice(1).join('='), url: base }]);
  return context;
}

/**
 * Sends one chat message over a second connection of the same browser and waits until the
 * server has published it: the author's own copy comes back on that connection. A refusal
 * from the server fails the test with the server's words.
 */
async function send(page, text) {
  const outcome = await page.evaluate(async (message) => {
    // The query keeps this connection out of the route that holds back the chat's own one.
    const socket = new WebSocket(`${location.origin.replace(/^http/, 'ws')}/api/v1/ws?sender`);
    await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
    const answer = new Promise((resolve) => {
      socket.onmessage = (event) => {
        const frame = JSON.parse(event.data);
        if (frame.t === 'error') resolve(`refused: ${frame.message}`);
        else if (frame.t === 'message' && frame.message.text === message) resolve('published');
      };
      setTimeout(() => resolve('no answer from the server in 10 s'), 10_000);
    });
    socket.send(JSON.stringify({ t: 'send', text: message }));
    const result = await answer;
    socket.close();
    return result;
  }, text);
  check(outcome === 'published', `the message was not published: ${outcome}`);
}

async function testLinks(browser, cookie, label, viewport) {
  const context = await ownerContext(browser, cookie, viewport);
  const page = await context.newPage();
  watchConsole(page, label, problems);
  // The chat's own connection reaches the server a second late, as on a slow network, and the
  // message is written in that second. A chat that read its history before its connection was
  // listening would never show it (this test once failed now and then for exactly that).
  let held = 0;
  await page.routeWebSocket(/\/api\/v1\/ws$/, (ws) => {
    held += 1;
    setTimeout(() => ws.connectToServer(), 1000);
  });
  await page.goto(base);
  await page.locator('.composer input').waitFor();
  const text = `${label}: дивись ${LOOK_ALIKE} і ${ORDINARY}`;
  await send(page, text);
  const line = page.locator('.msg', { hasText: `${label}: дивись` }).last();
  const warning = line.locator('button.link-warning');
  await warning.waitFor();
  check(held > 0, `${label}: the chat's own connection was not held back`);
  check((await warning.textContent()).includes('redditt.com'), `${label}: the warning hides the real domain: ${await warning.textContent()}`);
  check(await line.locator('a[href*="redditt"]').count() === 0, `${label}: the look-alike domain became a link`);
  const why = line.locator('.link-warning-why');
  check(await why.isHidden(), `${label}: the reasons show before a tap`);
  await warning.click();
  await why.waitFor();
  check((await why.textContent()).includes('reddit.com'), `${label}: the reason does not name the imitated site: ${await why.textContent()}`);
  check(await warning.getAttribute('aria-expanded') === 'true', `${label}: the warning does not say it is open`);
  const link = line.locator('a.chat-link');
  const href = await link.getAttribute('href');
  check(/^\/go\?m=[^&]+&i=1$/.test(href), `${label}: the ordinary link does not go through the warning page: ${href}`);
  check((await link.getAttribute('rel')).includes('noopener') && (await link.getAttribute('rel')).includes('noreferrer'), `${label}: rel ${await link.getAttribute('rel')}`);
  const width = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  check(width <= 0, `${label}: the warning widens the page by ${width} px`);
  await page.screenshot({ path: join(results, `links-${engineName}-${label}-chat.png`) });

  // The outside site itself is imitated: the test never leaves this computer.
  await context.route('https://uk.wikipedia.org/**', (route) => route.fulfill({ status: 200, contentType: 'text/html', body: '<p>outside</p>' }));

  // The big warning (В-735) names the domain in large letters, shows the full address, says who
  // answers for opening it, and offers to trust the domain on this device.
  const go = await context.newPage();
  watchConsole(go, `${label} /go`, problems);
  await go.goto(`${base}${href}`);
  await go.locator('.go-warning h1.go-host').waitFor();
  check(await go.locator('.go-host').textContent() === 'uk.wikipedia.org', `${label}: /go names ${await go.locator('.go-host').textContent()}`);
  check(decodeURI(await go.locator('.go-address code').textContent()) === ORDINARY, `${label}: /go shows ${await go.locator('.go-address code').textContent()}`);
  check((await go.locator('.go-responsibility').textContent()).includes('ви берете відповідальність на себе'), `${label}: /go does not say who answers for the link`);
  const hostSize = await go.locator('.go-host').evaluate((node) => parseFloat(getComputedStyle(node).fontSize));
  check(hostSize >= 30, `${label}: the domain is only ${hostSize} px tall`);
  const trust = go.locator('label.go-trust');
  await trust.waitFor();
  check((await trust.textContent()).includes('Довіряти uk.wikipedia.org і відкривати його посилання одразу'), `${label}: trust box says ${await trust.textContent()}`);
  check(await go.locator('a.go-cancel', { hasText: 'Скасувати' }).count() === 1, `${label}: /go has no «Скасувати»`);
  const button = go.locator('a.go-button', { hasText: 'Відкрити' });
  check(decodeURI(await button.getAttribute('href')) === ORDINARY, `${label}: /go leads to ${await button.getAttribute('href')}`);
  check((await button.getAttribute('rel')).includes('noreferrer'), `${label}: /go button rel`);
  const goWidth = await go.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  check(goWidth <= 0, `${label}: /go is ${goWidth} px too wide`);
  await go.screenshot({ path: join(results, `links-${engineName}-${label}-go.png`), fullPage: true });
  await go.goto(`${base}${href.replace(/i=1$/, 'i=0')}`);
  await go.locator('h1', { hasText: 'не відкривається' }).waitFor();
  check(await go.locator('a.go-button').count() === 0, `${label}: /go offers a button for the look-alike link`);
  check(await go.locator('.go-trust').count() === 0, `${label}: /go offers to trust a look-alike domain`);

  // Trusting the domain keeps it in this browser only; its links then open at once.
  await go.goto(`${base}${href}`);
  await go.locator('label.go-trust').waitFor();
  await go.locator('#go-trust').check();
  await go.locator('a.go-button').click();
  await go.waitForURL(/^https:\/\/uk\.wikipedia\.org\//);
  const stored = await page.evaluate(() => localStorage.getItem('syrnyk-trusted-domains'));
  check(stored === '["uk.wikipedia.org"]', `${label}: trusted domains stored as ${stored}`);
  await go.goto(`${base}${href}`);
  await go.waitForURL(/^https:\/\/uk\.wikipedia\.org\//);
  await go.close();
  await page.reload();
  const trustedLink = page.locator('.msg', { hasText: `${label}: дивись` }).last().locator('a.chat-link');
  await trustedLink.waitFor();
  check(/^\/go\?m=[^&]+&i=1$/.test(await trustedLink.getAttribute('href')), `${label}: a trusted link skips the warning page: ${await trustedLink.getAttribute('href')}`);
  check(await page.locator('.msg', { hasText: `${label}: дивись` }).last().locator('a[href*="redditt"]').count() === 0, `${label}: trust made the look-alike link clickable`);

  // «Вигляд» lists the trusted domains and removes them.
  await page.locator('button.look-button:visible').first().click();
  const section = page.locator('section.trusted-domains');
  await section.waitFor();
  check((await section.textContent()).includes('uk.wikipedia.org'), `${label}: «Довірені домени» shows ${await section.textContent()}`);
  await section.scrollIntoViewIfNeeded();
  await page.screenshot({ path: join(results, `links-${engineName}-${label}-trusted.png`) });
  await section.locator('button', { hasText: 'Прибрати' }).click();
  await page.locator('section.trusted-domains', { hasText: 'Довірених доменів немає.' }).waitFor();
  check(await page.evaluate(() => localStorage.getItem('syrnyk-trusted-domains')) === '[]', `${label}: the removed domain stays stored`);
  await page.locator('dialog[open] button', { hasText: 'Готово' }).click();
  await page.reload();
  const again = await context.newPage();
  await again.goto(`${base}${href}`);
  await again.locator('label.go-trust').waitFor();
  check(again.url().startsWith(base), `${label}: a removed domain still opens at once: ${again.url()}`);
  await again.close();
  return { context, page, line };
}

/** Staff open the queue from the chat and block the domain; the warning follows. */
async function testQueue({ context, page, line }) {
  const queueButton = page.locator('button.queue-button:not(.admission-button):not(.evasion-button)');
  await queueButton.waitFor();
  await queueButton.click();
  const dialog = page.locator('dialog#filter-queue');
  const entry = dialog.locator('article.caught', { hasText: 'redditt.com' }).first();
  await entry.waitFor();
  check((await entry.textContent()).includes('Підозріле посилання'), 'the queue entry does not say why');
  check(await entry.locator('button', { hasText: 'Імунітет' }).count() === 0, 'a link entry offers immunity');
  await dialog.locator('details.link-domains').waitFor();
  await page.screenshot({ path: join(results, `links-${engineName}-queue.png`) });
  await entry.locator('button', { hasText: 'Заблокувати redditt.com' }).click();
  await until('the blocked list', async () => (await page.evaluate(() => fetch('/api/v1/admin/link-domains').then((r) => r.json()))).blocked.includes('redditt.com'));
  await dialog.locator('button', { hasText: 'Закрити' }).last().click();
  await page.reload();
  const again = page.locator('.msg', { hasText: 'дивись' }).last().locator('button.link-warning');
  await again.waitFor();
  check((await again.textContent()).includes('Заблоковане посилання'), `the blocked domain is not shown as blocked: ${await again.textContent()}`);
  await context.close();
}

async function main() {
  startProcess(children, process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast'), ['serve', '--config', configPath], { env: { ...process.env, RUST_LOG: 'warn' } });
  await until('the server', async () => (await fetch(`${base}/healthz`)).ok);
  const cookie = await createOwner();
  const engine = process.env.FIREFOX ? firefox : chromium;
  const browser = openBrowser = await engine.launch(process.env.FIREFOX ? { executablePath: process.env.FIREFOX } : { executablePath: process.env.CHROMIUM || '/usr/bin/chromium' });
  // Firefox has no mobile emulation in Playwright; the phone there is only the width.
  const phone = engineName === 'firefox' ? { viewport: { width: 390, height: 844 } } : { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true };
  const shown = await testLinks(browser, cookie, 'phone', phone);
  await shown.context.close();
  await testQueue(await testLinks(browser, cookie, 'desktop', { viewport: { width: 1366, height: 900 } }));
  await browser.close();
  check(problems.length === 0, `browser errors:\n${problems.join('\n')}`);
  console.log(`Підозрілі посилання й довірені домени в ${engineName}: усе гаразд.`);
}

try {
  await main();
} catch (error) {
  console.error(`link safety (${engineName}): ${error.message}`);
  if (problems.length) console.error(problems.join('\n'));
  process.exitCode = 1;
} finally {
  await openBrowser?.close().catch(() => {});
  for (const child of children) child.kill('SIGKILL');
  rmSync(dataDir, { recursive: true, force: true });
}
