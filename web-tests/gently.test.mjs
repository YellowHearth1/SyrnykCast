// News every page hears at once (`gently` in `web/assets/common.js`).
import { test, mock } from 'node:test';
import assert from 'node:assert/strict';

globalThis.document = { querySelector: () => null, documentElement: { lang: 'uk', dataset: {} }, addEventListener() {} };
globalThis.localStorage = { getItem: () => null, setItem() {} };
const { gently } = await import('../web/assets/common.js');

test('a flood of votes asks at most once in a pause and the last vote is not lost', () => {
  mock.timers.enable({ apis: ['setTimeout'] });
  let clock = 0;
  mock.method(performance, 'now', () => clock);
  mock.method(Math, 'random', () => 0.5);
  const pass = (ms) => { for (let i = 0; i < ms; i += 10) { clock += 10; mock.timers.tick(10); } };
  let asked = 0;
  const moved = gently(() => { asked += 1; }, 1000, 2000);
  moved();
  assert.equal(asked, 0);
  pass(500);
  assert.equal(asked, 1);
  // A vote every 100 ms for ten seconds: one question in 2.5 s instead of a hundred.
  for (let i = 0; i < 100; i += 1) { moved(); pass(100); }
  assert.equal(asked, 5);
  moved();
  pass(5000);
  assert.equal(asked, 6);
  pass(5000);
  assert.equal(asked, 6);
  mock.reset();
  mock.timers.reset();
});
