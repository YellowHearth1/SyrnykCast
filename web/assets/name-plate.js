// The plate under a name in chat (В-531…В-534). The server decides how
// a saved plate is shown (`syrnyk_core::name_plate::shown`) and sends the result with each
// message; the twin below gives the editor the same answer at once, while the person picks
// colours. The contrast formula is WCAG's, as in `look.js` and `syrnyk_core::look`.

/** When no part of the name reaches this contrast with any part of the plate, it is refused. */
export const REFUSED_BELOW = 1.5;
/** From this contrast up the name reads well without an outline. */
export const READABLE_FROM = 4.5;

const BLACK = '#000000';
const WHITE = '#ffffff';
const isColour = (text) => /^#[0-9a-f]{6}$/i.test(text || '');

function luminance(hex) {
  const value = Number.parseInt(hex.slice(1), 16);
  const [r, g, b] = [(value >> 16) & 255, (value >> 8) & 255, value & 255].map((channel) => {
    const c = channel / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG contrast ratio of two `#rrggbb` colours. */
export function contrast(a, b) {
  const [first, second] = [luminance(a), luminance(b)];
  return (Math.max(first, second) + 0.05) / (Math.min(first, second) + 0.05);
}

/**
 * Twin of `outline_for`: `'refused'` when the name vanishes into the plate, `null` when it reads
 * as it is, or the outline colour. `undefined` for malformed colours.
 */
export function outlineFor(plateColours, nameColours) {
  if (!plateColours?.length || plateColours.length > 4 || !nameColours?.length) return undefined;
  if (![...plateColours, ...nameColours].every(isColour)) return undefined;
  const pairs = nameColours.flatMap((letters) => plateColours.map((under) => contrast(letters, under)));
  if (Math.max(...pairs) < REFUSED_BELOW) return 'refused';
  if (Math.min(...pairs) >= READABLE_FROM) return null;
  const weakest = (edge) => Math.min(...nameColours.map((letters) => contrast(letters, edge)));
  return weakest(BLACK) >= weakest(WHITE) ? BLACK : WHITE;
}

function bestText(plateColours) {
  const weakest = (letters) => Math.min(...plateColours.map((under) => contrast(letters, under)));
  return weakest(BLACK) >= weakest(WHITE) ? BLACK : WHITE;
}

/** Twin of `shown`: how the chat paints a name painted `nameColours` (empty: none chosen). */
export function shownPlate(plate, nameColours) {
  const colours = plate?.colours || [];
  const outline = outlineFor(colours, nameColours);
  if (nameColours.length && outline !== undefined && outline !== 'refused') {
    return { shape: plate.shape || 'square', colours, outline: outline || undefined };
  }
  if (!colours.length || !colours.every(isColour)) return null;
  const text = bestText(colours);
  return { shape: plate.shape || 'square', colours, text, outline: outlineFor(colours, [text]) || undefined };
}

/** The colours the chat paints a name with: a gradient's zones, else its one colour. */
export const paintedColours = (color, style) => (style?.zones?.length >= 2 ? style.zones : color ? [color] : []);

/**
 * Paints a name on its plate into `node` (the author element): the plate as the node's
 * background, the letters in an inner span with their own colour, gradient or the colour the
 * plate needs, and the outline around them. Colours are used as they are: the plate, not the
 * page's theme, is what the name must read on.
 */
export function paintPlate(node, name, shown, { color, style } = {}) {
  const colours = shown.colours.filter(isColour);
  node.classList.add('name-plate');
  node.classList.toggle('round', shown.shape === 'round');
  node.style.backgroundColor = colours[0] || '';
  node.style.backgroundImage = colours.length > 1 ? `linear-gradient(90deg, ${colours.join(', ')})` : '';
  const letters = document.createElement('span');
  letters.className = 'plate-text';
  letters.textContent = name;
  if (shown.text) {
    letters.style.color = shown.text;
  } else if (style?.zones?.length >= 2 && style.zones.every(isColour)) {
    const layers = [`linear-gradient(90deg, ${style.zones.join(', ')})`];
    const textured = /^[0-9a-f]{64}$/.test(style.texture || '');
    if (textured) layers.unshift(`url("/avatars/${style.texture}")`);
    letters.classList.add('styled-name');
    letters.classList.toggle('textured', textured);
    letters.style.backgroundImage = layers.join(', ');
    letters.style.color = 'transparent';
  } else if (isColour(color)) {
    letters.style.color = color;
  }
  if (isColour(shown.outline)) {
    letters.classList.add('outlined');
    letters.style.setProperty('--plate-outline', shown.outline);
  }
  node.replaceChildren(letters);
}
