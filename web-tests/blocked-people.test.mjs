// The list of people a viewer blocked for themselves (В-772).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { blockedPeople, blockPerson, personKey, unblockPerson, MAX_BLOCKED } from '../web/assets/blocked-people.js';

function memory(initial = {}) {
  const data = { ...initial };
  return { getItem: (key) => (key in data ? data[key] : null), setItem: (key, value) => { data[key] = String(value); } };
}

test('a site person is blocked by their id, a platform author by the account', () => {
  assert.equal(personKey({ person_id: 'abc', platform: 'twitch', author_id: '42' }), 'person:abc');
  assert.equal(personKey({ platform: 'twitch', author_id: '42' }), 'twitch:42');
  assert.equal(personKey({ platform: 'twitch' }), null);
});

test('blocking and unblocking keep one entry per person with the latest name', () => {
  const storage = memory();
  blockPerson('person:a', 'Олена', storage);
  blockPerson('twitch:1', 'troll', storage);
  blockPerson('person:a', 'Олена2', storage);
  assert.deepEqual(blockedPeople(storage), [{ key: 'twitch:1', name: 'troll' }, { key: 'person:a', name: 'Олена2' }]);
  unblockPerson('twitch:1', storage);
  assert.deepEqual(blockedPeople(storage), [{ key: 'person:a', name: 'Олена2' }]);
});

test('the list is bounded and survives broken storage', () => {
  const storage = memory();
  for (let n = 0; n < MAX_BLOCKED + 2; n += 1) blockPerson(`person:${n}`, 'x', storage);
  const list = blockedPeople(storage);
  assert.equal(list.length, MAX_BLOCKED);
  assert.equal(list[0].key, 'person:2');
  assert.deepEqual(blockedPeople(memory({ 'syrnyk-blocked-people-v1': '{' })), []);
  assert.deepEqual(blockedPeople(memory({ 'syrnyk-blocked-people-v1': '[{"key":""},{"key":"a","name":5}]' })), [{ key: 'a', name: '' }]);
  const blocked = { getItem: () => { throw new Error('blocked'); }, setItem: () => { throw new Error('blocked'); } };
  assert.deepEqual(blockPerson('a', 'b', blocked), [{ key: 'a', name: 'b' }]);
});
