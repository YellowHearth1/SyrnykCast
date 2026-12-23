// Helpers shared by the browser checks: child processes, waiting, console watching, test video.
import { spawn } from 'node:child_process';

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

/** Publishes a test picture over WHIP. A square turns white at every fourth wall-clock second. */
export function publishTestVideo(startChild, base, key, encoder = 'libx264') {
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
