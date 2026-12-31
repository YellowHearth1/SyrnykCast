// Getting into the chat in a real browser: the studio section, the rule points
// one by one with «Назад», the form, the test and the moderators' queue. The studio talks to the
// real server; the viewer is signed in by answering /api/v1/me in the browser, because signing in
// through Twitch or GitHub cannot happen in a test. What the server does with the answers is
// covered by the server's own tests (crates/syrnykcast/tests/full_path.rs).
// Run after `cargo build -p syrnykcast`: node chat-admission.mjs
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';
import { check, until, startProcess, watchConsole } from './support.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const results = join(root, 'web-tests', 'test-results');
const port = Number(process.env.PORT || 18480);
const base = `http://localhost:${port}`;
const password = 'довгий пароль для перевірки';
const RULES = '1. Поважайте одне одного.\n2. Без спойлерів.\n   Навіть натяків.\n3. Без реклами.';

mkdirSync(results, { recursive: true });
const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-admission-'));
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

/** The studio section: pick the test with the mouse, insert the example, save, then the rule points. */
async function testStudio(browser, cookie) {
  const context = await browser.newContext({ viewport: { width: 1366, height: 900 }, locale: 'uk-UA' });
  await context.addCookies([{ name: cookie.split('=')[0], value: cookie.split('=').slice(1).join('='), url: base }]);
  const page = await context.newPage();
  watchConsole(page, 'studio', problems);
  await page.goto(`${base}/admin#admission`);
  await page.waitForSelector('text=Як глядач потрапляє в чат');
  await page.check('input[name=admission-mode][value=quiz]');
  await page.waitForSelector('text=Питання тесту');
  await page.click('text=Вставити приклад тесту');
  await page.locator('button:has-text("Зберегти допуск")').first().click();
  await page.waitForSelector('#saved:not([hidden])');
  let settings = (await ownerApi(cookie, '/api/v1/admin/overview')).settings;
  check(settings.chat_admission.mode === 'quiz', `the studio saved mode ${settings.chat_admission.mode}`);
  check(settings.chat_admission.quiz.length === 3, 'the example test was not saved');
  check(settings.chat_admission.quiz[0].correct === 1, 'the right answer of the example was not kept');
  await page.screenshot({ path: join(results, 'admission-studio-quiz.png'), fullPage: true });

  await page.check('input[name=admission-mode][value=rule_points]');
  check(await page.locator('text=Питання тесту').isHidden(), 'the test editor stays visible for the rule points');
  await page.fill('textarea[maxlength="4000"]', RULES);
  await page.locator('button:has-text("Зберегти допуск")').first().click();
  await until('saved rule points', async () => (await ownerApi(cookie, '/api/v1/admin/overview')).settings.chat_admission.mode === 'rule_points');
  settings = (await ownerApi(cookie, '/api/v1/admin/overview')).settings;
  check(settings.chat_rules === RULES, 'the rules text was not saved');

  // The queue renders a request and sends the decision for the person id, never the name.
  const decisions = [];
  await page.route('**/api/v1/mod/admission?*', (route) => route.fulfill({ json: { open: 0, items: [] } }));
  await page.route('**/api/v1/mod/admission', (route) => route.fulfill({ json: { open: 1, items: [{
    person_id: 'person-7', display_name: 'Тарас', mode: 'form', status: 'pending', mistakes: 0, submitted_at: Date.now(), decided_by: '', declined: [],
    answers: [{ question: 'Як ви дізналися про канал?', answer: 'Від друга' }] }] } }));
  await page.route('**/api/v1/mod/admission/*', (route) => { decisions.push([route.request().url(), route.request().postDataJSON()]); return route.fulfill({ json: { ok: true } }); });
  await page.reload();
  await page.waitForSelector('text=Від друга');
  await page.locator('.caught button:has-text("Допустити")').click();
  await until('the decision', () => decisions.length === 1);
  check(decisions[0][0].endsWith('/api/v1/mod/admission/person-7') && decisions[0][1].decision === 'admit', `wrong decision: ${JSON.stringify(decisions)}`);
  await page.screenshot({ path: join(results, 'admission-studio-queue.png') });
  await context.close();
}

/** A phone viewer page whose /api/v1/me says a viewer is signed in and has to pass `details`. */
async function viewerPage(browser, details, answer) {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, locale: 'uk-UA', isMobile: true, hasTouch: true });
  const page = await context.newPage();
  watchConsole(page, `viewer ${details.mode}`, problems);
  const sent = [];
  await page.route('**/api/v1/me', async (route) => {
    const real = await (await route.fetch()).json();
    route.fulfill({ json: { ...real, viewer: { id: 'viewer-1', display_name: 'Тарас', roles: [], permissions: [], filter_exempt: false, avatar: null },
      chat_rules: { text: details.rules, version: details.rules_version, accepted: false }, chat_admission: { mode: details.mode, gate: details.gate } } });
  });
  // The real server knows no such viewer, so what an account keeps is answered here too: nothing yet.
  await page.route('**/api/v1/me/appearance', (route) => route.fulfill({ json: { prefs: null, updated_at: 0 } }));
  await page.route('**/api/v1/me/emoji-favourites', (route) => route.fulfill({ json: { favourites: null, updated_at: 0 } }));
  await page.route('**/api/v1/chat/admission', (route) => {
    if (route.request().method() === 'GET') return route.fulfill({ json: details });
    sent.push(route.request().postDataJSON());
    return route.fulfill({ json: answer });
  });
  await page.goto(base);
  await page.waitForSelector('[data-connected=true] .composer input:not([disabled])');
  await page.click('.composer input');
  await page.waitForSelector('.admission-card');
  return { context, page, sent };
}

async function testRulePoints(browser, details) {
  const { context, page, sent } = await viewerPage(browser, { ...details, gate: { state: 'needed' } }, { gate: { state: 'pending' }, mistakes: 0 });
  const card = page.locator('.admission-card');
  await card.locator('text=Пункт 1 з 3').waitFor();
  check(await card.locator('button:has-text("Назад")').isDisabled(), '«Назад» works on the first point');
  await page.screenshot({ path: join(results, 'admission-phone-point-1.png') });
  await card.locator('input[type=checkbox]').check();
  await card.locator('button:has-text("Далі")').click();
  await card.locator('text=Навіть натяків.').waitFor();
  await card.locator('button:has-text("Назад")').click();
  await card.locator('text=Пункт 1 з 3').waitFor();
  check(await card.locator('input[type=checkbox]').isChecked(), 'going back lost the tick');
  await card.locator('button:has-text("Далі")').click();
  await card.locator('button:has-text("Далі")').click();
  await card.locator('input[type=checkbox]').check();
  await card.locator('button:has-text("Далі")').click();
  await card.locator('text=Ви не погодилися з пунктами: 2').waitFor();
  await page.screenshot({ path: join(results, 'admission-phone-summary.png') });
  await card.locator('.admission-points button').nth(1).click();
  await card.locator('text=Пункт 2 з 3').waitFor();
  for (let step = 0; step < 2; step += 1) await card.locator('button:has-text("Далі")').click();
  await card.locator('button:has-text("Надіслати")').click();
  await card.locator('text=Заявку надіслано').waitFor();
  check(JSON.stringify(sent[0]) === JSON.stringify({ version: details.version, agreed: [true, false, true] }), `rule points sent ${JSON.stringify(sent)}`);
  const box = await card.boundingBox();
  check(box.x >= 0 && box.x + box.width <= 390, `the card leaves the phone screen: ${JSON.stringify(box)}`);
  await page.screenshot({ path: join(results, 'admission-phone-pending.png') });
  await context.close();
}

async function testForm(browser) {
  const details = { mode: 'form', gate: { state: 'rejected' }, version: 'f1', rules: RULES, rules_version: 'r', points: [], allowed_mistakes: 0, on_quiz_failure: 'retry', retry_minutes: 10,
    questions: [{ text: 'Як ви дізналися про канал?', kind: 'text', options: [], required: true },
      { text: 'Що вам цікаво?', kind: 'choice', options: ['Ігри', 'Розмови'], required: false }] };
  const { context, page, sent } = await viewerPage(browser, details, { gate: { state: 'pending' }, mistakes: 0 });
  const card = page.locator('.admission-card');
  await card.locator('text=відхилили попередню заявку').waitFor();
  await card.locator('text=(необов\'язково)').waitFor();
  await card.locator('textarea').fill('Від друга');
  await card.locator('label:has-text("Розмови") input').check();
  await page.screenshot({ path: join(results, 'admission-phone-form.png') });
  await card.locator('button:has-text("Надіслати анкету")').click();
  await card.locator('text=Заявку надіслано').waitFor();
  check(JSON.stringify(sent[0]) === JSON.stringify({ version: 'f1', answers: [{ text: 'Від друга' }, { choice: 1 }] }), `form sent ${JSON.stringify(sent)}`);
  await context.close();
}

async function testQuiz(browser) {
  const details = { mode: 'quiz', gate: { state: 'needed' }, version: 'q1', rules: '', rules_version: '', points: [], allowed_mistakes: 1, on_quiz_failure: 'retry', retry_minutes: 10,
    questions: [{ text: 'Столиця України?', kind: 'choice', options: ['Львів', 'Київ'], required: true }] };
  const retryAt = Date.now() + 10 * 60_000;
  const { context, page, sent } = await viewerPage(browser, details, { gate: { state: 'failed', retry_at: retryAt }, mistakes: 1 });
  const card = page.locator('.admission-card');
  await card.locator('text=Можна помилитися: 1.').waitFor();
  await card.locator('label:has-text("Львів") input').check();
  await card.locator('button:has-text("Перевірити відповіді")').click();
  await card.locator('text=Тест не пройдено, помилок: 1.').waitFor();
  await card.locator('text=Спробувати знову можна о').waitFor();
  check(JSON.stringify(sent[0]) === JSON.stringify({ version: 'q1', answers: [{ choice: 0 }] }), `test sent ${JSON.stringify(sent)}`);
  await page.screenshot({ path: join(results, 'admission-phone-quiz-failed.png') });
  await context.close();
}

async function main() {
  start(process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast'), ['serve', '--config', configPath]);
  await until('the server', async () => (await fetch(`${base}/healthz`)).ok);
  const cookie = await createOwner();
  const browser = openBrowser = await chromium.launch({ executablePath: process.env.CHROMIUM || '/usr/bin/chromium' });
  await testStudio(browser, cookie);
  // The owner may read what a viewer would be asked; the gate says the owner is exempt.
  const details = await ownerApi(cookie, '/api/v1/chat/admission');
  check(details.points.length === 3 && details.points[1] === '2. Без спойлерів.\nНавіть натяків.', `points: ${JSON.stringify(details.points)}`);
  await testRulePoints(browser, details);
  await testForm(browser);
  await testQuiz(browser);
  await browser.close();
  check(problems.length === 0, `browser errors:\n${problems.join('\n')}`);
  console.log('Допуск до чату в браузері: усе гаразд.');
}

function start(program, args) {
  return startProcess(children, program, args, { env: { ...process.env, RUST_LOG: 'warn' } });
}

try {
  await main();
} catch (error) {
  console.error(`chat admission: ${error.message}`);
  if (problems.length) console.error(problems.join('\n'));
  process.exitCode = 1;
} finally {
  await openBrowser?.close().catch(() => {});
  for (const child of children) child.kill('SIGKILL');
  rmSync(dataDir, { recursive: true, force: true });
}
