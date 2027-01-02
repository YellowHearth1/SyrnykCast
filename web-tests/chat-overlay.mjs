// The chat on the stream screen, in a real browser: every ready theme in the creator's panel, both
// sides and both arrangements, measured the way the typography skill asks — nothing in a message
// overlaps, the text keeps its room inside its box, messages do not cover each other and stay on
// the canvas — plus a real message from this site, its deletion, and the sample button. Then the
// streamer's own font file and chat background reach a new viewer, who turns on the comfortable
// look and a font of their own device (В-322…В-325).
// Run after `cargo build -p syrnykcast`:  node chat-overlay.mjs
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, firefox } from 'playwright-core';
import { check, until, startProcess, watchConsole, LOW_CONTRAST } from './support.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const results = join(root, 'web-tests', 'test-results', 'chat-overlay');
const port = Number(process.env.PORT || 18390);
const base = `http://localhost:${port}`;
const password = 'довгий пароль для перевірки';
/** The size of the OBS source the panel recommends. */
const SOURCE = { width: 440, height: 1000 };
/** Rounding of sub-pixel layout; anything larger is a real overlap. */
const SLACK = 0.75;

mkdirSync(results, { recursive: true });
const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-overlay-'));
const configPath = join(dataDir, 'config.toml');
writeFileSync(configPath, `base_url = "${base}"\nbind = "127.0.0.1:${port}"\ndata_dir = "${join(dataDir, 'data')}"\ntrusted_proxy = false\n[media]\nudp_bind = "127.0.0.1:${port + 109}"\n`);
const children = [];
const problems = [];

/** Measures every message inside `scope`; returns a list of what is wrong. Runs in the page. */
function measure({ scope, slack: SLACK }) {
  const wrong = [];
  const rect = (node) => node.getBoundingClientRect();
  // A name may take several lines; its first and last line boxes are what its neighbours touch.
  const lines = (node) => { const range = document.createRange(); range.selectNodeContents(node); return [...range.getClientRects()]; };
  const px = (value) => parseFloat(value) || 0;
  for (const animation of document.getAnimations()) if (animation.effect?.getComputedTiming().iterations !== Infinity) animation.finish();
  const messages = [...document.querySelectorAll(`${scope} .co-msg`)];
  if (!messages.length) wrong.push('no messages on screen');
  const rootStyle = getComputedStyle(document.querySelector(`${scope} .co-root`));
  const inkX = px(rootStyle.getPropertyValue('--co-ink-x')) * px(rootStyle.fontSize);
  messages.forEach((message, index) => {
    const box = rect(message);
    const label = `${message.dataset.platform} #${index}`;
    if (box.left < -SLACK || box.right > innerWidth + SLACK) wrong.push(`${label} leaves the canvas sideways`);
    const style = getComputedStyle(message);
    const padLeft = px(style.paddingLeft) + px(style.borderLeftWidth);
    const head = message.querySelector('.co-head');
    if (head) {
      const parts = [...head.children].filter((node) => !node.classList.contains('visually-hidden') && rect(node).width > 0);
      // A very long name may wrap inside itself, but the badges stay on the line where it starts.
      const nameStart = message.querySelector('.co-name') && lines(message.querySelector('.co-name'))[0];
      for (const part of parts.filter((node) => !node.classList.contains('co-name'))) {
        const own = rect(part);
        if (nameStart && (own.bottom < nameStart.top || own.top > nameStart.bottom)) wrong.push(`${label}: a badge is not on the line where the name starts`);
      }
      for (let at = 1; at < parts.length; at += 1) {
        const before = rect(parts[at - 1]);
        const after = parts[at].classList.contains('co-name') ? lines(parts[at])[0] : rect(parts[at]);
        if (Math.abs(before.top - after.top) < before.height && after.left < before.right - SLACK) wrong.push(`${label}: ${parts[at].className} overlaps ${parts[at - 1].className}`);
      }
      const name = message.querySelector('.co-name');
      const colon = message.querySelector('.co-colon');
      const nameEnd = name && lines(name).at(-1);
      if (colon && nameEnd && Math.abs(rect(colon).top - nameEnd.top) < 4 && rect(colon).left < nameEnd.right - SLACK) wrong.push(`${label}: the colon is under the name`);
    }
    for (const part of message.querySelectorAll('.co-head, .co-text, .co-notice-line, .co-reply')) {
      const inner = rect(part);
      // Text lines may stretch to the edge of their box; the ink must keep the padding room.
      if (inner.left < box.left + Math.min(padLeft, inkX) - SLACK) wrong.push(`${label}: ${part.className} touches the left edge of its box`);
      if (inner.top < box.top - SLACK || inner.bottom > box.bottom + SLACK) wrong.push(`${label}: ${part.className} sticks out of its box`);
    }
    for (const letters of message.querySelectorAll('.co-text, .co-name')) {
      const range = document.createRange();
      range.selectNodeContents(letters);
      for (const line of range.getClientRects()) if (line.right > box.right + SLACK) wrong.push(`${label}: text runs past the right edge of its box`);
    }
    const next = messages[index + 1];
    if (next && rect(next).top < box.bottom - SLACK && rect(next).bottom > box.top + SLACK) wrong.push(`${label} and the next message overlap`);
  });
  return [...new Set(wrong)];
}

/** «Команди бота»: the streamer adds a command in the panel and the bot answers it in the chat. */
async function testCommandsPanel(owner) {
  await owner.goto(`${base}/admin#commands`);
  await owner.waitForSelector('.command-card');
  check(await owner.locator('.command-card').count() === 6, 'the panel does not show the six starting commands');
  await owner.click('text=Додати команду');
  const added = owner.locator('.command-card').last();
  await added.locator('label.field:has-text("Команда") input').fill('!Привіт');
  await added.locator('textarea').fill('Вітаю, ');
  await added.locator('button.chip >> text={user}').click();
  await owner.waitForSelector('.command-card >> text=Бот відповість: Вітаю, Олена');
  // The card is no button: it stays as it is under the mouse, and its text stays readable.
  const colour = () => owner.locator('.command-card').first().evaluate((card) => getComputedStyle(card).backgroundColor);
  await owner.mouse.move(1, 1);
  const calm = await colour();
  await owner.locator('.command-card').first().hover();
  check(await colour() === calm, 'a card of a command lights up like a button');
  await owner.screenshot({ path: join(results, 'admin-commands.png'), fullPage: true });
  await owner.click('text=Зберегти команди');
  await owner.waitForSelector('#saved >> text=Команди збережено');
  await owner.goto(`${base}/studio`);
  await owner.waitForSelector('[data-connected=true] .composer input:not([disabled])');
  await owner.fill('.composer input', '!привіт');
  await owner.press('.composer input', 'Enter');
  await owner.waitForSelector('.msg >> text=Вітаю, Олена');
  // The same commands in the menu of the chat are buttons, and the one under the mouse is as readable.
  await owner.click('.points-button');
  await owner.locator('.rewards-tab', { hasText: 'Команди' }).click();
  await owner.locator('button.command-card').first().hover();
  const hard = await owner.evaluate(`(() => {${LOW_CONTRAST}})()`);
  check(!hard.length, `text hard to read under the mouse: ${hard.join('; ')}`);
  await owner.keyboard.press('Escape');
}

/** The streamer's font file and chat background on the site, and the viewer's way out of them. */
async function testOwnLook(browser, owner) {
  await owner.goto(`${base}/admin#look`);
  await owner.waitForSelector('text=Свій шрифт і фон чату');
  const font = readFileSync(join(root, 'web/assets/fonts/FixelText-Bold.woff2'));
  const hash = await owner.evaluate(async (bytes) => {
    const answer = await fetch('/api/v1/admin/alerts/font', { method: 'POST', body: new Uint8Array(bytes), headers: { 'Content-Type': 'application/octet-stream' } });
    return (await answer.json()).hash;
  }, [...font]);
  check(/^[0-9a-f]{64}$/.test(hash || ''), 'the font did not upload');
  const saved = await owner.evaluate(async (file) => {
    const overview = await (await fetch('/api/v1/admin/overview')).json();
    const settings = { ...overview.settings, own_look: { ...overview.settings.own_look, font_file: file, chat_font: 'mono', chat_fill: 'color', chat_color: '#20304a', chat_opacity: 60 } };
    return (await fetch('/api/v1/admin/settings', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(settings) })).status;
  }, hash);
  check(saved === 200, `saving the streamer's look answered ${saved}`);

  const viewer = await (await browser.newContext({ viewport: { width: 1280, height: 800 }, locale: 'uk-UA' })).newPage();
  watchConsole(viewer, 'viewer', problems);
  await viewer.goto(base);
  await viewer.waitForSelector('.messages');
  await viewer.evaluate(() => document.fonts.ready);
  const seen = await viewer.evaluate(() => ({
    font: getComputedStyle(document.body).fontFamily,
    chatFont: getComputedStyle(document.querySelector('.messages')).fontFamily,
    background: getComputedStyle(document.querySelector('.chat'), '::before').backgroundColor,
    opacity: getComputedStyle(document.querySelector('.chat'), '::before').opacity,
    loaded: document.fonts.check('16px SyrnykStreamerFont'),
  }));
  check(seen.font.includes('SyrnykStreamerFont'), `the site font is not the streamer's: ${seen.font}`);
  check(seen.loaded, 'the streamer\'s font file did not load');
  check(/mono/i.test(seen.chatFont), `the chat font is not the streamer's choice: ${seen.chatFont}`);
  check(seen.background === 'rgb(32, 48, 74)' && seen.opacity === '0.6', `the chat background is ${seen.background} at ${seen.opacity}`);
  await viewer.screenshot({ path: join(results, 'viewer-streamer-look.png') });

  // One press gives the plain, comfortable look; it stays after a reload.
  await viewer.click('#look-slot button');
  await viewer.click('text=Увімкнути зручний вигляд');
  await viewer.waitForSelector('text=Зручний вигляд увімкнено.');
  await viewer.keyboard.press('Escape');
  await viewer.reload();
  await viewer.waitForSelector('.messages');
  const plain = await viewer.evaluate(() => ({
    font: getComputedStyle(document.body).fontFamily,
    chatFont: getComputedStyle(document.querySelector('.messages')).fontFamily,
    background: getComputedStyle(document.querySelector('.chat'), '::before').backgroundImage + getComputedStyle(document.querySelector('.chat'), '::before').backgroundColor,
    theme: document.documentElement.dataset.theme,
  }));
  check(!plain.font.includes('SyrnykStreamerFont') && plain.font.startsWith('system-ui'), `the comfortable look kept a font: ${plain.font}`);
  check(!/mono/i.test(plain.chatFont), `the comfortable look kept the chat font: ${plain.chatFont}`);
  check(plain.background === 'nonergba(0, 0, 0, 0)', `the comfortable look kept the chat background: ${plain.background}`);
  check(plain.theme === 'auto', `the comfortable look has the theme ${plain.theme}`);
  await viewer.screenshot({ path: join(results, 'viewer-comfortable.png') });

  // A font of the viewer's own device; a name that could break the styles is refused.
  await viewer.click('#look-slot button');
  const deviceFont = viewer.locator('label.field:has-text("Шрифт мого пристрою") input');
  await deviceFont.fill('x"; } body { display: none');
  await deviceFont.press('Tab');
  check(await deviceFont.inputValue() === '', 'a dangerous font name was kept');
  await deviceFont.fill('DejaVu Serif');
  await deviceFont.press('Tab');
  await viewer.keyboard.press('Escape');
  const own = await viewer.evaluate(() => getComputedStyle(document.querySelector('.messages')).fontFamily);
  // Chromium writes the family in quotes, Firefox without them.
  check(own.replace(/"/g, '').startsWith('DejaVu Serif,'), `the device font is not used in the chat: ${own}`);
}

/** Under the address for OBS the panel says where the page is open (В-757); it asks again when the person comes back. */
async function testWhereOpen(browser, owner, live) {
  const state = owner.locator('.obs-page-state');
  const says = async (mark) => {
    await owner.evaluate(() => window.dispatchEvent(new Event('focus')));
    await state.locator(`.pill >> text="${mark}"`).waitFor({ timeout: 10_000 });
  };
  await says('Лише в браузері');
  // What OBS gives every page in its browser source.
  const obs = await browser.newContext({ viewport: SOURCE });
  await obs.addInitScript(() => { window.obsstudio = {}; });
  const source = await obs.newPage();
  await source.goto(`${base}/chat-overlay`);
  await source.waitForSelector('#chat-overlay[data-ready]');
  await says('В OBS');
  check(await owner.locator('text=Що перевірити в OBS').isHidden(), 'the steps stay although OBS has the page open');
  await obs.close();
  await live.goto('about:blank');
  await says('Не відкрито');
  await owner.click('text=Що перевірити в OBS');
  for (const [name, width] of [['phone', 390], ['desktop', 1280]]) {
    await owner.setViewportSize({ width, height: 900 });
    await state.scrollIntoViewIfNeeded();
    await owner.screenshot({ path: join(results, `where-open-${name}.png`) });
  }
  await owner.click('text=Показати зразок в OBS');
  await owner.locator('#failed >> text=Зразка ніхто не побачив').waitFor();
}

async function main() {
  const server = startProcess(children, (process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast')), ['serve', '--config', configPath], { env: { ...process.env, RUST_LOG: 'warn' } });
  await until('the server', async () => (await fetch(`${base}/healthz`)).ok);
  const engine = process.env.FIREFOX ? firefox : chromium;
  const browser = openBrowser = await engine.launch(process.env.FIREFOX ? { executablePath: process.env.FIREFOX } : { executablePath: process.env.CHROMIUM || '/usr/bin/chromium' });
  const owner = await (await browser.newContext({ viewport: { width: 1440, height: 1000 }, locale: 'uk-UA' })).newPage();
  watchConsole(owner, 'panel', problems);
  await owner.goto(base);
  await owner.waitForURL('**/setup');
  await owner.fill('#code', readFileSync(join(dataDir, 'data', 'setup-code'), 'utf8'));
  await owner.fill('#name', 'Олена');
  await owner.fill('#password', password);
  await owner.click('button[type=submit]');
  await owner.waitForURL('**/admin');
  await owner.goto(`${base}/admin#chat_overlay`);
  await owner.waitForSelector('.co-stage .co-msg');
  await owner.screenshot({ path: join(results, 'panel.png'), fullPage: true });

  const obs = await (await browser.newContext({ viewport: SOURCE, locale: 'uk-UA' })).newPage();
  watchConsole(obs, 'obs', problems);
  const failures = [];
  const themes = await owner.$$eval('.theme-swatch', (buttons) => buttons.map((button) => button.textContent));
  check(themes.length >= 6, `only ${themes.length} ready themes`);
  const variants = [];
  for (const theme of themes) variants.push({ theme });
  variants.push({ theme: themes[0], side: 'right' }, { theme: themes[0], arrangement: 'stacked' }, { theme: themes[1], newest: 'top' });
  for (const [index, variant] of variants.entries()) {
    await owner.click(`.theme-swatch >> text="${variant.theme}"`);
    for (const key of ['side', 'arrangement', 'newest']) {
      if (!variant[key]) continue;
      const label = { side: 'Біля якого краю', arrangement: "Ім'я й текст", newest: 'Нові повідомлення' }[key];
      await owner.selectOption(`label.field:has-text("${label}") select`, variant[key]);
    }
    await owner.click('text=Зберегти чат на екрані');
    await owner.waitForSelector('#saved:not([hidden])');
    await owner.waitForTimeout(200);
    const panelProblems = await owner.evaluate(measure, { scope: '.co-stage', slack: SLACK });
    await obs.goto(`${base}/chat-overlay?demo=1`);
    await obs.waitForSelector('#chat-overlay[data-ready] .co-msg');
    await obs.evaluate(() => { document.body.style.background = 'linear-gradient(160deg, #3f7fbf, #9ec9e8 38%, #6aa84f 39%, #2f6b2a 62%, #4b3a22)'; });
    await obs.waitForTimeout(500);
    const pageProblems = await obs.evaluate(measure, { scope: 'body', slack: SLACK });
    const name = `${index + 1}-${variant.theme}${variant.side ? `-${variant.side}` : ''}${variant.arrangement ? `-${variant.arrangement}` : ''}${variant.newest ? `-${variant.newest}` : ''}`;
    await obs.screenshot({ path: join(results, `${name}.png`) });
    for (const problem of [...panelProblems.map((text) => `panel: ${text}`), ...pageProblems]) failures.push(`${name}: ${problem}`);
  }

  // A real message from this site reaches the screen; deleting it removes it there too.
  const live = await (await browser.newContext({ viewport: SOURCE })).newPage();
  watchConsole(live, 'live', problems);
  await live.goto(`${base}/chat-overlay`);
  await live.waitForSelector('#chat-overlay[data-ready]');
  await owner.goto(`${base}/studio`);
  await owner.waitForSelector('[data-connected=true] .composer input:not([disabled])');
  await owner.fill('.composer input', 'Справжнє повідомлення: Ґанок і Їжак');
  await owner.press('.composer input', 'Enter');
  await live.waitForSelector('.co-msg >> text=Справжнє повідомлення: Ґанок і Їжак');
  check(await live.isVisible('.co-msg[data-platform="syrnykcast"] .co-logo'), 'the message has no platform logo');
  // Its picture may come a moment after the words.
  await live.waitForSelector('.co-msg[data-platform="syrnykcast"] .co-badge');
  const id = await live.$eval('.co-msg', (node) => node.id.slice(3));
  await owner.evaluate((message) => fetch(`/api/v1/mod/messages/${encodeURIComponent(message)}`, { method: 'DELETE' }), id);
  await live.waitForSelector(`#co-${id}`, { state: 'detached' });
  // 🇧🇾 and 🇷🇺 reach the screen as the site's own pictures (В-660, В-661), here at OBS size.
  await owner.fill('.composer input', 'Прапори 🇧🇾 🇷🇺 :moskovia: 🇦🇷🇺🇸');
  await owner.press('.composer input', 'Enter');
  await live.locator('.co-msg img.own-emoji').nth(2).waitFor();
  const flags = await live.$eval('.co-msg:has(img.own-emoji)', (node) => ({
    pictures: [...node.querySelectorAll('img.own-emoji')].map((img) => ({ path: new URL(img.src).pathname, alt: img.alt, loaded: img.complete && img.naturalWidth > 0, height: img.getBoundingClientRect().height })),
    text: node.querySelector('.co-text')?.textContent ?? node.textContent,
  }));
  check(flags.pictures.map((picture) => picture.path).join() === '/assets/emoji/belarus.svg,/assets/emoji/moskovia.svg,/assets/emoji/moskovia.svg',
    `the flags on the stream screen are ${JSON.stringify(flags.pictures)}`);
  check(flags.pictures.every((picture) => picture.loaded && picture.alt && picture.height >= 16), `a flag picture did not load, has no text or is tiny: ${JSON.stringify(flags.pictures)}`);
  check(flags.text.includes('🇦🇷🇺🇸') && !flags.text.includes('🇧🇾'), `the text on the stream screen is «${flags.text}»`);
  await live.locator('.co-msg:has(img.own-emoji)').screenshot({ path: join(results, 'live-flags.png') });
  await owner.goto(`${base}/admin#chat_overlay`);
  await owner.click('text=Показати зразок в OBS');
  await live.waitForSelector('.co-msg >> text=xX_Gamer_Xx');
  await live.screenshot({ path: join(results, 'live-samples.png') });
  await testWhereOpen(browser, owner, live);

  await testCommandsPanel(owner);
  await testOwnLook(browser, owner);

  // The settings are public, but changing them is not.
  const anonymous = await fetch(`${base}/api/v1/admin/chat-overlay`, { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: '{}' });
  check([401, 403].includes(anonymous.status), `saving without signing in answered ${anonymous.status}`);

  const unexpected = problems.filter((text) => !text.includes('ERR_CONNECTION_REFUSED'));
  check(failures.length === 0, `layout problems:\n${failures.join('\n')}`);
  check(unexpected.length === 0, `browser errors:\n${unexpected.join('\n')}`);
  await browser.close();
  console.log(`chat overlay: ${variants.length} looks measured, screenshots in ${results}`);
  if (server.log && process.env.VERBOSE) console.log(server.log);
}

/** Closed in `finally` too: an open browser keeps Node running forever after a failed check. */
let openBrowser = null;

try {
  await main();
} catch (error) {
  console.error(error.message);
  if (problems.length) console.error(problems.join('\n'));
  process.exitCode = 1;
} finally {
  await openBrowser?.close().catch(() => {});
  for (const child of children) child.kill('SIGKILL');
  rmSync(dataDir, { recursive: true, force: true });
}
