// The badge constructor and its editor (В-705, В-709) in a real browser: the editor loads only when
// opened, a badge is dragged with the mouse and snaps back to its aligned place with a guide shown,
// arrows nudge it by 1 px and by 10 px with Shift as one step of the history, undo and redo, the
// size and turn buttons, the pixel grid from 500 %, «Скинути» and its undo, «Зберегти» and the saved
// settings, the transform on the OBS page, the hints in English, and a phone at 390×844 with the
// hints under the stage and a badge dragged with a finger (through CDP touch events in Chromium).
// Run after `cargo build -p syrnykcast`:  node layout-editor.mjs   (FIREFOX=/usr/bin/firefox for Firefox)
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, firefox } from 'playwright-core';
import { check, until, startProcess, watchConsole } from './support.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const engineName = process.env.FIREFOX ? 'firefox' : 'chromium';
const results = join(root, 'web-tests', 'test-results', 'layout-editor');
const port = Number(process.env.PORT || 18430);
const base = `http://localhost:${port}`;
const password = 'довгий пароль для перевірки';
/** A badge moves in hundredths of the capital height, so one pixel comes back rounded by up to this. */
const ROUNDING = 0.2;

mkdirSync(results, { recursive: true });
const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-layout-'));
const configPath = join(dataDir, 'config.toml');
writeFileSync(configPath, `base_url = "${base}"\nbind = "127.0.0.1:${port}"\ndata_dir = "${join(dataDir, 'data')}"\ntrusted_proxy = false\n[media]\nudp_bind = "127.0.0.1:${port + 109}"\n`);
const children = [];
const problems = [];

const constructorCard = (page) => page.locator('section.card', { has: page.locator('h2', { hasText: 'Конструктор значків' }) });

async function openEditor(page) {
  await page.goto(`${base}/admin#chat_overlay`);
  await page.waitForSelector('.co-stage .co-msg');
  const card = constructorCard(page);
  const loaded = [];
  page.on('request', (request) => { if (request.url().includes('layout-editor')) loaded.push(request.url()); });
  check(!(await page.evaluate(() => [...document.scripts].some((script) => script.src.includes('layout-editor')))), 'the editor is part of the page before it is opened');
  await card.getByRole('button', { name: 'Відкрити конструктор' }).click();
  await page.waitForSelector('.le-spot');
  const sheet = page.locator('.le-full');
  check(await sheet.evaluate((node) => getComputedStyle(node).position === 'fixed' && node.getBoundingClientRect().top === 0 && node.parentElement === document.body), 'the open constructor does not take the whole window');
  check(loaded.some((url) => url.endsWith('/assets/layout-editor.js')) && loaded.some((url) => url.endsWith('/assets/layout-editor.css')), `the editor was not loaded on demand: ${loaded.join(', ')}`);
  return sheet;
}

const field = async (page, label) => Number((await page.getByLabel(label, { exact: true }).inputValue()).replace(',', '.'));
const centre = async (locator) => { const box = await locator.boundingBox(); return { x: box.x + box.width / 2, y: box.y + box.height / 2 }; };
const zoomOf = async (page) => Number((await page.locator('.le-zoom').textContent()).replace(/[^\d]/g, '')) / 100;

async function mouseDrag(page, from, to, { keepDown = false } = {}) {
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  for (let step = 1; step <= 10; step += 1) await page.mouse.move(from.x + ((to.x - from.x) * step) / 10, from.y + ((to.y - from.y) * step) / 10);
  if (!keepDown) await page.mouse.up();
}

async function desktop(browser) {
  const context = await browser.newContext({ viewport: { width: 1366, height: 900 }, locale: 'uk-UA' });
  const page = lastPage = await context.newPage();
  watchConsole(page, 'desktop', problems);
  await page.goto(base);
  await page.waitForURL('**/setup');
  await page.fill('#code', readFileSync(join(dataDir, 'data', 'setup-code'), 'utf8'));
  await page.fill('#name', 'Олена');
  await page.fill('#password', password);
  await page.click('button[type=submit]');
  await page.waitForURL('**/admin');
  const card = await openEditor(page);
  const keys = await page.locator('.le-keys').first().textContent();
  check(keys.includes('Enter'), `the hints panel lists no shortcuts: ${keys}`);

  // Zoom with the shortcuts: 100 %, then three steps up.
  await page.locator('.le-canvas').focus();
  await page.keyboard.press('Control+Digit1');
  for (let step = 0; step < 3; step += 1) await page.keyboard.press('Control+Equal');
  check(await zoomOf(page) === 3, `zoom is ${await zoomOf(page)}, not 3`);
  // Zoom keeps the middle of the view in place; the badges start at the left edge.
  await page.locator('.le-viewport').evaluate((view) => { view.scrollLeft = 0; view.scrollTop = 0; });

  // Select the platform logo by clicking it, then drag it with the mouse.
  const logo = page.locator('.le-stage [data-mark-key="logo"]').first();
  // The stage itself ignores the pointer (the canvas above it takes it), so click where the logo is drawn.
  const logoAt = await centre(logo);
  await page.mouse.click(logoAt.x, logoAt.y);
  const atLogo = await page.evaluate(({ x, y }) => { const node = document.elementFromPoint(x, y); return `${node?.tagName}.${node?.className} sheet=${JSON.stringify(document.querySelector('.le-full')?.getBoundingClientRect())} canvas=${JSON.stringify(document.querySelector('.le-canvas')?.getBoundingClientRect())}`; }, logoAt);
  check(await page.locator('.le-picker').inputValue() === 'logo', `clicking the logo at ${JSON.stringify(logoAt)} does not select it: ${atLogo}`);
  check((await page.locator('.le-hints').textContent()).includes('Переміщення'), 'the hints do not explain moving');
  const start = await centre(logo);
  await mouseDrag(page, start, { x: start.x + 60, y: start.y + 21 });
  const draggedX = await field(page, 'Вправо, px');
  check(Math.abs(draggedX) > 5, `the drag did not move the logo: x = ${draggedX}`);

  // Drag it back to 3 screen pixels from its aligned place: it snaps there and a guide shows.
  const zoom = await zoomOf(page);
  const now = await centre(page.locator('.le-frame'));
  const aligned = { x: now.x - draggedX * zoom, y: now.y - (await field(page, 'Вниз, px')) * zoom };
  await mouseDrag(page, now, { x: aligned.x + 3, y: aligned.y + 2 }, { keepDown: true });
  const guides = await page.locator('.le-guide').count();
  await page.mouse.up();
  check(guides > 0, 'no guide is shown while the logo is near its aligned place');
  check(await field(page, 'Вправо, px') === 0 && await field(page, 'Вниз, px') === 0, `the logo did not snap to its aligned place: ${await field(page, 'Вправо, px')}, ${await field(page, 'Вниз, px')}`);

  // Arrows: 1 px, and 10 px with Shift; the run is one step of the history.
  await page.keyboard.press('ArrowRight');
  const one = await field(page, 'Вправо, px');
  await page.keyboard.press('Shift+ArrowRight');
  const eleven = await field(page, 'Вправо, px');
  check(Math.abs(one - 1) < ROUNDING && Math.abs(eleven - 11) < ROUNDING, `arrows moved by ${one} and ${eleven - one}`);
  await page.keyboard.press('Control+KeyZ');
  check(await field(page, 'Вправо, px') === 0, `undo did not take back the run of nudges: ${await field(page, 'Вправо, px')}`);
  await page.keyboard.press('Control+Shift+KeyZ');
  check(Math.abs(await field(page, 'Вправо, px') - eleven) < 0.01, 'redo did not bring the nudges back');

  // Buttons do the same for people without a keyboard.
  await page.getByRole('button', { name: 'Повернути на 15° за годинниковою стрілкою' }).click();
  await page.getByRole('button', { name: 'Більше на 5 %' }).click();
  check(await field(page, 'Кут, °') === 15 && await field(page, 'Розмір, %') === 105, 'the turn and size buttons do not work');

  // The pixel grid appears from 500 % and Ctrl+' hides it.
  await page.locator('.le-canvas').focus();
  await page.keyboard.press('Control+Equal');
  await page.keyboard.press('Control+Equal');
  check(await zoomOf(page) === 5 && await page.locator('.le-grid').isVisible(), 'no pixel grid at 500 %');
  await page.keyboard.press('Control+Quote');
  check(!(await page.locator('.le-grid').isVisible()), "Ctrl+' does not hide the grid");
  await page.keyboard.press('Control+Quote');
  await page.keyboard.press('Control+Digit0');
  await page.screenshot({ path: join(results, `${engineName}-desktop.png`) });

  // «Скинути» puts every badge back, and the editor can undo it.
  await card.getByRole('button', { name: 'Скинути', exact: true }).click();
  check(await field(page, 'Вправо, px') === 0 && await field(page, 'Кут, °') === 0, 'reset left the logo moved');
  await page.getByRole('button', { name: 'Скасувати', exact: true }).click();
  check(await field(page, 'Кут, °') === 15, 'undo does not bring back what reset removed');

  // «Зберегти» stores the placement; the OBS page turns the logo and leaves the rest aligned.
  const saved = page.waitForResponse((response) => response.url().endsWith('/api/v1/admin/chat-overlay') && response.request().method() === 'PUT');
  await card.getByRole('button', { name: 'Зберегти', exact: true }).click();
  check((await saved).ok(), 'saving failed');
  const marks = await page.evaluate(async () => (await (await fetch('/api/v1/chat-overlay/settings')).json()).marks);
  check(marks.logo && marks.logo.rotate === 15 && marks.logo.scale === 105 && marks.logo.dx > 0 && Object.keys(marks).length === 1, `saved marks: ${JSON.stringify(marks)}`);
  const obs = await context.newPage();
  watchConsole(obs, 'obs', problems);
  await obs.goto(`${base}/chat-overlay?demo=1`);
  await obs.waitForSelector('.co-msg [data-mark-key="logo"]');
  const transforms = await obs.evaluate(() => ({
    logo: getComputedStyle(document.querySelector('[data-mark-key="logo"]')).transform,
    badge: getComputedStyle(document.querySelector('.co-badge')).transform,
  }));
  check(transforms.logo.startsWith('matrix') && transforms.badge === 'none', `OBS transforms: ${JSON.stringify(transforms)}`);

  // The hints speak English to an English reader.
  const english = await (await browser.newContext({ viewport: { width: 1366, height: 900 }, locale: 'en-GB', storageState: await context.storageState() })).newPage();
  watchConsole(english, 'english', problems);
  await openEditor(english);
  const hints = await english.locator('.le-hints').textContent();
  check(hints.includes('Hints') && hints.includes('All shortcuts') && hints.includes('Select'), `English hints: ${hints}`);
  await english.context().close();
  return context;
}

async function touchDrag(page, from, to) {
  const cdp = await page.context().newCDPSession(page);
  const at = (point) => [{ x: point.x, y: point.y, id: 1 }];
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: at(from) });
  for (let step = 1; step <= 10; step += 1) {
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: at({ x: from.x + ((to.x - from.x) * step) / 10, y: from.y + ((to.y - from.y) * step) / 10 }) });
  }
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
}

async function phone(browser, signedIn) {
  const options = { viewport: { width: 390, height: 844 }, hasTouch: true, locale: 'uk-UA', storageState: await signedIn.storageState() };
  if (engineName === 'chromium') options.isMobile = true;
  const page = lastPage = await (await browser.newContext(options)).newPage();
  watchConsole(page, 'phone', problems);
  await openEditor(page);
  await page.locator('.le-viewport').scrollIntoViewIfNeeded();
  const wide = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  check(wide <= 1, `the phone page scrolls sideways by ${wide} px`);
  const [stage, hints] = await Promise.all([page.locator('.le-viewport').boundingBox(), page.locator('.le-hints').boundingBox()]);
  check(hints.y >= stage.y + stage.height, 'the hints are not under the stage on a phone');
  const badge = page.locator('.le-stage [data-mark-key="vip"]').first();
  const from = await centre(badge);
  if (engineName === 'chromium') {
    await touchDrag(page, from, { x: from.x + 40, y: from.y + 25 });
    check(await page.locator('.le-picker').inputValue() === 'vip', 'a finger does not select the badge');
    check(Math.abs(await field(page, 'Вправо, px')) > 3, 'a finger does not move the badge');
  } else {
    // Playwright drives no touch drag in Firefox; a tap must still select the badge.
    await page.touchscreen.tap(from.x, from.y);
    check(await page.locator('.le-picker').inputValue() === 'vip', 'a tap does not select the badge');
  }
  await page.screenshot({ path: join(results, `${engineName}-phone.png`) });
}

async function main() {
  startProcess(children, (process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast')), ['serve', '--config', configPath], { env: { ...process.env, RUST_LOG: 'warn' } });
  await until('the server', async () => (await fetch(`${base}/healthz`)).ok);
  const engine = process.env.FIREFOX ? firefox : chromium;
  const browser = openBrowser = await engine.launch(process.env.FIREFOX ? { executablePath: process.env.FIREFOX } : { executablePath: process.env.CHROMIUM || '/usr/bin/chromium' });
  const signedIn = await desktop(browser);
  await phone(browser, signedIn);
  check(problems.length === 0, `console errors:\n${problems.join('\n')}`);
  console.log(`Конструктор значків у ${engineName}: усе гаразд (знімки: ${results}).`);
}

/** Closed in `finally` too: an open browser keeps Node running forever after a failed check. */
let openBrowser = null;
/** The page a failed check happened on, for a screenshot. */
let lastPage = null;

try {
  await main();
} catch (error) {
  console.error(error.message);
  await lastPage?.screenshot({ path: join(results, `${engineName}-failure.png`) }).catch(() => {});
  if (problems.length) console.error(problems.join('\n'));
  process.exitCode = 1;
} finally {
  await openBrowser?.close().catch(() => {});
  for (const child of children) child.kill('SIGKILL');
  rmSync(dataDir, { recursive: true, force: true });
}
