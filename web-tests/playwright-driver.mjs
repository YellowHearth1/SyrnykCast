// The small part of the WebDriver protocol that the webkit-*.mjs tests use, spoken by a browser of
// Playwright, so the same tests also run in Chromium (the engine of OBS) and in Firefox:
//   SMOKE_ENGINE=chromium node webkit-smoke.mjs        CHROMIUM=… or FIREFOX=… names the browser
// Started by the tests themselves: node playwright-driver.mjs --port=N chromium|firefox
import { createServer } from 'node:http';
import { randomUUID } from 'node:crypto';
import { chromium, firefox } from 'playwright-core';
import { withoutDecoder } from './support.mjs';

const ELEMENT = 'element-6066-11e4-a52e-4f735466cecf';
const port = Number(process.argv.find((argument) => argument.startsWith('--port=')).slice(7));
const engine = process.argv.at(-1);
const sessions = new Map();

async function open() {
  const browser = engine === 'firefox'
    ? await firefox.launch({ executablePath: process.env.FIREFOX, firefoxUserPrefs: { 'media.autoplay.default': 0 } })
    : await chromium.launch({ executablePath: process.env.CHROMIUM || '/usr/bin/chromium',
      // Playwright turns off direct WebRTC by default; the live page needs it.
      ignoreDefaultArgs: ['--force-webrtc-ip-handling-policy=disable_non_proxied_udp'],
      args: ['--autoplay-policy=no-user-gesture-required', '--force-webrtc-ip-handling-policy=default'] });
  // The language of the system, as WebKitGTK takes it: uk_UA.UTF-8 is uk-UA.
  const system = (process.env.LC_ALL || process.env.LANGUAGE || process.env.LANG || '').split(/[.:]/)[0].replace('_', '-');
  const context = await browser.newContext({ locale: /^[a-z]{2,3}(-[A-Z]{2})?$/.test(system) ? system : 'en-US', viewport: { width: 1280, height: 900 } });
  if (process.env.NO_DECODER) await withoutDecoder(context);
  const id = randomUUID();
  const page = await context.newPage();
  // As WebDriver does by default: a question of the page is dismissed.
  page.on('dialog', (dialog) => dialog.dismiss().catch(() => {}));
  sessions.set(id, { browser, context, page, elements: new Map() });
  return { sessionId: id, capabilities: { browserName: engine } };
}

/** Runs the body of a function in the page. The page's content security policy refuses `new Function`, so the text is the call itself. */
const run = (page, script, args) => page.evaluate(`(async () => { const answer = (function () { ${script}\n}).apply(null, ${JSON.stringify(args)}); return answer === undefined ? null : answer; })()`);
const runAsync = (page, script, args) => page.evaluate(`new Promise((resolve) => { (function () { ${script}\n}).apply(null, [...${JSON.stringify(args)}, resolve]); }).then((answer) => (answer === undefined ? null : answer))`);

async function act({ page, elements }, { actions }) {
  for (const source of actions) {
    for (const step of source.actions) {
      if (step.type === 'pause') await page.waitForTimeout(step.duration || 0);
      else if (step.type === 'pointerDown') await page.mouse.down();
      else if (step.type === 'pointerUp') await page.mouse.up();
      else if (step.type === 'pointerMove') {
        const element = step.origin?.[ELEMENT];
        const box = element ? await elements.get(element).boundingBox() : null;
        await page.mouse.move(step.x + (box ? box.x + box.width / 2 : 0), step.y + (box ? box.y + box.height / 2 : 0));
      } else throw new Error(`no such action here: ${step.type}`);
    }
  }
}

const cookieOf = ({ name, value, path, domain, httpOnly, secure, expiry, sameSite }) => ({ name, value, path: path || '/', domain, httpOnly, secure, ...(expiry ? { expires: expiry } : {}), ...(sameSite ? { sameSite } : {}) });

/** One command: its method, the parts of its path after the session, and its body. */
async function command(method, session, parts, body) {
  const { page, context, elements } = session;
  const what = `${method} ${parts.filter((part, index) => !(parts[0] === 'element' && index === 1) && !(parts[0] === 'cookie' && index === 1)).join('/')}`;
  switch (what) {
    case 'POST url':
      session.frame = null;
      // To the same address with a «#» Playwright only moves within the page; WebDriver opens it anew.
      if (page.url() === body.url) await page.reload({ waitUntil: 'load' }); else await page.goto(body.url, { waitUntil: 'load' });
      return null;
    // Scripts run in the frame chosen by its number, or in the page itself after `null`.
    case 'POST frame': {
      const frame = body.id === null ? null : page.mainFrame().childFrames()[body.id];
      if (frame === undefined) throw new Error(`no such frame: ${body.id}`);
      session.frame = frame;
      return null;
    }
    case 'POST execute/sync': return run(session.frame || page, body.script, body.args);
    case 'POST execute/async': return runAsync(session.frame || page, body.script, body.args);
    case 'GET screenshot': return (await page.screenshot()).toString('base64');
    case 'POST window/rect': await page.setViewportSize({ width: body.width, height: body.height }); return body;
    case 'POST element': {
      const element = await page.$(body.value);
      if (!element) throw new Error(`no such element: ${body.value}`);
      const id = randomUUID();
      elements.set(id, element);
      return { [ELEMENT]: id };
    }
    case 'POST element/click': await elements.get(parts[1]).click(); return null;
    case 'POST actions': await act(session, body); return null;
    case 'GET cookie': return (await context.cookies(page.url())).map(({ expires, ...cookie }) => ({ ...cookie, ...(expires > 0 ? { expiry: Math.floor(expires) } : {}) }));
    case 'DELETE cookie': await context.clearCookies({ name: decodeURIComponent(parts[1]) }); return null;
    case 'POST cookie': await context.addCookies([cookieOf({ domain: new URL(page.url()).hostname, ...body.cookie })]); return null;
    default: throw new Error(`not spoken here: ${what}`);
  }
}

async function answer(method, path, body) {
  if (path === '/status') return { ready: true };
  if (method === 'POST' && path === '/session') return open();
  const [, , id, ...parts] = path.split('/');
  const session = sessions.get(id);
  if (!session) throw new Error('no such session');
  if (method === 'DELETE' && !parts.length) { sessions.delete(id); await session.browser.close(); return null; }
  return command(method, session, parts, body);
}

createServer(async (request, response) => {
  let text = '';
  for await (const chunk of request) text += chunk;
  const reply = (status, value) => { response.writeHead(status, { 'Content-Type': 'application/json' }); response.end(JSON.stringify({ value })); };
  try { reply(200, await answer(request.method, request.url, text ? JSON.parse(text) : {})); } catch (error) { reply(500, { error: 'unknown error', message: error.message }); }
}).listen(port, '127.0.0.1');

const leave = async () => { await Promise.all([...sessions.values()].map(({ browser }) => browser.close().catch(() => {}))); process.exit(0); };
process.on('SIGTERM', leave);
process.on('SIGINT', leave);
