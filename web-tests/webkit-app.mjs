// The desktop app's own window (apps/syrnykcast-app/ui) in WebKitGTK, the engine Tauri uses on
// Linux, with the Rust side replaced by `app-tauri-mock.js`. It checks hiding in Discover
// (В-320): a game, a topic and a channel disappear from the list, Undo and «Show» bring them back,
// and every control has a name and readable text on a phone and on a computer, in Ukrainian and in
// English. Screenshots go to test-results/webkit-app-<language>-<size>.png.
// Needs no server build; with a display: xvfb-run -a node webkit-app.mjs
import { createServer } from 'node:http';
import { readFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs';
import { join, extname, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';
import { check, until, startProcess, UNNAMED, LOW_CONTRAST } from './support.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const ui = join(root, 'apps', 'syrnykcast-app', 'ui');
const results = join(root, 'web-tests', 'test-results');
const miniBrowser = process.env.MINIBROWSER || '/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser';
const port = Number(process.env.PORT || 18790);
const driverPort = port + 1;
const driver = `http://127.0.0.1:${driverPort}`;
const SIZES = { phone: [390, 844], computer: [1280, 900] };
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.png': 'image/png', '.woff2': 'font/woff2', '.txt': 'text/plain' };
mkdirSync(results, { recursive: true });

// The window's own files, with the stand-in loaded before the app's script.
const server = createServer((request, response) => {
  const path = new URL(request.url, 'http://localhost').pathname;
  if (path === '/tauri-mock.js') {
    response.writeHead(200, { 'Content-Type': TYPES['.js'] }).end(readFileSync(join(root, 'web-tests', 'app-tauri-mock.js')));
    return;
  }
  const file = normalize(join(ui, path === '/' ? 'index.html' : path));
  if (!file.startsWith(ui) || !existsSync(file)) { response.writeHead(404).end(); return; }
  let body = readFileSync(file);
  if (file.endsWith('index.html')) body = String(body).replace('<link rel="stylesheet"', '<script src="tauri-mock.js"></script>\n<link rel="stylesheet"');
  response.writeHead(200, { 'Content-Type': TYPES[extname(file)] || 'application/octet-stream' }).end(body);
});
await new Promise((resolve) => server.listen(port, '127.0.0.1', resolve));

async function wd(method, path, body) {
  const response = await fetch(`${driver}${path}`, { method, headers: { 'Content-Type': 'application/json' }, body: body === undefined ? undefined : JSON.stringify(body) });
  const answer = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(`${method} ${path}: ${answer.value?.message || response.status}`);
  return answer.value;
}

const children = [];
const problems = [];
try {
  startProcess(children, 'WebKitWebDriver', [`--port=${driverPort}`]);
  await until('the driver', async () => (await fetch(`${driver}/status`).catch(() => null))?.ok);
  const { sessionId } = await wd('POST', '/session', { capabilities: { alwaysMatch: { 'webkitgtk:browserOptions': { binary: miniBrowser, args: ['--automation'] } } } });
  const run = (script, args = []) => wd('POST', `/session/${sessionId}/execute/sync`, { script, args });
  /** Clicks the first visible element under `selector` whose text starts with `text`. */
  const press = (selector, text) => run(`const node = [...document.querySelectorAll(arguments[0])].find((item) => item.textContent.trim().startsWith(arguments[1]) && item.getClientRects().length);
    if (!node) return false; node.click(); return true;`, [selector, text]);
  const names = () => run('return [...document.querySelectorAll("#discover-cards .card-title")].map((node) => node.textContent);');
  try {
    for (const [language, words] of Object.entries({ uk: { game: 'Гру Factorio', hidden: 'Приховано', undo: 'Повернути', show: 'Показати', channel: 'Канал Марія' }, en: { game: 'Game Factorio', hidden: 'Hidden', undo: 'Undo', show: 'Show', channel: 'Channel Марія' } })) {
      for (const [size, [width, height]] of Object.entries(SIZES)) {
        const label = `${language} ${size}`;
        await wd('POST', `/session/${sessionId}/window/rect`, { width, height });
        // The stand-in answers the system's language from the address.
        await wd('POST', `/session/${sessionId}/url`, { url: `http://127.0.0.1:${port}/?lang=${language}&size=${size}` });
        await until(`${label}: the window`, async () => run('return document.documentElement.lang && !!document.getElementById("tab-discover").textContent;'));
        check(await run('return document.documentElement.lang;') === language, `${label}: the window is not in ${language}`);
        await run('document.getElementById("tab-discover").click();');
        await until(`${label}: three streamers`, async () => (await names()).length === 3);

        // A game: Taras plays Factorio.
        check(await run('const menu = document.querySelectorAll("#discover-cards .hide-menu")[1]; menu.querySelector("summary").click(); return menu.open;'), `${label}: the Hide menu does not open`);
        writeFileSync(join(results, `webkit-app-${language}-${size}-menu.png`), Buffer.from(await wd('GET', `/session/${sessionId}/screenshot`), 'base64'));
        check(await press('.hide-menu[open] button', words.game), `${label}: no «${words.game}» in the menu`);
        await until(`${label}: Factorio hidden`, async () => (await names()).length === 2);
        check(await run('return document.getElementById("toast").textContent;').then((text) => text.includes(words.hidden)), `${label}: no toast after hiding`);
        check(await press('#toast button', words.undo), `${label}: no Undo`);
        await until(`${label}: Factorio back after Undo`, async () => (await names()).length === 3);

        // A topic shared by two streamers hides both; «Show» in the hidden list brings them back.
        await run('document.querySelectorAll("#discover-cards .hide-menu")[0].querySelector("summary").click();');
        check(await press('.hide-menu[open] button', '#затишне'), `${label}: no topic in the menu`);
        await until(`${label}: both cosy streamers hidden`, async () => JSON.stringify(await names()) === JSON.stringify(['Заводи без кінця']));
        // A channel too: Maria is already hidden by the topic, so hide Taras's channel.
        await run('document.querySelector("#discover-cards .hide-menu summary").click();');
        check(await press('.hide-menu[open] button', words.channel.replace('Марія', 'Тарас')), `${label}: no channel in the menu`);
        await until(`${label}: nobody left`, async () => run('return document.querySelectorAll("#discover-cards .card").length === 0 && !!document.querySelector("#discover-cards .empty");'));
        check(await run('return document.querySelector("#discover-cards .empty").textContent;').then((text) => /приховано|hidden/i.test(text)), `${label}: an empty list does not say that everyone is hidden`);
        check(await run('const list = document.querySelector(".hidden-list"); list.open = true; return list.querySelector("summary").textContent;').then((text) => text.includes('(2)')), `${label}: the hidden list does not count 2`);
        problems.push(...(await run(`return (() => { ${UNNAMED} })();`)).map((item) => `${label}, unnamed: ${item}`));
        problems.push(...(await run(`return (() => { ${LOW_CONTRAST} })();`)).map((item) => `${label}, contrast: ${item}`));
        const wide = await run('return document.documentElement.scrollWidth - innerWidth;');
        check(wide <= 0, `${label}: the window scrolls sideways by ${wide}px`);
        const shot = await wd('GET', `/session/${sessionId}/screenshot`);
        writeFileSync(join(results, `webkit-app-${language}-${size}.png`), Buffer.from(shot, 'base64'));
        while (await press('.hidden-list li button', words.show)) await new Promise((resolve) => setTimeout(resolve, 150));
        await until(`${label}: everyone back`, async () => (await names()).length === 3);
        check(!await run('return !!document.querySelector(".hidden-list");'), `${label}: an empty hidden list is still shown`);
        const errors = await run('return document.getElementById("error").hidden ? "" : document.getElementById("error").textContent;');
        check(!errors, `${label}: the window shows an error: ${errors}`);
      }
    }
  } finally {
    await wd('DELETE', `/session/${sessionId}`).catch(() => {});
  }
} finally {
  for (const child of children) child.kill();
  server.close();
}
check(!problems.length, `problems:\n${problems.join('\n')}`);
console.log('Вікно застосунку у WebKitGTK обома мовами на телефоні й комп\'ютері: «Приховати» в «Огляді» працює, усе гаразд.');
