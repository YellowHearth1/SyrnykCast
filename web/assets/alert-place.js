// Where a card stands on the scene of the stream (В-705, В-709): the arithmetic shared by the page
// for OBS (alerts.js), the panel's previews and the constructor (admin-alert-place.js).
//
// A place is a point of a scene of 1920×1080 and the side of the card held at that point:
// `{ x, y, hold_x, hold_y, scale, rotate }`, the same as `Place` in syrnyk-core/src/alerts.rs. The
// held side stays put when the words get longer, and the card never leaves the scene: what is too
// big becomes smaller, what is too far comes back. On a source of another size everything keeps its
// distance from the held edge and grows or shrinks with the source.

/** The scene places are counted on, pixels. */
export const SCENE = Object.freeze({ width: 1920, height: 1080 });
/** Room between a card and the edge of the scene at the ready places. */
export const EDGE = 32;
/** Which part of the card stands at the point: its beginning, its middle or its end. */
const SHARE = { start: 0, middle: 0.5, end: 1 };
/** A card whose middle is this close to the middle of the scene grows both ways. */
const MIDDLE_ZONE = 1 / 40;

const radians = (degrees) => degrees * Math.PI / 180;

/** How much larger than the scene the canvas is. */
const enlarged = (canvas) => Math.min(canvas.width / SCENE.width, canvas.height / SCENE.height);

/** A coordinate of the scene on the canvas, as far from the held edge as on the scene. */
function across(value, hold, sceneSize, canvasSize, factor) {
  const share = SHARE[hold] ?? 0.5;
  return canvasSize * share + (value - sceneSize * share) * factor;
}

/** The middle of a turned box of `width`×`height`, brought back so that all of it is on the canvas. */
function onCanvas(middle, width, height, rotate, canvas) {
  const cos = Math.abs(Math.cos(radians(rotate)));
  const sin = Math.abs(Math.sin(radians(rotate)));
  const halfW = (width * cos + height * sin) / 2;
  const halfH = (width * sin + height * cos) / 2;
  const keep = (value, half, size) => (half * 2 >= size ? size / 2 : Math.min(size - half, Math.max(half, value)));
  return { x: keep(middle.x, halfW, canvas.width), y: keep(middle.y, halfH, canvas.height) };
}

/** The largest scale, at most `scale`, at which a card of this size fits the canvas. */
const fitting = (scale, size, canvas) => Math.min(scale, canvas.width / (size.width || 1), canvas.height / (size.height || 1));

/**
 * Where to draw a card of `size` (its own width and height, before scaling) held at `place`: the
 * shift of its box from the upper left corner of the canvas, the scale and the turn, all around the
 * middle of the box.
 */
export function drawnAt(place, size, canvas = SCENE) {
  const factor = enlarged(canvas);
  const scale = fitting((place.scale / 100) * factor, size, canvas);
  const width = size.width * scale;
  const height = size.height * scale;
  const middle = onCanvas({
    x: across(place.x, place.hold_x, SCENE.width, canvas.width, factor) + width * (0.5 - (SHARE[place.hold_x] ?? 0.5)),
    y: across(place.y, place.hold_y, SCENE.height, canvas.height, factor) + height * (0.5 - (SHARE[place.hold_y] ?? 0.5)),
  }, width, height, place.rotate || 0, canvas);
  return { x: middle.x - size.width / 2, y: middle.y - size.height / 2, scale, rotate: place.rotate || 0 };
}

/** The side of the card nearer to an edge of the scene; near the middle, the middle. */
function nearer(middle, size) {
  if (Math.abs(middle - size / 2) <= size * MIDDLE_ZONE) return 'middle';
  return middle < size / 2 ? 'start' : 'end';
}

/**
 * The place of a card of `size` whose box was dragged to the shift `x`, `y` on the scene. Its nearer
 * edges are held, so a longer text grows towards the middle of the scene.
 */
export function placeOf({ x, y, scale, rotate = 0 }, size) {
  const fits = fitting(scale / 100, size, SCENE);
  const width = size.width * fits;
  const height = size.height * fits;
  const middle = onCanvas({ x: x + size.width / 2, y: y + size.height / 2 }, width, height, rotate, SCENE);
  const holdX = nearer(middle.x, SCENE.width);
  const holdY = nearer(middle.y, SCENE.height);
  return {
    x: Math.round(middle.x + width * (SHARE[holdX] - 0.5)),
    y: Math.round(middle.y + height * (SHARE[holdY] - 0.5)),
    hold_x: holdX,
    hold_y: holdY,
    scale: Math.round(scale),
    rotate: Math.round(rotate),
  };
}

/** One of the nine ready places, at the usual distance from the edges. */
export function readyPlace(holdX, holdY, scale = 100) {
  const at = (hold, size) => Math.round(EDGE + SHARE[hold] * (size - 2 * EDGE));
  return { x: at(holdX, SCENE.width), y: at(holdY, SCENE.height), hold_x: holdX, hold_y: holdY, scale, rotate: 0 };
}

/** The same place as the simple «Де на екрані» and «Розмір» settings give. */
export function simplePlace(settings) {
  return readyPlace('middle', { top: 'start', center: 'middle', bottom: 'end' }[settings.position] || 'start', settings.scale);
}

/** Where the card about a new film stands while nobody has moved it: 48 px from the corner. */
export const FILM_HOME = Object.freeze({ x: 48, y: SCENE.height - 48, hold_x: 'start', hold_y: 'end', scale: 100, rotate: 0 });

/**
 * The place set in the constructor for this kind of alert, or null for the simple settings. What the
 * address of one OBS source says wins: `position` puts its alerts the simple way, `scale` changes the size.
 */
export function chosenPlace(settings, kind, override = {}) {
  const place = override.position ? null : settings.kinds?.[kind]?.place || settings.place;
  if (!place) return null;
  return override.scale ? { ...place, scale: override.scale * 100 } : place;
}

/**
 * Keeps `card` at `place` on the canvas it lies on. The card is put into a box of its own that carries
 * the shift, so the entrances and shakes of the card itself stay as they are. Returns the box; it
 * follows late pictures and fonts, new places and the size of the source.
 */
export function standAt(canvasNode, card, place) {
  const box = document.createElement('div');
  box.className = 'alert-spot';
  box.append(card);
  let at = place;
  const settle = () => {
    if (!box.isConnected) return;
    const canvas = { width: canvasNode.offsetWidth, height: canvasNode.offsetHeight };
    if (!canvas.width || !canvas.height) return;
    const banner = card.classList.contains('card-banner');
    if (banner) {
      // A stripe always goes from edge to edge: the size changes its letters, not its width.
      at = { ...at, x: SCENE.width / 2, hold_x: 'middle', rotate: 0 };
      box.style.width = `${canvas.width / ((at.scale / 100) * enlarged(canvas))}px`;
    }
    const drawn = drawnAt(at, { width: box.offsetWidth, height: box.offsetHeight }, canvas);
    box.style.transform = `translate(${drawn.x}px, ${drawn.y}px) rotate(${drawn.rotate}deg) scale(${drawn.scale})`;
  };
  // In the next frame: a change made here at once may ask to be measured again, and the browser
  // reports such a circle as an error of the page.
  const watcher = new ResizeObserver(() => requestAnimationFrame(settle));
  watcher.observe(card);
  watcher.observe(canvasNode);
  return { box, settle, move(next) { at = next; settle(); }, stop: () => watcher.disconnect() };
}
