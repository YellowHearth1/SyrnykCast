// The site's pages in WebKitGTK, the engine of the desktop app on Linux, driven through
// WebKitWebDriver (W3C WebDriver) under X11. It needs no browser download: Ubuntu's
// webkit2gtk-driver and libwebkit2gtk-4.1 packages are enough, so it runs where Playwright's own
// browsers cannot be fetched. Each page must draw its main parts and report no script error.
// Run after `cargo build -p syrnykcast` (and `cargo build -p syrnyk-media --example test_broadcaster`
// for the checks during a stream; gstreamer1.0-libav and gstreamer1.0-plugins-bad for the backup way),
// with a display: xvfb-run -a node webkit-smoke.mjs
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { createServer } from 'node:http';
import { fileURLToPath } from 'node:url';
import { check, until, startProcess, UNNAMED, LOW_CONTRAST } from './support.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const results = join(root, 'web-tests', 'test-results');
const port = Number(process.env.PORT || 18680);
const driverPort = port + 1;
const base = `http://localhost:${port}`;
const driver = `http://127.0.0.1:${driverPort}`;
const password = 'довгий пароль для перевірки';
const miniBrowser = process.env.MINIBROWSER || '/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser';

mkdirSync(results, { recursive: true });
const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-webkit-'));
const configPath = join(dataDir, 'config.toml');
writeFileSync(configPath, `base_url = "${base}"\nbind = "127.0.0.1:${port}"\ndata_dir = "${join(dataDir, 'data')}"\ntrusted_proxy = false\n[media]\nudp_bind = "127.0.0.1:${port + 109}"\n`);
const children = [];

/** One WebDriver call; the answer's `value`, or an error with WebDriver's own message. */
async function wd(method, path, body) {
  const response = await fetch(`${driver}${path}`, { method, headers: { 'Content-Type': 'application/json' }, body: body === undefined ? undefined : JSON.stringify(body) });
  const answer = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(`${method} ${path}: ${answer.value?.message || response.status}`);
  return answer.value;
}

async function createOwner() {
  const code = readFileSync(join(dataDir, 'data', 'setup-code'), 'utf8');
  const headers = { 'Content-Type': 'application/json', Origin: base };
  const setup = await fetch(`${base}/api/v1/setup`, { method: 'POST', headers, body: JSON.stringify({ code, display_name: 'Олена', password }) });
  check(setup.ok, `setup failed: ${setup.status}`);
}

// Collects script errors from the moment the page's scripts run: WebDriver has no console log in
// WebKit, so the page keeps them itself.
/** Red text that is a failure of the page's own code rather than a message for people. */
const CODE_FAILED = 'return [...document.querySelectorAll(".err")].map((node) => node.textContent).filter((text) => /uninitiali[sz]ed|before initiali[sz]ation|is not defined|is not a function|is not an object|undefined is not|null is not|Cannot read|Can.t find variable/.test(text));';

const WATCH = `
  if (!window.__errors) {
    window.__errors = [];
    addEventListener('error', (event) => window.__errors.push(String(event.message || event.error)));
    addEventListener('unhandledrejection', (event) => window.__errors.push(String(event.reason?.message || event.reason)));
  }`;

/** Opens `path`, waits for `selector` and returns the script errors seen after the page settled. */
/** What a missing value turns into when it reaches the page as text. */
const STRAY_WORDS = `const found = []; const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (walk.nextNode()) { const text = walk.currentNode.nodeValue.trim(); if (/^(null|undefined|NaN|\\[object \\w+\\])$/.test(text) && !walk.currentNode.parentElement.closest('script, style')) found.push(text + ' in ' + walk.currentNode.parentElement.textContent.slice(0, 60)); }
  return found;`;

async function visit(session, path, selector, label) {
  await wd('POST', `/session/${session}/url`, { url: `${base}${path}` });
  await wd('POST', `/session/${session}/execute/sync`, { script: WATCH, args: [] });
  await until(`${label}: ${selector}`, async () => wd('POST', `/session/${session}/execute/sync`, { script: 'return !!document.querySelector(arguments[0]);', args: [selector] }));
  // Lazy modules load after the first paint; give them a moment.
  await new Promise((resolve) => setTimeout(resolve, 800));
  const errors = await wd('POST', `/session/${session}/execute/sync`, { script: 'return window.__errors || [];', args: [] });
  // Every control a reader of the screen reaches has a name (В-656): a button, link or field
  // with no words, no label and no aria-label is read only as «button». Text stands out from
  // what is behind it enough to read (WCAG 1.4.3).
  const unnamed = await wd('POST', `/session/${session}/execute/sync`, { script: UNNAMED, args: [] });
  for (const item of unnamed) errors.push(`a control without a name: ${item}`);
  for (const item of await wd('POST', `/session/${session}/execute/sync`, { script: LOW_CONTRAST, args: [] })) errors.push(`text hard to read: ${item}`);
  for (const item of await wd('POST', `/session/${session}/execute/sync`, { script: STRAY_WORDS, args: [] })) errors.push(`a stray word on the page: ${item}`);
  const shot = await wd('GET', `/session/${session}/screenshot`);
  writeFileSync(join(results, `webkit-${label}.png`), Buffer.from(shot, 'base64'));
  return errors;
}

/**
 * «Часто вживані» in the emoji menu (В-638): an emoji counted three times through the page is on
 * top of the menu after the page is opened again, ahead of the streamer's emoji and the standard
 * ones.
 */
async function frequentEmoji(session) {
  const counted = await wd('POST', `/session/${session}/execute/async`, {
    script: `const pick = () => fetch("/api/v1/me/frequent", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ kind: "emote", item: "u:🧀" }) });
      pick().then(pick).then(pick).then((r) => arguments[0](r.status));`,
    args: [],
  });
  check(counted === 200, `counting an emoji in WebKit: ${counted}`);
  const errors = await visit(session, '/', '.emote-toggle', 'frequent-emoji');
  await wd('POST', `/session/${session}/execute/sync`, { script: 'document.querySelector(".emote-toggle").click();', args: [] });
  await until('the emoji menu', async () => wd('POST', `/session/${session}/execute/sync`, { script: 'return !!document.querySelector(".emote-menu .emote-section");', args: [] }));
  const first = await wd('POST', `/session/${session}/execute/sync`, {
    script: 'const section = document.querySelector(".emote-menu .emote-section:nth-of-type(2)"); return section ? [section.id, section.querySelector(".emoji-char")?.textContent || ""] : null;',
    args: [],
  });
  check(first?.[0] === 'emote-section-frequent' && first?.[1] === '🧀', `the most used emoji on top of the menu: ${JSON.stringify(first)}`);
  const shot = await wd('GET', `/session/${session}/screenshot`);
  writeFileSync(join(results, 'webkit-frequent-emoji.png'), Buffer.from(shot, 'base64'));
  if (errors.length) throw new Error(`frequent-emoji: ${errors.join('; ')}`);
}

/** Runs `script` in the page with a callback as its last argument and returns what it passed. */
const inPage = (session, script, args = []) => wd('POST', `/session/${session}/execute/async`, { script, args });

/**
 * Favourite emoji from the account (В-196): a favourite saved in the account reaches a browser
 * that never had it, and the emoji menu shows it under «Обране».
 */
async function favouriteEmoji(session) {
  const saved = await inPage(session, `fetch("/api/v1/me/emoji-favourites", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ favourites: ["u:🐝"] }) }).then((r) => arguments[0](r.status));`);
  check(saved === 200, `saving a favourite emoji in WebKit: ${saved}`);
  const errors = await visit(session, '/', '.emote-toggle', 'favourite-emoji');
  await until('the favourite to reach this browser', async () => wd('POST', `/session/${session}/execute/sync`, { script: 'return (localStorage.getItem("syrnyk-emotes-v1") || "").includes("u:🐝");', args: [] }));
  await wd('POST', `/session/${session}/execute/sync`, { script: 'document.querySelector(".emote-toggle").click();', args: [] });
  await until('the emoji menu', async () => wd('POST', `/session/${session}/execute/sync`, { script: 'return !!document.querySelector("#emote-section-fav");', args: [] }));
  const shown = await wd('POST', `/session/${session}/execute/sync`, { script: 'return document.querySelector("#emote-section-fav .emoji-char")?.textContent || "";', args: [] });
  check(shown === '🐝', `the account's favourite in the menu: ${shown}`);
  if (errors.length) throw new Error(`favourite-emoji: ${errors.join('; ')}`);
}

/** Channel goals (В-571): the card under the stream and the bar for OBS. */
async function channelGoals(session) {
  const goals = { goals: [{ kind: 'followers', title: 'Перші троє', target: 3 }] };
  const saved = await inPage(session, `fetch("/api/v1/admin/channel-goals", { method: "PUT", headers: { "Content-Type": "application/json" }, body: arguments[0] }).then((r) => arguments[1](r.status));`, [JSON.stringify(goals)]);
  check(saved === 200, `saving a channel goal in WebKit: ${saved}`);
  let errors = await visit(session, '/', '.channel-goals-card progress.goal-bar', 'channel-goals');
  const title = await wd('POST', `/session/${session}/execute/sync`, { script: 'return document.querySelector(".channel-goals-card .goal-title")?.textContent || "";', args: [] });
  check(title === 'Перші троє', `the goal's title under the stream: ${title}`);
  errors = errors.concat(await visit(session, '/goals-overlay?kind=followers', '.go-goal .go-fill', 'goals-overlay-followers'));
  const count = await wd('POST', `/session/${session}/execute/sync`, { script: 'return document.querySelector(".go-goal .go-count")?.textContent || "";', args: [] });
  check(count === '0 / 3', `the goal in the bar for OBS: ${count}`);
  // A fundraising goal that ends goes into the archive under the stream (В-629).
  for (const [method, body] of [['POST', { target: 500, title: 'Новий мікрофон' }], ['DELETE', null]]) {
    const done = await inPage(session, `fetch("/api/v1/admin/goal", { method: arguments[0], headers: { "Content-Type": "application/json" }, body: arguments[1] }).then((r) => arguments[2](r.status));`, [method, body ? JSON.stringify(body) : null]);
    check(done === 200, `${method} of a fundraising goal in WebKit: ${done}`);
  }
  errors = errors.concat(await visit(session, '/', '.goal-archive-card summary', 'goal-archive'));
  await wd('POST', `/session/${session}/execute/sync`, { script: 'document.querySelector(".goal-archive-card details").open = true; document.querySelector(".goal-archive-card").scrollIntoView();', args: [] });
  const archived = await wd('POST', `/session/${session}/execute/sync`, { script: 'return document.querySelector(".goal-archive li b")?.textContent || "";', args: [] });
  check(archived === 'Новий мікрофон', `the ended goal in the archive: ${archived}`);
  const shot = await wd('GET', `/session/${session}/screenshot`);
  writeFileSync(join(results, 'webkit-goal-archive.png'), Buffer.from(shot, 'base64'));
  // The ПриватБанк envelope (В-628): a link and a QR code under the stream.
  const envelope = { title: 'Конверт на дрон', url: 'https://www.privat24.ua/send/abc123', raised: 1500, goal: 10000 };
  const kept = await inPage(session, `fetch("/api/v1/admin/privat-envelope", { method: "PUT", headers: { "Content-Type": "application/json" }, body: arguments[0] }).then((r) => arguments[1](r.status));`, [JSON.stringify(envelope)]);
  check(kept === 200, `saving an envelope in WebKit: ${kept}`);
  errors = errors.concat(await visit(session, '/', '.envelope-card svg.qr-code', 'envelope'));
  const link = await wd('POST', `/session/${session}/execute/sync`, { script: 'const card = document.querySelector(".envelope-card"); card.scrollIntoView(); return card.querySelector("a.button").href;', args: [] });
  check(link === envelope.url, `the envelope's button: ${link}`);
  const card = await wd('GET', `/session/${session}/screenshot`);
  writeFileSync(join(results, 'webkit-envelope.png'), Buffer.from(card, 'base64'));
  errors = errors.concat(await visit(session, '/qr?for=envelope', '#qr svg.qr-code', 'qr-envelope'));
  errors = errors.concat(await visit(session, '/goals-overlay?kind=envelope', '.go-goal .go-fill', 'goals-overlay-envelope'));
  const bar = await wd('POST', `/session/${session}/execute/sync`, { script: 'return document.querySelector(".go-goal .go-count")?.textContent || "";', args: [] });
  check(bar === '1500 / 10000', `the envelope's bar for OBS: ${bar}`);
  if (errors.length) throw new Error(`channel-goals: ${errors.join('; ')}`);
}

/** The viewer's look from the account (В-164): a theme saved on another device applies here. */
async function lookFromAccount(session) {
  const saved = await inPage(session, `fetch("/api/v1/me/appearance", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ prefs: { theme: "syrnyk-svitlyi" } }) }).then((r) => arguments[0](r.status));`);
  check(saved === 200, `saving a look in WebKit: ${saved}`);
  const errors = await visit(session, '/', 'main', 'look-from-account');
  await until('the theme from the account', async () => wd('POST', `/session/${session}/execute/sync`, { script: 'return document.documentElement.dataset.theme === "syrnyk-svitlyi";', args: [] }));
  const shot = await wd('GET', `/session/${session}/screenshot`);
  writeFileSync(join(results, 'webkit-look-from-account.png'), Buffer.from(shot, 'base64'));
  if (errors.length) throw new Error(`look-from-account: ${errors.join('; ')}`);
}

/**
 * The buttons over a panel's text (В-572): «Жирний» and «Більший рядок» mark the selected words in
 * the owner's panel, and the viewer's page shows them bold and larger, with no marks left over.
 */
async function panelMarks(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  let errors = await visit(session, '/admin#channel', '.card', 'panel-marks');
  await until('the button that adds a panel', async () => js('return [...document.querySelectorAll("button")].some((button) => button.textContent === "Додати панель");'));
  await js('[...document.querySelectorAll("button")].find((button) => button.textContent === "Додати панель").click();');
  await until('the panel editor', async () => js('return !!document.querySelector(".text-marks");'));
  const value = await js(`const area = document.querySelector('.text-marks').closest('.card').querySelector('textarea');
    area.focus(); area.value = 'Розклад\\nГраю щовечора о 20:00'; area.dispatchEvent(new Event('input'));
    area.setSelectionRange(13, 21); area.dispatchEvent(new Event('select'));
    const bar = area.closest('.card').querySelector('.text-marks');
    [...bar.querySelectorAll('button')].find((button) => button.textContent === 'Жирний').click();
    area.setSelectionRange(0, 0);
    [...bar.querySelectorAll('button')].find((button) => button.textContent === 'Більший рядок').click();
    return area.value;`);
  check(value === '# Розклад\nГраю **щовечора** о 20:00', `the marks in the panel's text: ${JSON.stringify(value)}`);
  // A second panel goes above the first, and the first spans the whole width (В-575).
  await js(`const first = document.querySelector('.text-marks').closest('.card');
    [...first.querySelectorAll('label')].find((label) => label.textContent.includes('На всю ширину')).querySelector('input').click();
    [...document.querySelectorAll('button')].find((button) => button.textContent === 'Додати панель').click();`);
  await until('the second panel', async () => js('return document.querySelectorAll(".text-marks").length === 2;'));
  await js(`const second = [...document.querySelectorAll('.text-marks')][1].closest('.card');
    const title = second.querySelector('input'); title.value = 'Друга'; title.dispatchEvent(new Event('input'));
    second.querySelector('textarea').value = 'Текст другої';
    [...second.querySelectorAll('button')].find((button) => button.textContent === 'Вище').click();`);
  await js('[...document.querySelectorAll("button")].find((button) => button.textContent === "Зберегти панелі").click();');
  await new Promise((resolve) => setTimeout(resolve, 800));
  errors = errors.concat(await visit(session, '/', '#about-desktop .panel .panel-big', 'panel-marks-shown'));
  const shown = await js(`const panel = document.querySelector('#about-desktop .panel-big').closest('.panel');
    return { big: panel.querySelector('.panel-big').textContent, bold: panel.querySelector('strong')?.textContent, text: panel.textContent };`);
  check(shown.big === 'Розклад' && shown.bold === 'щовечора' && !shown.text.includes('**') && !shown.text.includes('# '), `the panel on the page: ${JSON.stringify(shown)}`);
  const layout = await js(`const panels = [...document.querySelectorAll('#about-desktop .panels > .panel')];
    const wide = panels.find((panel) => panel.classList.contains('is-wide'));
    const grid = wide?.parentElement.getBoundingClientRect();
    return { order: panels.map((panel) => panel.querySelector('h3')?.textContent).filter((title) => title === 'Друга' || title === 'Про канал'),
      wide: wide ? Math.round(wide.getBoundingClientRect().width) : 0, grid: grid ? Math.round(grid.width) : 0 };`);
  check(layout.order[0] === 'Друга' && layout.wide > layout.grid * 0.8, `the panels' order and width: ${JSON.stringify(layout)}`);
  if (errors.length) throw new Error(`panel marks: ${errors.join('; ')}`);
}

/**
 * A panel's picture (В-572): uploaded as the panel's own picture and saved with the panel, it shows
 * on the viewer's page with its description and leads where the panel's link does.
 */
async function panelPicture(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  const saved = await inPage(session, `const canvas = document.createElement('canvas'); canvas.width = 320; canvas.height = 160;
    const paint = canvas.getContext('2d'); paint.fillStyle = '#c9822b'; paint.fillRect(0, 0, 320, 160);
    const done = arguments[0];
    canvas.toBlob(async (blob) => {
      const uploaded = await (await fetch('/api/v1/admin/channel-image/panel?mode=manual', { method: 'POST', body: blob })).json();
      const small = document.createElement('canvas'); small.width = 112; small.height = 112;
      small.getContext('2d').fillRect(0, 0, 112, 112);
      const emote = await new Promise((resolve) => small.toBlob(resolve, 'image/png'));
      await fetch('/api/v1/admin/emotes/syrnyk?mode=manual', { method: 'POST', body: emote });
      const overview = await (await fetch('/api/v1/admin/overview')).json();
      const settings = overview.settings;
      settings.panels = [{ ...settings.panels[0], image: uploaded.hash, image_alt: 'Таблиця етерів', link_url: 'https://example.org/plan', text: 'Привіт :syrnyk: о 20:00' }, ...settings.panels.slice(1)];
      const response = await fetch('/api/v1/admin/settings', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(settings) });
      done(response.status);
    }, 'image/png');`, []);
  check(saved === 200, `saving a panel's picture: ${saved}`);
  const errors = await visit(session, '/', '#about-desktop .panel-picture-link img.panel-picture', 'panel-picture');
  await until('the panel picture loaded', async () => js('const image = document.querySelector("#about-desktop img.panel-picture"); return image.complete && image.naturalWidth === 320;'));
  const seen = await js('const image = document.querySelector("#about-desktop img.panel-picture"); return { alt: image.alt, href: image.closest("a").getAttribute("href") };');
  check(seen.alt === 'Таблиця етерів' && seen.href.includes('example.org'), `the panel's picture: ${JSON.stringify(seen)}`);
  // The channel's emoji by name in the panel's text, the same picture as in the chat.
  await until('the emoji in the panel', async () => js('const panel = document.querySelector("#about-desktop img.panel-picture").closest(".panel"); const emoji = panel.querySelector(".panel-text img.emote"); return !!emoji && emoji.alt === ":syrnyk:" && panel.textContent.includes("о 20:00");'));
  const size = await js('const emoji = document.querySelector("#about-desktop .panel-text img.emote"); return Math.round(emoji.getBoundingClientRect().height);');
  check(size > 10 && size < 60, `the emoji's height in the panel: ${size}`);
  // The «Емоджі» button in the panel editor puts the emoji's name at the cursor.
  errors.push(...await visit(session, '/admin#channel', '.text-marks', 'panel-emoji-button'));
  await js(`const bar = document.querySelector('.text-marks'); const area = bar.closest('.card').querySelector('textarea');
    area.focus(); area.setSelectionRange(0, 0); [...bar.querySelectorAll('button')].find((button) => button.textContent === 'Емоджі').click();`);
  await until('the emoji in the editor', async () => js('return !!document.querySelector(".panel-emoji-row button[aria-label=\'syrnyk\']");'));
  const typed = await js(`document.querySelector('.panel-emoji-row button[aria-label="syrnyk"]').click();
    return document.querySelector('.text-marks').closest('.card').querySelector('textarea').value;`);
  check(typed.startsWith(':syrnyk: '), `the emoji put in the panel's text: ${JSON.stringify(typed)}`);
  if (errors.length) throw new Error(`panel picture: ${errors.join('; ')}`);
}

/**
 * A poll above the chat folds away with «Пізніше» into one line with its time left, stays folded
 * after a reload of the page, and opens again from that line (В-635…В-637).
 */
async function foldedPoll(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  // With nothing running, the page does not load the cards' code at all (В-706).
  await visit(session, '/', '#share', 'no-poll');
  await new Promise((resolve) => setTimeout(resolve, 800));
  check(!(await js('return performance.getEntriesByType("resource").some((entry) => entry.name.endsWith("/assets/votes-panel.js"));')), 'the poll code loads with no poll running');
  const started = await inPage(session, 'fetch("/api/v1/votes/poll", { method: "POST", headers: { "Content-Type": "application/json" }, body: arguments[0] }).then((r) => arguments[1](r.status));', [JSON.stringify({ question: 'Яку гру далі?', options: ['Hitman', 'Stalker'], duration_seconds: 120, extra_vote_cost: 0 })]);
  check(started === 200, `starting a poll in WebKit: ${started}`);
  let errors = await visit(session, '/', '.votes .votes-card', 'poll-open');
  // A screen reader hears of the poll once, from a quiet live region, not from the ticking card.
  await until('the poll announced', async () => js('const region = document.getElementById("votes-announce"); return !!region && region.getAttribute("aria-live") === "polite" && /Яку гру далі\?/.test(region.textContent);'));
  await js('document.querySelector(".votes-later").click();');
  await until('the folded poll', async () => js('return !!document.querySelector(".votes .votes-chip") && !document.querySelector(".votes .votes-card");'));
  errors = errors.concat(await visit(session, '/', '.votes .votes-chip', 'poll-folded'));
  const line = await js('return document.querySelector(".votes-chip").textContent;');
  check(/\d:\d\d/.test(line), `the folded poll's time left: ${line}`);
  await js('document.querySelector(".votes-chip").click();');
  await until('the poll opened again', async () => js('return !!document.querySelector(".votes .votes-card");'));
  // With the chat hidden, the same poll shows over the video, and folding it there folds both.
  const overVideo = 'const box = document.querySelector("#player .player-votes"); return !!box && getComputedStyle(box).display !== "none" && !!box.querySelector(".votes-card");';
  check(!(await js(overVideo)), 'the poll over the video while the chat is in sight');
  await js('document.getElementById("chat-collapse").click();');
  await until('the poll over the video', async () => js(overVideo));
  writeFileSync(join(results, 'webkit-poll-over-video.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  await js('document.querySelector("#player .votes-later").click();');
  await until('both polls folded', async () => js('return !!document.querySelector("#player .votes-chip") && !!document.querySelector(".chat .votes .votes-chip");'));
  await js('document.querySelector("#player .votes-chip").click();');
  await until('both polls open', async () => js('return !!document.querySelector("#player .votes-card") && !!document.querySelector(".chat .votes .votes-card");'));
  await js('document.getElementById("chat-expand").click();');
  // In full screen the chat is out of sight, so the card shows over the video too (В-637). The
  // click comes through WebDriver, which counts as the viewer's own press.
  check(!(await js(overVideo)), 'the poll over the video once the chat is back');
  const button = await wd('POST', `/session/${session}/element`, { using: 'css selector', value: '#fullscreen' });
  await wd('POST', `/session/${session}/element/${Object.values(button)[0]}/click`, {});
  await until('the poll over the video in full screen', async () => js(`return document.fullscreenElement?.id === 'player' && (() => { ${overVideo} })();`));
  await new Promise((resolve) => setTimeout(resolve, 1500));
  writeFileSync(join(results, 'webkit-poll-fullscreen.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  await js('document.exitFullscreen();');
  await until('full screen closed', async () => js('return !document.fullscreenElement;'));
  // The streamer keeps the choice off the chat (В-636): the box above the chat empties, and the
  // card over the video still shows once the chat is hidden.
  const saved = await inPage(session, 'fetch("/api/v1/admin/votes-place", { method: "PUT", headers: { "Content-Type": "application/json" }, body: arguments[0] }).then((r) => arguments[1](r.status));', [JSON.stringify({ above_chat: false, over_video: true })]);
  check(saved === 200, `saving where the choice shows: ${saved}`);
  await until('no poll above the chat', async () => js('const box = document.querySelector(".chat .votes"); return box.hidden && !box.querySelector(".votes-card");'));
  await js('document.getElementById("chat-collapse").click();');
  await until('the poll over the video only', async () => js(overVideo));
  await js('document.getElementById("chat-expand").click();');
  await inPage(session, 'fetch("/api/v1/admin/votes-place", { method: "PUT", headers: { "Content-Type": "application/json" }, body: arguments[0] }).then((r) => arguments[1](r.status));', [JSON.stringify({ above_chat: true, over_video: true })]);
  await inPage(session, 'fetch("/api/v1/votes/poll/end", { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" }).then((r) => arguments[0](r.status));', []);
  if (errors.length) throw new Error(`folded poll: ${errors.join('; ')}`);
}

/**
 * Tomatoes (В-581): the owner turns them on in the panel's own card; offline the button stays
 * hidden, and a throw that arrives is drawn on the player where it was aimed, with the name.
 */
/**
 * «Ban sticker» in a message's menu (В-771): the owner sends a sticker of the channel to the chat,
 * bans it from the message's menu, and the message shows «Sticker banned» in place of the picture.
 */
async function stickerBan(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  const ready = await inPage(session, `const canvas = document.createElement('canvas'); canvas.width = 112; canvas.height = 112;
    const paint = canvas.getContext('2d'); paint.fillStyle = '#3a7'; paint.fillRect(0, 0, 112, 112);
    const done = arguments[0];
    canvas.toBlob(async (blob) => {
      const uploaded = await fetch('/api/v1/admin/stickers/kotyk?mode=manual', { method: 'POST', body: blob });
      const saved = await fetch('/api/v1/admin/stickers', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ enabled: true, price: 0 }) });
      done([uploaded.status, saved.status]);
    }, 'image/png');`, []);
  check(ready[0] === 200 && ready[1] === 200, `a sticker for the chat: ${JSON.stringify(ready)}`);
  const errors = await visit(session, '/', '.composer', 'sticker-ban');
  await new Promise((resolve) => setTimeout(resolve, 600));
  const sent = await inPage(session, 'fetch("/api/v1/me/stickers", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ name: "kotyk" }) }).then((r) => arguments[0](r.status));', []);
  check(sent === 200, `sending the sticker: ${sent}`);
  await until('the sticker in the chat', async () => js('return !!document.querySelector(".messages .msg img.sticker");'));
  await js(`window.prompt = () => 'перевірка';
    document.querySelector('.messages .msg img.sticker').closest('.msg').click();
    [...document.querySelectorAll('.msg-actions button')].find((button) => button.textContent === 'Ban sticker').click();`);
  await until('the banned sticker', async () => js('return !!document.querySelector(".messages .msg .sticker-banned") && !document.querySelector(".messages .msg img.sticker");'));
  // «Ban sticker set» (В-771): a sticker from the owner's own pack names its pack, so the whole
  // pack goes at once.
  const packed = await inPage(session, `const canvas = document.createElement('canvas'); canvas.width = 128; canvas.height = 128;
    const paint = canvas.getContext('2d'); paint.fillStyle = '#c53'; paint.fillRect(0, 0, 128, 128);
    const done = arguments[0];
    const json = (method, body) => ({ method, headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
    canvas.toBlob(async (blob) => {
      const on = await fetch('/api/v1/admin/packs', json('PUT', { enabled: true, review: false }));
      // Own packs come with a subscription, so the owner grants one to themselves.
      const me = (await (await fetch('/api/v1/me')).json()).viewer.id;
      const grant = await fetch('/api/v1/admin/subscriptions/grant', json('POST', { person_id: me, tier: 1, months: 1 }));
      if (grant.status !== 200) return done(['grant', grant.status, await grant.text()]);
      const made = await fetch('/api/v1/me/packs', json('POST', { name: 'Котики', kind: 'stickers' }));
      if (made.status !== 200) return done(['pack', made.status, await made.text()]);
      const pack = (await made.json()).id;
      const item = await fetch('/api/v1/me/packs/' + pack + '/items/mur?mode=manual', { method: 'POST', body: blob });
      await new Promise((resolve) => setTimeout(resolve, 1100));
      const sent = await fetch('/api/v1/me/stickers', json('POST', { name: 'mur', pack }));
      done([on.status, made.status, item.status, sent.status, pack]);
    }, 'image/png');`, []);
  check(packed.slice(0, 4).every((status) => status === 200), `a sticker from an own pack: ${JSON.stringify(packed)}`);
  await until('the pack sticker in the chat', async () => js('return !!document.querySelector(".messages .msg img.sticker");'));
  await js(`document.querySelector('.messages .msg img.sticker').closest('.msg').click();
    [...document.querySelectorAll('.msg-actions button')].find((button) => button.textContent === 'Ban sticker set').click();`);
  await until('the banned pack', async () => js('return document.querySelectorAll(".messages .msg .sticker-banned").length >= 2 && !document.querySelector(".messages .msg img.sticker");'));
  const bans = await inPage(session, 'fetch("/api/v1/mod/sticker-bans").then((r) => r.json()).then(arguments[0], (error) => arguments[0]({ error: String(error) }));', []);
  check(JSON.stringify(bans).includes('Котики'), `the pack in the bans list: ${JSON.stringify(bans).slice(0, 300)}`);
  if (errors.length) throw new Error(`sticker ban: ${errors.join('; ')}`);
}

/**
 * Every button and field a person can see has a name a screen reader says: its text, label,
 * aria-label or title. An icon alone tells a blind viewer nothing.
 */
async function namedButtons(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  const nameless = 'return [...document.querySelectorAll("button")].filter((button) => button.getClientRects().length && getComputedStyle(button).visibility !== "hidden" && !button.textContent.trim() && !button.getAttribute("aria-label") && !button.title && !button.getAttribute("aria-labelledby")).map((button) => button.id || button.className || button.outerHTML.slice(0, 80));';
  // A field's name comes from its <label>, aria-label or title; a placeholder vanishes as one types.
  const unlabelled = 'return [...document.querySelectorAll("input:not([type=hidden]), select, textarea")].filter((field) => field.getClientRects().length && !field.labels?.length && !field.getAttribute("aria-label") && !field.title && !field.getAttribute("aria-labelledby")).map((field) => field.id || field.name || field.className || field.outerHTML.slice(0, 80));';
  const sections = ['home', 'stats', 'alerts', 'chat_overlay', 'commands', 'friends', 'timers', 'auto_replies', 'quotes', 'start', 'security', 'health', 'channel', 'stream', 'login', 'accounts', 'donations', 'donatello', 'monobank', 'fluxer', 'privatbank', 'kofi', 'buy_me_a_coffee', 'patreon', 'requests', 'cinema', 'votes', 'space', 'backups', 'moving', 'subscriptions', 'emotes', 'look', 'site', 'words', 'caught', 'admission', 'people', 'rewards', 'achievements', 'webhooks', 'messaging', 'network'];
  const problems = [];
  for (const [path, selector] of [['/', '#share'], ...sections.map((name) => [`/admin#${name}`, '.card']), ['/studio', '.studio-main'], ['/help', 'h1']]) {
    const errors = await visit(session, path, selector, `named-${path.slice(1) || 'home'}`);
    await new Promise((resolve) => setTimeout(resolve, 500));
    // A section whose code fails stays at «Завантаження…» with no other sign.
    const late = await js('return window.__errors || [];');
    for (const error of new Set([...errors, ...late])) problems.push(`${path}: ${error}`);
    // A card catches its own failure and prints it in red, so the page has no error to report.
    for (const text of await js(CODE_FAILED)) problems.push(`${path}: a card failed: ${text}`);
    const found = await js(nameless);
    if (found.length) problems.push(`buttons with no name on ${path}: ${JSON.stringify(found)}`);
    const fields = await js(unlabelled);
    if (fields.length) problems.push(`fields with no label on ${path}: ${JSON.stringify(fields)}`);
  }
  // Every other page, overlays for OBS included, opens without an error in its code.
  for (const path of ['/setup', '/offline', '/privacy', '/recordings', '/clips', '/region', '/chat', '/emotes', '/alerts', '/chat-overlay', '/votes-overlay', '/goals-overlay', '/qr', '/check', '/requests/player', '/latency', '/latency/source']) {
    const errors = await visit(session, path, 'body', `page-${path.slice(1).replaceAll('/', '-')}`);
    await new Promise((resolve) => setTimeout(resolve, 500));
    const late = await js('return window.__errors || [];');
    // Controls without a name and low contrast are checked on the pages people use above.
    const failed = [...errors, ...late].filter((error) => !/^(a control without a name|text hard to read)/.test(error));
    for (const error of new Set(failed)) problems.push(`${path}: ${error}`);
    for (const text of await js(CODE_FAILED)) problems.push(`${path}: a part failed: ${text}`);
  }
  check(!problems.length, problems.join('\n'));
  // The page for a switched-off server speaks the viewer's language, as the rest of the site does.
  await visit(session, '/offline', '#off-title', 'offline-language');
  await new Promise((resolve) => setTimeout(resolve, 300));
  const offline = await js('return { lang: navigator.language.slice(0, 2), page: document.documentElement.lang, title: document.getElementById("off-title").textContent };');
  const english = offline.lang !== 'uk' && offline.lang !== 'be';
  check(offline.page === (english ? 'en' : 'uk') && (english ? offline.title === 'The server is switched off now' : offline.title === 'Сервер зараз вимкнено'), `the offline page in the viewer's language: ${JSON.stringify(offline)}`);
}

/**
 * «Озвучення чату» (В-640): the owner turns reading on in the card under «Сповіщення», and the
 * reading page then says so, or says that this computer has no voice that works offline.
 */
async function chatReadAloud(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  let errors = await visit(session, '/tts-overlay', '#tts[data-ready="true"]', 'tts-off');
  check(/вимкнено/.test(await js('return document.getElementById("tts-state").textContent;')), 'the reading page while reading is off');
  errors = errors.concat(await visit(session, '/admin#alerts', '.card', 'admin-tts'));
  await until('the reading card', async () => js('return [...document.querySelectorAll(".card h2")].some((node) => node.textContent === "Озвучення чату") && !!document.querySelector("input[aria-label=\'Адреса сторінки озвучення\']");'));
  await js(`const card = [...document.querySelectorAll('.card')].find((node) => node.querySelector('h2')?.textContent === 'Озвучення чату');
    const box = [...card.querySelectorAll('label.check')].find((label) => label.textContent.includes('Читати')).querySelector('input');
    box.checked = true;
    const viewers = [...card.querySelectorAll('select')].find((select) => select.closest('.field, label')?.textContent.includes('глядачам'));
    viewers.value = 'on';
    [...card.querySelectorAll('button')].find((button) => button.textContent === 'Зберегти').click();`);
  await until('reading saved', async () => (await inPage(session, 'fetch("/api/v1/tts").then((r) => r.json()).then((body) => arguments[0](body.enabled && body.viewers === "on"));', [])) === true);
  errors = errors.concat(await visit(session, '/tts-overlay', '#tts[data-ready="true"]', 'tts-on'));
  const line = await js('return document.getElementById("tts-state").textContent;');
  check(!/вимкнено/.test(line) && /голос|Почати|не вміє/.test(line), `the reading page once reading is on: ${line}`);
  writeFileSync(join(results, 'webkit-tts.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  // Viewers' pages read too: the first message to read brings the button into the player, on as
  // the streamer chose; the viewer turns it off and the choice stays.
  errors = errors.concat(await visit(session, '/', '.composer-field input', 'viewer-tts'));
  check(!await js('return !!document.getElementById("tts");'), 'the reading button before anything is read');
  // WebKitGTK here has no speech at all, so the page gets a stand-in voice that writes down what it says.
  await js(`window.__spoken = [];
    window.SpeechSynthesisUtterance = class { constructor(text) { this.text = text; } };
    window.speechSynthesis = { getVoices: () => [{ name: 'Тест', lang: 'uk-UA', localService: true, voiceURI: 'test' }],
      speak(utterance) { window.__spoken.push({ text: utterance.text, volume: utterance.volume }); setTimeout(() => utterance.onend?.(), 10); },
      cancel() {}, addEventListener() {} };`);
  const say = (text) => js(`const input = document.querySelector('.composer-field input'); input.value = ${JSON.stringify(text)};
    input.closest('form').querySelector('button[type=submit]').click();`);
  await say('%привіт глядачам');
  await until('the reading button in the player', async () => js('const button = document.getElementById("tts"); return !!button && button.getClientRects().length > 0 && button.getAttribute("aria-pressed") === "true";'));
  await until('the viewer\'s page reading aloud', async () => js('return window.__spoken.some((item) => item.text.endsWith(": привіт глядачам") && item.volume === 0.8);'));
  writeFileSync(join(results, 'webkit-viewer-tts.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  await js('document.getElementById("tts").click();');
  check(await js('return document.getElementById("tts").getAttribute("aria-pressed") === "false" && JSON.parse(localStorage.getItem("syrnyk-viewer-tts")).on === false;'), 'turning the reading off on the viewer\'s page');
  await say('%уже тихо');
  await until('the next message in the chat', async () => js('return [...document.querySelectorAll(".msg")].some((node) => node.textContent.includes("уже тихо"));'));
  await new Promise((resolve) => setTimeout(resolve, 500));
  check(await js('return !window.__spoken.some((item) => item.text.includes("уже тихо"));'), 'a viewer who turned reading off still hears the chat');
  await js('localStorage.removeItem("syrnyk-viewer-tts");');
  await inPage(session, 'fetch("/api/v1/admin/tts", { method: "PUT", headers: { "Content-Type": "application/json" }, body: arguments[0] }).then((r) => arguments[1](r.status));', [JSON.stringify({ enabled: false, mode: 'prefix', prefix: '%', max_chars: 200 })]);
  if (errors.length) throw new Error(`chat read aloud: ${errors.join('; ')}`);
}

/**
 * «Останнє відео й допис» (В-117): the owner's card in «Сайт», then the card under the stream with
 * what the feeds gave. This machine reaches no outside site, so the found items are written
 * straight into the site's database, as the half-hourly reading would.
 */
async function latestCard(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  let errors = await visit(session, '/admin#site', '.card', 'admin-latest');
  await until('the latest card in «Сайт»', async () => js('return [...document.querySelectorAll(".card h2")].some((node) => node.textContent === "Останнє відео й допис") && !!document.querySelector("input[placeholder^=\'https://www.youtube.com\']");'));
  const { DatabaseSync } = await import('node:sqlite');
  const db = new DatabaseSync(join(dataDir, 'data', 'syrnykcast.db'));
  const put = db.prepare('INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value');
  put.run('latest', JSON.stringify({ enabled: true, video: 'https://tube.example.ua/c/olena', post: '@olena@social.example.ua', spotify: 'https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M' }));
  put.run('latest_found', JSON.stringify({
    video: { title: 'Будуємо ферму до весни', url: 'https://tube.example.ua/w/abc123', published_ms: 1797789600000, picture: '', platform: 'peertube' },
    post: { text: 'Сьогодні етер о 20:00, гратимемо до півночі', url: 'https://social.example.ua/@olena/2', published_ms: 1797789600000, platform: 'fediverse' },
  }));
  db.close();
  errors = errors.concat(await visit(session, '/', '.channel-row', 'viewer-latest'));
  await js('document.getElementById("tab-about")?.click();');
  const seen = await until('the latest card under the stream', async () => js(`const card = document.querySelector('.latest-card');
    return card && card.getClientRects().length ? { text: card.textContent, links: [...card.querySelectorAll('a')].map((link) => link.href) } : null;`));
  check(/Будуємо ферму до весни/.test(seen.text) && /о 20:00/.test(seen.text) && /PeerTube/.test(seen.text) && /Fediverse/.test(seen.text), `the latest card: ${seen.text}`);
  check(seen.links.includes('https://tube.example.ua/w/abc123') && seen.links.includes('https://social.example.ua/@olena/2'), `the latest card's links: ${seen.links}`);
  // Spotify's player waits for a press: no frame, and nothing from Spotify, until then.
  check(await js('return !document.querySelector(".latest-card iframe") && [...document.querySelectorAll(".latest-card button")].some((button) => /Spotify/.test(button.textContent));'), 'the Spotify button before a press');
  await js('document.querySelector(".latest-card").scrollIntoView();');
  writeFileSync(join(results, 'webkit-latest.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  if (errors.length) throw new Error(`latest card: ${errors.join('; ')}`);
}

/**
 * Economy mode (В-486): ticked in «Вигляд», it hides avatars and link pictures, stops motion and
 * keeps the automatic quality at the lightest; unticked, the page is as before.
 */
async function economyMode(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  let errors = await visit(session, '/', '#share', 'economy-off');
  check(!(await js('return document.documentElement.classList.contains("economy");')), 'economy mode on by default');
  if (process.env.SHOW_REQUESTS) {
    await js('document.getElementById("about-desktop")?.scrollIntoView();');
    await new Promise((resolve) => setTimeout(resolve, 3000));
    console.log('requests', JSON.stringify(await js('return performance.getEntriesByType("resource").map((entry) => entry.name.replace(location.origin, ""));')));
  }
  // Only the page's own language file is loaded, not every language (В-486).
  const files = await js('return performance.getEntriesByType("resource").map((entry) => entry.name).filter((name) => name.includes("/assets/locales/")).map((name) => name.split("/").pop());');
  check(files.length === 1 && files[0] === `${await js('return document.documentElement.lang;')}.js`, `language files on the page: ${JSON.stringify(files)}`);
  await js('document.querySelector(".look-button").click();');
  await until('the look dialog', async () => js('return [...document.querySelectorAll("dialog[open] label")].some((label) => label.textContent.startsWith("Economy mode") || label.textContent.startsWith("Економний режим"));'));
  await js(`const label = [...document.querySelectorAll('dialog[open] label')].find((node) => /^(Economy mode|Економний режим)/.test(node.textContent));
    const box = label.querySelector('input'); box.click();`);
  await until('economy mode on', async () => js('return document.documentElement.classList.contains("economy") && document.documentElement.classList.contains("reduce-motion");'));
  errors = errors.concat(await visit(session, '/', '#share', 'economy-on'));
  const kept = await js('return { economy: document.documentElement.classList.contains("economy"), stored: JSON.parse(localStorage.getItem("syrnyk-look-v1")).economy };');
  check(kept.economy && kept.stored === true, `economy mode after a reload: ${JSON.stringify(kept)}`);
  await js('const next = { ...window.syrnykLook.read(), economy: false }; window.syrnykLook.save(next); window.syrnykLook.apply(next);');
  await until('economy mode off', async () => js('return !document.documentElement.classList.contains("economy");'));
  if (errors.length) throw new Error(`economy mode: ${errors.join('; ')}`);
}

/**
 * «Порядок карток під етером» (В-575): the owner moves the site's QR card above the channel's own
 * cards in the panel, and the page under the stream shows it on top.
 */
async function cardOrder(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  let errors = await visit(session, '/admin#channel', '.card', 'admin-about-order');
  await until('the order card', async () => js('return [...document.querySelectorAll(".card h2")].some((node) => node.textContent === "Порядок карток під етером") && !!document.querySelector("button[aria-label=\'Вище: QR-код сайту\']");'));
  // Up to the top, one press at a time, then save.
  for (let step = 0; step < 9; step += 1) {
    await js('const up = document.querySelector("button[aria-label=\'Вище: QR-код сайту\']"); if (up && !up.disabled) up.click();');
  }
  await js(`const card = [...document.querySelectorAll('.card')].find((node) => node.querySelector('h2')?.textContent === 'Порядок карток під етером');
    [...card.querySelectorAll('button')].find((button) => button.textContent === 'Зберегти порядок').click();`);
  await until('the order saved', async () => (await inPage(session, 'fetch("/api/v1/about-order").then((r) => r.json()).then((body) => arguments[0](body.order[0]));', [])) === 'site_qr');
  errors = errors.concat(await visit(session, '/', '#share', 'about-order'));
  await js('document.getElementById("about-desktop")?.scrollIntoView();');
  await new Promise((resolve) => setTimeout(resolve, 2500));
  const seen = await js(`const panels = document.querySelector('#about-desktop .panels');
    return [...(panels?.children || [])].map((card) => [card.className, card.style.order, Math.round(card.getBoundingClientRect().top), card.hidden, card.getClientRects().length]);`);
  const qr = seen.find(([name]) => name.includes('site-qr-card'));
  const others = seen.filter(([name, , , hidden, rects]) => !name.includes('site-qr-card') && !name.includes('support-ukraine') && !hidden && rects);
  check(qr && others.length && others.every(([, , top]) => qr[2] <= top), `the QR card first: ${JSON.stringify(seen)}`);
  await inPage(session, 'fetch("/api/v1/admin/about-order", { method: "PUT", headers: { "Content-Type": "application/json" }, body: "{\\"order\\": []}" }).then((r) => arguments[0](r.status));', []);
  if (errors.length) throw new Error(`card order: ${errors.join('; ')}`);
}

/** The backup way plays and says so (see `fallBack` in viewer.js). */
async function backupWay(session, js) {
  await until('the backup way', async () => js('const video = document.getElementById("rewind-video"); return video?.dataset.fallback === "yes" && !video.hidden;'), 30000)
    .catch(async (error) => { throw new Error(`${error.message}\nrewind: ${JSON.stringify(await (await fetch(`${base}/api/v1/rewind`)).json()).slice(0, 600)}\nnote: ${await js(PROBE)}`); });
  // The picture moves on: a second of the broadcast played within twenty (a stuck media source is
  // replaced after six).
  const started = Date.now();
  let later = [0, ''];
  while (Date.now() - started < 20000 && later[0] < 1) {
    await new Promise((resolve) => setTimeout(resolve, 500));
    later = await js('return [document.getElementById("rewind-video").currentTime, document.getElementById("rewind-note").textContent];');
  }
  const moved = 0;
  const state = await js('const v = document.getElementById("rewind-video"); return JSON.stringify({ paused: v.paused, ready: v.readyState, error: v.error?.code, muted: v.muted, ranges: [...Array(v.buffered.length).keys()].map((i) => [v.buffered.start(i), v.buffered.end(i)]), source: v.dataset.source });');
  const rewindState = later[0] > moved + 1 ? '' : JSON.stringify(await (await fetch(`${base}/api/v1/rewind`)).json()).replace(/"pieces":\[[^\]]*\]/g, (list) => `${list.slice(0, 120)}… (${(list.match(/seq|file/g) || []).length})`);
  check(later[0] > moved + 1, `the backup way plays: ${moved} then ${later[0]} ${state} ${rewindState}`);
  check(/запасним шляхом|backup way/.test(later[1]), `the backup way says so: ${later[1]}`);
  writeFileSync(join(results, 'webkit-backup-way-playing.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
}

/**
 * «Старий спосіб: RTMP і RTMPS»: the streamer opens the door in the panel, sees the address for OBS, and
 * FFmpeg sending over RTMP with the stream key makes the site live. Skipped without FFmpeg.
 */
async function rtmpDoor(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  const rtmpPort = port + 117;
  let errors = await visit(session, '/admin#stream', '.card', 'admin-rtmp');
  const card = `[...document.querySelectorAll('.card')].find((node) => node.querySelector('h2')?.textContent === 'Старий спосіб: RTMP і RTMPS')`;
  // The glossary loads after the panel and still marks its technical words (В-496).
  await until('a technical word explained', async () => js('return !!document.querySelector("#panel .term");'));
  await until('the RTMP card', async () => js(`const card = ${card}; return !!card && /Вимкнено/.test(card.textContent);`));
  await js(`const card = ${card};
    const box = [...card.querySelectorAll('input[type=checkbox]')][0]; box.checked = true;
    const portBox = card.querySelector('input[type=number]'); portBox.value = '${rtmpPort}';
    [...card.querySelectorAll('button')].find((button) => button.textContent === 'Зберегти').click();`);
  await until('the door open', async () => js(`const card = ${card}; return /Чекає на OBS/.test(card.textContent) && [...card.querySelectorAll('input')].some((node) => node.value === 'rtmp://' + location.hostname + ':${rtmpPort}/live');`));
  const ffmpeg = spawnSync('ffmpeg', ['-version']);
  if (ffmpeg.status === 0) {
    const key = await inPage(session, 'fetch("/api/v1/admin/overview").then((r) => r.json()).then((body) => arguments[0](body.stream_key));', []);
    startProcess(children, 'ffmpeg', ['-nostdin', '-loglevel', 'error', '-re', '-f', 'lavfi', '-i', 'testsrc2=s=320x180:r=30:d=30', '-f', 'lavfi', '-i', 'sine=d=30',
      // B-frames, as OBS's x264 makes unless told otherwise: the studio warns the owner about them.
      '-c:v', 'libx264', '-preset', 'veryfast', '-bf', '2', '-g', '30', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-f', 'flv', `rtmp://127.0.0.1:${rtmpPort}/live/${key}`], { env: process.env });
    await until('live over RTMP', async () => (await (await fetch(`${base}/api/v1/status`)).json()).live);
    // A viewer usually arrives some seconds into the broadcast, when the clip buffer holds a few pieces.
    await until('eight seconds in the clip buffer', async () => ((await (await fetch(`${base}/api/v1/rewind`)).json()).buffer?.pieces?.length || 0) >= 8, 30000);
    // A link shared now shows a picture of the broadcast.
    const frame = await until('a picture of the broadcast', async () => {
      const answer = await fetch(`${base}/frame.jpg`, { redirect: 'manual' });
      return answer.status === 200 && answer.headers.get('content-type') === 'image/jpeg' ? Buffer.from(await answer.arrayBuffer()) : null;
    }, 20000);
    writeFileSync(join(results, 'live-frame.jpg'), frame);
    check(/og:image" content="[^"]+\/frame\.jpg\?\d+"/.test(await (await fetch(base)).text()), 'the picture in the link card');
    errors = errors.concat(await visit(session, '/', '#share', 'backup-way'));
    // WebKitGTK here has no WebRTC: the picture comes the backup way, the clip buffer's pieces.
    // Its media source plays H.264 with Opus only with gstreamer1.0-libav and -plugins-bad.
    if (await js('return !!window.MediaSource?.isTypeSupported?.(\'video/mp4; codecs="avc1.42c01f,opus"\');')) await backupWay(session, js);
    else console.log('webkit smoke: this WebKitGTK plays no H.264 with Opus from a media source, the backup way is skipped');

    errors = errors.concat(await visit(session, '/studio', '.studio-main', 'studio-rtmp'));
    await until('the studio warning about B-frames', async () => js('const card = document.getElementById("health"); return !!card && !card.hidden && /B-кадри/.test(card.textContent);'), 30000);
    errors = errors.concat(await visit(session, '/admin#stream', '.card', 'admin-rtmp-live'));
    await until('the panel saying OBS sends', async () => js(`const card = ${card}; return !!card && /OBS надсилає етер/.test(card.textContent);`));
    await until('the end of the RTMP broadcast', async () => !(await (await fetch(`${base}/api/v1/status`)).json()).live, 40000);
  } else {
    console.log('webkit smoke: no FFmpeg, the RTMP broadcast is skipped');
  }
  const closed = await inPage(session, 'fetch("/api/v1/admin/rtmp-ingest", { method: "PUT", headers: { "Content-Type": "application/json" }, body: arguments[0] }).then((r) => arguments[1](r.status));', [JSON.stringify({ enabled: false, port: rtmpPort })]);
  check(closed === 200, `the door closed: ${closed}`);
  if (errors.length) throw new Error(`RTMP door: ${errors.join('; ')}`);
}

/**
 * A live stream from the test broadcaster (`cargo build -p syrnyk-media --example test_broadcaster`),
 * so what works only during a stream is seen too: the tomato button shows, a throw aimed at the
 * player lands there with the name, and the studio says who threw it (В-581). WebKitGTK here has
 * no WebRTC, so the picture itself is not played.
 */
const PROBE = `return [document.getElementById("rewind-note")?.textContent, typeof MediaSource,
  ...['avc1.42c01f,opus', 'avc1.42c01f', 'avc1.42c01f,mp4a.40.2'].map((codecs) => window.MediaSource?.isTypeSupported?.('video/mp4; codecs="' + codecs + '"'))].join(' | ');`;
async function liveStream(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  const caster = process.env.BROADCASTER_BIN || join(dirname(process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast')), 'examples/test_broadcaster');
  if (!existsSync(caster)) { console.log(`webkit smoke: no ${caster}, the live checks are skipped`); return; }
  const key = await inPage(session, 'fetch("/api/v1/admin/overview").then((r) => r.json()).then((body) => arguments[0](body.stream_key));', []);
  const saved = await inPage(session, 'fetch("/api/v1/admin/tomatoes", { method: "PUT", headers: { "Content-Type": "application/json" }, body: arguments[0] }).then((r) => arguments[1](r.status));', [JSON.stringify({ enabled: true, price: 0, pause_seconds: 1 })]);
  check(saved === 200, `free tomatoes: ${saved}`);
  // «Пробний етер» first: the studio sees what the broadcaster sends, and the site shows nothing.
  let errors = await visit(session, '/studio', '.studio-main', 'studio-rehearsal');
  const press = (name) => js(`const button = document.getElementById('rehearsal-${name}'); if (!button || button.hidden || button.disabled) return false; button.click(); return true;`);
  await until('the rehearsal turned on', () => press('begin'));
  await until('the rehearsal waiting for OBS', () => js('return !document.getElementById("rehearsal-end").hidden;'));
  const broadcaster = startProcess(children, caster, [base, key], { env: process.env });
  const status = async () => (await fetch(`${base}/api/v1/status`)).json();
  await until('the rehearsal in the studio', () => js('return /^(ПРОБНИЙ ЕТЕР|REHEARSAL)$/.test(document.getElementById("live").textContent) && !document.getElementById("health").hidden && /\\d+p/.test(document.getElementById("health").textContent);'), 30000)
    .catch((error) => { throw new Error(`${error.message}\nbroadcaster: ${broadcaster.out} ${broadcaster.log}`); });
  check(await press('look'), 'the button that shows the picture');
  await until('the picture of the rehearsal', () => js('return !!document.querySelector("#rehearsal video") && !!document.querySelector("#rehearsal .rehearsal-picture p").textContent;'));
  check(!(await status()).live, 'viewers see no broadcast during a rehearsal');
  await js('document.getElementById("title").value = "Ще не збережена назва"; document.getElementById("rehearsal").scrollIntoView();');
  await new Promise((resolve) => setTimeout(resolve, 400));
  writeFileSync(join(results, 'webkit-studio-rehearsal.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  await js('window.confirm = () => true;');
  check(await press('open'), 'the button that opens the broadcast');
  await until('the live stream', async () => (await status()).live);
  await until('the studio on the air', () => js('return document.getElementById("live").textContent === "НАЖИВО" && document.getElementById("rehearsal").hidden && !document.getElementById("health").hidden;'));
  await new Promise((resolve) => setTimeout(resolve, 1500));
  check(await js('return document.getElementById("title").value === "Ще не збережена назва";'), 'the title being written outlives the status of the broadcast');
  errors = errors.concat(await visit(session, '/', '#share', 'live'));
  await until('the tomato button during the stream', async () => js('const button = document.getElementById("tomato"); return !!button && !button.hidden;'));
  const button = await wd('POST', `/session/${session}/element`, { using: 'css selector', value: '#tomato' });
  await wd('POST', `/session/${session}/element/${Object.values(button)[0]}/click`, {});
  const player = await wd('POST', `/session/${session}/element`, { using: 'css selector', value: '#player' });
  const origin = { 'element-6066-11e4-a52e-4f735466cecf': Object.values(player)[0] };
  await wd('POST', `/session/${session}/actions`, { actions: [{ type: 'pointer', id: 'mouse', parameters: { pointerType: 'mouse' }, actions: [
    { type: 'pointerMove', duration: 0, origin, x: -100, y: 40 }, { type: 'pointerDown', button: 0 }, { type: 'pointerUp', button: 0 }] }] });
  await until('the splat on the player', async () => js('return document.querySelector("#player .tomato-splat .tomato-name")?.textContent === "Олена";'));
  const spot = await js(`const player = document.getElementById('player').getBoundingClientRect(); const splat = document.querySelector('#player .tomato-splat').getBoundingClientRect();
    return { x: (splat.left + splat.width / 2 - player.left) / player.width, y: (splat.top + splat.height / 2 - player.top) / player.height };`);
  // A frame for the picture to catch up: the screenshot shows what was last drawn.
  await new Promise((resolve) => setTimeout(resolve, 400));
  writeFileSync(join(results, 'webkit-live-tomato.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  check(spot.x < 0.5 && spot.y > 0.5, `the splat where the pointer was: ${JSON.stringify(spot)}`);
  // The studio names the thrower in its chat.
  errors = errors.concat(await visit(session, '/studio', '.studio-main', 'live-studio'));
  // The studio says what viewers get; the test broadcaster sends no sound, and the card says so.
  await until('the health card', async () => js('const card = document.getElementById("health"); return !!card && !card.hidden && /\\d+p/.test(card.textContent) && /Звук не надходить/.test(card.textContent);'), 30000)
    .catch(async (error) => { throw new Error(`${error.message}: ${await js('const card = document.getElementById("health"); return card ? card.hidden + " " + card.textContent : "none";')}`); });
  await js('document.getElementById("health").scrollIntoView();');
  await new Promise((resolve) => setTimeout(resolve, 400));
  writeFileSync(join(results, 'webkit-studio-health.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  // Marking a moment: with recordings off the studio says why it cannot; the marks themselves are
  // in the server's tests, here only what the button says and that the mark can be taken back.
  const form = `const form = document.getElementById('moment-form'); const [mark, undo] = form.querySelectorAll('button'); const said = form.querySelector('[role=status]').textContent;`;
  await js(`${form} mark.click();`);
  await until('why the moment is not marked', async () => js(`${form} return /Записи етерів вимкнено/.test(said) && undo.hidden && !mark.disabled;`));
  await js(`const real = window.fetch; window.fetch = (url, options) => (String(url).includes('/mod/marker') ? Promise.resolve(new Response(JSON.stringify({ at: 1700000000000, ok: true }), { headers: { 'Content-Type': 'application/json' } })) : real(url, options));
    ${form} form.querySelector('input').value = 'перша перемога'; mark.click();`);
  await until('the marked moment', async () => js(`${form} return /: .*перша перемога\\.$/.test(said) && !undo.hidden && !undo.disabled;`));
  await js(`${form} form.scrollIntoView();`);
  await new Promise((resolve) => setTimeout(resolve, 400));
  writeFileSync(join(results, 'webkit-studio-moment.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  await js(`${form} undo.click();`);
  await until('the mark taken back', async () => js(`${form} return !said.includes('перша перемога') && undo.hidden;`));
  await new Promise((resolve) => setTimeout(resolve, 1200));
  const thrown = await inPage(session, 'fetch("/api/v1/tomatoes", { method: "POST", headers: { "Content-Type": "application/json" }, body: arguments[0] }).then((r) => arguments[1](r.status));', [JSON.stringify({ x: 500, y: 500 })]);
  check(thrown === 200, `a throw seen by the studio: ${thrown}`);
  await until('the studio line', async () => js('return [...document.querySelectorAll(".chat-error.good")].some((node) => node.textContent.includes("Помідор від Олена"));'));
  broadcaster.kill();
  await until('the stream over', async () => !(await (await fetch(`${base}/api/v1/status`)).json()).live);
  await inPage(session, 'fetch("/api/v1/admin/tomatoes", { method: "PUT", headers: { "Content-Type": "application/json" }, body: arguments[0] }).then((r) => arguments[1](r.status));', [JSON.stringify({ enabled: false, price: 1, pause_seconds: 10 })]);
  if (errors.length) throw new Error(`live stream: ${errors.join('; ')}`);
}

/**
 * «Донати й збори» (В-625): one list of every way to give. With the envelope added earlier and
 * nothing else connected, it counts one, and its button opens that source's own section.
 */
async function donationSources(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  const errors = await visit(session, '/admin#donations', '.donation-source', 'admin-donations');
  const seen = await js(`return { title: document.querySelector('.card h2, .card h3, .card summary')?.textContent,
    rows: [...document.querySelectorAll('.donation-source')].map((row) => [row.querySelector('b').textContent, row.querySelector('.good, .note:not(small)')?.textContent]) };`);
  const envelope = seen.rows.find(([name]) => name === 'Конверт ПриватБанку');
  check(seen.rows.length === 7 && envelope?.[1] === 'Підключено' && /1 з 7/.test(seen.title || ''), `the donation sources: ${JSON.stringify(seen)}`);
  await js(`[...document.querySelectorAll('.donation-source')].find((row) => row.querySelector('b').textContent === 'Ko-fi').querySelector('button').click();`);
  await until('the Ko-fi section', async () => js('return location.hash === "#kofi" || document.querySelector("#panel-title")?.textContent === "Ko-fi";'));
  if (errors.length) throw new Error(`donation sources: ${errors.join('; ')}`);
}

async function tomatoes(session) {
  // Off by default, so the page does not even load their code (В-706).
  const loaded = 'return performance.getEntriesByType("resource").some((entry) => entry.name.endsWith("/assets/tomatoes.js"));';
  let errors = await visit(session, '/', '#share', 'tomatoes-off');
  await new Promise((resolve) => setTimeout(resolve, 800));
  check(!(await wd('POST', `/session/${session}/execute/sync`, { script: loaded, args: [] })), 'the tomatoes code loads while they are off');
  errors = errors.concat(await visit(session, '/admin#emotes', '.card', 'admin-tomatoes'));
  const card = await wd('POST', `/session/${session}/execute/sync`, { script: 'return [...document.querySelectorAll(".card h2, .card h3, .card summary")].some((node) => node.textContent.includes("Помідори в етер"));', args: [] });
  check(card, 'the tomatoes card in the panel');
  const saved = await inPage(session, 'fetch("/api/v1/admin/tomatoes", { method: "PUT", headers: { "Content-Type": "application/json" }, body: arguments[0] }).then((r) => arguments[1](r.status));', [JSON.stringify({ enabled: true, price: 2, pause_seconds: 10 })]);
  check(saved === 200, `saving tomatoes in WebKit: ${saved}`);
  errors = errors.concat(await visit(session, '/', '#share', 'tomatoes-offline'));
  await until('the tomatoes code once they are on', async () => wd('POST', `/session/${session}/execute/sync`, { script: loaded, args: [] }));
  await new Promise((resolve) => setTimeout(resolve, 500));
  const seen = await inPage(session, `import('/assets/tomatoes.js').then((module) => {
      module.showSplat({ name: 'Олена', x: 250, y: 750 });
      const player = document.getElementById('player').getBoundingClientRect();
      const splat = document.querySelector('#player .tomato-splat').getBoundingClientRect();
      arguments[0]({ button: document.getElementById('tomato')?.hidden, name: document.querySelector('#player .tomato-name')?.textContent,
        x: Math.round((splat.left + splat.width / 2 - player.left) / player.width * 1000), y: Math.round((splat.top + splat.height / 2 - player.top) / player.height * 1000) });
    }).catch((error) => arguments[0]({ error: String(error) }));`, []);
  const shot = await wd('GET', `/session/${session}/screenshot`);
  writeFileSync(join(results, 'webkit-tomato.png'), Buffer.from(shot, 'base64'));
  check(seen.button === true, `the tomato button offline: ${JSON.stringify(seen)}`);
  check(seen.name === 'Олена' && Math.abs(seen.x - 250) < 40 && Math.abs(seen.y - 750) < 60, `the splat: ${JSON.stringify(seen)}`);
  // Aiming: the page is told a stream is live, so the button shows; the server, which knows no
  // stream is live, refuses the throw, and the page says why.
  await wd('POST', `/session/${session}/execute/sync`, { script: `const real = window.fetch;
    window.fetch = (input, init) => String(input) === '/api/v1/tomatoes' && (init?.method || 'GET') === 'GET'
      ? real(input, init).then((r) => r.json()).then((offer) => new Response(JSON.stringify({ ...offer, live: true })))
      : real(input, init);`, args: [] });
  await inPage(session, 'fetch("/api/v1/admin/tomatoes", { method: "PUT", headers: { "Content-Type": "application/json" }, body: arguments[0] }).then((r) => arguments[1](r.status));', [JSON.stringify({ enabled: true, price: 3, pause_seconds: 10 })]);
  await until('the tomato button', async () => wd('POST', `/session/${session}/execute/sync`, { script: 'return document.getElementById("tomato")?.hidden === false;', args: [] }));
  await wd('POST', `/session/${session}/execute/sync`, { script: `document.getElementById('tomato').click();
    const box = document.getElementById('player').getBoundingClientRect();
    document.getElementById('player').dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, clientX: box.left + box.width / 2, clientY: box.top + box.height / 2 }));`, args: [] });
  await until('the refusal under the stream', async () => wd('POST', `/session/${session}/execute/sync`, { script: 'return (document.querySelector(".tomato-note")?.textContent || "").includes("під час етеру");', args: [] }));
  // The button and its note fit a phone too.
  await wd('POST', `/session/${session}/window/rect`, { width: 390, height: 844 });
  try {
    await new Promise((resolve) => setTimeout(resolve, 600));
    const phone = await wd('POST', `/session/${session}/execute/sync`, { script: `document.getElementById('tomato').scrollIntoView({ block: 'center' });
      scrollTo(10000, scrollY); const moved = scrollX; scrollTo(0, scrollY); const box = document.getElementById('tomato').getBoundingClientRect();
      return { moved, right: Math.round(box.right), width: innerWidth };`, args: [] });
    writeFileSync(join(results, 'webkit-phone-tomato.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
    check(phone.moved <= 1 && phone.right <= phone.width + 1, `the tomato button on a phone: ${JSON.stringify(phone)}`);
  } finally {
    await wd('POST', `/session/${session}/window/rect`, { width: 1280, height: 900 });
  }
  if (errors.length) throw new Error(`tomatoes: ${errors.join('; ')}`);
}

/**
 * The viewer's windows on a narrow screen: the account, the look and the emoji menu must fit the
 * window and leave the page without sideways scrolling. «Subscribe» opens only with Donatello, a
 * monobank jar or a ПриватБанк account, which this test has not, so the page's own module opens it
 * with the server's offer and a made-up Donatello page: only the layout is checked here.
 */
async function phoneWindows(session) {
  await wd('POST', `/session/${session}/window/rect`, { width: 390, height: 844 });
  const problems = [];
  // The ПриватБанк envelope's card with its QR code, under the stream on the phone.
  const saved = await wd('POST', `/session/${session}/execute/async`, {
    script: 'fetch("/api/v1/admin/privat-envelope", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ title: "На дрон", url: "https://www.privat24.ua/send/example", raised: 1500, goal: 10000 }) }).then((r) => arguments[0](r.status));',
    args: [],
  });
  check(saved === 200, `the envelope: ${saved}`);
  // On a phone the description and its cards sit in the «Про канал» tab, drawn when it opens.
  const envelopeErrors = await visit(session, '/', '#tab-about', 'phone-envelope');
  await wd('POST', `/session/${session}/execute/sync`, { script: 'document.getElementById("tab-about").click();', args: [] });
  await until('the envelope card in the tab', async () => wd('POST', `/session/${session}/execute/sync`, { script: 'return !!document.querySelector("#about .envelope-card .envelope-qr svg");', args: [] }));
  const card = await wd('POST', `/session/${session}/execute/sync`, {
    script: `const card = document.querySelector('#about .envelope-card'); card.scrollIntoView(); const box = card.getBoundingClientRect();
      return { left: Math.round(box.left), right: Math.round(box.right), width: innerWidth, href: card.querySelector('a.button')?.getAttribute('href'), errors: window.__errors || [] };`,
    args: [],
  });
  writeFileSync(join(results, 'webkit-phone-envelope.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  if (card.left < -1 || card.right > card.width + 1) problems.push(`envelope: the card spans ${card.left}..${card.right} of ${card.width}px`);
  if (card.href !== 'https://www.privat24.ua/send/example') problems.push(`envelope: the button leads to ${card.href}`);
  if (envelopeErrors.length || card.errors.length) problems.push(`envelope: ${[...envelopeErrors, ...card.errors].join('; ')}`);
  // The site's own QR code, folded at the end of the tab: opened, it fits the phone.
  await visit(session, '/', '#tab-about', 'phone-site-qr');
  await wd('POST', `/session/${session}/execute/sync`, { script: 'document.getElementById("tab-about").click();', args: [] });
  await until('the site QR card', async () => wd('POST', `/session/${session}/execute/sync`, { script: 'return !!document.querySelector("#about .site-qr-card details");', args: [] }));
  const siteQr = await wd('POST', `/session/${session}/execute/sync`, {
    script: `const card = document.querySelector('#about .site-qr-card'); card.querySelector('details').open = true; card.scrollIntoView();
      const box = card.querySelector('svg.qr-code').getBoundingClientRect();
      const last = [...card.parentElement.children].every((other) => other === card || other.getBoundingClientRect().top < card.getBoundingClientRect().top);
      return { left: Math.round(box.left), right: Math.round(box.right), width: innerWidth, last };`,
    args: [],
  });
  writeFileSync(join(results, 'webkit-phone-site-qr.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  if (!siteQr.last) problems.push('site qr: the card is not the last one under the stream');
  if (siteQr.left < -1 || siteQr.right > siteQr.width + 1) problems.push(`site qr: the code spans ${siteQr.left}..${siteQr.right} of ${siteQr.width}px`);
  // The same envelope as a QR code for OBS.
  const qrErrors = await visit(session, '/qr?for=envelope', '#qr svg.qr-code', 'qr-envelope');
  if (qrErrors.length) problems.push(`qr envelope: ${qrErrors.join('; ')}`);
  const windows = [
    ['account', 'button.account-button', 'dialog[open]'],
    ['look', '#look-slot button', 'dialog#look[open]'],
    ['emoji', '.emote-toggle', '.emote-menu'],
    ['subscribe', null, 'dialog#subscribe-dialog[open]'],
  ];
  const openSubscribe = `const done = arguments[0];
    Promise.all([fetch('/api/v1/subscriptions').then((r) => r.json()), fetch('/api/v1/me/subscription').then((r) => r.json()), import('/assets/subscribe-dialog.js')])
      .then(([offer, mine, module]) => { module.openSubscribe({ ...offer, enabled: true, donatello_url: 'https://donatello.to/example' }, mine); done(true); })
      .catch((error) => done(String(error)));`;
  try {
    for (const [label, opener, shown] of windows) {
      const errors = await visit(session, '/', opener || 'button.account-button', `phone-${label}`);
      if (opener) await wd('POST', `/session/${session}/execute/sync`, { script: 'document.querySelector(arguments[0]).click();', args: [opener] });
      else {
        const opened = await wd('POST', `/session/${session}/execute/async`, { script: openSubscribe, args: [] });
        if (opened !== true) problems.push(`${label}: ${opened}`);
      }
      await until(`the ${label} window`, async () => wd('POST', `/session/${session}/execute/sync`, { script: 'return !!document.querySelector(arguments[0]);', args: [shown] }));
      await new Promise((resolve) => setTimeout(resolve, 600));
      const seen = await wd('POST', `/session/${session}/execute/sync`, {
        script: `const box = document.querySelector(arguments[0]).getBoundingClientRect();
          scrollTo(10000, scrollY); const moved = scrollX; scrollTo(0, scrollY);
          return { left: Math.round(box.left), right: Math.round(box.right), width: innerWidth, moved, errors: window.__errors || [] };`,
        args: [shown],
      });
      const shot = await wd('GET', `/session/${session}/screenshot`);
      writeFileSync(join(results, `webkit-phone-${label}.png`), Buffer.from(shot, 'base64'));
      if (seen.left < -1 || seen.right > seen.width + 1) problems.push(`${label}: the window spans ${seen.left}..${seen.right} of ${seen.width}px`);
      if (seen.moved > 1) problems.push(`${label}: the page scrolls ${seen.moved}px sideways`);
      if (errors.length || seen.errors.length) problems.push(`${label}: ${[...errors, ...seen.errors].join('; ')}`);
    }
  } finally {
    await wd('POST', `/session/${session}/window/rect`, { width: 1280, height: 900 });
  }
  check(problems.length === 0, `the viewer's windows on a narrow screen:\n${problems.join('\n')}`);
}

/**
 * A new stream key ends the broadcast that came with the old one, over WHIP and over RTMP, at once
 * and for good: the site does not wait for OBS to come back, and the old key opens nothing.
 */
async function newStreamKey(session) {
  const caster = process.env.BROADCASTER_BIN || join(dirname(process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast')), 'examples/test_broadcaster');
  const status = async () => (await fetch(`${base}/api/v1/status`)).json();
  const send = (path, method, body) => inPage(session, 'fetch(arguments[0], { method: arguments[1], headers: { "Content-Type": "application/json" }, body: arguments[2] }).then((r) => r.json()).then((answer) => arguments[3](answer));', [path, method, JSON.stringify(body)]);
  const read = () => inPage(session, 'fetch("/api/v1/admin/overview").then((r) => r.json()).then((body) => arguments[0](body.stream_key));', []);
  const change = async (way, old) => {
    await until(`live over ${way}`, async () => (await status()).live, 30000);
    // A broadcast of a moment would end without waiting for OBS anyway.
    await new Promise((resolve) => setTimeout(resolve, 2500));
    const fresh = (await send('/api/v1/admin/stream-key', 'POST', {})).stream_key;
    check(fresh && fresh !== old, `a new key over ${way}`);
    await until(`the end of the broadcast over ${way}`, async () => { const now = await status(); return !now.live && !now.returning; }, 5000);
    const refused = await fetch(`${base}/whip`, { method: 'POST', headers: { Authorization: `Bearer ${old}`, 'Content-Type': 'application/sdp' }, body: 'v=0' });
    check(refused.status === 401, `the old key after ${way}: ${refused.status}`);
    await new Promise((resolve) => setTimeout(resolve, 1500));
    check(!(await status()).live, `the broadcast over ${way} came back`);
  };
  if (existsSync(caster)) {
    const key = await read();
    const sender = startProcess(children, caster, [base, key], { env: process.env });
    await change('WHIP', key);
    sender.kill('SIGKILL');
  } else console.log(`webkit smoke: no ${caster}, the key change over WHIP is skipped`);
  if (spawnSync('ffmpeg', ['-version']).status === 0) {
    const rtmpPort = port + 118;
    await send('/api/v1/admin/rtmp-ingest', 'PUT', { enabled: true, port: rtmpPort });
    const key = await read();
    const sender = startProcess(children, 'ffmpeg', ['-nostdin', '-loglevel', 'error', '-re', '-f', 'lavfi', '-i', 'testsrc2=s=320x180:r=30:d=60', '-f', 'lavfi', '-i', 'sine=d=60',
      '-c:v', 'libx264', '-preset', 'veryfast', '-bf', '0', '-g', '30', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-f', 'flv', `rtmp://127.0.0.1:${rtmpPort}/live/${key}`], { env: process.env });
    await change('RTMP', key);
    await until('the RTMP connection closed', async () => sender.exitCode !== null, 10000);
    await send('/api/v1/admin/rtmp-ingest', 'PUT', { enabled: false, port: rtmpPort });
  }
}

/**
 * The account window opens, offers the person's data and signs the person out everywhere else:
 * another sign-in of the same person is written directly, and after one press it is gone.
 */
async function accountWindow(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  const { DatabaseSync } = await import('node:sqlite');
  const db = new DatabaseSync(join(dataDir, 'data', 'syrnykcast.db'));
  const now = Date.now();
  const count = () => db.prepare('SELECT COUNT(*) AS open FROM sessions').get().open;
  db.prepare('INSERT INTO sessions (token_hash, person_id, created_at, expires_at) SELECT ?, person_id, ?, ? FROM sessions LIMIT 1').run('a-lost-phone', now - 86_400_000, now + 86_400_000);
  await js('document.querySelector("button.account-button").click();');
  await until('the account window', async () => js('return !!document.querySelector(\'dialog[open] a[href="/api/v1/me/data"]\');'));
  await until('the button for other sign-ins', async () => js('return !!document.getElementById("end-other-sign-ins");'));
  await js('document.getElementById("end-other-sign-ins").scrollIntoView({ block: "center" });');
  writeFileSync(join(results, 'webkit-account-sign-ins.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  await js('document.getElementById("end-other-sign-ins").click();');
  await until('the other sign-ins to end', async () => js('return !document.getElementById("end-other-sign-ins") && !!document.getElementById("other-sign-ins").textContent;'));
  check(count() === 1, `sign-ins left: ${count()}`);
  db.close();
}

/**
 * «Пошук у чаті» in the Studio: a word in another case finds the message, a name opens the card,
 * the card lists what the person wrote, and a found message is deleted from the list.
 */
async function chatSearch(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  const { DatabaseSync } = await import('node:sqlite');
  const db = new DatabaseSync(join(dataDir, 'data', 'syrnykcast.db'));
  const add = db.prepare("INSERT INTO messages (id, platform, author_id, author_name, text, sent_at) VALUES (?, 'twitch', ?, ?, ?, ?)");
  add.run('search-1', '901', 'Олена', 'Сирники з вишнею', 1_700_000_000_000);
  add.run('search-2', '901', 'Олена', 'а я люблю з маком', 1_700_000_001_000);
  for (let n = 0; n < 40; n += 1) add.run(`search-many-${n}`, '902', 'Тарас', `балачка ${n}`, 1_700_000_002_000 + n);
  db.prepare("INSERT OR REPLACE INTO settings (key, value) VALUES ('recent_streams', ?)").run(JSON.stringify([{ title: 'Сирники, серія 2', game: 'Hollow Knight', game_url: 'https://example.com/hollow-knight' }]));
  const errors = await visit(session, '/studio', '#chat-search form', 'studio-search');
  await until('the recent streams', async () => js('return !document.getElementById("recent-streams").hidden;'));
  await js('document.getElementById("recent-streams").open = true;');
  writeFileSync(join(results, 'webkit-studio-recent.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  await js('document.querySelector(".recent-stream").click();');
  const filled = await js('return ["title", "game", "game-url"].map((id) => document.getElementById(id).value);');
  check(JSON.stringify(filled) === JSON.stringify(['Сирники, серія 2', 'Hollow Knight', 'https://example.com/hollow-knight']), `the recent stream: ${filled}`);
  const search = (words) => js(`document.getElementById('chat-search-words').value = ${JSON.stringify(words)}; document.querySelector('#chat-search form').requestSubmit();`);
  const found = () => js('return [...document.querySelectorAll("#chat-search-results .found-text")].map((node) => node.textContent);');
  await search('СИРНИКИ олена');
  await until('the message in another case', async () => JSON.stringify(await found()) === JSON.stringify(['Сирники з вишнею']));
  await js('document.querySelector("#chat-search-results .link-button").click();');
  await until('the card of the author', async () => js('return !!document.querySelector("#user-card[open] .person-messages");'));
  await js('document.querySelector("#user-card .person-messages").open = true;');
  await until('what the person wrote', async () => js('return document.querySelectorAll("#user-card .found-text").length === 2;'));
  writeFileSync(join(results, 'webkit-person-messages.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  await js('document.getElementById("user-card").close();');
  // The owner wrote this one: the card of somebody with an account changes their points.
  const owner = db.prepare('SELECT id, points FROM people ORDER BY created_at LIMIT 1').get();
  db.prepare("INSERT INTO messages (id, platform, author_id, author_name, text, sent_at) VALUES ('search-points', 'syrnykcast', ?, 'Власник', 'про бали', 1700000003000)").run(owner.id);
  await search('про бали');
  await until('the message of the owner', async () => JSON.stringify(await found()) === JSON.stringify(['про бали']));
  await js('document.querySelector("#chat-search-results .link-button").click();');
  await until('the points in the card', async () => js('return !!document.querySelector("#user-card[open] .user-points");'));
  const points = () => js('return Number(document.querySelector("#user-card .user-points h3 b").textContent.replace(/\\D/g, ""));');
  const changePoints = (button, amount) => js(`document.querySelector('#user-card .points-amount').value = '${amount}'; document.querySelector('#user-card .${button}-points').click();`);
  await changePoints('give', 1500);
  await until('the points given', async () => (await points()) === owner.points + 1500);
  await changePoints('take', 500);
  await until('the points taken', async () => (await points()) === owner.points + 1000);
  await js('document.querySelector("#user-card .user-points").scrollIntoView({ block: "center" });');
  writeFileSync(join(results, 'webkit-person-points.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  await js('document.getElementById("user-card").close();');
  db.prepare('UPDATE people SET points = ? WHERE id = ?').run(owner.points, owner.id);
  await search('балачка');
  await until('the first part of a long list', async () => (await found()).length === 30);
  await js('document.querySelector("#chat-search-results .stack-tight > button").click();');
  await until('the rest of a long list', async () => (await found()).length === 40);
  await js('document.getElementById("chat-search").scrollIntoView({ block: "start" });');
  writeFileSync(join(results, 'webkit-studio-search.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  await js('document.querySelector("#chat-search-results .list-row button.danger").click();');
  await until('the deleted message to go', async () => (await found()).length === 39);
  check(db.prepare("SELECT COUNT(*) AS gone FROM messages WHERE platform = 'twitch' AND author_id = '902' AND deleted_at IS NOT NULL").get().gone === 1, 'the found message is not deleted');
  db.exec("DELETE FROM messages WHERE id LIKE 'search-%'");
  db.close();
  await visit(session, '/', 'button.account-button', 'after-search');
  check(!errors.length, `chat search: ${errors.join('; ')}`);
}

/** A backup that failed is said on the home page of the panel, with the way to the copies. */
async function failedBackup(session) {
  const { DatabaseSync } = await import('node:sqlite');
  const js = (script, ...args) => wd('POST', `/session/${session}/execute/sync`, { script, args });
  const db = new DatabaseSync(join(dataDir, 'data', 'syrnykcast.db'));
  const before = db.prepare("SELECT value FROM settings WHERE key = 'backups_last'").get();
  const save = db.prepare("INSERT OR REPLACE INTO settings (key, value) VALUES ('backups_last', ?)");
  save.run(JSON.stringify({ at: Date.now(), error: 'База даних пошкоджена, тож нову копію не зроблено.' }));
  const warning = 'a.button.primary[href="#backups"]';
  const errors = await visit(session, '/admin#home', warning, 'backup-failed');
  const text = await js('return document.querySelector(arguments[0]).closest(".card").textContent;', warning);
  check(text.includes('База даних пошкоджена'), `the failed backup on the home page: ${text}`);
  writeFileSync(join(results, 'webkit-backup-failed.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  save.run(before?.value ?? JSON.stringify({ at: Date.now(), error: '' }));
  db.close();
  await visit(session, '/admin#home', '.stat-tiles', 'backup-made');
  check(!await js('return !!document.querySelector(arguments[0]);', warning), 'the warning stayed after a good copy');
  check(!errors.length, `failed backup: ${errors.join('; ')}`);
}

/**
 * The roles in «Люди й ролі»: the owner makes one with a few rights, and the person who has it
 * sees only the sections it opens, each of them without a refused request.
 */
async function helperPanel(session) {
  const js = (script, ...args) => wd('POST', `/session/${session}/execute/sync`, { script, args });
  const problems = await visit(session, '/admin#people', '.card', 'admin-roles');
  await until('the roles card', async () => js('return [...document.querySelectorAll(".card h2")].some((node) => node.textContent === "Нова роль");'));
  await js(`const card = [...document.querySelectorAll('.card')].find((node) => node.querySelector('h2')?.textContent === 'Нова роль');
    card.querySelector('input:not([type=checkbox])').value = 'Помічниця';
    for (const label of card.querySelectorAll('label.check')) if (!/повільного|фільтра слів$/.test(label.textContent)) label.querySelector('input').checked = true;
    card.querySelector('button.primary').click();`);
  await until('the new role in the list', async () => js('return [...document.querySelectorAll(".card strong")].some((node) => node.textContent === "Помічниця");'));
  writeFileSync(join(results, 'webkit-admin-roles.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  // This machine reaches no sign-in service, so the person and their session are written directly.
  const { DatabaseSync } = await import('node:sqlite');
  const { createHash } = await import('node:crypto');
  const db = new DatabaseSync(join(dataDir, 'data', 'syrnykcast.db'));
  const now = Date.now();
  const token = 'helper-session-for-the-smoke-test';
  db.prepare('INSERT INTO people (id, display_name, name_key, created_at) VALUES (?, ?, ?, ?)').run('smoke-helper', 'Олена', 'олена-помічниця', now);
  db.prepare("INSERT INTO person_roles (person_id, role_id) SELECT ?, id FROM roles WHERE title = 'Помічниця'").run('smoke-helper');
  db.prepare('INSERT INTO sessions (token_hash, person_id, created_at, expires_at) VALUES (?, ?, ?, ?)').run(createHash('sha256').update(token).digest('hex'), 'smoke-helper', now, now + 3_600_000);
  db.close();
  const cookies = await wd('GET', `/session/${session}/cookie`);
  const own = cookies.find((cookie) => cookie.httpOnly && !cookie.name.includes('browser'));
  await wd('DELETE', `/session/${session}/cookie/${own.name}`);
  await wd('POST', `/session/${session}/cookie`, { cookie: { ...own, value: token } });
  try {
    problems.push(...await visit(session, '/admin', '.card', 'helper-panel'));
    const sections = await js('return [...document.querySelectorAll("#tabs button")].map((button) => button.dataset.panel);');
    const expected = ['achievements', 'alerts', 'auto_replies', 'caught', 'chat_overlay', 'commands', 'emotes', 'friends', 'journal', 'people', 'quotes', 'rewards', 'timers', 'votes', 'words'];
    check(JSON.stringify([...sections].sort()) === JSON.stringify(expected), `the helper's sections: ${sections}`);
    for (const name of sections) {
      problems.push(...(await visit(session, `/admin#${name}`, '.card', `helper-${name}`)).map((error) => `${name}: ${error}`));
      await new Promise((resolve) => setTimeout(resolve, 400));
      const red = await js("return [...document.querySelectorAll('.err')].filter((node) => node.textContent.trim() && node.getClientRects().length).map((node) => node.textContent);");
      if (red.length) problems.push(`${name}: ${red.join('; ')}`);
    }
    await visit(session, '/admin#people', '.card', 'helper-people');
    check(await js('return ![...document.querySelectorAll(".card h2")].some((node) => node.textContent === "Нова роль");'), 'a helper is offered to make roles');
  } finally {
    await wd('DELETE', `/session/${session}/cookie/${own.name}`);
    await wd('POST', `/session/${session}/cookie`, { cookie: own });
    // Leaving the page makes the next one start as the owner: a change after «#» alone reloads nothing.
    await visit(session, '/', 'button.account-button', 'owner-again');
  }
  // «Журнал дій» in words, for a group chosen and for all.
  problems.push(...await visit(session, '/admin#journal', '#journal-rows .list-row', 'journal'));
  const lines = () => js('return [...document.querySelectorAll("#journal-rows b")].map((node) => node.textContent);');
  const everything = await lines();
  check(everything.length > 1 && everything.every((text) => /^[А-ЯҐЄІЇа-яґєії]/.test(text)), `the log without words: ${everything}`);
  writeFileSync(join(results, 'webkit-admin-journal.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  await js(`const group = document.querySelector('#panel select'); group.value = 'people'; group.dispatchEvent(new Event('change'));`);
  await until('the log of roles', async () => { const shown = await lines(); return shown.length > 0 && shown.every((text) => /рол|входи|запис|досягнення/.test(text)); });
  // The owner signs the helper out everywhere, as after a stolen account.
  problems.push(...await visit(session, '/admin#people', 'input[type=search]', 'owner-people'));
  await js(`window.confirm = () => true; const field = document.querySelector('#panel input[type=search]');
    field.value = 'Олена'; field.dispatchEvent(new Event('input', { bubbles: true }));`);
  await until('the helper among the people', async () => js('return document.querySelectorAll(".end-sign-ins").length === 1;'));
  await js('document.querySelector(".end-sign-ins").click();');
  const open = new DatabaseSync(join(dataDir, 'data', 'syrnykcast.db'));
  await until('the end of the helper\'s sign-ins', async () => open.prepare("SELECT COUNT(*) AS left FROM sessions WHERE person_id = 'smoke-helper'").get().left === 0);
  open.close();
  writeFileSync(join(results, 'webkit-admin-person.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  check(!problems.length, `the helper's panel:\n${problems.join('\n')}`);
}

/**
 * Links to one recording and one clip: the recording's cover is in the list, and the page opens
 * what the link names. The files are made here, because a real recording takes a broadcast.
 */
async function sharedLinks(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  const video = (path) => spawnSync('ffmpeg', ['-nostdin', '-loglevel', 'error', '-y', '-f', 'lavfi', '-i', 'testsrc2=s=640x360:r=10:d=4', '-c:v', 'libx264', '-pix_fmt', 'yuv420p', path]).status === 0;
  const data = join(dataDir, 'data');
  mkdirSync(join(data, 'recordings', '1700000000000'), { recursive: true });
  if (!video(join(data, 'recordings', '1700000000000', 'part-00000.mp4'))) { console.log('webkit smoke: no FFmpeg, the links to recordings are skipped'); return; }
  writeFileSync(join(data, 'recordings', '1700000000000', 'parts.csv'), 'part-00000.mp4,0,4\n');
  const { DatabaseSync } = await import('node:sqlite');
  const db = new DatabaseSync(join(data, 'syrnykcast.db'));
  db.exec("INSERT INTO recordings (id, file, title, started_at, duration_ms, bytes, keep) VALUES (900, '1700000000000', 'Перший бос', 1700000000000, 4000, 10, 1)");
  db.exec("INSERT INTO messages (id, platform, author_id, author_name, text, sent_at) VALUES ('rc-1', 'syrnykcast', 'taras', 'Тарас', 'початок', 1700000001000), ('rc-2', 'syrnykcast', 'taras', 'Тарас', 'кінець', 1700000003500)");
  db.exec("INSERT INTO kept_clips (id, person_id, title, duration_ms, bytes, created_at) SELECT id + 900, (SELECT id FROM people LIMIT 1), title, 4000, 10, 1700000000000 FROM (SELECT 1 AS id, 'Стрибок' AS title UNION SELECT 2, 'Падіння')");
  db.exec("INSERT OR REPLACE INTO settings (key, value) VALUES ('recording_marks', '[{\"at\":1699999999000,\"game\":true,\"name\":\"Hitman\"},{\"at\":1700000001000,\"name\":\"перша перемога\"},{\"at\":1700000002500,\"name\":\"\"}]')");
  db.close();
  const shown = await inPage(session, `(async () => {
    const { settings } = await (await fetch('/api/v1/admin/recordings')).json();
    return (await fetch('/api/v1/admin/recordings', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ ...settings, show_chat: true, min_free_gb: 1 }) })).status;
  })().then(arguments[0]);`, []);
  check(shown === 200, `the chat beside recordings: ${shown}`);
  let errors = await visit(session, '/recordings?id=900&t=2', '.recording-item', 'recording-link');
  await until('the cover', async () => js('const cover = document.querySelector(".recording-cover"); return !!cover && cover.complete && cover.naturalWidth === 640;'));
  const seen = await js('return { title: document.getElementById("watch-title").textContent, open: !document.getElementById("watch").hidden, buttons: [...document.querySelectorAll(".recording-controls button")].map((button) => button.textContent) };');
  check(seen.open && seen.title === 'Перший бос' && seen.buttons.some((text) => /Поділитися|Share/.test(text)), `the recording's link: ${JSON.stringify(seen)}`);
  // M turns the sound off and on, whatever the layout; the chat beside keeps its keys.
  const sound = async (where) => js(`const place = ${where}; place.dispatchEvent(new KeyboardEvent('keydown', { code: 'KeyM', key: 'ь', bubbles: true, cancelable: true })); return document.getElementById('video').muted;`);
  const muted = [await sound('document.body'), await sound('document.getElementById("chat-list")'), await sound('document.getElementById("play")')];
  check(JSON.stringify(muted) === '[true,false,true]', `the keys of the player: ${JSON.stringify(muted)}`);
  // This WebKitGTK plays no H.264, so the module itself is asked for two moments of the recording.
  const lines = await inPage(session, `(async () => {
    const { RecordingChat } = await import('/assets/recording-chat.js');
    const list = document.getElementById('chat-list');
    const chat = new RecordingChat(list);
    await chat.open(900);
    const words = async (time) => { chat.show(time); await new Promise((next) => setTimeout(next, 600)); chat.show(time); return [...list.children].map((node) => node.textContent); };
    return [document.getElementById('chat').hidden, await words(2), await words(3.9), await words(1.5), await words(0.5)];
  })().then(arguments[0]);`, []);
  check(JSON.stringify(lines) === JSON.stringify([false, ['Тарас: початок'], ['Тарас: початок', 'Тарас: кінець'], ['Тарас: початок'], []]), `the chat beside the recording: ${JSON.stringify(lines)}`);
  // The chapters: a press goes to the moment, the one on the screen is marked.
  const chapters = await until('the chapters', async () => js('const nodes = [...document.querySelectorAll("#chapters li button")].map((node) => [...node.children].map((child) => child.textContent).join(" ")); return nodes.length ? nodes : null;'));
  check(/^0:00 Hitman\|0:01 перша перемога\|0:02 (Позначений момент|Marked moment)$/.test(chapters.join('|')), `the chapters: ${JSON.stringify(chapters)}`);
  const marked = await inPage(session, `(async () => {
    const { showChapters } = await import('/assets/recording-chapters.js');
    const box = document.createElement('nav');
    let asked = 0;
    const mark = showChapters(box, [{ at: 0, game: true, name: 'a' }, { at: 60, game: false, name: '' }], (to) => { asked = to; });
    const current = (time) => { mark(time); return [...box.querySelectorAll('li button')].findIndex((button) => button.hasAttribute('aria-current')); };
    const seen = [current(10), current(61), current(5)];
    box.querySelectorAll('li button')[1].click();
    return [...seen, asked];
  })().then(arguments[0]);`, []);
  check(JSON.stringify(marked) === '[0,1,0,60]', `the chapter on the screen: ${JSON.stringify(marked)}`);
  writeFileSync(join(results, 'webkit-recording-link.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  errors = errors.concat(await visit(session, '/clips?id=901', '.clip-tile', 'clip-link'));
  const tiles = await until('both clips', async () => js('const names = [...document.querySelectorAll(".clip-tile h2")].map((node) => node.textContent); return names.length === 2 ? names : null;'));
  check(tiles[0] === 'Стрибок' && tiles[1] === 'Падіння', `the clip of the link stands first: ${tiles}`);
  writeFileSync(join(results, 'webkit-clip-link.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  // The owner takes the recording away as one file: made on a press, offered under the title and the day.
  errors = errors.concat(await visit(session, '/admin#stream', '#recordings .recording-admin-list', 'recording-whole'));
  const line = `const line = [...document.querySelectorAll('#recordings .recording-admin-list li')].find((node) => node.textContent.includes('Перший бос'));`;
  await js(`${line} line.scrollIntoView(); [...line.querySelectorAll('button')].find((button) => /^(Одним файлом|As one file)$/.test(button.textContent)).click();`);
  const offered = await until('the recording as one file', () => js(`${line} const link = line.querySelector('a[download]'); return link && [link.download, link.getAttribute('href'), link.textContent];`))
    .catch(async (error) => { throw new Error(`${error.message}: ${await js(`${line} return line.textContent;`)}`); });
  check(offered[0] === 'Перший бос 2023-11-14.mp4' && offered[1] === '/api/v1/admin/recordings/900/whole/file', `the one file: ${JSON.stringify(offered)}`);
  await new Promise((resolve) => setTimeout(resolve, 400));
  writeFileSync(join(results, 'webkit-recording-whole.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  if (errors.length) throw new Error(`links: ${errors.join('; ')}`);
}

/**
 * The panel in two windows and under quick fingers: a command saved in another window stays when
 * this one saves its list, a double click adds one reward, and a slow section does not come up over
 * the one opened after it.
 */
async function panelTwice(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  let errors = await visit(session, '/admin#commands', '.command-card', 'admin-commands-twice');
  const list = async () => (await inPage(session, 'fetch("/api/v1/admin/commands").then((r) => r.json()).then((body) => arguments[0](body.commands));', []));
  const before = await list();
  const other = [...before, { ...before[0], name: 'деінде', aliases: [], response: 'Додано в іншому вікні.' }];
  const saved = await inPage(session, 'fetch("/api/v1/admin/commands", { method: "PUT", headers: { "Content-Type": "application/json" }, body: arguments[0] }).then((r) => arguments[1](r.status));', [JSON.stringify(other)]);
  check(saved === 200, `a command from another window: ${saved}`);
  await js('document.querySelector(".sticky-save .primary").click();');
  await until('the commands of both windows', async () => js('return [...document.querySelectorAll(".command-card input")].some((node) => node.value === "деінде");'));
  check((await list()).length === before.length + 1, 'the command from another window is lost');
  errors = errors.concat(await visit(session, '/admin#rewards', '.card', 'admin-rewards-twice'));
  await until('the reward form', async () => js('return [...document.querySelectorAll(".card h2")].some((node) => node.textContent === "Нова нагорода");'));
  await js(`const card = [...document.querySelectorAll('.card')].find((node) => node.querySelector('h2')?.textContent === 'Нова нагорода');
    const title = card.querySelector('input'); title.value = 'Подвійний клік'; title.dispatchEvent(new Event('input', { bubbles: true }));
    const add = card.querySelector('button.primary'); add.click(); add.click();`);
  await until('the new reward', async () => js('return document.getElementById("panel").textContent.includes("Подвійний клік — 100");'));
  const rewards = await inPage(session, 'fetch("/api/v1/admin/rewards").then((r) => r.json()).then((body) => arguments[0](body.filter((reward) => reward.title === "Подвійний клік").length));', []);
  check(rewards === 1, `a double click added ${rewards} rewards`);
  await js(`const real = window.fetch; window.fetch = (url, options) => (String(url).endsWith('/admin/rules') ? new Promise((next) => setTimeout(next, 900)).then(() => real(url, options)) : real(url, options));
    for (const name of ['words', 'quotes']) document.querySelector('#tabs button[data-panel="' + name + '"]').click();`);
  await new Promise((resolve) => setTimeout(resolve, 1800));
  const shown = await js('return [document.getElementById("panel-title")?.textContent, document.getElementById("panel").textContent.includes("Додати правило")];');
  check(shown[0] === 'Цитати' && !shown[1], `the section opened last: ${JSON.stringify(shown)}`);
  // The Studio: games found for words already erased do not come up.
  errors = errors.concat(await visit(session, '/studio', '.studio-main', 'studio-late-answers'));
  await js(`const real = window.fetch; const answer = (body, status = 200) => new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } });
    window.fetch = (url, options) => (String(url).includes('/games/search?q=hit') ? new Promise((next) => setTimeout(next, 700)).then(() => answer({ available: true, results: [{ id: 'x', title: 'Hitman', status: '', tone: '' }] }))
      : real(url, options));
    const field = document.getElementById('game'); field.focus();
    const type = (text) => { field.value = text; field.dispatchEvent(new Event('input', { bubbles: true })); };
    type('hitman'); setTimeout(() => type(''), 600);`);
  await new Promise((resolve) => setTimeout(resolve, 1900));
  check(await js('return document.getElementById("game-results").hidden;'), 'games found for erased words came up');
  await js(`const field = document.getElementById('game'); field.value = 'hitman'; field.dispatchEvent(new Event('input', { bubbles: true }));`);
  await until('the games found', async () => js('return document.querySelector("#game-results button")?.textContent === "Hitman";'));
  if (errors.length) throw new Error(`the panel in two windows: ${errors.join('; ')}`);
}

/** «Стан сервера»: the numbers of this very computer, a chart for each of them, and the log. */
async function serverHealth(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  const errors = await visit(session, '/admin#health', '.card', 'admin-health');
  // The first look comes ten seconds after the start, the second one makes a line.
  await until('the numbers and the lines', async () => js('const values = [...document.querySelectorAll(".stat-tile-value")].map((node) => node.textContent); return values.length === 4 && /^\\d+ %$/.test(values[0]) && /^\\d+ %$/.test(values[1]) && document.querySelectorAll(".health-line").length >= 3;'), 40000);
  const seen = await js(`const plot = document.querySelector('.health-plot'); const box = plot.getBoundingClientRect();
    plot.dispatchEvent(new PointerEvent('pointermove', { clientX: box.right - 2, clientY: box.top + 5, bubbles: true }));
    const moment = document.querySelector('.health-note').textContent;
    plot.dispatchEvent(new PointerEvent('pointerleave'));
    return { moment, rest: document.querySelector('.health-note').textContent, log: [...document.querySelectorAll('.card h2')].map((node) => node.textContent) };`);
  check(/^О \d\d:\d\d: \d+ %$/.test(seen.moment) && /^Найбільше за годину: \d+ %/.test(seen.rest) && seen.log.includes('Останні збої'), `the server's health: ${JSON.stringify(seen)}`);
  // A whole hour with a broadcast, a restart in the middle and a computer that does not cope: the
  // panel reads the numbers again within ten seconds.
  await js(`const real = window.fetch; const now = Date.now();
    const looks = Array.from({ length: 360 }, (_, i) => ({ at: now - (359 - i) * 10000, cpu: i > 330 ? 97 : 30 + 20 * Math.sin(i / 9), memory: 6e9 + i * 5e6, received: 8e5, sent: i > 120 ? 2.4e6 + 3e5 * Math.sin(i / 5) : 2e4, late_ms: 0 })).filter((_, i) => i < 60 || i > 90);
    window.fetch = (url, options) => (String(url).endsWith('/admin/health') ? Promise.resolve(new Response(JSON.stringify({ looks, every_s: 10, cores: 8, memory_total: 16e9, own_memory: 2.1e8, started_at: now - 2.7e6, viewers: 41, chats: 38, troubles: ['processor'],
      journal: [{ at: now - 60000, error: true, text: 'a clip could not be kept error=No space left on device', times: 1 }, { at: now - 900000, error: false, text: 'the relay did not answer relay=wss://relay.example.ua', times: 12 }] }), { headers: { 'Content-Type': 'application/json' } })) : real(url, options));`);
  await until('the trouble in words', async () => js('return /Процесор зайнятий повністю/.test(document.getElementById("panel").textContent) && document.querySelectorAll(".health-line").length === 6 && document.querySelectorAll(".health-log li").length === 2;'));
  const contrast = await js(LOW_CONTRAST);
  check(contrast.length === 0, `text hard to read in the server's health: ${contrast.join('; ')}`);
  writeFileSync(join(results, 'webkit-admin-health.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  if (errors.length) throw new Error(`the server's health: ${errors.join('; ')}`);
}

/**
 * The player on other sites (/embed): the owner names a site in the panel, the page of the player
 * opens, and a frame on a site that was not named stays empty.
 */
async function playerElsewhere(session) {
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  const embed = async () => (await fetch(`${base}/embed`)).status;
  check(await embed() === 404, 'the player page before the owner named a site');
  let errors = await visit(session, '/admin#site', '.card', 'admin-embed');
  const card = `[...document.querySelectorAll('.card')].find((node) => node.querySelector('h2')?.textContent === 'Програвач на інших сайтах')`;
  const save = (sites) => js(`const card = ${card}; card.querySelector('textarea').value = ${JSON.stringify(sites)}; card.querySelector('button.primary').click();`);
  await until('the player card', async () => js(`return !!${card};`));
  await save('example.ua');
  await until('a wrong address refused', async () => js('return /Не схоже на адресу сайту: example.ua/.test(document.getElementById("failed").textContent);'));
  // Something saved elsewhere since this page opened stays: an old tab does not put old settings back.
  const titled = await inPage(session, `(async () => {
    const { settings } = await (await fetch('/api/v1/admin/overview')).json();
    settings.tagline = 'Змінено деінде';
    settings.next_stream_at_ms = Date.now() + 86400000;
    return (await fetch('/api/v1/admin/settings', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(settings) })).status;
  })().then(arguments[0]);`, []);
  check(titled === 200, `the settings changed elsewhere: ${titled}`);
  await save('https://blog.example.ua/post');
  await until('the code to paste', async () => js(`const card = ${card}; const box = card.querySelector('input[readonly]'); return card.querySelector('textarea').value === 'https://blog.example.ua' && box.checkVisibility() && box.value.includes('/embed"');`));
  await js(`${card}.scrollIntoView();`);
  writeFileSync(join(results, 'webkit-embed-card.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  const kept = await inPage(session, 'fetch("/api/v1/admin/overview").then((r) => r.json()).then((body) => arguments[0](body.settings.tagline));', []);
  check(kept === 'Змінено деінде', `an old tab put the old settings back: ${kept}`);
  errors = errors.concat(await visit(session, '/embed', '#site', 'embed'));
  await until('the player saying the channel is offline', async () => js('const text = document.getElementById("player-message"); return !text.hidden && text.textContent.length > 10 && document.getElementById("site").textContent.length > 5;'));
  // The announced stream has a link to the viewer's calendar.
  errors = errors.concat(await visit(session, '/', '#next-stream a', 'next-stream'));
  check((await (await fetch(`${base}/schedule.ics`)).text()).includes('BEGIN:VEVENT'), 'the announced stream in the calendar');
  // A page of another site: localhost and 127.0.0.1 are different sites for the browser.
  const other = createServer((request, response) => { response.setHeader('Content-Type', 'text/html'); response.end(`<iframe id="player" src="${base}/embed" width="640" height="360"></iframe>`); });
  await new Promise((resolve) => other.listen(port + 118, 'localhost', resolve));
  const inFrame = async () => {
    await wd('POST', `/session/${session}/url`, { url: `http://localhost:${port + 118}/` });
    await new Promise((resolve) => setTimeout(resolve, 1200));
    await wd('POST', `/session/${session}/frame`, { id: 0 });
    const shown = await js('return !!document.getElementById("player-message");').catch(() => false);
    await wd('POST', `/session/${session}/frame`, { id: null });
    return shown;
  };
  const strange = await inFrame();
  await visit(session, '/admin#site', '.card', 'admin-embed');
  await until('the player card', async () => js(`return !!${card};`));
  await save('*');
  await until('every site allowed', async () => (await fetch(`${base}/embed`)).headers.get('content-security-policy').endsWith("'self' *"));
  const allowed = await inFrame();
  writeFileSync(join(results, 'webkit-embed-frame.png'), Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
  other.close();
  check(!strange && allowed, `the frame on a strange site: ${strange}, on an allowed one: ${allowed}`);
  await visit(session, '/admin#site', '.card', 'admin-embed');
  await until('the player card', async () => js(`return !!${card};`));
  await save('');
  await until('the player page off again', async () => await embed() === 404);
  if (errors.length) throw new Error(`the player on other sites: ${errors.join('; ')}`);
}

async function main() {
  startProcess(children, process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast'), ['serve', '--config', configPath], { env: { ...process.env, RUST_LOG: 'warn' } });
  await until('the server', async () => (await fetch(`${base}/healthz`)).ok);
  await createOwner();
  startProcess(children, 'WebKitWebDriver', [`--port=${driverPort}`], { env: process.env });
  await until('the driver', async () => (await fetch(`${driver}/status`).catch(() => null))?.ok);
  const created = await wd('POST', '/session', { capabilities: { alwaysMatch: { 'webkitgtk:browserOptions': { binary: miniBrowser, args: ['--automation'] } } } });
  const session = created.sessionId;
  const problems = [];
  try {
    await wd('POST', `/session/${session}/window/rect`, { width: 1280, height: 900 }).catch(() => {});
    const pages = [
      ['/', 'main', 'viewer'],
      ['/clips', '#note', 'clips'],
      ['/goals-overlay', '#goals[data-ready="true"]', 'goals-overlay'],
      ['/votes-overlay', '#votes[data-ready="true"]', 'votes-overlay'],
      ['/privacy', 'article[lang="uk"]', 'privacy'],
    ];
    for (const [path, selector, label] of pages) {
      const errors = await visit(session, path, selector, label);
      if (errors.length) problems.push(`${label}: ${errors.join('; ')}`);
    }
    // Signed in as the owner through the page itself, so the browser keeps its own session cookie.
    const signedIn = await wd('POST', `/session/${session}/execute/async`, {
      script: 'fetch("/api/v1/login", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ password: arguments[0] }) }).then((r) => arguments[1](r.status));',
      args: [password],
    });
    check(signedIn === 200, `the owner's sign-in in WebKit: ${signedIn}`);
    const errors = await visit(session, '/', 'button.account-button', 'signed-in');
    if (errors.length) problems.push(`signed-in: ${errors.join('; ')}`);
    // `SMOKE_ONLY=helperPanel,tomatoes` runs only the named checks, for work on one of them.
    const only = process.env.SMOKE_ONLY?.split(',');
    for (const part of [frequentEmoji, accountWindow, favouriteEmoji, channelGoals, lookFromAccount, panelMarks, panelPicture, foldedPoll, tomatoes, phoneWindows, donationSources, stickerBan, chatReadAloud, economyMode, latestCard, cardOrder, liveStream, rtmpDoor, newStreamKey, helperPanel, chatSearch, failedBackup, sharedLinks, playerElsewhere, panelTwice, serverHealth, namedButtons]) {
      if (!only || only.includes(part.name)) await part(session);
    }
    for (const [path, selector, label] of [['/admin#monobank', '.card', 'admin-monobank'], ['/admin#fluxer', '.card', 'admin-fluxer'], ['/admin#privatbank', '.card', 'admin-privatbank'], ['/admin#stream', '#recordings select', 'admin-recordings'], ['/admin#subscriptions', '.card', 'admin-subscriptions'], ['/admin#stats', '.card', 'admin-stats']]) {
      const seen = await visit(session, path, selector, label);
      if (seen.length) problems.push(`${label}: ${seen.join('; ')}`);
    }
  } finally {
    await wd('DELETE', `/session/${session}`).catch(() => {});
  }
  check(problems.length === 0, `script errors in WebKit:\n${problems.join('\n')}`);
  console.log('Сторінки сайту у WebKitGTK під X11: усе гаразд.');
}

try {
  await main();
} catch (error) {
  // A network failure names its cause and where it happened, so a flaky run can be read later.
  const cause = error.cause ? ` (${error.cause.code || error.cause.message})` : '';
  const where = error.message === 'fetch failed' ? `\n${(error.stack || '').split('\n').slice(1, 4).join('\n')}` : '';
  console.error(`webkit smoke: ${error.message}${cause}${where}`);
  process.exitCode = 1;
} finally {
  for (const child of children) child.kill('SIGKILL');
  rmSync(dataDir, { recursive: true, force: true });
}
