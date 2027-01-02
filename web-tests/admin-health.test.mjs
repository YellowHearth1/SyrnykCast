// The scales and gaps of the charts in «Стан сервера» (`web/assets/admin-health.js`).
import { test } from 'node:test';
import assert from 'node:assert/strict';

globalThis.document = { querySelector: () => null, documentElement: { lang: 'uk', dataset: {} }, addEventListener() {} };
globalThis.localStorage = { getItem: () => null, setItem() {} };
const { clockTrouble, niceTop, pieces } = await import('../web/assets/admin-health.js');

test('the top of a scale is a round number above the highest value', () => {
  assert.deepEqual([0, 1, 1.1, 4.2, 5, 6_300_000, 17_000_000].map(niceTop), [1, 1, 2, 5, 5, 10_000_000, 20_000_000]);
  assert.equal(niceTop(NaN), 1);
});

test('a pause and an unknown value break the line instead of joining over them', () => {
  const at = (seconds, value = 1) => ({ at: seconds * 1000, value });
  const sizes = (points) => pieces(points, 30_000).map((piece) => piece.length);
  assert.deepEqual(sizes([at(0), at(10), at(20)]), [3]);
  assert.deepEqual(sizes([at(0), at(10), at(100), at(110)]), [2, 2]);
  assert.deepEqual(sizes([at(0), at(10, null), at(20), at(30, 0)]), [1, 2]);
  assert.deepEqual(sizes([at(0, null), at(10, null)]), []);
  assert.deepEqual(sizes([]), []);
});

test('a wrong clock of the server is named, and a right one is not', () => {
  const now = 1_800_000_000_000;
  const wrong = (off_s) => clockTrouble({ troubles: ['clock'], clock: { off_s }, now }, now)[0];
  assert.match(wrong(-7_500), /відстає на 2 год 5 хв/);
  assert.match(wrong(45), /поспішає на 45 с/);
  assert.match(wrong(null), /зовсім не той час/);
  assert.equal(clockTrouble({ troubles: [], clock: { off_s: 2 }, now }, now), null);
});

test('before the server knows the time, the browser compares its own clock', () => {
  const now = 1_800_000_000_000;
  assert.match(clockTrouble({ troubles: [], clock: null, now }, now - 300_000)[0], /розходяться на 5 хв/);
  assert.equal(clockTrouble({ troubles: [], clock: null, now }, now - 20_000), null);
  // The server's clock is right, so this device's is not, and its owner sees that elsewhere.
  assert.equal(clockTrouble({ troubles: [], clock: { off_s: 0 }, now }, now - 300_000), null);
  assert.equal(clockTrouble({ looks: [] }, now), null);
});
