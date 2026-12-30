// The scales and gaps of the charts in «Стан сервера» (`web/assets/admin-health.js`).
import { test } from 'node:test';
import assert from 'node:assert/strict';

globalThis.document = { querySelector: () => null, documentElement: { lang: 'uk', dataset: {} }, addEventListener() {} };
globalThis.localStorage = { getItem: () => null, setItem() {} };
const { niceTop, pieces } = await import('../web/assets/admin-health.js');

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
