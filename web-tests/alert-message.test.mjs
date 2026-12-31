// A long donation message is cut on the alert in OBS, at a word and never inside an emoji.
import assert from 'node:assert/strict';
import test from 'node:test';
import { ALERT_CHARS, alertWords } from '../web/assets/alert-message.js';

test('a message that fits stays as it is', () => {
  assert.equal(alertWords('На новий мікрофон'), 'На новий мікрофон');
  assert.equal(alertWords(''), '');
  assert.equal(alertWords(undefined), '');
  const full = 'я'.repeat(ALERT_CHARS);
  assert.equal(alertWords(full), full);
});

test('a longer one ends at a word', () => {
  const short = alertWords('слово '.repeat(300));
  assert.ok([...short].length <= ALERT_CHARS);
  assert.match(short, /слово…$/);
});

test('one endless word and a row of emoji are cut between signs', () => {
  assert.equal([...alertWords('я'.repeat(2000))].length, ALERT_CHARS);
  const family = '👩‍👩‍👧';
  const short = alertWords(family.repeat(1000));
  assert.equal(short.slice(0, -1).replaceAll(family, ''), '');
  assert.ok(short.endsWith('…'));
});
