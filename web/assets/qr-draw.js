// Draws a QR code the server computed (crates/syrnykcast/src/qr.rs): `{ size, bits }`, row by row,
// '1' for a dark square. One drawing for every code of the site (В-580): the second factor in the
// panel and the codes on the stream screen. Round dots and rounded corner marks, dark on white,
// with the quiet border of four squares that phone cameras need; the corner marks stay solid,
// because that is what a camera finds first.
const SVG = 'http://www.w3.org/2000/svg';
const QUIET = 4;
const FINDER = 7;

function node(tag, attributes) {
  const element = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(attributes)) element.setAttribute(key, String(value));
  return element;
}

/** True for squares of the three corner marks, which are drawn whole. */
const inFinder = (x, y, size) => (x < FINDER && y < FINDER) || (x >= size - FINDER && y < FINDER) || (x < FINDER && y >= size - FINDER);

/** A round dot in the square at (x, y), as two half circles of a path. */
const dot = (x, y) => `M${x + 0.06} ${y + 0.5}a.44 .44 0 1 0 .88 0a.44 .44 0 1 0 -.88 0`;

/**
 * The code as an SVG element that scales to any size. `label` is printed under the code;
 * `title` is what a screen reader says.
 */
export function qrSvg(qr, { label = '', title = '' } = {}) {
  const side = qr.size + QUIET * 2;
  const labelHeight = label ? 5 : 0;
  const svg = node('svg', { viewBox: `0 0 ${side} ${side + labelHeight}`, class: 'qr-code', role: 'img' });
  if (title) svg.append(Object.assign(node('title', {}), { textContent: title }));
  svg.append(node('rect', { width: side, height: side + labelHeight, rx: 3, fill: '#fff' }));
  const dots = [];
  [...qr.bits].forEach((bit, index) => {
    const x = index % qr.size;
    const y = Math.floor(index / qr.size);
    if (bit === '1' && !inFinder(x, y, qr.size)) dots.push(dot(x + QUIET, y + QUIET));
  });
  svg.append(node('path', { d: dots.join(''), fill: '#111' }));
  for (const [x, y] of [[0, 0], [qr.size - FINDER, 0], [0, qr.size - FINDER]]) {
    svg.append(node('rect', { x: x + QUIET + 0.5, y: y + QUIET + 0.5, width: 6, height: 6, rx: 1.6, fill: 'none', stroke: '#111', 'stroke-width': 1 }));
    svg.append(node('rect', { x: x + QUIET + 2, y: y + QUIET + 2, width: 3, height: 3, rx: 0.8, fill: '#111' }));
  }
  if (label) {
    // Smaller letters for a long address, so it always fits the white card.
    const size = Math.min(2.6, (side - 4) / (label.length * 0.62));
    const text = node('text', { x: side / 2, y: side + 1.5, 'text-anchor': 'middle', 'font-size': size.toFixed(2), fill: '#111', class: 'qr-label' });
    text.textContent = label;
    svg.append(text);
  }
  return svg;
}
