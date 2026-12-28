// Where alerts stand on the scene (В-705): the arithmetic the page for OBS, the previews and the
// constructor share (`web/assets/alert-place.js`).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { FILM_HOME, SCENE, chosenPlace, drawnAt, placeOf, readyPlace, simplePlace } from '../web/assets/alert-place.js';

const card = { width: 600, height: 200 };
/** The edges of a drawn card without a turn. */
const edges = (drawn, size) => {
  const middle = { x: drawn.x + size.width / 2, y: drawn.y + size.height / 2 };
  const half = { x: size.width * drawn.scale / 2, y: size.height * drawn.scale / 2 };
  return { left: middle.x - half.x, right: middle.x + half.x, top: middle.y - half.y, bottom: middle.y + half.y };
};
const near = (seen, wanted, note) => assert.ok(Math.abs(seen - wanted) < 0.01, `${note}: ${seen}, not ${wanted}`);

test('the simple settings and the ready places stand 32 px from the edges', () => {
  assert.deepEqual(simplePlace({ position: 'top', scale: 100 }), { x: 960, y: 32, hold_x: 'middle', hold_y: 'start', scale: 100, rotate: 0 });
  assert.deepEqual(simplePlace({ position: 'bottom', scale: 150 }), { x: 960, y: 1048, hold_x: 'middle', hold_y: 'end', scale: 150, rotate: 0 });
  assert.deepEqual(simplePlace({ position: 'center', scale: 50 }), { x: 960, y: 540, hold_x: 'middle', hold_y: 'middle', scale: 50, rotate: 0 });
  const corner = edges(drawnAt(readyPlace('end', 'end'), card), card);
  near(corner.right, SCENE.width - 32, 'the right edge');
  near(corner.bottom, SCENE.height - 32, 'the lower edge');
});

test('a longer text grows away from the held edge', () => {
  const place = readyPlace('end', 'start', 120);
  for (const size of [card, { width: 1000, height: 420 }]) {
    const seen = edges(drawnAt(place, size), size);
    near(seen.right, 1888, 'the held right edge');
    near(seen.top, 32, 'the held upper edge');
  }
});

test('a card never leaves the scene', () => {
  // Too big for the scene: smaller, in the middle of what is left.
  const wide = drawnAt({ ...readyPlace('start', 'start', 300) }, { width: 1200, height: 300 });
  near(wide.scale, 1.6, 'the scale that fits');
  const seen = edges(wide, { width: 1200, height: 300 });
  assert.ok(seen.left >= -0.01 && seen.right <= SCENE.width + 0.01);
  // Held by the wrong side at the edge, and turned on its end: brought back.
  const off = edges(drawnAt({ x: 0, y: 1080, hold_x: 'end', hold_y: 'start', scale: 100, rotate: 0 }, card), card);
  near(off.left, 0, 'the left edge of a card held beyond it');
  near(off.bottom, SCENE.height, 'the lower edge of a card held beyond it');
  const turned = drawnAt({ x: 0, y: 0, hold_x: 'start', hold_y: 'start', scale: 100, rotate: 90 }, card);
  near(turned.y + card.height / 2, card.width / 2, 'a card turned on its end stands lower, by half of its width');
});

test('a dragged card remembers its nearer edges and comes back to the same place', () => {
  for (const [x, y, holds] of [[40, 50, ['start', 'start']], [1200, 700, ['end', 'end']], [660, 440, ['middle', 'middle']], [650, 800, ['middle', 'end']]]) {
    const place = placeOf({ x, y, scale: 100, rotate: 0 }, card);
    assert.deepEqual([place.hold_x, place.hold_y], holds);
    const drawn = drawnAt(place, card);
    near(drawn.x, x, 'x');
    near(drawn.y, y, 'y');
  }
  const turned = placeOf({ x: 300, y: 300, scale: 130, rotate: 30 }, card);
  assert.deepEqual([turned.scale, turned.rotate], [130, 30]);
  const drawn = drawnAt(turned, card);
  assert.ok(Math.abs(drawn.x - 300) <= 0.5 && Math.abs(drawn.y - 300) <= 0.5);
});

test('a source of another size keeps the picture', () => {
  for (const canvas of [{ width: 2560, height: 1440 }, { width: 1280, height: 720 }]) {
    const factor = canvas.width / SCENE.width;
    for (const place of [readyPlace('end', 'end', 150), readyPlace('middle', 'start'), FILM_HOME]) {
      const scene = edges(drawnAt(place, card), card);
      const seen = edges(drawnAt(place, card, canvas), card);
      for (const side of ['left', 'right', 'top', 'bottom']) near(seen[side], scene[side] * factor, `${side} at ${canvas.width}`);
    }
  }
  // A tall source for a vertical stream: the distance from the held edges stays, the card fits.
  const tall = { width: 1080, height: 1920 };
  const seen = edges(drawnAt(readyPlace('end', 'end', 150), card, tall), card);
  near(tall.width - seen.right, 32 * 0.5625, 'from the right edge');
  near(tall.height - seen.bottom, 32 * 0.5625, 'from the lower edge');
  assert.ok(seen.left >= 0);
});

test('a kind has its own place, and the address of one source wins', () => {
  const shared = readyPlace('start', 'start');
  const own = readyPlace('end', 'end', 130);
  const settings = { position: 'top', scale: 100, place: shared, kinds: { support: { place: own }, raid: { place: null } } };
  assert.equal(chosenPlace(settings, 'support'), own);
  assert.equal(chosenPlace(settings, 'raid'), shared);
  assert.equal(chosenPlace({ ...settings, place: null }, 'raid'), null);
  assert.equal(chosenPlace(settings, 'support', { position: 'center' }), null);
  assert.equal(chosenPlace(settings, 'support', { position: null, scale: 1.5 }).scale, 150);
  // Settings of a server older than places.
  assert.equal(chosenPlace({ position: 'top', scale: 100, kinds: {} }, 'raid'), null);
});
