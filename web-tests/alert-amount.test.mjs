// A support alert's variation is picked by the whole amount of the donation (В-278).
import assert from 'node:assert/strict';
import test from 'node:test';
import { amountCount } from '../web/assets/alert-amount.js';

test('the whole number of an amount is read in any common spelling', () => {
  assert.equal(amountCount('100 ₴'), 100);
  assert.equal(amountCount('1 000,50 грн'), 1000);
  assert.equal(amountCount('1\u00a0250 UAH'), 1250);
  assert.equal(amountCount('$5.00'), 5);
  assert.equal(amountCount('€3'), 3);
  assert.equal(amountCount('500 бітів'), 500);
});

test('no number counts as nothing', () => {
  assert.equal(amountCount(''), 0);
  assert.equal(amountCount('без суми'), 0);
  assert.equal(amountCount(undefined), 0);
});

test('only the first number counts, and a typo-sized one counts as nothing', () => {
  assert.equal(amountCount('12 з 30'), 12);
  assert.equal(amountCount('99999999999999999999 ₴'), 0);
});
