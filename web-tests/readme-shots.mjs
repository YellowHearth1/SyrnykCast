// The README's screenshots: the viewer page in several built-in themes, every picture the same size.
// The channel, the names and the messages are invented examples. Run after `cargo build -p syrnykcast`
// with a display, once per language (the page follows the browser's language):
//   LANG=en_US.UTF-8 xvfb-run -a node readme-shots.mjs en
//   LANG=uk_UA.UTF-8 xvfb-run -a node readme-shots.mjs uk
// The pictures go to docs/screenshots/themes/<language>/.
import { mkdtempSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { check, until, startProcess } from './support.mjs';

const language = process.argv[2] === 'uk' ? 'uk' : 'en';
const root = fileURLToPath(new URL('..', import.meta.url));
const out = join(root, 'docs', 'screenshots', 'themes', language);
const port = Number(process.env.PORT || 18780);
const driverPort = port + 1;
const base = `http://localhost:${port}`;
const driver = `http://127.0.0.1:${driverPort}`;
const password = 'довгий пароль для перевірки';
const miniBrowser = process.env.MINIBROWSER || '/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser';
/** Every picture is this size. */
const WIDTH = 1280;
const HEIGHT = 800;
/** The themes shown, in order. */
export const THEMES = ['chornytsia', 'smetana', 'catppuccin-latte', 'catppuccin-frappe', 'catppuccin-macchiato', 'catppuccin-mocha', 'retro', 'suchasna'];

mkdirSync(out, { recursive: true });
const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-shots-'));
const configPath = join(dataDir, 'config.toml');
writeFileSync(configPath, `base_url = "${base}"\nbind = "127.0.0.1:${port}"\ndata_dir = "${join(dataDir, 'data')}"\ntrusted_proxy = false\n[media]\nudp_bind = "127.0.0.1:${port + 109}"\n`);
const children = [];

async function wd(method, path, body) {
  const response = await fetch(`${driver}${path}`, { method, headers: { 'Content-Type': 'application/json' }, body: body === undefined ? undefined : JSON.stringify(body) });
  const answer = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(`${method} ${path}: ${answer.value?.message || response.status}`);
  return answer.value;
}

/** Invented chat lines: who, where from, their badges and colour, and what they wrote. */
const CHAT = {
  en: [
    ['Olena', 'syrnykcast', ['owner'], '', 'Good evening! Today: syrnyky with blueberries, step by step.'],
    ['Taras', 'twitch', ['moderator'], '#3d9be9', 'Hello everyone 👋'],
    ['Marta', 'youtube', ['member'], '#e05b9a', 'How much cottage cheese per serving?'],
    ['Olena', 'syrnykcast', ['owner'], '', '@Marta 500 g for about ten syrnyky'],
    ['Bohdan', 'syrnykcast', [], '#4caf50', 'The crust looks perfect'],
    ['Iryna', 'twitch', ['subscriber'], '#ff9800', 'Saving this recipe!'],
    ['Bot', 'syrnykcast', ['bot'], '', 'Recipe: !recipe · Rules: !rules'],
  ],
  uk: [
    ['Олена', 'syrnykcast', ['owner'], '', 'Добрий вечір! Сьогодні сирники з чорницею, крок за кроком.'],
    ['Тарас', 'twitch', ['moderator'], '#3d9be9', 'Привіт усім 👋'],
    ['Марта', 'youtube', ['member'], '#e05b9a', 'Скільки сиру на одну порцію?'],
    ['Олена', 'syrnykcast', ['owner'], '', '@Марта 500 г приблизно на десять сирників'],
    ['Богдан', 'syrnykcast', [], '#4caf50', 'Скоринка вийшла ідеальна'],
    ['Ірина', 'twitch', ['subscriber'], '#ff9800', 'Зберігаю рецепт!'],
    ['Бот', 'syrnykcast', ['bot'], '', 'Рецепт: !рецепт · Правила: !правила'],
  ],
};

function addChat() {
  const now = Date.now();
  const rows = CHAT[language].map(([name, platform, badges, color, text], index) => [
    `shot-${index}`, platform, `${platform}-${name}`, name, text, now - (CHAT[language].length - index) * 40_000,
    JSON.stringify(badges), color, badges.includes('owner') ? 1 : 0, badges.includes('moderator') ? 1 : 0,
  ]);
  const script = `
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
db.executemany("INSERT INTO messages (id, platform, author_id, author_name, text, sent_at, author_badges, author_color, is_owner, is_moderator) VALUES (?,?,?,?,?,?,?,?,?,?)", json.loads(sys.argv[2]))
db.commit()`;
  const done = spawnSync('python3', ['-c', script, join(dataDir, 'data', 'syrnykcast.db'), JSON.stringify(rows)]);
  check(done.status === 0, `the chat lines: ${done.stderr}`);
}

async function main() {
  startProcess(children, process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast'), ['serve', '--config', configPath], { env: { ...process.env, RUST_LOG: 'warn' } });
  await until('the server', async () => (await fetch(`${base}/healthz`)).ok);
  const headers = { 'Content-Type': 'application/json', Origin: base };
  const code = readFileSync(join(dataDir, 'data', 'setup-code'), 'utf8');
  const setup = await fetch(`${base}/api/v1/setup`, { method: 'POST', headers, body: JSON.stringify({ code, display_name: CHAT[language][0][0], password }) });
  check(setup.ok, `setup: ${setup.status}`);
  const login = await fetch(`${base}/api/v1/login`, { method: 'POST', headers, body: JSON.stringify({ password }) });
  const cookie = login.headers.get('set-cookie').split(';')[0];
  const owner = { ...headers, Cookie: cookie };
  addChat();
  const save = async (change) => {
    const settings = (await (await fetch(`${base}/api/v1/admin/overview`, { headers: owner })).json()).settings;
    Object.assign(settings, change);
    const saved = await fetch(`${base}/api/v1/admin/settings`, { method: 'PUT', headers: owner, body: JSON.stringify(settings) });
    check(saved.ok, `settings: ${saved.status} ${await saved.text()}`);
  };
  await save(language === 'uk'
    ? { site_name: 'Сирникова кухня', stream_title: 'Печемо сирники з чорницею', tagline: 'Готуємо разом щочетверга' }
    : { site_name: 'Syrnyk Kitchen', stream_title: 'Baking syrnyky with blueberries', tagline: 'Cooking together every Thursday' });

  startProcess(children, 'WebKitWebDriver', [`--port=${driverPort}`], { env: process.env });
  await until('the driver', async () => (await fetch(`${driver}/status`).catch(() => null))?.ok);
  const created = await wd('POST', '/session', { capabilities: { alwaysMatch: { 'webkitgtk:browserOptions': { binary: miniBrowser, args: ['--automation'] } } } });
  const session = created.sessionId;
  const js = (script) => wd('POST', `/session/${session}/execute/sync`, { script, args: [] });
  try {
    for (const theme of THEMES) {
      await save({ theme, palette: null });
      // The window's outer size differs from the page's by the frame: set it until the page is exact.
      await wd('POST', `/session/${session}/window/rect`, { width: WIDTH, height: HEIGHT });
      await wd('POST', `/session/${session}/url`, { url: `${base}/` });
      await until('the chat lines', async () => js('return document.querySelectorAll(".msg").length >= 5;'));
      const [innerWidth, innerHeight] = await js('return [innerWidth, innerHeight];');
      await wd('POST', `/session/${session}/window/rect`, { width: WIDTH * 2 - innerWidth, height: HEIGHT * 2 - innerHeight });
      await new Promise((resolve) => setTimeout(resolve, 800));
      const size = await js('return [innerWidth, innerHeight];');
      check(size[0] === WIDTH && size[1] === HEIGHT, `page size ${size} for ${theme}`);
      const file = join(out, `${theme}.png`);
      writeFileSync(file, Buffer.from(await wd('GET', `/session/${session}/screenshot`), 'base64'));
      console.log(`readme shots: ${file}`);
    }
  } finally {
    await wd('DELETE', `/session/${session}`).catch(() => {});
  }
}

main()
  .catch((error) => { console.error(`readme shots: ${error.message}`); process.exitCode = 1; })
  .finally(() => { for (const child of children) child.kill('SIGKILL'); });
