// OBS Browser Source: draws the current server time into every frame.
import { BAND_HEIGHT, BAND_TOP, COLUMNS, encodeCells } from './latency-code.js';
import { serverClockOffset } from './latency-clock.js';

const canvas = document.querySelector('#code');
const context = canvas.getContext('2d', { alpha: false });
let offset = 0;

function draw() {
  const now = Date.now() + offset;
  const { width, height } = canvas;
  context.fillStyle = '#15171c';
  context.fillRect(0, 0, width, height);
  const top = Math.round(height * BAND_TOP);
  const bandHeight = Math.round(height * BAND_HEIGHT);
  encodeCells(now).forEach((bit, column) => {
    const left = Math.round((column * width) / COLUMNS);
    const right = Math.round(((column + 1) * width) / COLUMNS);
    context.fillStyle = bit ? '#ffffff' : '#000000';
    context.fillRect(left, top, right - left, bandHeight);
  });
  context.fillStyle = '#ffc83d';
  context.font = '700 92px monospace';
  context.textAlign = 'center';
  context.fillText(new Date(now).toISOString().slice(11, 23), width / 2, top - 80);
  context.font = '40px sans-serif';
  context.fillStyle = '#ffffff';
  context.fillText('Тест затримки SyrnykCast', width / 2, top + bandHeight + 100);
  requestAnimationFrame(draw);
}

serverClockOffset().then((value) => { offset = value; }).catch(() => {});
requestAnimationFrame(draw);
