// The stream-screen pages and the chat additions of 20–21.12.2026, in a real browser: the goals
// strip for OBS (/goals-overlay, with ?kind=), the poll for OBS (/votes-overlay), the clips section
// (/clips), the goals strip above the chat (В-539), «!кліп» with nothing on air (В-126) and the
// code that ties a chat account to the profile (stage 5є) next to «Завантажити мої дані». Every page
// stays free of console errors.
// Run after `cargo build -p syrnykcast`: node stream-screen.mjs (FIREFOX=<path> for Firefox).
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, firefox } from 'playwright-core';
import { check, until, startProcess, watchConsole } from './support.mjs';

const engineName = process.env.FIREFOX ? 'firefox' : 'chromium';
const root = fileURLToPath(new URL('..', import.meta.url));
const results = join(root, 'web-tests', 'test-results');
const port = Number(process.env.PORT || (engineName === 'firefox' ? 18670 : 18660));
const base = `http://localhost:${port}`;
const password = 'довгий пароль для перевірки';

mkdirSync(results, { recursive: true });
const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-screen-'));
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

async function call(cookie, method, path, body) {
  const response = await fetch(`${base}${path}`, { method, headers: { Cookie: cookie, Origin: base, 'Content-Type': 'application/json' }, body: body === undefined ? undefined : JSON.stringify(body) });
  const data = await response.json().catch(() => null);
  check(response.ok, `${method} ${path}: ${response.status} ${JSON.stringify(data)}`);
  return data;
}

async function ownerContext(browser, cookie, options) {
  const context = await browser.newContext({ locale: 'uk-UA', ...options });
  await context.addCookies([{ name: cookie.split('=')[0], value: cookie.split('=').slice(1).join('='), url: base }]);
  return context;
}

/** /goals-overlay: a plate a goal on a transparent page; ?kind= keeps one. */
async function testGoalsOverlay(browser, cookie) {
  await call(cookie, 'PUT', '/api/v1/admin/channel-goals', { goals: [{ kind: 'followers', title: '', target: 3 }] });
  await call(cookie, 'POST', '/api/v1/admin/goal', { title: 'Новий мікрофон', target: 300 });
  const context = await browser.newContext({ locale: 'uk-UA', viewport: { width: 600, height: 300 } });
  const page = await context.newPage();
  watchConsole(page, 'goals-overlay', problems);
  await page.goto(`${base}/goals-overlay`);
  await page.locator('#goals[data-ready="true"]').waitFor();
  const plates = page.locator('.go-goal');
  await until('both goals on the strip', async () => (await plates.count()) === 2);
  const text = await page.locator('#goals').textContent();
  check(text.includes('Ціль: послідовники') && text.includes('0 / 3') && text.includes('Залишилося: 3 послідовники'), `the followers' plate: ${text}`);
  check(text.includes('Новий мікрофон'), `the fundraising plate: ${text}`);
  const background = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
  check(background === 'rgba(0, 0, 0, 0)' || background === 'transparent', `the page is not transparent: ${background}`);
  await page.screenshot({ path: join(results, `screen-${engineName}-goals.png`), omitBackground: engineName !== 'firefox' });
  await page.goto(`${base}/goals-overlay?kind=fund`);
  await page.locator('#goals[data-ready="true"]').waitFor();
  check(await page.locator('.go-goal').count() === 1 && (await page.locator('.go-goal').textContent()).includes('Новий мікрофон'), '?kind=fund keeps only the fundraising goal');
  await context.close();
}

/** /votes-overlay: empty while nothing runs, then the poll with its answers and time left. */
async function testVotesOverlay(browser, cookie) {
  const context = await browser.newContext({ locale: 'uk-UA', viewport: { width: 600, height: 400 } });
  const page = await context.newPage();
  watchConsole(page, 'votes-overlay', problems);
  await page.goto(`${base}/votes-overlay`);
  await page.locator('#votes[data-ready="true"]').waitFor();
  check(await page.locator('.go-goal').count() === 0, 'the poll strip shows something with nothing running');
  await call(cookie, 'POST', '/api/v1/votes/poll', { question: 'Яку гру далі?', options: ['Hitman', 'Stalker'], duration_seconds: 120, extra_vote_cost: 0 });
  await page.locator('.go-goal h2', { hasText: 'Яку гру далі?' }).waitFor();
  const text = await page.locator('#votes').textContent();
  check(text.includes('Hitman') && text.includes('Stalker') && /Голосуйте на .* · ще \d+:\d\d/.test(text), `the poll on screen: ${text}`);
  await page.screenshot({ path: join(results, `screen-${engineName}-votes.png`), omitBackground: engineName !== 'firefox' });
  await call(cookie, 'POST', '/api/v1/votes/poll/end', {});
  await page.locator('#votes', { hasText: 'Голосування завершено' }).waitFor();
  await context.close();
}

/** /clips with no clip yet, then the chat: the goals strip, «!кліп» off air and the account's code. */
async function testClipsAndChat(browser, cookie, label, options) {
  const context = await ownerContext(browser, cookie, options);
  const page = await context.newPage();
  watchConsole(page, `${label} clips`, problems);
  await page.goto(`${base}/clips`);
  await page.locator('#note', { hasText: 'Кліпів ще немає' }).waitFor();

  const overview = await call(cookie, 'GET', '/api/v1/admin/overview');
  await call(cookie, 'PUT', '/api/v1/admin/settings', { ...overview.settings, chat_goals: true });
  await page.goto(base);
  const strip = page.locator('.chat-goals .chat-goal');
  await until(`${label}: the goals above the chat`, async () => (await strip.count()) === 2);
  await page.screenshot({ path: join(results, `screen-${engineName}-${label}-chat-goals.png`) });

  const input = page.locator('.composer input');
  await input.fill('!кліп');
  await input.press('Enter');
  await page.locator('.chat-error', { hasText: 'етер не йде' }).waitFor();
  check(await page.locator('.msg', { hasText: '!кліп' }).count() === 0, `${label}: the command reached the chat`);

  await page.locator('button.account-button').first().click();
  const link = page.locator('dialog[open] section.link-chat-account');
  await link.waitFor();
  await link.locator('button', { hasText: 'Прив\'язати чат' }).click();
  await link.locator('p.note[role="status"]', { hasText: '!код SC-' }).waitFor();
  await page.screenshot({ path: join(results, `screen-${engineName}-${label}-chat-link.png`) });
  // «Завантажити мої дані» in the same window gives the person's own file.
  const download = page.locator('dialog[open] a[href="/api/v1/me/data"]');
  check(await download.count() === 1, `${label}: no link to download one's data`);
  const data = await call(cookie, 'GET', '/api/v1/me/data');
  check(data.tables.people[0].display_name === 'Олена' && !JSON.stringify(data).includes('password_hash'), `${label}: the data file`);
  await context.close();
}

async function main() {
  startProcess(children, process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast'), ['serve', '--config', configPath], { env: { ...process.env, RUST_LOG: 'warn' } });
  await until('the server', async () => (await fetch(`${base}/healthz`)).ok);
  const cookie = await createOwner();
  const engine = process.env.FIREFOX ? firefox : chromium;
  const browser = openBrowser = await engine.launch(process.env.FIREFOX ? { executablePath: process.env.FIREFOX } : { executablePath: process.env.CHROMIUM || '/usr/bin/chromium' });
  await testGoalsOverlay(browser, cookie);
  await testVotesOverlay(browser, cookie);
  const phone = engineName === 'firefox' ? { viewport: { width: 390, height: 844 } } : { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true };
  await testClipsAndChat(browser, cookie, 'desktop', { viewport: { width: 1366, height: 900 } });
  await testClipsAndChat(browser, cookie, 'phone', phone);
  await browser.close();
  check(problems.length === 0, `browser errors:\n${problems.join('\n')}`);
  console.log(`Сторінки для екрана етеру, кліпи й чат у ${engineName}: усе гаразд.`);
}

try {
  await main();
} catch (error) {
  console.error(`stream screen (${engineName}): ${error.message}`);
  if (problems.length) console.error(problems.join('\n'));
  process.exitCode = 1;
} finally {
  await openBrowser?.close().catch(() => {});
  for (const child of children) child.kill('SIGKILL');
  rmSync(dataDir, { recursive: true, force: true });
}
