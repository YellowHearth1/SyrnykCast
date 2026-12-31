// The players' keys never get in the way of typing, lists, buttons and the browser's own keys.
import assert from 'node:assert/strict';
import test from 'node:test';

globalThis.document = { body: { closest: () => null } };
const { forPlayer } = await import('../web/assets/player-keys.js');

/** A focused element: `inside` lists what it is or stands in, as `closest` would find it. */
const focused = (...inside) => ({ closest: (selector) => (selector.split(', ').some((one) => inside.includes(one)) ? {} : null) });
const pressed = (code, target = globalThis.document.body, more = {}) => forPlayer({ code, target, ...more }, '#player');

test('the page itself and the player take the keys', () => {
  assert.equal(pressed('KeyM'), true);
  assert.equal(pressed('Space'), true);
  assert.equal(pressed('KeyF', focused('#player', 'button')), true);
});

test('writing, choosing and other parts of the page keep their keys', () => {
  assert.equal(pressed('KeyM', focused('textarea')), false);
  assert.equal(pressed('KeyK', focused('#player', 'select')), false);
  assert.equal(pressed('KeyF', focused('a')), false, 'a link in the chat');
});

test('a focused button takes the space bar and a slider takes the arrows', () => {
  assert.equal(pressed('Space', focused('#player', 'button')), false);
  assert.equal(pressed('ArrowLeft', focused('#player', 'input')), false);
  assert.equal(pressed('KeyJ', focused('#player', 'input')), true);
});

test('the browser keeps its own shortcuts, and a held key only winds', () => {
  assert.equal(pressed('KeyF', undefined, { ctrlKey: true }), false);
  assert.equal(pressed('KeyM', undefined, { altKey: true }), false);
  assert.equal(pressed('KeyM', undefined, { repeat: true }), false);
  assert.equal(pressed('ArrowRight', undefined, { repeat: true }), true);
  assert.equal(pressed('KeyK', undefined, { defaultPrevented: true }), false);
});
