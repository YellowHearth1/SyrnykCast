// The most used items of a menu (web/assets/frequent.js, В-638): the ones the server names come
// first in its order, the rest keep the streamer's order, nothing is shown twice or lost.
import assert from 'node:assert/strict';
import test from 'node:test';
import { frequent, splitFrequent } from '../web/assets/frequent.js';

const rewards = ['song', 'water', 'hat', 'dance'].map((id) => ({ id }));
const ids = (items) => items.map((item) => item.id);
const byId = (item) => item.id;

test('the most used come first in the order of use, the rest in the streamer\'s order', () => {
  const { top, rest } = splitFrequent(rewards, ['hat', 'song'], byId);
  assert.deepEqual(ids(top), ['hat', 'song']);
  assert.deepEqual(ids(rest), ['water', 'dance']);
});

test('items the streamer removed since are skipped', () => {
  const { top, rest } = splitFrequent(rewards, ['gone', 'dance'], byId);
  assert.deepEqual(ids(top), ['dance']);
  assert.deepEqual(ids(rest), ['song', 'water', 'hat']);
});

test('without use, or for a guest, nothing moves', () => {
  for (const keys of [[], null, undefined]) {
    const { top, rest } = splitFrequent(rewards, keys, byId);
    assert.deepEqual(top, []);
    assert.deepEqual(ids(rest), ids(rewards));
  }
});

test('a guest asks the server nothing', async () => {
  assert.equal(await frequent({ viewer: null }), null);
});
