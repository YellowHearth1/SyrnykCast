// A viewer whose network goes away for some seconds and comes back with another address, as when a router
// reconnects or a phone leaves Wi-Fi: every connection made before is dead for good, and nobody says so.
// The picture must come back by itself within seconds. Everything of the viewer goes through doors made
// here, one for the site and one for the video. Then the streamer's program falls silent instead, as when
// its network goes: the page says why the picture stands. At last the server itself is started anew.
// Chromium only: `node lost-network.mjs`.
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { createSocket } from 'node:dgram';
import { connect, createServer } from 'node:net';
import { networkInterfaces, tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';
import { check, publishTestVideo, removeFolder, startProcess, until } from './support.mjs';

/**
 * How long the network is gone, and how soon after it the picture must move, in seconds. In the short
 * break the browser notices nothing, and the server has to follow it to its new address; in the long one
 * the page connects anew.
 */
const BREAKS = [[3, 8], [10, 15]];
/** The chat's connection dies with the network too, and its own silence would show only after a minute. */
const CHAT_BACK_MS = 20_000;
/** How soon the picture moves after the server and OBS are back. A browser alone needs 8 s or more. */
const RESTART_S = 6.5;

const root = fileURLToPath(new URL('..', import.meta.url));
const port = Number(process.env.PORT || 18870);
const [sitePort, videoPort, videoDoorPort] = [port + 1, port + 2, port + 3];
const base = `http://localhost:${port}`;
// Browsers do not pair a network address with a loopback one, so this computer's own is used.
const address = Object.values(networkInterfaces()).flat().find((one) => one.family === 'IPv4' && !one.internal)?.address || '127.0.0.1';

const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-lost-'));
const configPath = join(dataDir, 'config.toml');
writeFileSync(configPath, `base_url = "${base}"\nbind = "127.0.0.1:${sitePort}"\ndata_dir = "${join(dataDir, 'data')}"\ntrusted_proxy = false\n[media]\nudp_bind = "${address}:${videoPort}"\nannounce = "${address}:${videoDoorPort}"\n`);

const children = [];
let browser = null;
let gone = false;
/** Grows with every new address of the viewer. */
let networks = 0;

/** The way to the site. A connection made while the network is gone is tried again, as the system does. */
const ways = new Set();
const siteDoor = createServer((from) => {
  const way = { from, to: null, dead: false };
  ways.add(way);
  from.on('error', () => {});
  from.on('close', () => { ways.delete(way); way.to?.destroy(); });
  from.pause();
  const open = (wait) => {
    if (from.destroyed) return;
    if (gone) { setTimeout(open, wait, wait * 2); return; }
    way.to = connect(sitePort, '127.0.0.1');
    way.to.on('error', () => {});
    way.to.on('close', () => { if (!way.dead) from.destroy(); });
    from.on('data', (data) => { if (!way.dead) way.to.write(data); });
    way.to.on('data', (data) => { if (!way.dead) from.write(data); });
    from.resume();
  };
  open(1000);
});

/** The way of the video. The broadcaster comes first, and only the viewers' network goes away. */
const videoDoor = createSocket({ type: 'udp4', recvBufferSize: 4e6, sendBufferSize: 4e6 });
const people = new Map();
videoDoor.on('message', (packet, from) => {
  const id = `${from.address}:${from.port}`;
  if (!people.has(id)) people.set(id, { broadcaster: people.size === 0 });
  const one = people.get(id);
  if (!one.broadcaster && gone) return;
  if (one.network !== networks && !(one.broadcaster && one.out)) {
    // The server sees a new address from now on, and the old one leads nowhere.
    one.out?.close();
    one.network = networks;
    one.out = createSocket({ type: 'udp4', recvBufferSize: 4e6 });
    one.out.on('message', (answer) => { if (one.broadcaster || !gone) videoDoor.send(answer, from.port, from.address); });
    one.out.bind(0, address);
  }
  one.out.send(packet, videoPort, address);
});

/** The streamer writes into the chat from a network that is well. */
function say(headers, text) {
  return new Promise((resolve, reject) => {
    const socket = new WebSocket(`ws://127.0.0.1:${sitePort}/api/v1/ws`, { headers: { Cookie: headers.Cookie, Origin: base } });
    socket.onopen = () => socket.send(JSON.stringify({ t: 'send', text }));
    socket.onmessage = ({ data }) => { if (JSON.parse(data).t === 'sent') { socket.close(); resolve(); } };
    socket.onerror = () => reject(new Error('the message was not written'));
  });
}

const frames = (page) => page.evaluate(() => document.querySelector('#video').getVideoPlaybackQuality().totalVideoFrames);
/** Waits until the picture moves and says how long that took, in seconds. */
async function moves(page, limit) {
  const started = Date.now();
  await until('the picture to move', async () => {
    const before = await frames(page);
    await page.waitForTimeout(300);
    return (await frames(page)) - before > 3;
  }, limit * 1000);
  return (Date.now() - started) / 1000;
}

try {
  await new Promise((resolve) => { siteDoor.listen(port, '127.0.0.1', resolve); });
  videoDoor.bind(videoDoorPort, address);
  const direct = `http://127.0.0.1:${sitePort}`;
  const serve = async () => {
    const started = startProcess(children, process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast'), ['serve', '--config', configPath]);
    await until('the server to answer', async () => (await fetch(direct).catch(() => null))?.ok);
    return started;
  };
  const server = await serve();
  const headers = { 'Content-Type': 'application/json', Origin: base };
  const setup = await fetch(`${direct}/api/v1/setup`, { method: 'POST', headers,
    body: JSON.stringify({ code: readFileSync(join(dataDir, 'data/setup-code'), 'utf8'), display_name: 'Олена', password: 'довгий пароль для перевірки' }) });
  check(setup.ok, `setup failed: ${setup.status}`);
  headers.Cookie = setup.headers.get('set-cookie').split(';')[0];
  const { stream_key: key } = await (await fetch(`${direct}/api/v1/admin/overview`, { headers })).json();
  const publish = () => publishTestVideo((program, args, options) => startProcess(children, program, args, options), direct, key);
  const broadcaster = publish();

  browser = await chromium.launch({ executablePath: process.env.CHROMIUM || '/usr/bin/chromium',
    ignoreDefaultArgs: ['--force-webrtc-ip-handling-policy=disable_non_proxied_udp'],
    args: ['--autoplay-policy=no-user-gesture-required', '--force-webrtc-ip-handling-policy=default'] });
  const page = await (await browser.newContext({ viewport: { width: 1280, height: 800 }, locale: 'uk-UA' })).newPage();
  await page.goto(base);
  await moves(page, 60);
  for (const [seconds, limit] of BREAKS) {
    await page.waitForTimeout(3000);
    gone = true;
    for (const way of ways) way.dead = true;
    await page.waitForTimeout(seconds * 1000);
    networks += 1;
    gone = false;
    const took = await moves(page, 60);
    console.log(`Мережі не було ${seconds} с: картинка вернулася за ${took.toFixed(1)} с.`);
    check(took <= limit, `after ${seconds} s without a network the picture took ${took.toFixed(1)} s to come back`);
    check(await page.locator('[data-fallback]:visible').count() === 0, 'the direct way is taken again, not the backup one');
    const word = `Після ${seconds} с без мережі`;
    await say(headers, word);
    const asked = Date.now();
    await page.waitForSelector(`.messages .msg:has-text("${word}")`, { timeout: CHAT_BACK_MS });
    console.log(`Чат показав нове повідомлення за ${((Date.now() - asked) / 1000).toFixed(1)} с.`);
  }

  // The streamer's side: the connection stays, so the picture goes on as soon as something comes again.
  await page.reload();
  await moves(page, 60);
  await page.waitForSelector('#chat[data-connected]');
  await page.evaluate(() => { const Real = RTCPeerConnection; window.made = 0; window.RTCPeerConnection = class extends Real { constructor(...all) { super(...all); window.made += 1; } }; });
  broadcaster.kill('SIGSTOP');
  const stopped = Date.now();
  await page.waitForSelector('#player-message:has-text("обірвався")', { timeout: 8000 });
  console.log(`Стример замовк: сторінка сказала про це за ${((Date.now() - stopped) / 1000).toFixed(1)} с.`);
  check(await page.locator('#live-pill').isHidden(), 'the page still says the channel is live');
  broadcaster.kill('SIGCONT');
  const took = await moves(page, 20);
  console.log(`Стримера знову чути: картинка пішла за ${took.toFixed(1)} с.`);
  await page.waitForSelector('#player-message', { state: 'hidden', timeout: 5000 });
  await page.waitForSelector('#live-pill:not([hidden])');
  check(await page.evaluate(() => window.made) === 0, 'the player connected anew though its connection was alive');

  // The server is started anew, as for an update, and OBS is back before the page hears of anything.
  broadcaster.kill('SIGKILL');
  server.kill('SIGTERM');
  await new Promise((resolve) => { server.once('exit', resolve); });
  await serve();
  publish();
  const again = await moves(page, 30);
  console.log(`Сервер запущено наново: картинка вернулася за ${again.toFixed(1)} с.`);
  check(again <= RESTART_S, `after a restart of the server the picture took ${again.toFixed(1)} s to come back`);
  check(await page.evaluate(() => window.made) === 1, 'the player connected more than once');
} catch (error) {
  console.error(`lost network: ${error.message}`);
  process.exitCode = 1;
} finally {
  await browser?.close();
  for (const child of children) child.kill('SIGKILL');
  for (const { from, to } of ways) { from.destroy(); to?.destroy(); }
  siteDoor.close();
  videoDoor.close();
  for (const { out } of people.values()) out?.close();
  await removeFolder(dataDir);
}
