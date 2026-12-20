// Checks the screen-reading part of the latency page with two pictures of known delay.
// Run after starting a server: node latency-capture.mjs BASE_URL
import { chromium } from 'playwright-core';

const base = process.argv[2];
const OWN_DELAY_MS = 200;
const SECOND_DELAY_MS = 1700;
const ALLOWED_ERROR_MS = 120;

const browser = await chromium.launch({
  executablePath: process.env.CHROMIUM || '/usr/bin/chromium',
  args: ['--auto-accept-this-tab-capture', '--auto-select-tab-capture-source-by-title=Тест затримки', '--enable-usermedia-screen-capturing'],
});
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
  await page.goto(`${base}/latency?second=self&delay=0`);
  await page.evaluate(async ([ownDelay, secondDelay]) => {
    const { BAND_HEIGHT, BAND_TOP, COLUMNS, encodeCells } = await import('/assets/latency-code.js');
    const add = (selector, delay) => {
      const canvas = Object.assign(document.createElement('canvas'), { width: 960, height: 540 });
      canvas.style.cssText = 'position:absolute;inset:0;width:100%;height:100%;z-index:2';
      document.querySelector(selector).append(canvas);
      const context = canvas.getContext('2d', { alpha: false });
      const draw = () => {
        context.fillStyle = '#222'; context.fillRect(0, 0, 960, 540);
        encodeCells(Date.now() - delay).forEach((bit, column) => {
          context.fillStyle = bit ? '#fff' : '#000';
          context.fillRect(Math.round((column * 960) / COLUMNS), 540 * BAND_TOP, Math.ceil(960 / COLUMNS), 540 * BAND_HEIGHT);
        });
        requestAnimationFrame(draw);
      };
      draw();
    };
    add('#own-frame', ownDelay);
    add('#second-frame', secondDelay);
    document.querySelector('#capture').disabled = false;
  }, [OWN_DELAY_MS, SECOND_DELAY_MS]);
  await page.click('#capture');
  await page.waitForFunction(() => document.querySelector('#verdict').textContent !== '', null, { timeout: 20000 });
  await page.waitForTimeout(3000);
  const cells = await page.$$eval('#stats tr', (rows) => rows.map((row) => [...row.children].map((cell) => cell.textContent)));
  const seconds = (text) => Number.parseFloat(text) * 1000;
  const own = seconds(cells[1][1]);
  const second = seconds(cells[2][1]);
  const difference = second - own;
  console.log(JSON.stringify({ ownMs: own, secondMs: second, differenceMs: difference, verdict: await page.textContent('#verdict') }));
  if (Math.abs(difference - (SECOND_DELAY_MS - OWN_DELAY_MS)) > ALLOWED_ERROR_MS) throw new Error('the measured difference is wrong');
} finally {
  await browser.close();
}
