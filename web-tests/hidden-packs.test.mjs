// The list of sticker packs a viewer hid for themselves (В-772).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { hiddenPacks, hidePack, showPack, MAX_HIDDEN } from '../web/assets/hidden-packs.js';

function memory(initial = {}) {
  const data = { ...initial };
  return { getItem: (key) => (key in data ? data[key] : null), setItem: (key, value) => { data[key] = String(value); }, data };
}

test('a hidden pack is remembered and shown again', () => {
  const storage = memory();
  assert.deepEqual(hiddenPacks(storage), []);
  hidePack('a', storage);
  hidePack('b', storage);
  hidePack('a', storage);
  assert.deepEqual(hiddenPacks(storage), ['b', 'a']);
  showPack('b', storage);
  assert.deepEqual(hiddenPacks(storage), ['a']);
});

test('the list keeps the most recently hidden packs', () => {
  const storage = memory();
  for (let n = 0; n < MAX_HIDDEN + 3; n += 1) hidePack(`p${n}`, storage);
  const list = hiddenPacks(storage);
  assert.equal(list.length, MAX_HIDDEN);
  assert.equal(list[0], 'p3');
  assert.equal(list.at(-1), `p${MAX_HIDDEN + 2}`);
});

test('a broken or blocked storage does not break the chat', () => {
  assert.deepEqual(hiddenPacks(memory({ 'syrnyk-hidden-packs-v1': 'not json' })), []);
  assert.deepEqual(hiddenPacks(memory({ 'syrnyk-hidden-packs-v1': '[1, "x", null, ""]' })), ['x']);
  const blocked = { getItem: () => { throw new Error('blocked'); }, setItem: () => { throw new Error('blocked'); } };
  assert.deepEqual(hiddenPacks(blocked), []);
  assert.deepEqual(hidePack('a', blocked), ['a']);
});
