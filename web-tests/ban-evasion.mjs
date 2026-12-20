// The staff queue «Схоже на обхід бана», the refusal for a banned e-mail address and the free name
// variants in a real browser (requirements В-702…В-704). The server is real; the queue's contents
// come through `page.route`, because a real notice needs two sign-ins through Twitch or Google,
// which the Rust test `a_banned_person_cannot_return_through_another_account` covers end to end.
// Checked at phone and computer width, in Ukrainian and in English.
// Run after `cargo build -p syrnykcast`: node ban-evasion.mjs (FIREFOX=<path> for Firefox).
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, firefox } from 'playwright-core';
import { check, until, startProcess, watchConsole } from './support.mjs';

const engineName = process.env.FIREFOX ? 'firefox' : 'chromium';
const root = fileURLToPath(new URL('..', import.meta.url));
const results = join(root, 'web-tests', 'test-results');
const port = Number(process.env.PORT || (engineName === 'firefox' ? 18770 : 18760));
const base = `http://localhost:${port}`;
const password = 'довгий пароль для перевірки';

mkdirSync(results, { recursive: true });
const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-evasion-'));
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

async function ownerContext(browser, cookie, options) {
  const context = await browser.newContext({ locale: 'uk-UA', ...options });
  await context.addCookies([{ name: cookie.split('=')[0], value: cookie.split('=').slice(1).join('='), url: base }]);
  return context;
}

/** Two open notices: an ordinary account banned automatically, and a moderator only reported. */
function sampleNotices() {
  const at = Date.now() - 60_000;
  return [
    { id: 'n1', person_id: 'p1', person_name: 'Тарас', banned_person_id: 'p0', banned_name: 'Олена', auto_banned: true, ban_active: true, created_at: at, decision: null, decided_by: '' },
    { id: 'n2', person_id: 'p2', person_name: 'Модераторка', banned_person_id: 'p0', banned_name: 'Олена', auto_banned: false, ban_active: false, created_at: at, decision: null, decided_by: '' },
  ];
}

/** Answers the queue API from a list in memory and records every decision. */
async function fakeQueue(page) {
  const notices = sampleNotices();
  const decisions = [];
  await page.route('**/api/v1/mod/ban-evasion**', (route) => {
    const url = new URL(route.request().url());
    const decided = url.pathname.match(/\/api\/v1\/mod\/ban-evasion\/([^/]+)\/(keep|release)$/);
    if (decided && route.request().method() === 'POST') {
      decisions.push(`${decided[1]}:${decided[2]}`);
      const notice = notices.find((item) => item.id === decided[1]);
      notice.decision = decided[2];
      notice.ban_active = decided[2] === 'keep' && notice.auto_banned;
      return route.fulfill({ json: { ok: true } });
    }
    const open = notices.filter((item) => !item.decision);
    return route.fulfill({ json: { open: open.length, items: url.searchParams.get('all') ? notices : open } });
  });
  return decisions;
}

async function noHorizontalScroll(page, what) {
  const sizes = await page.evaluate(() => ({ scroll: document.documentElement.scrollWidth, width: window.innerWidth,
    dialog: Math.ceil(document.querySelector('dialog[open]')?.getBoundingClientRect().right || 0) }));
  check(sizes.scroll <= sizes.width, `${what}: the page scrolls sideways (${sizes.scroll} > ${sizes.width})`);
  check(sizes.dialog <= sizes.width, `${what}: the dialog sticks out (${sizes.dialog} > ${sizes.width})`);
}

/** The counter beside the message field opens the queue; both decisions reach the server. */
async function testQueue(browser, cookie, label, options) {
  const context = await ownerContext(browser, cookie, options);
  const page = await context.newPage();
  watchConsole(page, `queue ${label}`, problems);
  const decisions = await fakeQueue(page);
  await page.goto(base);
  const button = page.locator('.evasion-button');
  await button.waitFor();
  check(await button.locator('.queue-count').textContent() === '2', 'the counter does not say 2');
  await button.click();
  const dialog = page.locator('dialog#ban-evasion');
  await dialog.waitFor();
  await dialog.getByText('Акаунт «Тарас» увійшов із того самого браузера, що й забанений акаунт «Олена».').waitFor();
  await dialog.getByText('Сайт уже забанив цей акаунт автоматично.').waitFor();
  const staff = dialog.locator('article.caught', { hasText: 'Модераторка' });
  check(await staff.locator('button').count() === 1, 'a moderator\'s notice offers more than «Зрозуміло»');
  await noHorizontalScroll(page, label);
  await page.screenshot({ path: join(results, `ban-evasion-${engineName}-${label}.png`) });
  await dialog.getByRole('button', { name: 'Це інша людина — розблокувати' }).click();
  await until('the released notice to leave the list', async () => (await dialog.locator('article.caught').count()) === 1);
  await staff.getByRole('button', { name: 'Зрозуміло' }).click();
  await dialog.getByText('Нових збігів немає.').waitFor();
  check(decisions.join(',') === 'n1:release,n2:release', `decisions sent: ${decisions.join(',')}`);
  await dialog.getByText('Показати вирішені').click();
  await dialog.getByText('Розблоковано').first().waitFor();
  check(await dialog.locator('button', { hasText: 'Залишити бан' }).count() === 0, 'a decided notice still has buttons');
  await context.close();
}

/** The English page names the queue in English. */
async function testEnglish(browser, cookie) {
  const context = await ownerContext(browser, cookie, { locale: 'en-GB', viewport: { width: 1366, height: 900 } });
  const page = await context.newPage();
  watchConsole(page, 'queue en', problems);
  await fakeQueue(page);
  await page.goto(base);
  await page.locator('.evasion-button').click();
  await page.locator('dialog#ban-evasion h2', { hasText: 'Looks like ban evasion' }).waitFor();
  await page.getByRole('button', { name: 'Another person — unban' }).waitFor();
  await context.close();
}

/** Without notices the button stays hidden: the real server answers here. */
async function testEmptyQueue(browser, cookie) {
  const context = await ownerContext(browser, cookie, { viewport: { width: 390, height: 844 } });
  const page = await context.newPage();
  watchConsole(page, 'empty queue', problems);
  const answered = page.waitForResponse((response) => response.url().endsWith('/api/v1/mod/ban-evasion'));
  await page.goto(base);
  const real = await (await answered).json();
  check(real.open === 0 && real.items.length === 0, `a new site has notices: ${JSON.stringify(real)}`);
  check(await page.locator('.evasion-button').isHidden(), 'the button shows with no notices');
  await context.close();
}

/** A sign-in refused for a banned e-mail address explains itself in both languages. */
async function testRefusal(browser) {
  for (const [locale, text] of [['uk-UA', 'Вхід заборонено: ця пошта належить забаненому акаунту.'], ['en-GB', 'Sign-in refused: this e-mail address belongs to a banned account.']]) {
    const context = await browser.newContext({ locale, viewport: { width: 390, height: 844 } });
    const page = await context.newPage();
    watchConsole(page, `refusal ${locale}`, problems);
    await page.goto(`${base}/?login_error=banned`);
    await page.getByText(text).waitFor();
    await context.close();
  }
}

/** A taken name: three free variants as buttons; one press puts a variant in the field. */
async function testNameOffers(browser, cookie, label, options) {
  const context = await ownerContext(browser, cookie, options);
  const page = await context.newPage();
  watchConsole(page, `names ${label}`, problems);
  await page.route('**/api/v1/me/name', (route) => route.fulfill({ status: 400,
    json: { error: 'Це або дуже схоже ім\'я вже зайнято.', suggestions: ['Тарас2', 'Тарас8', 'Тарас9'] } }));
  await page.goto(base);
  await page.locator('.account-button').click();
  const dialog = page.locator('dialog[open]');
  const field = dialog.locator('label.field input').first();
  await field.fill('Тарас');
  await dialog.getByRole('button', { name: 'Зберегти' }).first().click();
  const offers = dialog.locator('.name-offer');
  await offers.first().waitFor();
  check(await offers.count() === 3, `${await offers.count()} variants offered`);
  await dialog.getByText('Дефіс, підкреслення чи схожа літера ім\'я не відрізняють').waitFor();
  await noHorizontalScroll(page, `names ${label}`);
  await page.screenshot({ path: join(results, `ban-evasion-${engineName}-names-${label}.png`) });
  await offers.nth(1).click();
  check(await field.inputValue() === 'Тарас8', `the field holds ${await field.inputValue()}`);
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
  const desktop = { viewport: { width: 1366, height: 900 } };
  await testEmptyQueue(browser, cookie);
  await testQueue(browser, cookie, 'phone', phone);
  await testQueue(browser, cookie, 'desktop', desktop);
  await testEnglish(browser, cookie);
  await testRefusal(browser);
  await testNameOffers(browser, cookie, 'phone', phone);
  await testNameOffers(browser, cookie, 'desktop', desktop);
  await browser.close();
  // The refused rename answers 400 on purpose, and the browser reports every such answer.
  const unexpected = problems.filter((text) => !(text.includes('status of 400') && text.includes('/api/v1/me/name')));
  check(unexpected.length === 0, `browser errors:\n${unexpected.join('\n')}`);
  console.log(`Черга обходу бана в ${engineName}: усе гаразд.`);
}

try {
  await main();
} catch (error) {
  console.error(`ban evasion (${engineName}): ${error.message}`);
  if (problems.length) console.error(problems.join('\n'));
  process.exitCode = 1;
} finally {
  await openBrowser?.close().catch(() => {});
  for (const child of children) child.kill('SIGKILL');
  rmSync(dataDir, { recursive: true, force: true });
}
