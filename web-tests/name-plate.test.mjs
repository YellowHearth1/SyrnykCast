// The page's twin of `syrnyk_core::name_plate` must give the same answers as the server, on the
// same examples as its Rust tests.
import assert from 'node:assert/strict';
import test from 'node:test';
import { outlineFor, paintedColours, shownPlate } from '../web/assets/name-plate.js';

const RAINBOW = ['#ef4444', '#facc15', '#22c55e', '#3b82f6'];

test('a white name on a white plate is refused', () => {
  assert.equal(outlineFor(['#ffffff'], ['#ffffff']), 'refused');
  assert.equal(outlineFor(['#f4f4f4', '#ffffff'], ['#fafafa']), 'refused');
});

test('a strong contrast needs no outline', () => {
  assert.equal(outlineFor(['#ffffff'], ['#000000']), null);
  assert.equal(outlineFor(['#1a1a2e'], ['#ffd166']), null);
});

test('a weak contrast gets the outline that stands out', () => {
  assert.equal(outlineFor(['#cccccc'], ['#ffffff']), '#000000');
  assert.equal(outlineFor(['#5a5a5a'], ['#10105a']), '#ffffff');
});

test('a rainbow name on a rainbow plate reads with an outline', () => {
  assert.match(outlineFor(RAINBOW, RAINBOW), /^#(000000|ffffff)$/);
});

test('malformed colours give no answer', () => {
  assert.equal(outlineFor([], ['#ffffff']), undefined);
  assert.equal(outlineFor(['#000000', '#111111', '#222222', '#333333', '#444444'], ['#ffffff']), undefined);
  assert.equal(outlineFor(['red'], ['#ffffff']), undefined);
});

test('a name without colour or lost on the plate is painted to read', () => {
  assert.deepEqual(shownPlate({ colours: ['#fde68a'] }, []), { shape: 'square', colours: ['#fde68a'], text: '#000000', outline: undefined });
  assert.equal(shownPlate({ colours: ['#1e1b4b'] }, []).text, '#ffffff');
  assert.equal(shownPlate({ colours: ['#ffffff'] }, ['#fefefe']).text, '#000000');
  const own = shownPlate({ shape: 'round', colours: ['#cccccc'] }, ['#ffffff']);
  assert.deepEqual(own, { shape: 'round', colours: ['#cccccc'], outline: '#000000' });
  assert.equal(shownPlate({ colours: ['nope'] }, []), null);
});

test('a gradient name is painted with its zones, else with its colour', () => {
  assert.deepEqual(paintedColours('#123456', { zones: ['#000000', '#ffffff'] }), ['#000000', '#ffffff']);
  assert.deepEqual(paintedColours('#123456', null), ['#123456']);
  assert.deepEqual(paintedColours(null, null), []);
});
