import assert from 'node:assert/strict';
import test from 'node:test';
import { COLUMNS, columnsFromPixels, crc8, decodeCells, encodeCells, latencyFrom } from '../web/assets/latency-code.js';

const brightness = (cells) => cells.map((bit) => (bit ? 235 : 16));

test('CRC-8 matches the published check value', () => {
  assert.equal(crc8([...'123456789'].map((c) => c.charCodeAt(0))), 0xf4);
});

test('time codes survive a round trip', () => {
  for (const ms of [0, 1, 1794996433000, 2 ** 32 - 1, 2 ** 32 + 5]) {
    assert.equal(decodeCells(brightness(encodeCells(ms))), ms % 2 ** 32);
  }
});

test('every single damaged column is rejected or still decodes correctly', () => {
  const ms = 1794996433123;
  const clean = brightness(encodeCells(ms));
  for (let index = 0; index < COLUMNS; index += 1) {
    const damaged = [...clean];
    damaged[index] = damaged[index] > 100 ? 16 : 235;
    assert.equal(decodeCells(damaged), null, `column ${index}`);
  }
});

test('flat or wrongly sized pictures are not read as time', () => {
  assert.equal(decodeCells(Array(COLUMNS).fill(128)), null);
  assert.equal(decodeCells([1, 2, 3]), null);
});

test('columns are read from RGBA pixels', () => {
  const [width, height] = [480, 24];
  const cells = encodeCells(1794996433123);
  const pixels = new Uint8ClampedArray(width * height * 4);
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      const value = cells[Math.floor((x * COLUMNS) / width)] ? 230 : 20;
      pixels.set([value, value, value, 255], (y * width + x) * 4);
    }
  }
  assert.equal(decodeCells(columnsFromPixels(pixels, width, height)), 1794996433123 % 2 ** 32);
});

test('latency works across the 32-bit wrap and rejects nonsense', () => {
  assert.equal(latencyFrom(2 ** 32 + 100, 2 ** 32 - 50), 150);
  assert.equal(latencyFrom(1000, 900), 100);
  assert.equal(latencyFrom(1000, 2000), null);
});
