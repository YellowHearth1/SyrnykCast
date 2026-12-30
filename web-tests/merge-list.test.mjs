// A list saved whole keeps what was saved elsewhere since the page read it (web/assets/admin-ui.js).
import assert from 'node:assert/strict';
import test from 'node:test';

globalThis.document ??= { documentElement: { lang: 'uk' }, querySelector: () => null, cookie: '' };
const { mergeList } = await import('../web/assets/admin-ui.js');

const item = (name, text = '') => ({ name, text });
const key = (entry) => entry.name;

test('what another tab added, changed or removed stays so', () => {
  const base = [item('a'), item('b'), item('c')];
  const mine = [item('a', 'here'), item('b'), item('c'), item('new here')];
  const now = [item('a'), item('b', 'there'), item('new there')];
  assert.deepEqual(mergeList(base, mine, now, key), [item('a', 'here'), item('b', 'there'), item('new here'), item('new there')]);
});

test('what was removed or renamed here does not come back', () => {
  const base = [item('a'), item('b')];
  assert.deepEqual(mergeList(base, [item('renamed')], base, key), [item('renamed')]);
  assert.deepEqual(mergeList(base, [], base, key), []);
});

test('without changes elsewhere the list is saved as it is here, in its order', () => {
  const base = [item('a'), item('b')];
  assert.deepEqual(mergeList(base, [item('b'), item('a', 'x')], base, key), [item('b'), item('a', 'x')]);
  assert.deepEqual(mergeList(['one', 'two'], ['two', 'mine'], ['one', 'two', 'theirs']), ['two', 'mine', 'theirs']);
});
