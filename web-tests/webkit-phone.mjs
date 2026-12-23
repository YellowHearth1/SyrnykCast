// A free site (В-588) on a phone and on a computer, in Ukrainian and in English, in WebKitGTK under
// X11. WebKit takes its language from the system locale, so each language gets a WebDriver of its
// own with LANG set; a locale the system lacks is built with localedef into the test's own folder
// (LOCPATH), so nothing is installed. The page must draw in the right language, show no «Subscribe» button and no prices,
// fit the phone's width without sideways scrolling, and report no script error. Screenshots go to
// test-results/webkit-free-<language>-<size>.png.
// Run after `cargo build -p syrnykcast`, with a display: xvfb-run -a node webkit-phone.mjs
import { mkdtempSync, readFileSync, rmSync, writeFileSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';
import { check, until, startProcess, UNNAMED, LOW_CONTRAST } from './support.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const results = join(root, 'web-tests', 'test-results');
const port = Number(process.env.PORT || 18690);
const base = `http://localhost:${port}`;
const password = 'довгий пароль для перевірки';
const miniBrowser = process.env.MINIBROWSER || '/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser';
const SIZES = { phone: [390, 844], computer: [1280, 900] };
/** Other public pages, checked at the phone's width only. */
const PAGES = ['/help', '/privacy', '/recordings', '/clips', '/qr', '/qr?for=envelope', '/emotes', '/check'];
/** Every section of the owner's panel, checked on the phone, signed in; the panel is in Ukrainian. */
const PANEL = [
  '#home', '#stats', '#alerts', '#chat_overlay', '#commands', '#friends', '#timers', '#auto_replies',
  '#quotes', '#start', '#security', '#channel', '#stream', '#login', '#accounts', '#donations', '#donatello', '#monobank',
  '#fluxer', '#privatbank', '#kofi', '#buy_me_a_coffee', '#requests', '#cinema', '#votes', '#moving',
  '#subscriptions', '#emotes', '#look', '#site', '#words', '#caught', '#admission', '#people', '#rewards',
  '#achievements', '#webhooks', '#messaging', '#network',
];
/** Pages for the streamer that are written in Ukrainian only, so their language is not checked. */

mkdirSync(results, { recursive: true });
const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-webkit-phone-'));
const configPath = join(dataDir, 'config.toml');
writeFileSync(configPath, `base_url = "${base}"\nbind = "127.0.0.1:${port}"\ndata_dir = "${join(dataDir, 'data')}"\ntrusted_proxy = false\n[media]\nudp_bind = "127.0.0.1:${port + 109}"\n`);
const children = [];
/** The widths the page really got, for the report. */
const widths = [];

/** One WebDriver call against the driver at `driver`; the answer's `value`. */
async function wd(driver, method, path, body) {
  const response = await fetch(`${driver}${path}`, { method, headers: { 'Content-Type': 'application/json' }, body: body === undefined ? undefined : JSON.stringify(body) });
  const answer = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(`${method} ${path}: ${answer.value?.message || response.status}`);
  return answer.value;
}

/** Signs the owner in through the API and makes the site completely free. */
async function freeSite() {
  const code = readFileSync(join(dataDir, 'data', 'setup-code'), 'utf8');
  const headers = { 'Content-Type': 'application/json', Origin: base };
  const setup = await fetch(`${base}/api/v1/setup`, { method: 'POST', headers, body: JSON.stringify({ code, display_name: 'Олена', password }) });
  check(setup.ok, `setup failed: ${setup.status}`);
  const cookie = setup.headers.get('set-cookie')?.split(';')[0];
  const owner = { ...headers, Cookie: cookie };
  const overview = await (await fetch(`${base}/api/v1/admin/overview`, { headers: owner })).json();
  // Subscriptions on, so a paid site would show the button: the free site must hide it.
  const subscriptions = await (await fetch(`${base}/api/v1/admin/subscriptions`, { headers: owner })).json();
  const on = await fetch(`${base}/api/v1/admin/subscriptions`, { method: 'PUT', headers: owner, body: JSON.stringify({ ...subscriptions.settings, enabled: true }) });
  check(on.ok, `subscriptions on: ${on.status}`);
  const saved = await fetch(`${base}/api/v1/admin/settings`, { method: 'PUT', headers: owner, body: JSON.stringify({ ...overview.settings, free_site: true }) });
  check(saved.ok, `free site on: ${saved.status}`);
  // A ПриватБанк envelope: a free site takes no money, so its card must not show.
  const envelope = await fetch(`${base}/api/v1/admin/privat-envelope`, { method: 'PUT', headers: owner, body: JSON.stringify({ title: 'На дрон', url: 'https://www.privat24.ua/send/example', raised: 1500, goal: 10000 }) });
  check(envelope.ok, `the envelope: ${envelope.status}`);
}

const WATCH = `
  if (!window.__errors) {
    window.__errors = [];
    addEventListener('error', (event) => window.__errors.push(String(event.message || event.error)));
    addEventListener('unhandledrejection', (event) => window.__errors.push(String(event.reason?.message || event.reason)));
  }`;

/** The environment for a browser in `code`: the locale, built into the test's folder if needed. */
function localeEnv(code) {
  const name = `${code === 'uk' ? 'uk_UA' : 'en_GB'}.UTF-8`;
  const folder = join(dataDir, 'locales');
  mkdirSync(folder, { recursive: true });
  execFileSync('localedef', ['-i', name.split('.')[0], '-f', 'UTF-8', join(folder, name)]);
  return { ...process.env, LOCPATH: folder, LANG: name, LC_ALL: name, LANGUAGE: code };
}

/** One language: its own driver, the page at both sizes. */
async function language(code, driverPort) {
  const driver = `http://127.0.0.1:${driverPort}`;
  startProcess(children, 'WebKitWebDriver', [`--port=${driverPort}`], { env: localeEnv(code) });
  await until(`the ${code} driver`, async () => (await fetch(`${driver}/status`).catch(() => null))?.ok);
  const { sessionId } = await wd(driver, 'POST', '/session', { capabilities: { alwaysMatch: { 'webkitgtk:browserOptions': { binary: miniBrowser, args: ['--automation'] } } } });
  const run = (script, args = []) => wd(driver, 'POST', `/session/${sessionId}/execute/sync`, { script, args });
  const problems = [];
  try {
    for (const [size, [width, height]] of Object.entries(SIZES)) {
      await wd(driver, 'POST', `/session/${sessionId}/window/rect`, { width, height });
      await wd(driver, 'POST', `/session/${sessionId}/url`, { url: `${base}/` });
      await run(WATCH);
      await until(`${code} ${size}: the page`, async () => run('return !!document.querySelector(".stream-title, main h1, main") && document.readyState === "complete";'));
      await new Promise((resolve) => setTimeout(resolve, 1200));
      const seen = await run(`return {
        lang: document.documentElement.lang,
        subscribe: !document.getElementById("subscribe")?.hidden,
        wide: document.documentElement.scrollWidth - innerWidth,
        width: innerWidth,
        envelope: !!document.querySelector(".envelope-card"),
        errors: window.__errors || [],
      };`);
      const shot = await wd(driver, 'GET', `/session/${sessionId}/screenshot`);
      writeFileSync(join(results, `webkit-free-${code}-${size}.png`), Buffer.from(shot, 'base64'));
      if (seen.lang !== code) problems.push(`${code} ${size}: the page is in «${seen.lang}»`);
      if (seen.subscribe) problems.push(`${code} ${size}: «Subscribe» shows on a free site`);
      if (seen.wide > 1) problems.push(`${code} ${size}: ${seen.wide}px wider than the ${seen.width}px window`);
      if (seen.envelope) problems.push(`${code} ${size}: the ПриватБанк envelope shows on a free site`);
      if (seen.errors.length) problems.push(`${code} ${size}: ${seen.errors.join('; ')}`);
      for (const item of await run(UNNAMED)) problems.push(`${code} ${size}: a control without a name: ${item}`);
      for (const item of await run(LOW_CONTRAST)) problems.push(`${code} ${size}: text hard to read: ${item}`);
      // The window manager may keep a window wider than asked; the report says what was tried.
      widths.push(`${code} ${size}: ${seen.width}px`);
    }
    // The other public pages on the phone: in the right language, no sideways scrolling, no errors.
    await wd(driver, 'POST', `/session/${sessionId}/window/rect`, { width: SIZES.phone[0], height: SIZES.phone[1] });
    for (const path of PAGES) {
      await wd(driver, 'POST', `/session/${sessionId}/url`, { url: `${base}${path}` });
      await run(WATCH);
      await until(`${code} ${path}`, async () => run('return document.readyState === "complete";'));
      await new Promise((resolve) => setTimeout(resolve, 900));
      const seen = await run('return { lang: document.documentElement.lang, wide: document.documentElement.scrollWidth - innerWidth, prompts: document.querySelectorAll("#prompts .list-row").length, heading: document.querySelector("h1")?.textContent, errors: window.__errors || [] };');
      // The help page: its whole text, and the AI requests under it, in the reader's language.
      if (path === '/help' && (seen.prompts !== 8 || seen.heading !== (code === 'uk' ? 'Довідка з налаштування' : 'Setup help'))) problems.push(`${code} /help: «${seen.heading}» with ${seen.prompts} AI requests`);
      if (seen.wide > 1) {
        const shot = await wd(driver, 'GET', `/session/${sessionId}/screenshot`);
        writeFileSync(join(results, `webkit-phone-${code}${path.replace('/', '-')}.png`), Buffer.from(shot, 'base64'));
        problems.push(`${code} ${path}: ${seen.wide}px wider than the window`);
      }
      if (seen.lang && seen.lang !== code) problems.push(`${code} ${path}: the page is in «${seen.lang}»`);
      if (seen.errors.length) problems.push(`${code} ${path}: ${seen.errors.join('; ')}`);
      for (const item of await run(UNNAMED)) problems.push(`${code} ${path}: a control without a name: ${item}`);
      for (const item of await run(LOW_CONTRAST)) problems.push(`${code} ${path}: text hard to read: ${item}`);
    }
    // The owner's panel and the stream studio on the phone, once: they are the same in both languages.
    if (code === 'uk') {
      const signedIn = await wd(driver, 'POST', `/session/${sessionId}/execute/async`, {
        script: 'fetch("/api/v1/login", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ password: arguments[0] }) }).then((r) => arguments[1](r.status));',
        args: [password],
      });
      check(signedIn === 200, `the owner's sign-in: ${signedIn}`);
      for (const hash of [...PANEL.map((section) => `/admin${section}`), '/studio', '/tts-overlay']) {
        await wd(driver, 'POST', `/session/${sessionId}/url`, { url: `${base}${hash}` });
        await run(WATCH);
        await until(`the panel ${hash}`, async () => run('return document.readyState === "complete" && !!document.querySelector(".card, main");'));
        await new Promise((resolve) => setTimeout(resolve, 900));
        // What counts is whether the page itself moves sideways: a row that scrolls in its own box is fine.
        const seen = await run(`scrollTo(10000, scrollY); const moved = scrollX; scrollTo(0, scrollY);
          return { wide: moved, errors: window.__errors || [] };`);
        if (seen.wide > 1) {
          // Which top part of the page makes it wide: hide each in turn and measure again.
          const parts = await run(`const found = [];
            const wide = () => { scrollTo(10000, scrollY); const x = scrollX; scrollTo(0, scrollY); return x; };
            const walk = (box, depth) => {
              for (const child of box.children) {
                const before = child.style.display;
                child.style.display = 'none';
                const narrow = wide() <= 1;
                child.style.display = before;
                if (narrow) {
                  found.push(child.tagName.toLowerCase() + (typeof child.className === 'string' && child.className ? '.' + child.className.trim().split(/\\s+/).join('.') : '') + ' «' + (child.textContent || '').trim().slice(0, 30) + '»');
                  if (depth < 8) walk(child, depth + 1);
                  return;
                }
              }
            };
            walk(document.body, 0);
            return found.join(' > ');`);
          problems.push(`${hash}: the part that makes it wide: ${parts}`);
          await run('scrollTo(10000, scrollY);');
          const shot = await wd(driver, 'GET', `/session/${sessionId}/screenshot`);
          writeFileSync(join(results, `webkit-phone${hash.replace(/[/#]/g, '-')}.png`), Buffer.from(shot, 'base64'));
          problems.push(`${hash}: ${seen.wide}px wider than the window`);
        }
        if (seen.errors.length) problems.push(`${hash}: ${seen.errors.join('; ')}`);
      }
    }
  } finally {
    await wd(driver, 'DELETE', `/session/${sessionId}`).catch(() => {});
  }
  return problems;
}

async function main() {
  startProcess(children, process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast'), ['serve', '--config', configPath], { env: { ...process.env, RUST_LOG: 'warn' } });
  await until('the server', async () => (await fetch(`${base}/healthz`)).ok);
  await freeSite();
  const problems = [...await language('uk', port + 1), ...await language('en', port + 2)];
  check(problems.length === 0, `the free site in WebKit:\n${problems.join('\n')}`);
  console.log(`Безплатний сайт у WebKitGTK на телефоні й комп'ютері обома мовами: усе гаразд (${widths.join(', ')}).`);
}

try {
  await main();
} catch (error) {
  console.error(`webkit phone: ${error.message}`);
  process.exitCode = 1;
} finally {
  for (const child of children) child.kill('SIGKILL');
  rmSync(dataDir, { recursive: true, force: true });
}
