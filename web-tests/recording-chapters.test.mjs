// Which chapter of a recording is on the screen (web/assets/recording-chapters.js).
import assert from 'node:assert/strict';
import test from 'node:test';

globalThis.document ??= { documentElement: { lang: 'uk' }, querySelector: () => null, cookie: '' };
globalThis.localStorage ??= { getItem: () => null, setItem: () => {} };
const { chapterAt, chapterLines } = await import('../web/assets/recording-chapters.js');

test('a chapter lasts until the next one begins', () => {
  const chapters = [{ at: 30 }, { at: 600 }, { at: 1200.5 }];
  assert.deepEqual([0, 29, 30, 599, 600, 1200.4, 9000].map((time) => chapterAt(chapters, time)), [-1, -1, 0, 0, 1, 2, 2]);
  assert.equal(chapterAt([], 5), -1);
});

test('the copied list starts at 0:00, as YouTube wants', () => {
  assert.equal(chapterLines([{ at: 0, game: true, name: 'Hitman' }, { at: 3725.9, game: false, name: 'перша перемога' }]), '0:00 Hitman\n1:02:05 перша перемога');
  assert.match(chapterLines([{ at: 95, game: true, name: 'Stalker' }]), /^0:00 [^\n]+\n1:35 Stalker$/);
  assert.equal(chapterLines([]), '');
});
