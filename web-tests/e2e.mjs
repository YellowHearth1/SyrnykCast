// End-to-end check of the real path: FFmpeg publishes over WHIP, Chromium plays over WHEP.
// Run from this folder after `cargo build -p syrnykcast`: npm install && npm test
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';
import { check, until, startProcess, watchConsole as watch, publishTestVideo, measureLatency, median, webrtcWorks } from './support.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const results = join(root, 'web-tests', 'test-results');
const port = Number(process.env.PORT || 18080);
const udpPort = port + 109;
const base = `http://localhost:${port}`;
const password = 'довгий пароль для перевірки';
const encoder = process.env.ENCODER || 'libx264';
const LATENCY_SAMPLES = 6;

mkdirSync(results, { recursive: true });
const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-e2e-'));
const configPath = join(dataDir, 'config.toml');
writeFileSync(configPath, `base_url = "${base}"\nbind = "127.0.0.1:${port}"\ndata_dir = "${join(dataDir, 'data')}"\ntrusted_proxy = false\n[media]\nudp_bind = "0.0.0.0:${udpPort}"\n`);

const children = [];
const problems = [];
const report = {};

const start = (program, args, options) => startProcess(children, program, args, options);
const watchConsole = (page, label) => watch(page, label, problems);
const publish = (key) => publishTestVideo(start, base, key, encoder);

/** Starts the setup wizard for `config` and returns it with the link it prints. */
async function startWizard(config) {
  const wizard = start((process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast')), ['setup', '--config', config, '--no-open'],
    { env: { ...process.env, RUST_LOG: 'warn', XDG_DATA_HOME: join(dataDir, 'xdg') } });
  return [wizard, await until('the wizard link', () => wizard.out.match(/http:\/\/127\.0\.0\.1:\d+\/#\S+/)?.[0])];
}

/** Another domain than the saved one: the wizard offers the saved one as the old one (В-753). */
async function testDomainChange(browser) {
  const config = join(dataDir, 'moved.toml');
  writeFileSync(config, `base_url = "https://old.example.ua"\nbind = "127.0.0.1:8080"\ndata_dir = "${join(dataDir, 'moved')}"\n`);
  const [wizard, address] = await startWizard(config);
  const context = await browser.newContext({ locale: 'uk-UA' });
  const page = await context.newPage();
  watchConsole(page, 'wizard');
  await page.goto(address);
  await page.waitForFunction(() => document.querySelector('#domain').value === 'old.example.ua');
  const type = async (domain) => { await page.fill('#domain', domain); await page.locator('#domain').blur(); };
  await type('new.example.ua');
  check(await page.inputValue('#previous') === 'old.example.ua', 'the wizard does not offer the old domain');
  check(await page.isVisible('#previous'), 'the offered old domain is hidden');
  await type('old.example.ua');
  check(await page.inputValue('#previous') === '', 'the old domain stays though nothing changes');
  await type('new.example.ua');
  await page.fill('#previous', '');
  await page.fill('#https-port', '443');
  check(await page.inputValue('#previous') === '', 'the old domain comes back though the owner cleared it');
  await context.close();
  wizard.kill('SIGTERM');
}

/** «Сайт переїхав» on the home page: what still knows the old address, ticked off one by one (В-753). */
async function testAddressChange(page) {
  const item = (id, kind, title, address) => ({ id, kind, title, address, done: false });
  let change = { from: 'https://old.example.ua', to: 'https://stream.example.ua', at: 1, items: [
    item('sign-in-twitch', 'sign_in', 'Twitch', 'https://stream.example.ua/auth/callback/twitch'),
    item('webhook-kofi', 'webhook', 'Ko-fi', 'https://stream.example.ua/api/v1/kofi/webhook'),
    item('obs', 'obs', '', 'https://stream.example.ua/whip')] };
  await page.route('**/api/v1/admin/summary', async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, json: { ...await response.json(), address_changed: true } });
  });
  await page.route('**/api/v1/admin/address-change', async (route) => {
    const request = route.request();
    if (request.method() === 'DELETE') change = null;
    if (request.method() === 'POST') { const { id, done } = request.postDataJSON(); change.items.find((one) => one.id === id).done = done; }
    await route.fulfill({ json: { change } });
  });
  await page.click('#tabs >> text="Головна"');
  const card = page.locator('.card', { hasText: 'Сайт переїхав' });
  await card.waitFor();
  check(await card.locator('input[readonly]').count() === 3, 'the card does not show the three addresses');
  check(await card.locator('a[href="https://dev.twitch.tv/console/apps"]').count() === 1, 'no link to the application on Twitch');
  const asked = ['silent', 'no_name'];
  await page.route('**/api/v1/admin/address-change/check', (route) => route.fulfill({ json: { reach: { to: asked.shift(), from: 'here' } } }));
  await card.locator('button', { hasText: 'Перевірити обидві адреси' }).click();
  await card.locator('.err', { hasText: 'з телефона без Wi-Fi' }).waitFor();
  check(await card.locator('.good').count() === 1, 'the old address that leads here is not called fine');
  await page.screenshot({ path: join(results, 'admin-address-change.png'), fullPage: true });
  await card.getByLabel('OBS: трансляція').check();
  await card.locator('button', { hasText: 'лишилося 2' }).waitFor();
  check(await card.locator('input[readonly]').count() === 2, 'a finished line still shows its address');
  await card.locator('button', { hasText: 'лишилося 2' }).click();
  await card.waitFor({ state: 'detached' });
  await page.unroute('**/api/v1/admin/summary');
  await page.unroute('**/api/v1/admin/address-change');
  await page.unroute('**/api/v1/admin/address-change/check');
}

async function testWizard(browser) {
  const config = join(dataDir, 'wizard.toml');
  const [wizard, address] = await startWizard(config);
  const refused = await fetch(address.split('#')[0] + 'api/state');
  check(refused.status === 403, 'the wizard API works without its token');
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, locale: 'uk-UA' });
  const page = await context.newPage();
  watchConsole(page, 'wizard');
  await page.goto(address);
  await page.waitForSelector('#port-buttons button', { state: 'attached' });
  // Rare fields wait under «Додатково»; a pasted address is cut down to the domain.
  check(!(await page.evaluate(() => document.querySelector('#advanced').open)), '«Додатково» is open for a newcomer');
  await page.fill('#domain', 'https://Stream.Example.ua/watch?x=1');
  await page.uncheck('#external');
  await page.click('#form button[type=submit]');
  check(await page.inputValue('#domain') === 'stream.example.ua', `the pasted address was not cut to the domain: ${await page.inputValue('#domain')}`);
  await page.waitForSelector('text=Домен ще не вказує на сервер', { timeout: 15000 }).catch(() => page.waitForSelector('#report .list-row'));
  await page.screenshot({ path: join(results, 'wizard-domain.png'), fullPage: true });
  await page.check('input[value=local]');
  if (!(await page.evaluate(() => document.querySelector('#advanced').open))) await page.click('#advanced summary');
  await page.click('#port-buttons button:not([disabled])');
  await page.click('#form button[type=submit]');
  await page.waitForFunction(() => !document.querySelector('#apply-box').hidden);
  await page.click('#save');
  await page.waitForSelector('text=Налаштування збережено');
  check(readFileSync(config, 'utf8').includes('http://localhost:'), 'the wizard did not save the local address');
  await context.close();
  wizard.kill('SIGTERM');
}

async function testOffline(page, server) {
  await page.evaluate(() => navigator.serviceWorker.ready);
  await page.reload();
  await until('service worker control', () => page.evaluate(() => Boolean(navigator.serviceWorker.controller)));
  await until('cached offline page', () => page.evaluate(async () => Boolean(await caches.match('/offline'))));
  // After an update the page must run the new code at once, not the old copy from the cache:
  // mixing the two once showed «forgejo» instead of «Forgejo» on the live site.
  const original = await (await fetch(`${base}/assets/i18n.js`)).text();
  await page.context().route('**/assets/i18n.js', (route) => route.fulfill({ status: 200, contentType: 'text/javascript; charset=utf-8',
    body: `${original}\nglobalThis.syrnykFreshCode = true;\n` }));
  await page.reload();
  await until('the new code after an update', () => page.evaluate(() => globalThis.syrnykFreshCode === true), 8000);
  await page.context().unroute('**/assets/i18n.js');
  server.kill('SIGKILL');
  await page.waitForTimeout(300);
  await page.reload({ timeout: 15000 });
  await page.waitForSelector('text=Сервер зараз вимкнено');
  await page.waitForSelector('text=Наш Fediverse');
  await page.screenshot({ path: join(results, 'phone-offline.png') });
}

/** A viewer picks their own theme, it survives a reload, and the streamer's design can be switched off. */
async function testLook(browser) {
  const context = await browser.newContext({ viewport: { width: 1366, height: 800 }, locale: 'uk-UA' });
  const page = await context.newPage();
  watchConsole(page, 'look');
  await page.goto(base);
  await page.waitForSelector('.msg');
  check(await page.evaluate(() => document.documentElement.dataset.theme) === 'streamer', 'a new viewer does not see the streamer\'s look');
  await page.click('.look-button');
  await page.waitForSelector('#look .swatch');
  const tiles = await page.$$eval('#look .swatch', (nodes) => nodes.length);
  check(tiles >= 24, `only ${tiles} themes in the Appearance window`);
  await page.click('#look .swatch >> text="Папір"');
  const applied = await page.evaluate(() => ({ theme: document.documentElement.dataset.theme, scheme: getComputedStyle(document.documentElement).colorScheme, bg: getComputedStyle(document.body).backgroundColor }));
  check(applied.theme === 'papir' && applied.scheme === 'light' && applied.bg === 'rgb(247, 247, 248)', `the theme was not applied: ${JSON.stringify(applied)}`);
  await page.screenshot({ path: join(results, 'look-dialog.png') });
  await page.click('#look >> text="Готово"');
  await page.reload();
  await page.waitForSelector('.msg');
  check(await page.evaluate(() => document.documentElement.dataset.theme) === 'papir', 'the chosen theme was forgotten after a reload');
  await page.screenshot({ path: join(results, 'look-paper.png') });
  // Theatre mode and a collapsible chat, as people know them from Twitch.
  await page.keyboard.press('Alt+KeyT');
  check(await page.evaluate(() => document.documentElement.classList.contains('theatre') && getComputedStyle(document.querySelector('.topbar')).display === 'none'), 'Alt+T did not open theatre mode');
  await page.keyboard.press('Escape');
  check(await page.evaluate(() => !document.documentElement.classList.contains('theatre')), 'Escape did not leave theatre mode');
  await page.click('#chat-collapse');
  check(await page.isHidden('.side') && await page.isVisible('#chat-expand'), 'the chat did not collapse');
  await page.click('#chat-expand');
  check(await page.isVisible('.side'), 'the chat did not come back');
  check(/^\d+ глядач(і|ів)?$/.test(await page.textContent('#viewers')), 'the viewer count reads wrong');
  await page.click('.look-button');
  await page.click('#look >> text="Не застосовувати оформлення стримера"');
  const off = await page.evaluate(() => ({ css: document.querySelector('link[href="/custom.css"]').disabled, layout: document.documentElement.dataset.streamerLayout }));
  check(off.css && off.layout === 'off', `the streamer's design is still applied: ${JSON.stringify(off)}`);
  await context.close();
}

/** The promise to viewers exists in both interface languages. */
async function testPrivacyPage(browser) {
  for (const [locale, heading] of [['uk-UA', 'Ваша приватність'], ['en-US', 'Your privacy']]) {
    const context = await browser.newContext({ locale });
    const page = await context.newPage();
    await page.goto(`${base}/privacy`);
    await page.waitForSelector(`h1:visible:has-text("${heading}")`);
    check((await page.locator('h1:visible').count()) === 1, 'both languages are shown at once');
    await context.close();
  }
}

/**
 * A browser set to muscovite in any form is refused on every page and gets no stream (В-648…В-650);
 * Belarusian and Ukrainian browsers watch as usual. The refusal is looked at on a computer and a phone.
 */
async function testRussianInterface(browser, canPlay) {
  for (const [locale, viewport] of [['ru-RU', { width: 1366, height: 800 }], ['ru-BY', { width: 390, height: 844 }]]) {
    const context = await browser.newContext({ viewport, locale });
    const page = await context.newPage();
    const response = await page.goto(base);
    check(response.status() === 403, `a ${locale} browser got ${response.status()} for the viewer page`);
    await page.waitForSelector('h1:has-text("Not available in a muscovite interface")');
    await page.click('summary:has-text("Українською")');
    await page.waitForSelector('details[lang="uk"] h2:has-text("Недоступно з московським інтерфейсом")');
    check(await page.locator('video').count() === 0, `a ${locale} browser got the player`);
    // The browser adds Accept-Language to its own requests, so the stream is refused too.
    const statuses = await page.evaluate(async () => Promise.all([
      fetch('/whep', { method: 'POST', headers: { 'Content-Type': 'application/sdp' }, body: 'v=0\r\n' }).then((r) => r.status),
      fetch('/api/v1/me').then((r) => r.status),
      fetch('/chat').then((r) => r.status),
    ]));
    check(statuses.every((status) => status === 403), `a ${locale} browser was not refused everywhere: ${statuses}`);
    await page.screenshot({ path: join(results, `russian-interface-${viewport.width}.png`), fullPage: true });
    await context.close();
  }
  // A page that reached the browser anyway (a cache, a header changed on the way) leaves for /region.
  // Every request is rewritten: extraHTTPHeaders would add a second header next to Chromium's own.
  const gated = await browser.newContext({ locale: 'ru-RU' });
  await gated.route('**/*', (route) => route.continue({ headers: { ...route.request().headers(), 'accept-language': 'uk-UA' } }));
  const gatedPage = await gated.newPage();
  for (const path of ['/', '/chat', '/studio']) {
    await gatedPage.goto(`${base}${path}`);
    await gatedPage.waitForURL('**/region');
    check(await gatedPage.locator('video').count() === 0, `the client-side gate left the player on ${path}`);
  }
  await gated.close();
  for (const locale of ['be-BY', 'uk-UA']) {
    const context = await browser.newContext({ viewport: { width: 1366, height: 800 }, locale });
    const page = await context.newPage();
    watchConsole(page, locale);
    const response = await page.goto(base);
    check(response.status() === 200, `a ${locale} browser got ${response.status()} for the viewer page`);
    if (canPlay) await until(`video in a ${locale} browser`, () => page.evaluate(() => document.querySelector('video')?.currentTime > 0.3), 20000);
    else await page.waitForSelector('video');
    check(!page.url().endsWith('/region'), `a ${locale} browser was sent to /region`);
    await context.close();
  }
}

/** «Подяка за фолов» (В-692): the switch and a template are saved, and the reset brings the defaults back. */
async function testFollowThanks(page) {
  const stored = () => page.evaluate(async () => (await (await fetch('/api/v1/admin/overview')).json()).settings.follow_thanks);
  await page.click('#tabs >> text="Сайт"');
  const box = page.locator('.card', { hasText: 'Дякувати за фолов на Twitch і YouTube' }).last();
  await box.waitFor();
  const template = box.locator('input:not([type=checkbox])').first();
  check(await template.inputValue() === 'Дякую за фолов, {нік}!', 'the thanks template does not start with the default');
  await template.fill('Вітаю, {нік}!');
  await box.locator('input[type=checkbox]').uncheck();
  await box.locator('button', { hasText: 'Зберегти' }).click();
  await until('the thanks settings to be saved', async () => {
    const thanks = await stored();
    return thanks.template === 'Вітаю, {нік}!' && thanks.enabled === false;
  });
  await page.setViewportSize({ width: 390, height: 800 });
  await box.scrollIntoViewIfNeeded();
  await box.screenshot({ path: join(results, 'admin-follow-thanks-phone.png') });
  await page.setViewportSize({ width: 1366, height: 800 });
  await box.locator('button', { hasText: 'Скинути до типових' }).click();
  await until('the default template to come back', async () => await template.inputValue() === 'Дякую за фолов, {нік}!');
  await box.locator('input[type=checkbox]').check();
  await box.locator('button', { hasText: 'Зберегти' }).click();
  await until('the thanks to be switched on again', async () => (await stored()).enabled === true);
  await box.screenshot({ path: join(results, 'admin-follow-thanks.png') });
}

/** Replies, channel events and a person's card, seen from the studio and from a phone. */
async function testChatTools(context, phonePage) {
  const studio = await context.newPage();
  watchConsole(studio, 'studio');
  await studio.goto(`${base}/studio`);
  await studio.waitForSelector('#tools h3:has-text("Оголошення")');
  await studio.fill('.composer input', '@Олена відповідь на повідомлення');
  await studio.press('.composer input', 'Enter');
  await phonePage.waitForSelector('.msg:has-text("відповідь на повідомлення") .msg-reply');
  check(!(await phonePage.textContent('.msg:has-text("відповідь на повідомлення")')).includes('@Олена відповідь'), 'the answered name is repeated in the text');
  await studio.fill('#tools textarea', 'За 10 хвилин нова гра');
  await studio.click('#tools >> text="Оголосити"');
  await studio.waitForSelector('#tools .pill.ok');
  await phonePage.waitForSelector('.notice-announcement:has-text("За 10 хвилин нова гра")');
  await phonePage.screenshot({ path: join(results, 'phone-chat-events.png') });
  // «Режим фільму» (requirement В-586): one button, and the open board RustTheater reads says so.
  const filmTools = studio.locator('#tools .stack:has(> h3:has-text("Режим фільму"))');
  const filmMode = filmTools.locator('button[role=switch]');
  await filmMode.click();
  await filmTools.locator('button[aria-checked="true"]').waitFor();
  check((await (await fetch(`${base}/api/v1/cinema`)).json()).film_mode === true, 'the board does not show «режим фільму»');
  await filmTools.screenshot({ path: join(results, 'studio-film-mode.png') });
  await filmMode.click();
  await filmTools.locator('button[aria-checked="false"]').waitFor();
  await studio.click('.msg:has-text("Повідомлення з телефона номер 14") .author-button');
  await studio.waitForSelector('#user-card h2');
  check(await studio.isVisible('#user-card button:has-text("Забанити")'), 'the card lists no actions');
  check(await studio.isDisabled('#user-card button:has-text("Забанити")'), 'the channel owner can be banned from the card');
  await studio.screenshot({ path: join(results, 'studio-user-card.png') });
  await studio.keyboard.press('Escape');
  await studio.goto(`${base}/chat`);
  await studio.waitForSelector('.msg:has-text("Повідомлення з телефона номер 14")');
  check(await studio.isVisible('.composer input'), 'the chat page has no message box');
  await studio.close();
}

/** The owner's first screen, the two sections it leads to and the sign-in guides. */
/** Standard emoji are offered even on a channel without its own. */
async function testEmojiMenu(page) {
  await page.click('.emote-toggle');
  await page.waitForSelector('.emote-menu');
  const smileys = await page.locator('#emote-section-u-smileys .emote-grid button').count();
  check(smileys > 50, `the first emoji group is not drawn at once (${smileys} buttons)`);
  const fits = await page.evaluate(() => {
    const box = document.querySelector('.emote-menu').getBoundingClientRect();
    return box.left >= 0 && box.right <= innerWidth + 1 && box.top >= 0 && document.documentElement.scrollWidth <= innerWidth;
  });
  check(fits, 'the emoji menu does not fit on the phone screen');
  await page.screenshot({ path: join(results, 'phone-emoji.png') });
  await page.fill('.emote-menu input[type=search]', 'серце');
  await page.waitForSelector('#emote-section-found button');
  check(!(await page.evaluate(() => [...document.querySelectorAll('.emote-menu .emoji-char')].some((node) => node.textContent === '🇷🇺'))), 'the menu offers the flag of muscovy');
  await page.click('#emote-section-found button[title="червоне серце"]');
  check((await page.inputValue('.composer input')).includes('❤️'), 'the chosen emoji is not in the message box');
  // The two flags the site draws itself (В-660, В-661): in the menu, found by search, and in chat.
  const ownTiles = () => page.evaluate(() => [...document.querySelectorAll('#emote-section-found button img')]
    .map((img) => ({ src: new URL(img.src).pathname, title: img.parentElement.title })));
  for (const [query, path, title] of [['прапор', '/assets/emoji/belarus.svg', 'Білорусь'], ['flag', '/assets/emoji/belarus.svg', 'Білорусь'],
    ['московія', '/assets/emoji/moskovia.svg', 'московія'], ['moskovia', '/assets/emoji/moskovia.svg', 'московія']]) {
    await page.fill('.emote-menu input[type=search]', query);
    await page.waitForSelector('#emote-section-found button');
    const tiles = await ownTiles();
    check(tiles.some((tile) => tile.src === path && tile.title === title), `«${query}» does not find ${path}: ${JSON.stringify(tiles)}`);
  }
  await page.fill('.emote-menu input[type=search]', '');
  await page.click('.emote-rail button[aria-label="Прапори"]');
  const flags = await page.evaluate(() => {
    const section = document.querySelector('#emote-section-u-flags');
    const chars = [...section.querySelectorAll('.emoji-char')].map((node) => node.textContent);
    const own = [...section.querySelectorAll('img')].map((img) => new URL(img.src).pathname);
    return { chars, own, belarusAfter: chars.indexOf('🇧🇼') };
  });
  check(!flags.chars.includes('🇷🇺') && !flags.chars.includes('🇧🇾'), 'the menu offers a regime flag');
  check(flags.own.join() === '/assets/emoji/belarus.svg,/assets/emoji/moskovia.svg', `the flags group has ${JSON.stringify(flags.own)}`);
  await page.locator('#emote-section-u-flags').screenshot({ path: join(results, 'phone-emoji-flags.png') });
  await page.fill('.emote-menu input[type=search]', 'московія');
  await page.click('#emote-section-found button[title="московія"]');
  check((await page.inputValue('.composer input')).includes(':moskovia:'), 'the chosen moskovia is not in the message box');
  await page.keyboard.press('Escape');
  await page.fill('.composer input', 'Дякую за етер ❤️');
  await page.press('.composer input', 'Enter');
  await page.waitForSelector('text=Дякую за етер ❤️');
  // A pair inside 🇦🇷🇺🇸 is not a flag of its own, so it stays two ordinary flags.
  await page.fill('.composer input', 'Прапори 🇧🇾 🇷🇺 :moskovia: :belarus: 🇦🇷🇺🇸');
  await page.press('.composer input', 'Enter');
  const message = page.locator('.msg', { hasText: 'Прапори' }).last();
  await message.locator('img.own-emoji').nth(3).waitFor();
  const shown = await message.evaluate((node) => ({
    pictures: [...node.querySelectorAll('img.own-emoji')].map((img) => ({ path: new URL(img.src).pathname, alt: img.alt, loaded: img.complete && img.naturalWidth > 0 })),
    text: node.textContent,
  }));
  check(shown.pictures.map((picture) => picture.path).join() === '/assets/emoji/belarus.svg,/assets/emoji/moskovia.svg,/assets/emoji/moskovia.svg,/assets/emoji/belarus.svg',
    `the flags in the message are ${JSON.stringify(shown.pictures)}`);
  check(shown.pictures.every((picture) => picture.loaded && picture.alt), `a flag picture did not load or has no text: ${JSON.stringify(shown.pictures)}`);
  check(shown.text.includes('🇦🇷🇺🇸') && !shown.text.includes('🇧🇾') && !shown.text.replace('🇦🇷🇺🇸', '').includes('🇷🇺'), `the message text is «${shown.text}»`);
  await message.screenshot({ path: join(results, 'phone-chat-flags.png') });
}

/** Instant donations from Donatello: the panel gives the address and the key to paste. */
async function testDonatelloCallback(ownerPage) {
  await ownerPage.click('#tabs >> text="Donatello"');
  await ownerPage.waitForSelector('text=Миттєві донати (колбеки)');
  await ownerPage.click('button:has-text("Увімкнути миттєві донати")');
  await ownerPage.waitForSelector('text=Від Donatello ще нічого не надходило.');
  const fields = await ownerPage.evaluate(() => [...document.querySelectorAll('input[readonly]')].map((box) => ({ type: box.type, value: box.value })));
  check(fields.some((box) => box.value.endsWith('/api/v1/donatello/callback')), `no callback address in the panel: ${JSON.stringify(fields.map((box) => box.value.slice(0, 40)))}`);
  check(fields.some((box) => box.type === 'password' && box.value.length >= 40), 'the callback key is not offered hidden');
  await ownerPage.screenshot({ path: join(results, 'admin-donatello-callback.png'), fullPage: true });
}

/** The watch streak and instant playback in the points menu, and their cards for the owner (В-501…В-503). */
async function testPointsMenu(ownerPage, phonePage) {
  await ownerPage.evaluate(async () => {
    const { settings } = await (await fetch('/api/v1/admin/requests')).json();
    await fetch('/api/v1/admin/requests', { method: 'PUT', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ ...settings, instant_price: 100, instant_max_s: 60 }) });
  });
  await ownerPage.click('#tabs >> text="Нагороди"');
  await ownerPage.waitForSelector('text=Так виходить: 2-й поспіль — 300');
  await ownerPage.screenshot({ path: join(results, 'admin-streaks.png'), fullPage: true });
  await ownerPage.click('#tabs >> text="Замовлення відео"');
  // Nothing plays without the player in OBS, and the card says so before a viewer pays.
  await ownerPage.waitForSelector('text=Програвач в OBS зараз не відповідає');
  await ownerPage.screenshot({ path: join(results, 'admin-instant.png'), fullPage: true });

  await phonePage.click('.points-button');
  await phonePage.waitForSelector('.streak-block >> text=Серія переглядів');
  await phonePage.waitForSelector('.streak-block >> text=Цей етер зарахується');
  await phonePage.click('.instant-card .reward-head');
  await phonePage.fill('.instant-card input[type=url]', 'https://youtu.be/dQw4w9WgXcQ');
  await phonePage.waitForSelector('.instant-card >> text=Коштуватиме: 50 балів');
  check(await phonePage.isVisible('.instant-card >> text=Відтворити за 50'), 'the instant playback button does not say its price');
  const fits = await phonePage.evaluate(() => {
    const box = document.querySelector('.rewards-menu').getBoundingClientRect();
    return box.left >= 0 && box.right <= innerWidth + 1 && document.documentElement.scrollWidth <= innerWidth;
  });
  check(fits, 'the points menu does not fit on the phone screen');
  await phonePage.screenshot({ path: join(results, 'phone-points-menu.png') });
  await phonePage.keyboard.press('Escape');
}

/**
 * «Етер на Twitch, YouTube й інші сервіси» (requirement В-483): a pasted key comes back only as its last four
 * characters, a switched-on platform waits for the broadcast, and the forwarding is switched off
 * again so that no later step of this test connects to the real YouTube.
 */
async function testRestream(page) {
  const card = page.locator('section.card', { has: page.locator('h2', { hasText: /^Етер на Twitch, YouTube й інші сервіси$/ }) });
  await card.locator('label.check', { hasText: 'Пересилати етер на YouTube' }).waitFor();
  const youtube = () => card.locator('fieldset', { has: page.locator('legend', { hasText: 'YouTube' }) });
  await youtube().locator('summary', { hasText: 'Вставити ключ вручну' }).click();
  await youtube().locator('input[type=password]').fill('abcd-efgh-ijkl-mnop-WXYZ');
  await youtube().locator('button', { hasText: 'Зберегти ключ' }).click();
  await card.locator('text=Ключ етеру збережено (закінчується на WXYZ)').waitFor();
  check(!(await card.innerText()).includes('abcd-efgh'), 'the panel shows a stream key in full');
  await youtube().locator('label.check', { hasText: 'Пересилати етер на YouTube' }).click();
  await card.locator('button.primary', { hasText: /^Зберегти$/ }).click();
  await card.locator('text=Щойно OBS почне трансляцію, сервер перешле її на YouTube').waitFor();
  await card.screenshot({ path: join(results, 'admin-restream.png') });
  await youtube().locator('label.check', { hasText: 'Пересилати етер на YouTube' }).click();
  await card.locator('button.primary', { hasText: /^Зберегти$/ }).click();
  await card.locator('text=Пересилання на YouTube вимкнено.').waitFor();
  page.once('dialog', (dialog) => dialog.accept());
  await youtube().locator('button', { hasText: 'Забути ключ' }).click();
  await youtube().locator('text=Ключа етеру ще немає.').waitFor();
  // Twitch's connection test without going live, a safe first try with a real key.
  const twitch = () => card.locator('fieldset', { has: page.locator('legend', { hasText: 'Twitch' }) });
  await twitch().locator('summary', { hasText: 'Вставити ключ вручну' }).click();
  await twitch().locator('input[type=password]').fill('live_123456789_AbCdEfWXYZ');
  await twitch().locator('button', { hasText: 'Зберегти ключ' }).click();
  await twitch().locator('label.check', { hasText: 'Перевірка з\'єднання без етеру' }).click();
  await twitch().locator('text=увімкнено перевірку з\'єднання без етеру').waitFor();
  await card.screenshot({ path: join(results, 'admin-restream-test.png') });
  page.once('dialog', (dialog) => dialog.accept());
  await twitch().locator('button', { hasText: 'Забути ключ' }).click();
  await twitch().locator('text=Ключа етеру ще немає.').waitFor();
}

/** One switch makes the site free (requirement В-588); the subscriptions section then says so. */
async function testFreeSite(page) {
  // A viewer page opened before the switch follows it without a reload (В-588).
  const open = await page.context().newPage();
  watchConsole(open, 'viewer before the free-site switch');
  await open.goto(base);
  await open.waitForSelector('[data-connected="true"]');
  await open.evaluate(() => {
    window.freeSiteSeen = [];
    document.addEventListener('free-site-changed', (event) => window.freeSiteSeen.push(event.detail.free));
  });
  await page.click('#tabs >> text="Сайт"');
  const card = page.locator('.card:has(h2:has-text("Платні можливості"))');
  await card.locator('label.check', { hasText: 'Сайт повністю безплатний' }).click();
  await card.locator('button', { hasText: 'Зберегти' }).click();
  await page.waitForSelector('#saved:has-text("Збережено")');
  await card.screenshot({ path: join(results, 'admin-free-site.png') });
  await open.waitForFunction(() => window.freeSiteSeen.includes(true));
  check(await open.locator('#subscribe').isHidden(), 'the subscribe button stays on a page opened before the site became free');
  await page.click('#tabs >> text="Підписки"');
  await page.waitForSelector('h2:has-text("Сайт безплатний")');
  // The streamer's tools for one person: a trial until a day and a donation that never arrived (В-585).
  await page.fill('input[type=search][aria-label="Пошук глядача"]', 'Олена');
  await page.locator('.list-row:has-text("Олена") button', { hasText: 'Відкрити' }).click();
  await page.waitForSelector('h3:has-text("Донат не дійшов до гаманця")');
  await page.fill('input[placeholder="25"]', '40');
  await page.waitForSelector('text=До гаманця прийде');
  await page.locator('.person-tools').screenshot({ path: join(results, 'admin-person-tools.png') });
  await page.click('#tabs >> text="Сайт"');
  const again = page.locator('.card:has(h2:has-text("Платні можливості"))');
  check(await again.locator('input[type=checkbox]').isChecked(), 'the free site switch did not stay on');
  await again.locator('label.check', { hasText: 'Сайт повністю безплатний' }).click();
  await again.locator('button', { hasText: 'Зберегти' }).click();
  await page.waitForSelector('#saved:has-text("Збережено")');
  await open.waitForFunction(() => window.freeSiteSeen.includes(false));
  await open.close();
}

async function testFirstRun(page) {
  await page.waitForSelector('h2:has-text("Що зробити спершу")');
  check(await page.getAttribute('#tabs button:first-child', 'aria-selected') === 'true', 'the first section is not the one shown');
  const open = await page.locator('.step:not(.done)').count();
  check(open === 9, `a new server should have 9 open steps, found ${open}`);
  await page.waitForSelector('text=Обов\'язкових кроків лишилось: 3.');
  await page.screenshot({ path: join(results, 'admin-first-steps.png'), fullPage: true });
  await page.click('.step:has-text("Підключити OBS") >> text="Перевірити"');
  await page.waitForSelector('#failed:has-text("Сервер ще не бачив OBS")');

  await page.click('.step:has-text("Назвати канал") >> text="Відкрити"');
  await page.waitForSelector('text=Банер і фон каналу');
  await page.fill('.card:has-text("Назва каналу") input >> nth=0', 'Канал Олени');
  await page.click('text=Зберегти назву');
  await page.waitForSelector('#saved:has-text("Збережено")');
  await page.click('#tabs >> text="Емоджі"');
  await page.waitForSelector('text=Категорії емоджі');
  await page.click('#tabs >> text="Що зробити спершу"');
  // A name is all the channel needs; the pictures wait among the optional steps.
  await page.waitForSelector('.step.done:has-text("Назвати канал")');
  await page.waitForSelector('text=Обов\'язкових кроків лишилось: 2.');
  check(await page.locator('.card:has-text("За бажанням") .step:not(.done):has-text("Додати аватарку й банер")').count() === 1,
    'the avatar and banner step is not among the optional ones');

  await page.click('#tabs >> text="Вхід"');
  await page.waitForSelector('text=Працює без ключів');
  const twitch = page.locator('details[data-provider="twitch"]');
  await twitch.locator(':scope > summary').click();
  const shown = await twitch.locator('input[readonly]').evaluateAll((boxes) => boxes.map((box) => box.value));
  check(shown.includes('Канал Олени') && shown.some((value) => value.endsWith('/auth/callback/twitch')), `the Twitch guide lacks its values: ${shown}`);
  const forgejo = page.locator('details[data-provider="forgejo"]');
  await forgejo.locator(':scope > summary').click();
  check(await forgejo.locator('text=Створити застосунок').isDisabled(), 'the quick way needs a server address first');
  check(await forgejo.locator('text=Відкрити налаштування Forgejo').isHidden(), 'a link without a server would lead nowhere');
  await forgejo.locator('input[type=url]').fill('https://git.example.ua/');
  check(await forgejo.locator('text=Створити застосунок').isEnabled(), 'the quick way stays off after the address is typed');
  const link = await forgejo.locator('text=Відкрити налаштування Forgejo').getAttribute('href');
  check(link === 'https://git.example.ua/user/settings/applications', `wrong link to the server: ${link}`);
  check(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), 'the sign-in guides make the page scroll sideways');
  await page.screenshot({ path: join(results, 'admin-login-guide.png'), fullPage: true });
  await twitch.getByRole('button', { name: 'Зберегти й перевірити', exact: true }).click();
  await twitch.locator('text=Заповніть Client ID і секрет.').waitFor();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.click('#tabs >> text="Що зробити спершу"');
  await page.waitForSelector('.step');
  check(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), 'the first steps make a phone screen scroll sideways');
  await page.screenshot({ path: join(results, 'admin-first-steps-phone.png'), fullPage: true });
  await page.setViewportSize({ width: 1366, height: 800 });
}

async function main() {
  const server = start((process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast')), ['serve', '--config', configPath], { env: { ...process.env, RUST_LOG: 'warn' } });
  await until('the server', async () => (await fetch(`${base}/healthz`)).ok);
  const browser = openBrowser = await chromium.launch({ executablePath: process.env.CHROMIUM || '/usr/bin/chromium', // Playwright turns off direct WebRTC by default; this test needs it.
    ignoreDefaultArgs: ['--force-webrtc-ip-handling-policy=disable_non_proxied_udp'],
    args: ['--autoplay-policy=no-user-gesture-required', '--force-webrtc-ip-handling-policy=default'] });

  await testWizard(browser);
  await testDomainChange(browser);
  await testPrivacyPage(browser);
  const desktop = await browser.newContext({ viewport: { width: 1366, height: 800 }, locale: 'uk-UA' });
  const ownerPage = await desktop.newPage();
  watchConsole(ownerPage, 'owner');
  await ownerPage.goto(base);
  await ownerPage.waitForURL('**/setup');
  // The wizard's link brings the code in the fragment: the page fills it in and drops it from the address.
  const setupCode = readFileSync(join(dataDir, 'data', 'setup-code'), 'utf8').trim();
  await ownerPage.goto(`${base}/setup#code=${encodeURIComponent(setupCode)}`);
  await ownerPage.waitForSelector('#code-brought:not([hidden])');
  check(await ownerPage.inputValue('#code') === setupCode, 'the setup page did not take the code from the link');
  check(!ownerPage.url().includes(setupCode), 'the setup code stays in the address bar');
  check(await ownerPage.locator('#code-help').isHidden(), 'the help on finding the code is shown although the code is there');
  await ownerPage.fill('#name', 'Олена');
  await ownerPage.fill('#password', password);
  await ownerPage.click('button[type=submit]');
  await ownerPage.waitForURL('**/admin');
  await testFirstRun(ownerPage);
  await testFreeSite(ownerPage);
  await ownerPage.click('#tabs >> text="Трансляція"');
  await ownerPage.waitForSelector('text=Підключення OBS');
  await testRestream(ownerPage);
  // Technical words carry an explanation for newcomers (В-495, В-496).
  const term = ownerPage.locator('#panel .term').first();
  await term.waitFor();
  await term.focus();
  check(await ownerPage.isVisible('#term-tip'), 'a technical word shows no explanation on focus');
  check((await ownerPage.textContent('#term-tip')).length > 40, 'the explanation of a technical word is empty');
  await ownerPage.keyboard.press('Escape');
  check(!(await ownerPage.isVisible('#term-tip')), 'Escape does not close the explanation');
  await ownerPage.screenshot({ path: join(results, 'admin-stream.png'), fullPage: true });
  for (const tab of ['Сайт', 'Вигляд', 'Вхід', 'Бот і платформи', 'Заборонені слова', 'Люди й ролі', 'Вебхуки', 'Нагороди', 'Домен і мережа']) {
    await ownerPage.click(`#tabs >> text="${tab}"`);
    await ownerPage.waitForTimeout(120);
  }
  await testFollowThanks(ownerPage);
  await testAddressChange(ownerPage);
  await ownerPage.click('#tabs >> text="Вигляд"');
  await ownerPage.waitForSelector('text=Усі кольори читаються добре.');
  await ownerPage.screenshot({ path: join(results, 'admin-look.png'), fullPage: true });
  await ownerPage.click('#tabs >> text="Заборонені слова"');
  await ownerPage.waitForSelector('text=national-mild');
  await ownerPage.screenshot({ path: join(results, 'admin-words.png') });
  const key = await ownerPage.evaluate(async () => (await (await fetch('/api/v1/admin/overview')).json()).stream_key);
  await ownerPage.evaluate(() => fetch('/api/v1/admin/stream', { method: 'PUT', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ title: 'Вечірнє проходження', game: 'Hitman: Codename 47', game_url: 'https://store.steampowered.com/app/6900/' }) }));
  await ownerPage.evaluate(async () => {
    const overview = await (await fetch('/api/v1/admin/overview')).json();
    const settings = { ...overview.settings, social_links: [{ title: 'Наш Fediverse', url: 'https://social.example.ua/@olena' }], next_stream_note: 'У п\'ятницю о 20:00',
      panels: [{ title: 'Підтримка', text: 'Збір на ЗСУ: https://example.ua/zbir.', link_url: '', link_title: '' }] };
    await fetch('/api/v1/admin/settings', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(settings) });
  });

  const ffmpeg = publish(key);
  await until('the live status', async () => (await (await fetch(`${base}/api/v1/status`)).json()).live, 15000)
    .catch((error) => { throw new Error(`${error.message}\nffmpeg: ${ffmpeg.log}`); });

  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, locale: 'uk-UA' });
  const phonePage = await phone.newPage();
  watchConsole(phonePage, 'phone');
  await phonePage.goto(base);
  const canPlay = await webrtcWorks(phonePage);
  report.videoTested = canPlay;
  if (canPlay) {
    await until('video on the phone', () => phonePage.evaluate(() => { const v = document.querySelector('video'); return v.videoWidth > 0 && v.currentTime > 0.3; }), 20000)
      .catch(async (error) => { await phonePage.screenshot({ path: join(results, 'phone-failed.png') }); throw new Error(`${error.message}\nffmpeg: ${ffmpeg.log}\nserver: ${server.log}`); });
    const latency = await measureLatency(phonePage, LATENCY_SAMPLES);
    report.latencyMs = { median: Math.round(median(latency)), samples: latency.map(Math.round), encoder };
  }
  check(await phonePage.isVisible('text=Hitman: Codename 47'), 'the game is not visible');
  await phonePage.screenshot({ path: join(results, 'phone-viewer.png') });
  await phonePage.click('#game');
  // The page comes from the catalog's site; without it the small card of the same game appears.
  await phonePage.waitForSelector('#game-card .gc-close');
  check((await phonePage.evaluate(() => document.querySelector('#game-card iframe')?.title || document.querySelector('#game-card h2')?.textContent || '')).includes('Hitman'), 'the game card shows another game');
  check(await phonePage.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), 'the game card makes the phone page scroll sideways');
  await phonePage.screenshot({ path: join(results, 'phone-game-card.png') });
  await phonePage.click('#game-card .gc-close');

  await phonePage.click('text=Увійти');
  await phonePage.click('text=Вхід власника');
  await phonePage.fill('dialog input[type=password]', password);
  await phonePage.click('dialog button[type=submit]');
  await phonePage.waitForFunction(() => !document.querySelector('.composer input')?.disabled);
  if (canPlay) await until('video after sign-in', () => phonePage.evaluate(() => document.querySelector('video').currentTime > 0.3));
  for (let index = 1; index <= 14; index += 1) {
    await phonePage.fill('.composer input', `Повідомлення з телефона номер ${index}`);
    await phonePage.press('.composer input', 'Enter');
    await phonePage.waitForSelector(`text=Повідомлення з телефона номер ${index}`);
    await phonePage.waitForTimeout(1050);
  }
  await phonePage.focus('.composer input');
  await phonePage.waitForTimeout(200);
  const layout = await phonePage.evaluate(() => {
    const box = (selector) => { const r = document.querySelector(selector).getBoundingClientRect(); return { top: r.top, bottom: r.bottom, left: r.left, right: r.right }; };
    return { player: box('.player'), messages: box('.messages'), composer: box('.composer'), viewport: innerHeight, width: innerWidth, scrollWidth: document.documentElement.scrollWidth, playing: !document.querySelector('video').paused };
  });
  report.phoneLayout = layout;
  check(layout.player.bottom <= layout.messages.top + 1, 'chat overlaps the video');
  check(layout.composer.bottom <= layout.viewport + 1, 'message box is below the screen');
  check(layout.scrollWidth <= layout.width, 'the page scrolls sideways');
  check(!canPlay || layout.playing, 'video stopped while chatting');
  await phonePage.screenshot({ path: join(results, 'phone-chat.png') });
  await testEmojiMenu(phonePage);
  await testPointsMenu(ownerPage, phonePage);
  await testDonatelloCallback(ownerPage);
  // The streamer's statistics.
  await ownerPage.click('#tabs >> text="Статистика"');
  await ownerPage.waitForSelector('text=Найактивніші в чаті');
  await ownerPage.screenshot({ path: join(results, 'admin-stats.png'), fullPage: true });

  check(await phonePage.evaluate(() => document.querySelector('#about').childElementCount === 0), 'the description loaded before it was opened');
  await phonePage.click('#tab-about');
  await phonePage.waitForSelector('#about >> text=Наш Fediverse');
  // The ratings card loads with the description; it stays hidden while nobody is in it.
  await phonePage.waitForTimeout(500);
  report.ratingsShown = await phonePage.evaluate(() => { const box = document.querySelector('.about-ratings'); return box ? !box.hidden : null; });
  check(report.ratingsShown !== null, 'the ratings card is missing from the description');
  await phonePage.screenshot({ path: join(results, 'phone-about-ratings.png'), fullPage: true });
  // An outside address in a panel opens the big warning first (В-735), with the address itself.
  const panelLink = await phonePage.evaluate(() => {
    const link = document.querySelector(`#about a[href="/go?u=${encodeURIComponent('https://example.ua/zbir')}"]`);
    return link ? { rel: link.rel, text: link.textContent } : null;
  });
  check(panelLink?.rel.includes('nofollow') && panelLink.text === 'example.ua/zbir', `an address in a panel is not a safe link: ${JSON.stringify(panelLink)}`);
  check(await phonePage.isVisible('#about .about-links >> text=Наш Fediverse'), 'the channel links are not under «Про канал»');
  await phonePage.screenshot({ path: join(results, 'phone-about.png') });
  // «Підтримайте оборону України» starts with two banners (В-741), the Ukrainian site of each fund.
  const support = phonePage.locator('#about .support-ukraine');
  await support.waitFor();
  const banners = await support.locator('.support-ukraine-link').allTextContents();
  check(banners.length === 2 && banners[0].includes('Спільнота Стерненка') && banners[0].includes('Русоріз') && banners[1].includes('Stand for Ukraine'), `the support card shows ${JSON.stringify(banners)}`);
  check(await support.locator('.support-ukraine-link').first().getAttribute('href') === 'https://www.sternenkofund.org/', 'the Sternenko banner does not lead to the Ukrainian site');
  const supportWidth = await phonePage.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  check(supportWidth <= 0, `the support card makes the phone page ${supportWidth} px too wide`);
  await support.screenshot({ path: join(results, 'support-ukraine-phone.png') });
  await phonePage.click('#tab-chat');
  await testChatTools(desktop, phonePage);

  const landscape = await phone.newPage();
  await landscape.setViewportSize({ width: 844, height: 390 });
  await landscape.goto(base);
  await landscape.waitForSelector('.msg');
  await landscape.screenshot({ path: join(results, 'phone-landscape.png') });
  await landscape.close();

  const desktopViewer = await desktop.newPage();
  watchConsole(desktopViewer, 'desktop');
  await desktopViewer.goto(base);
  if (canPlay) await until('desktop video', () => desktopViewer.evaluate(() => document.querySelector('video').currentTime > 0.3));
  await desktopViewer.waitForTimeout(600);
  await desktopViewer.screenshot({ path: join(results, 'desktop-viewer.png') });
  // The menu lists each picture height of the broadcast, or the plain names without heights
  // (В-490…В-492): «auto» first, «audio» last, and the lightest picture just before it.
  const qualities = await desktopViewer.evaluate(() => [...document.querySelectorAll('#quality option')].map((option) => option.value));
  check(qualities[0] === 'auto' && qualities.at(-1) === 'audio' && qualities.length >= 3, `the quality menu is not «auto … audio»: ${qualities}`);
  await desktopViewer.selectOption('#quality', qualities.at(-2));
  // The same card at computer width, and in English with the English site of the fund.
  await desktopViewer.locator('#about-desktop').scrollIntoViewIfNeeded();
  const desktopSupport = desktopViewer.locator('#about-desktop .support-ukraine');
  await desktopSupport.waitFor();
  await desktopSupport.scrollIntoViewIfNeeded();
  await desktopSupport.screenshot({ path: join(results, 'support-ukraine-desktop.png') });
  const english = await browser.newContext({ viewport: { width: 1366, height: 800 }, locale: 'en-GB' });
  const englishViewer = await english.newPage();
  await englishViewer.goto(base);
  await englishViewer.locator('#about-desktop').scrollIntoViewIfNeeded();
  const englishSupport = englishViewer.locator('#about-desktop .support-ukraine');
  await englishSupport.waitFor();
  check((await englishSupport.locator('h3').textContent()) === 'Support Ukraine\'s defence', `the English card is titled ${await englishSupport.locator('h3').textContent()}`);
  const englishFund = englishSupport.locator('.support-ukraine-link').first();
  check((await englishFund.textContent()).includes('Sternenko Community') && await englishFund.getAttribute('href') === 'https://www.sternenkofund.org/en', `the English banner is ${await englishFund.textContent()} → ${await englishFund.getAttribute('href')}`);
  await englishSupport.scrollIntoViewIfNeeded();
  await englishSupport.screenshot({ path: join(results, 'support-ukraine-desktop-en.png') });
  await english.close();
  await testRussianInterface(browser, canPlay);

  await testLook(browser);

  await ownerPage.goto(`${base}/studio`);
  await ownerPage.waitForSelector('.msg');
  await ownerPage.waitForSelector('text=Активних покарань немає');
  await ownerPage.screenshot({ path: join(results, 'studio.png') });

  const status = await (await fetch(`${base}/api/v1/status`)).json();
  report.status = { live: status.live, viewers: status.viewers, layers: status.layers };
  check(!canPlay || status.viewers >= 2, 'the relay does not count viewers');
  ffmpeg.kill('SIGTERM');
  await until('the end of the stream', async () => !(await (await fetch(`${base}/api/v1/status`)).json()).live);
  const feed = await (await fetch(`${base}/feed.atom`)).text();
  check(feed.includes('Hitman: Codename 47'), 'the finished stream is not in the feed');
  // The offline test stops the server on purpose, so failed connections after that are expected.
  // Chromium words them in several ways (refused, socket not connected), so anything before the
  // stop is checked strictly and anything after it only for errors that are not about the network.
  const beforeStop = problems.length;
  await testOffline(phonePage, server);
  const network = /ERR_CONNECTION_REFUSED|ERR_SOCKET_NOT_CONNECTED|ERR_CONNECTION_RESET|Failed to fetch|WebSocket connection to/;
  const unexpected = [...problems.slice(0, beforeStop), ...problems.slice(beforeStop).filter((text) => !network.test(text))];
  check(unexpected.length === 0, `browser errors:\n${unexpected.join('\n')}`);
  await browser.close();
  writeFileSync(join(results, 'report.json'), JSON.stringify(report, null, 2));
  console.log(JSON.stringify(report, null, 2));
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
