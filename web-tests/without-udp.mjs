// A viewer whose network lets no UDP through, as in some offices, hotels and mobile networks: the video
// has to come over TCP, on the same port, soon and without stops. The broadcaster has UDP. Between the
// server and everybody stands a door made here, which drops the viewers' UDP and passes their TCP.
// Chromium only: `node without-udp.mjs`.
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { createSocket } from 'node:dgram';
import { connect, createServer } from 'node:net';
import { networkInterfaces, tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';
import { check, publishTestVideo, removeFolder, startProcess, until } from './support.mjs';

/** How soon the picture must come, and how long it is watched, in seconds. */
const [SOON, WATCHED] = [10, 10];

const root = fileURLToPath(new URL('..', import.meta.url));
const port = Number(process.env.PORT || 18840);
const [doorPort, videoPort] = [port + 1, port + 2];
const base = `http://localhost:${port}`;
// Browsers do not pair a network address with a loopback one, so this computer's own is used.
const address = Object.values(networkInterfaces()).flat().find((one) => one.family === 'IPv4' && !one.internal)?.address || '127.0.0.1';

const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-tcp-'));
const configPath = join(dataDir, 'config.toml');
writeFileSync(configPath, `base_url = "${base}"\nbind = "127.0.0.1:${port}"\ndata_dir = "${join(dataDir, 'data')}"\ntrusted_proxy = false\n[media]\nudp_bind = "${address}:${videoPort}"\nannounce = "${address}:${doorPort}"\n`);

const children = [];
let browser = null;

/** The broadcaster comes first; nobody after it has UDP. */
let broadcaster = null;
let dropped = 0;
const door = createSocket({ type: 'udp4', recvBufferSize: 4e6, sendBufferSize: 4e6 });
const behind = createSocket({ type: 'udp4', recvBufferSize: 4e6, sendBufferSize: 4e6 });
behind.on('message', (packet) => door.send(packet, broadcaster.port, broadcaster.address));
door.on('message', (packet, from) => {
  broadcaster ??= from;
  if (from.port === broadcaster.port && from.address === broadcaster.address) behind.send(packet, videoPort, address);
  else dropped += 1;
});
const tcpDoor = createServer((from) => {
  const to = connect(videoPort, address);
  for (const [one, other] of [[from, to], [to, from]]) {
    one.setNoDelay();
    one.on('error', () => other.destroy());
    one.pipe(other);
  }
});

/** What the browser knows of the way the video comes and of the video itself. */
const facts = (page) => page.evaluate(async () => {
  for (const pc of window.connections) {
    if (pc.connectionState !== 'connected') continue;
    const all = [...(await pc.getStats()).values()];
    const pair = all.find((one) => one.type === 'candidate-pair' && one.nominated && one.state === 'succeeded');
    const video = all.find((one) => one.type === 'inbound-rtp' && one.kind === 'video');
    return { way: all.find((one) => one.id === pair?.localCandidateId)?.protocol, frames: video?.framesDecoded || 0, stops: video?.freezeCount || 0 };
  }
  return { way: null, frames: 0, stops: 0 };
});

try {
  await new Promise((resolve) => { behind.bind(0, address, resolve); });
  await new Promise((resolve) => { door.bind(doorPort, address, resolve); });
  await new Promise((resolve) => { tcpDoor.listen(doorPort, address, resolve); });
  startProcess(children, process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast'), ['serve', '--config', configPath]);
  await until('the server to answer', async () => (await fetch(base).catch(() => null))?.ok);
  const headers = { 'Content-Type': 'application/json', Origin: base };
  const code = readFileSync(join(dataDir, 'data', 'setup-code'), 'utf8');
  const setup = await fetch(`${base}/api/v1/setup`, { method: 'POST', headers, body: JSON.stringify({ code, display_name: 'Олена', password: 'довгий пароль для перевірки' }) });
  check(setup.ok, `setup failed: ${setup.status}`);
  headers.Cookie = setup.headers.get('set-cookie').split(';')[0];
  const { stream_key: key } = await (await fetch(`${base}/api/v1/admin/overview`, { headers })).json();
  publishTestVideo((program, args) => startProcess(children, program, args), base, key);
  await until('the broadcast', async () => (await (await fetch(`${base}/api/v1/status`)).json()).live, 40_000);

  // Chromium makes WebRTC's TCP connections through the system's proxy, when there is one.
  const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !/_proxy$/i.test(name)));
  browser = await chromium.launch({ executablePath: process.env.CHROMIUM || '/usr/bin/chromium', env,
    ignoreDefaultArgs: ['--force-webrtc-ip-handling-policy=disable_non_proxied_udp'],
    args: ['--autoplay-policy=no-user-gesture-required', '--force-webrtc-ip-handling-policy=default'] });
  const page = await (await browser.newContext({ locale: 'uk-UA', viewport: { width: 1280, height: 800 } })).newPage();
  await page.addInitScript(() => {
    window.connections = [];
    window.RTCPeerConnection = class extends RTCPeerConnection { constructor(...args) { super(...args); window.connections.push(this); } };
  });
  const asked = Date.now();
  await page.goto(base);
  await until('the picture', async () => (await facts(page)).frames > 0, SOON * 1000);
  const waited = Date.now() - asked;
  // On a busy computer the browser names the chosen way a moment after the first picture.
  await until('the way the video comes', async () => (await facts(page)).way, SOON * 1000);
  const before = await facts(page);
  await page.waitForTimeout(WATCHED * 1000);
  const after = await facts(page);
  check(before.way === 'tcp' && after.way === 'tcp', `the video comes over ${before.way}, then ${after.way}`);
  check(dropped > 0, 'the browser did not try UDP: the door was not in the way');
  // A test picture has 30 frames a second; a slow computer may show fewer.
  check(after.frames - before.frames >= WATCHED * 10, `${after.frames - before.frames} frames in ${WATCHED} s`);
  check(after.stops === before.stops, `the picture stopped ${after.stops - before.stops} times`);
  console.log(`Мережа без UDP: картинка через ${(waited / 1000).toFixed(1)} с, далі ${after.frames - before.frames} кадрів за ${WATCHED} с без зупинок, через TCP.`);
} catch (error) {
  console.error(`without UDP: ${error.message}`);
  process.exitCode = 1;
} finally {
  await browser?.close().catch(() => {});
  for (const child of children) child.kill('SIGKILL');
  door.close();
  behind.close();
  tcpDoor.close();
  await removeFolder(dataDir);
  process.exit();
}
