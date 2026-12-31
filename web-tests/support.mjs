// Helpers shared by the browser checks: child processes, waiting, console watching, test video.
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, rmSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

/** Throws with `message` unless `condition` holds. */
export function check(condition, message) {
  if (!condition) throw new Error(message);
}

/** Polls `probe` until it returns something truthy or the time runs out. */
export async function until(what, probe, timeoutMs = 20000) {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    try { const value = await probe(); if (value) return value; } catch { /* not ready yet */ }
    check(Date.now() < deadline, `timed out waiting for ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 150));
  }
}

/** Starts a program, keeps the end of its error output and remembers it for clean-up. */
export function startProcess(children, program, args, options = {}) {
  const child = spawn(program, args, { stdio: ['ignore', 'pipe', 'pipe'], ...options });
  child.out = '';
  child.stdout.on('data', (chunk) => { child.out += chunk; });
  child.log = '';
  child.stderr.on('data', (chunk) => { child.log = (child.log + chunk).slice(-4000); });
  children.push(child);
  return child;
}

/** The driver of the webkit-*.mjs tests: WebKitGTK's own, or a browser of Playwright named in SMOKE_ENGINE. */
export const ENGINE = process.env.SMOKE_ENGINE || 'webkit';
export const ENGINE_NAME = { webkit: 'WebKitGTK', chromium: 'Chromium', firefox: 'Firefox' }[ENGINE];
/** Where the screenshots of these tests go, apart for each engine. */
export const engineResults = (root) => join(root, 'web-tests', 'test-results', ...(ENGINE === 'webkit' ? [] : [`pages-${ENGINE}`]));
export const startDriver = (children, port, env = process.env) => (ENGINE === 'webkit'
  ? startProcess(children, 'WebKitWebDriver', [`--port=${port}`], { env })
  : startProcess(children, process.execPath, [fileURLToPath(new URL('playwright-driver.mjs', import.meta.url)), `--port=${port}`, ENGINE], { env }));

/** Collects console errors and page exceptions into `problems`; a failed load names its address. */
export function watchConsole(page, label, problems) {
  page.on('console', (message) => {
    if (message.type() !== 'error') return;
    const where = message.location()?.url;
    problems.push(`${label}: ${message.text()}${where && message.text().startsWith('Failed to load resource') ? ` (${where})` : ''}`);
  });
  page.on('pageerror', (error) => problems.push(`${label}: ${error.message}`));
}

export const ENCODER_ARGS = {
  libx264: ['-c:v', 'libx264', '-preset', 'ultrafast', '-tune', 'zerolatency', '-profile:v', 'baseline'],
  h264_nvenc: ['-c:v', 'h264_nvenc', '-preset', 'p1', '-tune', 'ull', '-profile:v', 'baseline', '-rc', 'cbr'],
};

/** FFmpeg publishes over WHIP by itself from version 8. */
const ffmpegKnowsWhip = () => /authorization/.test(spawnSync('ffmpeg', ['-hide_banner', '-h', 'muxer=whip'], { encoding: 'utf8' }).stdout || '');

/**
 * Publishes a test picture over WHIP. A square turns white at every fourth wall-clock second. With an
 * older FFmpeg the same picture goes through the project's own test broadcaster
 * (`cargo build -p syrnyk-media --example test_broadcaster`), which stands next to the server.
 * `likeObs` always takes that one: it sends lost packets again the way OBS does.
 */
export function publishTestVideo(startChild, base, key, encoder = 'libx264', likeObs = false) {
  if (likeObs || (encoder === 'libx264' && !ffmpegKnowsWhip())) {
    const server = process.env.SYRNYKCAST_BIN || join(fileURLToPath(new URL('..', import.meta.url)), 'target/debug/syrnykcast');
    const caster = process.env.BROADCASTER_BIN || join(dirname(server), 'examples/test_broadcaster');
    check(existsSync(caster), `${likeObs ? '' : 'this FFmpeg has no WHIP (it needs version 8), and '}there is no ${caster}: cargo build -p syrnyk-media --example test_broadcaster`);
    return startChild(caster, [base, key, '--picture', ...(likeObs ? ['--like-obs'] : [])]);
  }
  const marker = "drawbox=x=0:y=0:w=120:h=120:color=black:t=fill,drawbox=x=0:y=0:w=120:h=120:color=white:t=fill:enable='lt(mod(time(0)\\,4)\\,2)'";
  return startChild('ffmpeg', ['-hide_banner', '-loglevel', 'warning', '-re', '-f', 'lavfi', '-i', 'testsrc2=s=1280x720:r=30',
    '-re', '-f', 'lavfi', '-i', 'sine=frequency=330:sample_rate=48000', '-vf', marker, ...ENCODER_ARGS[encoder], '-b:v', '2500k', '-bf', '0', '-g', '30',
    '-pix_fmt', 'yuv420p', '-c:a', 'libopus', '-b:a', '96k', '-ac', '2', '-f', 'whip', '-authorization', key, `${base}/whip`]);
}

/** Milliseconds from the square turning white on the server's clock to the frame shown here. */
export function measureLatency(page, samples) {
  return page.evaluate(async (wanted) => {
    const video = document.querySelector('video');
    const canvas = document.createElement('canvas');
    canvas.width = 8; canvas.height = 8;
    const context = canvas.getContext('2d', { willReadFrequently: true });
    const values = [];
    let previous = null;
    return new Promise((resolve) => {
      const onFrame = () => {
        const scale = video.videoWidth / 1280;
        context.drawImage(video, 20 * scale, 20 * scale, 60 * scale, 60 * scale, 0, 0, 8, 8);
        const bright = context.getImageData(4, 4, 1, 1).data[0] > 128;
        if (previous === false && bright) values.push(((Date.now() / 1000) % 4) * 1000);
        previous = bright;
        if (values.length >= wanted) resolve(values); else video.requestVideoFrameCallback(onFrame);
      };
      video.requestVideoFrameCallback(onFrame);
    });
  }, samples);
}

/** Says what a test could not check here; `scripts/check-browser.sh` names it among the skipped. */
export const skip = (what) => console.log(`Пропущено: ${what}`);

/** Runs in the page: what it knows about the live picture, for the report of a test that saw none. */
export const liveFacts = () => ({
  h264: globalThis.RTCRtpReceiver?.getCapabilities('video')?.codecs.filter(({ mimeType }) => /h264/i.test(mimeType)).map(({ sdpFmtpLine }) => /profile-level-id=(\w+)/.exec(sdpFmtpLine || '')?.[1] || '?'),
  source: ['video/mp4; codecs="avc1.42c01f,opus"', 'video/mp4; codecs="avc1.42c01f"'].map((mime) => globalThis.MediaSource?.isTypeSupported(mime)),
  live: [document.querySelector('#video').videoWidth, document.querySelector('#video').currentTime],
  tracks: document.querySelector('#video').srcObject?.getTracks().map((track) => `${track.kind} ${track.muted ? 'muted' : 'flows'}`),
  backup: [document.getElementById('rewind-video')?.dataset.fallback, document.getElementById('rewind-video')?.videoWidth],
  words: [document.querySelector('#player-message:not([hidden])')?.textContent, document.querySelector('#rewind-note:not([hidden])')?.textContent],
  quality: [...document.querySelectorAll('#quality option')].map((option) => option.textContent),
});

/**
 * How the viewer's page shows the broadcast: `direct` over WebRTC, or `backup` through the site when
 * the browser has no H.264 for WebRTC. So it is with Playwright's Firefox on a computer without a
 * video decoder of its own: Mozilla's OpenH264 comes only to an ordinary Firefox.
 */
export async function livePicture(page, wait = 45_000) {
  let way = '';
  await until('the live picture', async () => {
    way = await page.evaluate(() => {
      const live = document.querySelector('#video');
      const backup = document.getElementById('rewind-video');
      if (live.videoWidth > 2 && live.currentTime > 0.3) return 'direct';
      return backup?.dataset.fallback === 'yes' && backup.videoWidth > 2 && backup.currentTime > 0 ? 'backup' : '';
    });
    return way;
  }, wait).catch(async (error) => { throw new Error(`${error.message}: ${JSON.stringify(await page.evaluate(liveFacts).catch(String))}`); });
  return way;
}

/**
 * Makes Chromium a browser without H.264 for live video, as `NO_DECODER` asks for the tests of the live
 * picture. `codec`: the browser knows it and does not ask for H.264, so no video comes at all. Anything
 * else: it asks and has nothing to show the video with, which is taken away between the network and the
 * decoder.
 */
export const withoutDecoder = (target, how = process.env.NO_DECODER) => (how === 'codec' ? target.addInitScript(() => {
  const real = RTCRtpReceiver.getCapabilities.bind(RTCRtpReceiver);
  const others = (kind) => { const all = real(kind); return all && { ...all, codecs: all.codecs.filter(({ mimeType }) => !/h264/i.test(mimeType)) }; };
  RTCRtpReceiver.getCapabilities = others;
  const add = RTCPeerConnection.prototype.addTransceiver;
  RTCPeerConnection.prototype.addTransceiver = function addWithoutH264(kind, options) {
    const transceiver = add.call(this, kind, options);
    if (kind === 'video') transceiver.setCodecPreferences(others('video').codecs);
    return transceiver;
  };
}) : target.addInitScript(() => {
  const Real = window.RTCPeerConnection;
  window.RTCPeerConnection = class extends Real {
    constructor(options) {
      super({ ...options, encodedInsertableStreams: true });
      this.addEventListener('track', ({ receiver, track }) => {
        const { readable, writable } = receiver.createEncodedStreams();
        readable.pipeTo(track.kind === 'video' ? new WritableStream({ write() {} }) : writable).catch(() => {});
      });
    }
  };
}));

/** Removes a test's folder. FFmpeg of a server that was just killed may write one more file, so it is tried again. */
export async function removeFolder(folder) {
  for (let left = 20; left > 0; left -= 1) {
    try { rmSync(folder, { recursive: true, force: true }); return; } catch { await new Promise((resolve) => setTimeout(resolve, 200)); }
  }
}

export const median = (values) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)];

/** Some headless browsers offer no WebRTC network candidates; video then cannot be tested there. */
export function webrtcWorks(page) {
  return page.evaluate(async () => {
    const pc = new RTCPeerConnection();
    const found = [];
    pc.onicecandidate = (event) => { if (event.candidate) found.push(event.candidate.candidate); };
    pc.createDataChannel('probe');
    await pc.setLocalDescription(await pc.createOffer());
    await new Promise((resolve) => setTimeout(resolve, 1500));
    pc.close();
    return found.length > 0;
  });
}

/** The visible buttons, links and fields with no accessible name, and pictures with no alt, described for the report. */
export const UNNAMED = `
  const named = (node) => {
    if ((node.getAttribute('aria-label') || '').trim()) return true;
    const by = node.getAttribute('aria-labelledby');
    if (by && by.split(/\\s+/).some((id) => (document.getElementById(id)?.textContent || '').trim())) return true;
    if (node.labels && [...node.labels].some((label) => label.textContent.trim())) return true;
    if ((node.getAttribute('title') || '').trim()) return true;
    if (['submit', 'button', 'reset'].includes(node.type) && node.tagName === 'INPUT' && node.value) return true;
    if (node.tagName === 'INPUT' && node.type === 'image' && node.alt) return true;
    if (['BUTTON', 'A', 'SUMMARY'].includes(node.tagName) || node.getAttribute('role') === 'button') {
      if (node.textContent.trim()) return true;
      if ([...node.querySelectorAll('img[alt], svg title')].some((part) => (part.alt || part.textContent || '').trim())) return true;
    }
    return false;
  };
  const shown = (node) => {
    if (node.closest('[hidden], [aria-hidden="true"], [inert]')) return false;
    const box = node.getBoundingClientRect();
    return box.width > 0 && box.height > 0 && getComputedStyle(node).visibility !== 'hidden';
  };
  const controls = document.querySelectorAll('button, a[href], input:not([type=hidden]), select, textarea, summary, [role=button]');
  // A picture says what it shows in alt, or alt="" when it only decorates; without alt a reader
  // of the screen reads its file name.
  const pictures = [...document.querySelectorAll('img:not([alt])')].filter(shown);
  return [...[...controls].filter((node) => shown(node) && !named(node)), ...pictures].slice(0, 20)
    .map((node) => node.outerHTML.slice(0, 160));
`;

/**
 * Text that does not stand out enough from what is behind it (WCAG 2.2, 1.4.3): at least 4.5 to
 * 1, or 3 to 1 for large text. Only plain colours are judged; text over a picture or a gradient is
 * left out, as is text that is hidden, disabled or a placeholder.
 */
export const LOW_CONTRAST = `
  // Computed colours come as rgb() or, after color-mix(), as color(srgb 0–1 values).
  const parse = (text) => {
    const rgb = /rgba?\\(([^)]+)\\)/.exec(text || '');
    if (rgb) {
      const [r, g, b, a = 1] = rgb[1].split(/[ ,\\/]+/).filter(Boolean).map(Number);
      return { r, g, b, a };
    }
    const srgb = /color\\(srgb ([^)]+)\\)/.exec(text || '');
    if (!srgb) return null;
    const [r, g, b, a = 1] = srgb[1].split(/[ \\/]+/).filter(Boolean).map(Number);
    return { r: r * 255, g: g * 255, b: b * 255, a };
  };
  const light = ({ r, g, b }) => {
    const part = (value) => { const c = value / 255; return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
    return 0.2126 * part(r) + 0.7152 * part(g) + 0.0722 * part(b);
  };
  const over = (top, bottom) => ({ r: top.r * top.a + bottom.r * (1 - top.a), g: top.g * top.a + bottom.g * (1 - top.a), b: top.b * top.a + bottom.b * (1 - top.a), a: 1 });
  const behind = (node) => {
    const layers = [];
    for (let at = node; at; at = at.parentElement) {
      const style = getComputedStyle(at);
      if (style.backgroundImage !== 'none' || style.filter !== 'none' || style.mixBlendMode !== 'normal') return null;
      const colour = parse(style.backgroundColor);
      if (colour && colour.a > 0) { layers.push(colour); if (colour.a >= 1) break; }
    }
    let result = { r: 255, g: 255, b: 255, a: 1 };
    for (const layer of layers.reverse()) result = over(layer, result);
    return result;
  };
  const found = [];
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  const seen = new Set();
  while (walker.nextNode()) {
    const text = walker.currentNode;
    const node = text.parentElement;
    if (!node || seen.has(node) || !text.textContent.trim()) continue;
    seen.add(node);
    if (node.closest('[hidden], [aria-hidden="true"], [inert], :disabled, video, canvas, svg, .sr-only, option')) continue;
    const box = node.getBoundingClientRect();
    if (!box.width || !box.height) continue;
    const style = getComputedStyle(node);
    if (style.visibility === 'hidden' || Number(style.opacity) < 0.1) continue;
    const back = behind(node);
    if (!back) continue;
    const fore = parse(style.color);
    if (!fore) continue;
    const shown = over(fore, back);
    const [a, b] = [light(shown), light(back)].sort((x, y) => y - x);
    const ratio = (a + 0.05) / (b + 0.05);
    const size = parseFloat(style.fontSize);
    const large = size >= 24 || (size >= 18.66 && Number(style.fontWeight) >= 700);
    if (ratio < (large ? 3 : 4.5)) found.push(ratio.toFixed(2) + ' «' + text.textContent.trim().slice(0, 40) + '» ' + node.tagName.toLowerCase() + (node.className ? '.' + String(node.className).split(' ')[0] : '') + ' ' + style.color + ' on ' + JSON.stringify(back));
    if (found.length >= 25) break;
  }
  return found;
`;
