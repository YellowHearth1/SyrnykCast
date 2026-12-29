// Where a card under the stream goes (web/assets/about-tiles.js), without a browser.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { columnsOf, placeInOrder } from '../web/assets/about-tiles.js';

test('a card without a place of its own stands with its card', () => {
  const order = ['panel:p2', 'support_board', 'channel', 'site_qr'];
  assert.equal(placeInOrder('panel:p2', order), 0);
  assert.equal(placeInOrder('jar', order), 1);
  assert.equal(placeInOrder('panel:p1', order), 2);
  assert.equal(placeInOrder('rules', order), 2);
  assert.equal(placeInOrder('jar', ['jar', ...order]), 0);
  // «Підтримайте оборону України» keeps its own first-or-last choice, whatever the list says.
  assert.equal(placeInOrder('support_ukraine', ['channel', 'support_ukraine']), -1);
  assert.equal(placeInOrder('support_ukraine', order, true), 1000);
  assert.equal(placeInOrder('anything', []), 0);
});

test('a card never leaves the twelve columns', () => {
  assert.deepEqual(columnsOf(undefined, false), { width: 4, start: 0 });
  assert.deepEqual(columnsOf(undefined, true), { width: 12, start: 0 });
  assert.deepEqual(columnsOf({ width: 6, start: 7 }, false), { width: 6, start: 7 });
  assert.deepEqual(columnsOf({ width: 0, start: 9 }, false), { width: 4, start: 9 });
  // A panel «На всю ширину» with a column of its own has no room there: the width wins.
  assert.deepEqual(columnsOf({ width: 0, start: 5 }, true), { width: 12, start: 0 });
});
