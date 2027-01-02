// What the panel says of a page for OBS: where it is open now (`web/assets/admin-obs-pages.js`).
import { test } from 'node:test';
import assert from 'node:assert/strict';

globalThis.document = { querySelector: () => null, documentElement: {} };
const { fromElsewhere, whereOpen } = await import('../web/assets/admin-obs-pages.js');

test('a page in OBS is fine, and two sources with sound are named', () => {
  assert.deepEqual(whereOpen({ obs: 1, obs_elsewhere: 0, browser: 2 }), { good: true, mark: 'В OBS', text: 'Сторінку відкрито в OBS.' });
  assert.equal(whereOpen({ obs: 2 }).text, 'Сторінку відкрито в OBS у 2 джерелах.');
  assert.match(whereOpen({ obs: 2 }, { sound: true }).text, /звук двічі/);
  assert.match(whereOpen({ obs: 21 }).text, /у 21 джерелі\./);
  assert.match(whereOpen({ obs: 11 }).text, /у 11 джерелах\./);
});

test('a page that is open nowhere, or only where nobody sees it on the stream, says so', () => {
  assert.equal(whereOpen(undefined).mark, 'Не відкрито');
  assert.equal(whereOpen({ obs: 0, obs_elsewhere: 0, browser: 1 }).mark, 'Лише в браузері');
  // The pages are open to everyone, so an OBS somewhere else may be a stranger's.
  assert.match(whereOpen({ obs: 0, obs_elsewhere: 1, browser: 0 }).text, /з іншої мережі.*не ваш OBS/);
});

test('the owner at localhost gets the address that works from another computer', () => {
  const site = 'https://stream.example.ua';
  assert.equal(fromElsewhere('http://localhost:8081/alerts?kinds=raid', site), `${site}/alerts?kinds=raid`);
  assert.equal(fromElsewhere(`${site}/alerts`, site), null);
  assert.equal(fromElsewhere('http://localhost:8081/alerts', 'http://localhost:8080'), null, 'a site that is not on the internet yet');
});

test('reading the chat aloud works in a browser too', () => {
  assert.equal(whereOpen({ browser: 1 }, { browser: true }).good, true);
});
