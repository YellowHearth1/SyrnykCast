// What a viewer behind a bad network gets: a server of its own, a test picture of 720p with the
// server's 480p and 240p, and a Chromium viewer whose packets go through a network made here, which
// loses some of them, holds them up or lets through only so many. A measurement, not a pass-or-fail
// test: the numbers differ from run to run, and `scripts/check.sh` does not run it.
//
// Usage: node web-tests/bad-network.mjs [NETWORK…]
// A network is «loss,delay,jitter,kbps», 0 for none: «0.05,60,20,0» loses 5 % of the packets and
// holds each up for 60 to 80 ms, «0,25,0,900» lets 900 kbit/s through. Each lasts a minute. With «up:»
// before it, as «up:0.03,40,10,0», the same happens on the broadcaster's way to the server instead.
// SYRNYKCAST_BIN is the server program (target/debug/syrnykcast otherwise), CHROMIUM a browser.
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { createSocket } from 'node:dgram';
import { networkInterfaces, tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';
import { publishTestVideo, removeFolder, startProcess, until } from './support.mjs';

const NETWORKS = ['0.03,25,0,0', '0.1,25,0,0', '0.05,60,20,0', '0,25,0,1800', '0,25,0,700'];
const SECONDS = 60;
const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const bin = process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast');
const port = 47_900 + Math.floor(Math.random() * 80) * 10;
const base = `http://localhost:${port}`;
// The address viewers are told, and the server's own one behind it.
const [doorPort, serverPort] = [port + 1, port + 2];
// Browsers do not pair a network address with a loopback one, so this computer's own is used.
const address = Object.values(networkInterfaces()).flat().find((one) => one.family === 'IPv4' && !one.internal)?.address || '127.0.0.1';
const networks = (process.argv.length > 2 ? process.argv.slice(2) : NETWORKS).map((text) => {
  const [loss = 0, delay = 0, jitter = 0, kbps = 0] = text.replace('up:', '').split(',').map(Number);
  return { text, up: text.startsWith('up:'), loss, delay, jitter, kbps };
});

const PERFECT = { up: false, loss: 0, delay: 0, jitter: 0, kbps: 0 };
let network = PERFECT;
/** How long a queue in front of a narrow connection holds, in ms; what comes on top is lost. */
const QUEUE = 300;

/** One way of one connection: `send` passes a packet on when and if the network lets it through. */
function way() {
  let last = 0;
  let free = 0;
  return (size, send) => {
    if (Math.random() < network.loss) return;
    const now = performance.now();
    let leaves = now + network.delay + Math.random() * network.jitter;
    if (network.kbps) {
      free = Math.max(free, now);
      if (free - now > QUEUE) return;
      // The headers of UDP, IP and Ethernet take room as well.
      free += ((size + 42) * 8) / network.kbps;
      leaves += free - now;
    }
    // Packets held up differently still come in order, as on a real network.
    last = Math.max(last, leaves);
    if (last - now < 0.5) send(); else setTimeout(send, last - now);
  };
}

/** The network between the server and everybody else. The broadcaster comes first, the viewers after. */
function openDoor() {
  const door = createSocket({ type: 'udp4', recvBufferSize: 4e6, sendBufferSize: 4e6 });
  const people = new Map();
  door.on('message', (packet, from) => {
    const id = `${from.address}:${from.port}`;
    let one = people.get(id);
    if (!one) {
      one = { back: createSocket({ type: 'udp4', recvBufferSize: 4e6 }), broadcaster: people.size === 0, there: way(), here: way() };
      people.set(id, one);
      one.back.bind(0, address);
      one.back.on('message', (answer) => {
        const send = () => door.send(answer, from.port, from.address);
        if (one.broadcaster || network.up) send(); else one.here(answer.length, send);
      });
    }
    const send = () => one.back.send(packet, serverPort, address);
    if (one.broadcaster && network.up) one.there(packet.length, send); else send();
  });
  door.bind(doorPort, address);
}

/** What the viewer's browser counted so far. */
const counted = (page) => page.evaluate(async () => {
  const out = { height: document.querySelector('#video').videoHeight };
  for (const pc of window.connections) {
    if (pc.connectionState === 'closed') continue;
    for (const one of (await pc.getStats()).values()) {
      if (one.type !== 'inbound-rtp') continue;
      if (one.kind === 'audio') out.guessed = (one.concealedSamples || 0) / 48_000;
      else Object.assign(out, { freezes: one.freezeCount || 0, frozen: one.totalFreezesDuration || 0, waited: one.jitterBufferDelay, shown: one.jitterBufferEmittedCount });
    }
  }
  return out;
});

const folder = mkdtempSync(join(tmpdir(), 'syrnykcast-bad-network-'));
const children = [];
const start = (program, args, options) => startProcess(children, program, args, options);
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM || undefined,
  ignoreDefaultArgs: ['--force-webrtc-ip-handling-policy=disable_non_proxied_udp'],
  args: ['--autoplay-policy=no-user-gesture-required', '--force-webrtc-ip-handling-policy=default'] });
let failed = false;
try {
  openDoor();
  const config = join(folder, 'config.toml');
  writeFileSync(config, `base_url = "${base}"\nbind = "127.0.0.1:${port}"\ndata_dir = "${folder}/data"\ntrusted_proxy = false\n[media]\nudp_bind = "${address}:${serverPort}"\nannounce = "${address}:${doorPort}"\n`);
  start(bin, ['serve', '--config', config]);
  await until('the server', async () => (await fetch(base).catch(() => null))?.ok);
  const headers = { 'Content-Type': 'application/json', Origin: base };
  const setup = await fetch(`${base}/api/v1/setup`, { method: 'POST', headers,
    body: JSON.stringify({ code: readFileSync(join(folder, 'data/setup-code'), 'utf8'), display_name: 'Олена', password: 'довгий пароль для перевірки' }) });
  headers.Cookie = setup.headers.get('set-cookie').split(';')[0];
  const admin = async (path, options = {}) => (await fetch(`${base}/api/v1/admin/${path}`, { headers, ...options })).json();
  await admin('video-processing', { method: 'PUT',
    body: JSON.stringify({ server_layers: true, encoder: 'libx264', layers: [{ height: 480, kbps: 1200 }, { height: 240, kbps: 400 }] }) });
  publishTestVideo(start, base, (await admin('overview')).stream_key, 'libx264', true);
  await until('the server\'s qualities', async () => (await admin('video-processing')).state.state === 'running', 40_000);

  const page = await (await browser.newContext({ viewport: { width: 1280, height: 800 } })).newPage();
  await page.addInitScript(() => {
    window.connections = [];
    window.RTCPeerConnection = class extends RTCPeerConnection { constructor(...args) { super(...args); window.connections.push(this); } };
  });
  console.log('loss,delay,jitter,kbps | stutters | stood still | sound guessed | waited | picture, second by second');
  for (const next of networks) {
    // Every network meets a player that remembers nothing of the one before it.
    network = PERFECT;
    await page.goto(base);
    await page.waitForFunction(() => document.querySelector('#video').videoWidth > 2, null, { timeout: 60_000 });
    await page.waitForTimeout(3000);
    const before = await counted(page);
    network = next;
    const heights = [];
    let now = before;
    for (let second = 0; second < SECONDS; second += 1) {
      await page.waitForTimeout(1000);
      now = await counted(page);
      heights.push(now.height);
    }
    const waited = ((now.waited - before.waited) / (now.shown - before.shown)) * 1000;
    const run = heights.reduce((out, height) => { if (out.at(-1)?.[0] === height) out.at(-1)[1] += 1; else out.push([height, 1]); return out; }, []);
    console.log(`${next.text} | ${now.freezes - before.freezes} | ${(now.frozen - before.frozen).toFixed(1)} s | ${((now.guessed || 0) - (before.guessed || 0)).toFixed(1)} s | ${waited.toFixed(0)} ms | ${run.map(([height, seconds]) => `${height}p ${seconds} s`).join(', ')}`);
  }
} catch (error) {
  failed = true;
  console.error(String(error).slice(0, 600));
} finally {
  await browser.close();
  for (const child of children) child.kill('SIGKILL');
  await removeFolder(folder);
}
process.exit(failed ? 1 : 0);
