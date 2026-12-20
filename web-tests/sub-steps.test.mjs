// Subscriber badges by months (web/assets/sub-steps.js, В-694): one default badge, the owner's
// picture of a step, or the picture of the nearest lower step that has one.
import assert from 'node:assert/strict';
import test from 'node:test';
import { SUB_STEP_MONTHS, stepPicture } from '../web/assets/sub-steps.js';

test('without pictures every step shows the default badge', () => {
  for (let step = 0; step < SUB_STEP_MONTHS.length; step += 1) {
    assert.equal(stepPicture([], step), null);
    assert.equal(stepPicture(undefined, step), null);
    assert.equal(stepPicture(Array(8).fill(null), step), null);
  }
});

test('a step shows its own picture', () => {
  assert.equal(stepPicture(['a', 'b', 'c'], 1), 'b');
  assert.equal(stepPicture([null, null, null, 'six'], 3), 'six');
});

test('a step without a picture shows the nearest lower step that has one', () => {
  const images = ['first', null, 'three', null, null, 'twelve', null, null];
  assert.deepEqual([0, 1, 2, 3, 4, 5, 6, 7].map((step) => stepPicture(images, step)),
    ['first', 'first', 'three', 'three', 'three', 'twelve', 'twelve', 'twelve']);
});

test('lower steps never borrow from higher ones', () => {
  const images = [null, null, null, null, null, null, null, 'two years'];
  assert.deepEqual([0, 3, 6].map((step) => stepPicture(images, step)), [null, null, null]);
  assert.equal(stepPicture(images, 7), 'two years');
});

test('steps above the last one show the last step', () => {
  assert.equal(stepPicture(['a', null, null, null, null, null, null, 'top'], 42), 'top');
  assert.equal(SUB_STEP_MONTHS.length, 8);
});
