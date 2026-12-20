// On-screen alerts, measured the way the typography skill asks: every text effect with every
// look (plain, outlined, upper case with a shadow, gradient letters with an outline) and names in
// Ukrainian and Latin. Infinite effects are paused and stepped through their cycle; at each step
// no letter of a moving name may touch its neighbour or the punctuation right after it, the text
// keeps even room inside its background, and the card stays on the canvas. Screenshots of the
// worst moments are saved for a look by eye.
// Run after `cargo build -p syrnykcast`:  node alerts-typography.mjs   (FIREFOX=… for Firefox)
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, firefox } from 'playwright-core';
import { check, until, startProcess, watchConsole } from './support.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const engineName = process.env.FIREFOX ? 'firefox' : 'chromium';
const results = join(root, 'web-tests', 'test-results', 'alerts-typography', engineName);
const port = Number(process.env.PORT || (engineName === 'firefox' ? 18470 : 18460));
const base = `http://localhost:${port}`;
/** A stream canvas that is quick to draw; the layout scales with it. */
const CANVAS = { width: 1280, height: 720 };
/** Rounding of sub-pixel layout; anything larger is a real overlap. */
const SLACK = 0.75;
/** Moments of every infinite effect that are measured. */
const STEPS = 16;

const EFFECTS = ['none', 'wave', 'wiggle', 'glow', 'bounce', 'pulse', 'rainbow', 'shake', 'jello', 'typewriter', 'flicker', 'float'];
/** Test strings from the skill: capitals with descenders, Ї and Й, kerning pairs, a hyphen, Latin, an emoji. */
const NAMES = ['ПЕРЕВІРКА', 'Ґанок ЇЖАК Щастя Йосип', 'AVATAR TATA ГАДЮКА', 'Олександра-Анастасія', 'xX_Gamer_Xx', 'Лисичка 🦊'];
/** A colon and an exclamation mark right after the moving name: where collisions show first. */
const TEMPLATE = 'Рейд від {name}: {viewers}!';
const LOOKS = {
  plain: {},
  outline: { stroke: 8, stroke_color: '#000000' },
  upper: { uppercase: true, stroke: 6, stroke_color: '#000000', shadow: 20, shadow_x: 4, shadow_y: 6, shadow_color: '#000000', depth: 3 },
  gradient: { fill: 'gradient', gradient_from: '#ffd700', gradient_to: '#0057b7', gradient_angle: 90, stroke: 6, stroke_color: '#000000' },
};

mkdirSync(results, { recursive: true });
const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-alert-type-'));
const configPath = join(dataDir, 'config.toml');
writeFileSync(configPath, `base_url = "${base}"\nbind = "127.0.0.1:${port}"\ndata_dir = "${join(dataDir, 'data')}"\ntrusted_proxy = false\n[media]\nudp_bind = "127.0.0.1:${port + 109}"\n`);
const children = [];
const problems = [];

/**
 * Builds one card in the page, steps its animations and returns what is wrong plus the step with
 * the smallest gap. Runs in the page.
 */
async function measureCard({ effect, name, look, template, steps, slack }) {
  const render = await import('/assets/alert-render.js');
  const settings = window.alertSettings ||= await (await fetch('/api/v1/alerts/settings')).json();
  const style = render.resolveStyle(settings, 'raid', null);
  style.effect = effect;
  style.template = template;
  style.image = null;
  style.particles = 'none';
  style.screen = 'none';
  style.look = { ...style.look, ...look };
  const place = document.getElementById('typo-place');
  place.replaceChildren();
  render.placeAlerts(place, settings, { position: 'center' });
  const card = await render.buildCard(settings, style, { kind: 'raid', platform: 'twitch', count: 42, values: render.values({ name, count: 42, platform: 'twitch' }) });
  place.append(card);
  await document.fonts.ready;
  const wrong = [];
  const rect = (node) => node.getBoundingClientRect();
  const animations = () => card.getAnimations({ subtree: true });
  // Entrances and the typewriter end; what loops is paused and stepped through.
  for (const animation of animations()) if (animation.effect.getComputedTiming().iterations !== Infinity) animation.finish();
  const loops = animations().filter((animation) => animation.effect.getComputedTiming().iterations === Infinity);
  const cycle = Math.max(1, ...loops.map((animation) => animation.effect.getComputedTiming().duration));
  for (const animation of loops) animation.pause();
  const variable = card.querySelector('.alert-var');
  const title = card.querySelector('.alert-title');
  const body = card.querySelector('.alert-body');
  // The first character after the name: the colon of «… {name}: …».
  const after = () => {
    let node = variable.nextSibling;
    while (node && !(node.textContent || '').trim()) node = node.nextSibling;
    if (!node) return null;
    const text = node.nodeType === Node.TEXT_NODE ? node : node.querySelector('.alert-letter')?.firstChild || node.firstChild;
    if (!text || text.nodeType !== Node.TEXT_NODE) return node.getBoundingClientRect();
    const range = document.createRange();
    const start = text.textContent.search(/\S/);
    range.setStart(text, Math.max(0, start));
    range.setEnd(text, Math.max(0, start) + 1);
    return range.getBoundingClientRect();
  };
  const ink = parseFloat(getComputedStyle(card).getPropertyValue('--alert-stroke')) || 0;
  let worst = { gap: Infinity, step: 0 };
  for (let step = 0; step <= (loops.length ? steps : 0); step += 1) {
    for (const animation of loops) animation.currentTime = 1000 + (cycle * step) / steps;
    const letters = [...variable.querySelectorAll('.alert-letter')];
    // Letters of one word stand side by side; a word may move to the next line as a whole.
    for (let index = 1; index < letters.length; index += 1) {
      if (letters[index].parentElement !== letters[index - 1].parentElement) continue;
      if (!(letters[index - 1].textContent || '').trim() || !(letters[index].textContent || '').trim()) continue;
      const left = rect(letters[index - 1]);
      const right = rect(letters[index]);
      if (Math.abs(left.top - right.top) > left.height / 2) continue;
      const gap = right.left - left.right;
      if (gap < worst.gap) worst = { gap, step, where: `${letters[index - 1].textContent}${letters[index].textContent}` };
      if (gap < -slack) wrong.push(`step ${step}: «${letters[index - 1].textContent}» touches «${letters[index].textContent}» (${gap.toFixed(2)} px)`);
    }
    const mark = after();
    const last = (letters.length ? rect(letters.at(-1)) : rect(variable));
    if (mark && Math.abs(mark.top - last.top) < last.height / 2) {
      const gap = mark.left - last.right;
      if (gap < worst.gap) worst = { gap, step, where: 'name → colon' };
      if (gap < -slack) wrong.push(`step ${step}: the name touches the colon after it (${gap.toFixed(2)} px)`);
    }
  }
  for (const animation of loops) animation.currentTime = 1000;
  // Room around the text inside its background, and the card on the canvas.
  const outer = rect(body);
  const text = rect(title);
  const padding = getComputedStyle(body);
  const roomLeft = text.left - outer.left - parseFloat(padding.borderLeftWidth);
  const roomRight = outer.right - text.right - parseFloat(padding.borderRightWidth);
  if (Math.abs(roomLeft - roomRight) > 2) wrong.push(`uneven room inside the background: ${roomLeft.toFixed(1)} px left, ${roomRight.toFixed(1)} px right`);
  if (text.left < outer.left - slack || text.right > outer.right + slack) wrong.push('the text sticks out of its background');
  const whole = rect(card);
  if (whole.left < -slack || whole.right > innerWidth + slack || whole.top < -slack || whole.bottom > innerHeight + slack) wrong.push('the card leaves the canvas');
  if (ink && roomLeft < ink / 2 - slack) wrong.push('the outline has no room at the edge');
  // For the screenshot: the worst moment stays on screen.
  for (const animation of loops) animation.currentTime = 1000 + (cycle * worst.step) / steps;
  return { wrong, worst: Number.isFinite(worst.gap) ? { ...worst, gap: Math.round(worst.gap * 100) / 100 } : null };
}

async function main() {
  start((process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast')), ['serve', '--config', configPath], { env: { ...process.env, RUST_LOG: 'warn' } });
  await until('the server', async () => (await fetch(`${base}/healthz`)).ok);
  const engine = engineName === 'firefox' ? firefox : chromium;
  const browser = openBrowser = await engine.launch(process.env.FIREFOX ? { executablePath: process.env.FIREFOX } : { executablePath: process.env.CHROMIUM || '/usr/bin/chromium' });
  const page = await browser.newPage({ viewport: CANVAS, locale: 'uk-UA' });
  watchConsole(page, `alerts ${engineName}`, problems);
  await page.goto(`${base}/alerts?sound=0`);
  await page.evaluate(() => { const place = document.createElement('div'); place.id = 'typo-place'; document.body.append(place); });
  const report = { engine: engineName, cards: 0, smallestGap: null, failures: [] };
  const shots = new Set(['wiggle', 'jello', 'shake', 'wave']);
  for (const effect of EFFECTS) {
    for (const [lookName, look] of Object.entries(LOOKS)) {
      for (const name of NAMES) {
        const { wrong, worst } = await page.evaluate(measureCard, { effect, name, look, template: TEMPLATE, steps: STEPS, slack: SLACK });
        report.cards += 1;
        if (worst && (report.smallestGap === null || worst.gap < report.smallestGap.gap)) report.smallestGap = { ...worst, effect, look: lookName, name };
        for (const text of wrong) report.failures.push(`${effect} · ${lookName} · ${name}: ${text}`);
        if (shots.has(effect) && name === NAMES[0]) await page.locator('#typo-place .alert-card').screenshot({ path: join(results, `${effect}-${lookName}.png`) });
      }
    }
  }
  writeFileSync(join(results, 'report.json'), JSON.stringify(report, null, 2));
  console.log(JSON.stringify({ engine: report.engine, cards: report.cards, smallestGap: report.smallestGap, failures: report.failures.length }, null, 2));
  check(report.failures.length === 0, `letters collide or text leaves its room:\n${report.failures.slice(0, 30).join('\n')}`);
  check(problems.length === 0, `browser errors:\n${problems.join('\n')}`);
  await browser.close();
}

/** Closed in `finally` too: an open browser keeps Node running forever after a failed check. */
let openBrowser = null;
const start = (program, args, options) => startProcess(children, program, args, options);

try {
  await main();
} catch (error) {
  console.error(error.message);
  if (problems.length) console.error(problems.join('\n'));
  process.exitCode = 1;
} finally {
  await openBrowser?.close().catch(() => {});
  for (const child of children) child.kill('SIGKILL');
  rmSync(dataDir, { recursive: true, force: true });
}
