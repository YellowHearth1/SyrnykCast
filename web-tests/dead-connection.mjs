// Connections that die without a word, as when a router reconnects or a phone slept: nothing comes any
// more and nobody says so. Between the browser and the server stands a door made here, which can stop
// passing what goes through the connections it already has. The chat must notice and come back, and a
// message written meanwhile must not vanish; a page for OBS must show again what happens in the chat.
// Everything on its way from the server takes a while, as over a mobile network, so the connections die
// while the page is still getting its files: a browser keeps six to a site, and all six are held by then.
// One engine per run: `FIREFOX=<path> node dead-connection.mjs` for Firefox, Chromium otherwise.
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { connect, createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, firefox } from 'playwright-core';
import { check, removeFolder, startProcess, until, watchConsole } from './support.mjs';

const engineName = process.env.FIREFOX ? 'firefox' : 'chromium';
const root = fileURLToPath(new URL('..', import.meta.url));
const port = Number(process.env.PORT || (engineName === 'firefox' ? 18890 : 18880));
const serverPort = port + 1;
const base = `http://localhost:${port}`;
const password = 'довгий пароль для перевірки';

const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-dead-'));
const configPath = join(dataDir, 'config.toml');
writeFileSync(configPath, `base_url = "${base}"\nbind = "127.0.0.1:${serverPort}"\ndata_dir = "${join(dataDir, 'data')}"\ntrusted_proxy = false\n[media]\nudp_bind = "127.0.0.1:${port + 109}"\n`);

const children = [];
const problems = [];
const passing = new Set();
let browser = null;

/** How long an answer of the server is on its way. */
const WAY_MS = 150;

/** Six pictures that hang hold every connection a browser keeps to a site. */
let picturesAsked = null;
const sixPictures = new Promise((resolve) => { picturesAsked = resolve; });

const door = createServer((from) => {
  const to = connect(serverPort, '127.0.0.1');
  const way = { from, to, dead: false, picture: false };
  passing.add(way);
  from.on('data', (data) => {
    way.picture = data.includes('?on-its-way');
    if ([...passing].filter((one) => one.picture && !one.dead).length === 6) picturesAsked();
  });
  const pass = (one, other, wayMs = 0) => {
    const go = (data) => { if (!way.dead) other.write(data); };
    one.on('data', (data) => { if (wayMs) setTimeout(go, wayMs, data); else go(data); });
    one.on('error', () => {});
    one.on('close', () => { passing.delete(way); if (!way.dead) setTimeout(() => other.destroy(), wayMs); });
  };
  pass(from, to);
  pass(to, from, WAY_MS);
});
/** Everything open now goes on to look open and passes nothing. */
const killConnections = () => { for (const way of passing) way.dead = true; };

async function createOwner() {
  const code = readFileSync(join(dataDir, 'data', 'setup-code'), 'utf8');
  const headers = { 'Content-Type': 'application/json', Origin: base };
  const setup = await fetch(`${base}/api/v1/setup`, { method: 'POST', headers, body: JSON.stringify({ code, display_name: 'Олена', password }) });
  check(setup.ok, `setup failed: ${setup.status}`);
  const [name, ...value] = setup.headers.get('set-cookie').split(';')[0].split('=');
  return { name, value: value.join('='), url: base };
}

/** Which of the messages of this test the chat shows, in order. */
const said = async (page) => (await page.locator('.messages .msg').allTextContents())
  .flatMap((text) => ['Перше', 'Друге'].filter((word) => text.includes(word)));

try {
  await new Promise((resolve) => door.listen(port, '127.0.0.1', resolve));
  startProcess(children, process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast'), ['serve', '--config', configPath]);
  await until('the server to answer', async () => (await fetch(base).catch(() => null))?.ok);
  const cookie = await createOwner();
  browser = engineName === 'firefox'
    ? await firefox.launch({ executablePath: process.env.FIREFOX })
    : await chromium.launch({ executablePath: process.env.CHROMIUM || '/usr/bin/chromium' });
  const context = await browser.newContext({ locale: 'uk-UA' });
  await context.addCookies([cookie]);
  const page = await context.newPage();
  watchConsole(page, engineName, problems);
  // The page for OBS is asked to believe that more than a minute passed; the chat waits for real.
  const overlay = await context.newPage();
  await overlay.clock.install();
  await overlay.goto(`${base}/chat-overlay`);
  // A page with pictures on their way, as in a chat full of emotes, and with no service worker to end them.
  const plain = await browser.newContext({ locale: 'uk-UA', serviceWorkers: 'block' });
  await plain.addCookies([cookie]);
  const pictures = await plain.newPage();
  watchConsole(pictures, engineName, problems);
  await pictures.goto(base);
  await pictures.locator('[data-connected=true]').first().waitFor();
  await pictures.waitForLoadState('networkidle');
  await page.goto(base);
  await page.locator('[data-connected=true]').first().waitFor();
  const input = page.locator('.composer input').first();
  const write = async (text) => { await input.fill(text); await input.press('Enter'); };
  await write('Перше');
  await until('the first message', async () => (await said(page)).join() === 'Перше');
  await until('the first message in OBS', async () => (await overlay.content()).includes('Перше'));
  await pictures.evaluate(() => {
    const box = document.createElement('div');
    box.style.position = 'fixed';
    for (const name of ['owner', 'owner@2x', 'moderator', 'moderator@2x', 'bot', 'bot@2x']) {
      box.append(Object.assign(document.createElement('img'), { src: `/assets/badges/${name}.png?on-its-way` }));
    }
    document.body.append(box);
  });
  await sixPictures;
  // Answered messages are forgotten: none of them comes back later.
  killConnections();
  await pictures.locator('.composer input').first().fill('Третє');
  await pictures.locator('.composer input').first().press('Enter');
  await write('Друге');
  check((await input.inputValue()) === '', 'the box empties at once');
  await until('the message back in the box', async () => (await input.inputValue()) === 'Друге', 40_000);
  const note = await page.locator('.chat-error').first().textContent();
  check(note.includes('не дійшло'), `the page says what happened: ${note}`);
  await page.locator('[data-connected=true]').first().waitFor();
  check((await said(page)).join() === 'Перше', 'nothing is shown that was not said');
  await until('the message back beside the pictures', async () => (await pictures.locator('.composer input').first().inputValue()) === 'Третє', 20_000);
  await until('the pictures that were on their way', () => pictures.evaluate(() => [...document.querySelectorAll('img[src$=on-its-way]')]
    .filter((picture) => picture.complete && picture.naturalWidth).length === 6));
  await input.press('Enter');
  await until('the second message', async () => (await said(page)).join() === 'Перше,Друге');

  check(!(await overlay.content()).includes('Друге'), 'the page for OBS is still deaf');
  await overlay.clock.fastForward('01:20');
  await until('the page for OBS to come back', async () => (await overlay.content()).includes('Друге'));
  check(problems.length === 0, problems.join('\n'));
  console.log(`З'єднання, що померло мовчки, у ${engineName}: усе гаразд.`);
} catch (error) {
  console.error(`dead connection (${engineName}): ${error.message}`);
  process.exitCode = 1;
} finally {
  await browser?.close();
  for (const child of children) child.kill('SIGKILL');
  for (const { from, to } of passing) { from.destroy(); to.destroy(); }
  door.close();
  await removeFolder(dataDir);
}
