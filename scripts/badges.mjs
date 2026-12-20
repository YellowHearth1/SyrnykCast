// Draws web/assets/badges.svg, the chat's role badges (В-694, В-695), from the shapes below and
// writes the ink box of every symbol into GLYPH_BOXES of web/assets/badges.js.
// `node scripts/badges.mjs` rewrites both files; `--check` only fails when they are out of date.
//
// The badges are solid shapes, not outlines: the logos next to them (Twitch, YouTube, this site's
// own mark) are solid, and an outline of the same size looks lighter, smaller and lower than a
// solid shape — a line of 1.5 on a 16 grid is one pale device pixel at the size of chat letters
// (icon-text-optical-alignment skill, rules 3 and 4). Details are cut out of the shape (a check in
// the shield, eyes of the bot) and stay at least 1.8 units wide, so they survive small sizes.
//
// Everything is built from polygons, circles and rounded rectangles, so the ink box is computed
// exactly; the outline runs clockwise and holes counter-clockwise (nonzero fill rule), so touching
// parts merge and holes stay open.
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const svgPath = `${root}web/assets/badges.svg`;
const jsPath = `${root}web/assets/badges.js`;

const num = (value) => String(Math.round(value * 1000) / 1000);

/** A closed polygon, clockwise on screen (y down) for a shape, counter-clockwise for a hole. */
function polygon(points, hole = false) {
  let area = 0;
  points.forEach(([x, y], index) => {
    const [nx, ny] = points[(index + 1) % points.length];
    area += x * ny - nx * y;
  });
  const ordered = (area > 0) === !hole ? points : [...points].reverse();
  return { d: `M${ordered.map(([x, y]) => `${num(x)} ${num(y)}`).join('L')}Z`, points };
}

/** A circle as two arcs; sweep 1 runs clockwise on screen. */
function circle(cx, cy, r, hole = false) {
  const sweep = hole ? 0 : 1;
  return {
    d: `M${num(cx - r)} ${num(cy)}A${num(r)} ${num(r)} 0 1 ${sweep} ${num(cx + r)} ${num(cy)}A${num(r)} ${num(r)} 0 1 ${sweep} ${num(cx - r)} ${num(cy)}Z`,
    points: [[cx - r, cy - r], [cx + r, cy + r]],
  };
}

/** A rectangle with round corners, clockwise. */
function roundRect(x, y, w, h, r) {
  const a = (tx, ty) => `A${num(r)} ${num(r)} 0 0 1 ${num(tx)} ${num(ty)}`;
  return {
    d: `M${num(x + r)} ${num(y)}H${num(x + w - r)}${a(x + w, y + r)}V${num(y + h - r)}${a(x + w - r, y + h)}H${num(x + r)}${a(x, y + h - r)}V${num(y + r)}${a(x + r, y)}Z`,
    points: [[x, y], [x + w, y + h]],
  };
}

/** A check mark of width `w` along the polyline a → b → c, as a hole (mitred at b). */
function checkHole([a, b, c], w) {
  const h = w / 2;
  const unit = ([x, y]) => { const length = Math.hypot(x, y); return [x / length, y / length]; };
  const n1 = unit([-(b[1] - a[1]), b[0] - a[0]]); // normal of a → b, pointing down-left
  const n2 = unit([-(c[1] - b[1]), c[0] - b[0]]); // normal of b → c, pointing down-right
  const shift = (p, n, s) => [p[0] + n[0] * h * s, p[1] + n[1] * h * s];
  // The two sides meet at b at the bisector; for a right angle that is h·√2 from b.
  const bisector = unit([n1[0] + n2[0], n1[1] + n2[1]]);
  const miter = h / Math.cos(Math.acos(n1[0] * n2[0] + n1[1] * n2[1]) / 2);
  return polygon([
    shift(a, n1, -1), [b[0] - bisector[0] * miter, b[1] - bisector[1] * miter], shift(c, n2, -1),
    shift(c, n2, 1), [b[0] + bisector[0] * miter, b[1] + bisector[1] * miter], shift(a, n1, 1),
  ], true);
}

/** The tangent point on a circle (centre c, radius r) of a line from p, on the side `side` (±1). */
function tangent([cx, cy], r, [px, py], side) {
  const d = Math.hypot(px - cx, py - cy);
  const angle = Math.atan2(py - cy, px - cx) + side * Math.acos(r / d);
  return [cx + r * Math.cos(angle), cy + r * Math.sin(angle)];
}

/** The shield's outline: straight top and sides, curves to a point; its ink box is 2.5…13.5 × 1.75…14.25. */
const SHIELD = { d: 'M8 1.75L13.5 3.6V7.5C13.5 10.6 11.3 13.1 8 14.25C4.7 13.1 2.5 10.6 2.5 7.5V3.6Z', points: [[2.5, 1.75], [13.5, 14.25]] };

const heart = (() => {
  const left = [5.3, 5.9]; const right = [10.7, 5.9]; const r = 3.35; const tip = [8, 14.1];
  return [circle(...left, r), circle(...right, r),
    polygon([tangent(left, r, tip, 1), left, [8, 5.9], right, tangent(right, r, tip, -1), tip])];
})();

/** The badges, each a list of parts; `hole` parts are cut out of the others. */
const GLYPHS = {
  // Owner: a crown with three balls on its points.
  crown: [
    polygon([[2.4, 5.6], [5.35, 8.6], [8, 4.2], [10.65, 8.6], [13.6, 5.6], [12.65, 12.6], [3.35, 12.6]]),
    circle(2.4, 5.1, 1.2), circle(8, 3.5, 1.2), circle(13.6, 5.1, 1.2),
  ],
  // Moderator: a shield with a check cut out.
  shield: [SHIELD, checkHole([[5.3, 8.1], [7.2, 10], [10.75, 6.45]], 2)],
  // VIP: a ticket with notches at the sides and a perforation.
  ticket: [
    { d: 'M2.25 3.5H13.75V6.6A1.4 1.4 0 0 0 13.75 9.4V12.5H2.25V9.4A1.4 1.4 0 0 0 2.25 6.6Z', points: [[2.25, 3.5], [13.75, 12.5]] },
    polygon([[9.55, 4.8], [10.95, 4.8], [10.95, 6.4], [9.55, 6.4]], true),
    polygon([[9.55, 7.2], [10.95, 7.2], [10.95, 8.8], [9.55, 8.8]], true),
    polygon([[9.55, 9.6], [10.95, 9.6], [10.95, 11.2], [9.55, 11.2]], true),
  ],
  // Subscriber of the site and of Twitch, member of YouTube: a heart.
  heart,
  // Verified: a disc with a check cut out.
  verified: [circle(8, 8, 6.5), checkHole([[5.05, 8.2], [7.05, 10.2], [11, 6.25]], 2)],
  // Bot: a head with an antenna and two eyes cut out.
  bot: [
    roundRect(2, 4.4, 12, 9.6, 2.4), polygon([[7.25, 2.9], [8.75, 2.9], [8.75, 4.8], [7.25, 4.8]]), circle(8, 2.9, 1.3),
    polygon([[4.9, 7.4], [6.7, 7.4], [6.7, 10.4], [4.9, 10.4]], true),
    polygon([[9.3, 7.4], [11.1, 7.4], [11.1, 10.4], [9.3, 10.4]], true),
  ],
};

/** The ink box of a glyph; holes lie inside the shapes, so they do not widen it. */
function inkBox(parts) {
  const points = parts.flatMap((part) => part.points);
  const xs = points.map(([x]) => x); const ys = points.map(([, y]) => y);
  const [x, y] = [Math.min(...xs), Math.min(...ys)];
  return `${num(x)} ${num(y)} ${num(Math.max(...xs) - x)} ${num(Math.max(...ys) - y)}`;
}

const boxes = Object.fromEntries(Object.entries(GLYPHS).map(([name, parts]) => [name, inkBox(parts)]));
const symbols = Object.entries(GLYPHS).map(([name, parts]) => `<symbol id="${name}" viewBox="${boxes[name]}" fill="currentColor"><path d="${parts.map((part) => part.d).join('')}"/></symbol>`);
const svg = `<svg xmlns="http://www.w3.org/2000/svg">
<!-- Chat badges of SyrnykCast, drawn for this project (Apache-2.0, like the code). Written by
     scripts/badges.mjs: change the shapes there, not here. Solid shapes on a 16 grid; each symbol's
     viewBox is exactly its ink, and badges.js keeps the same boxes. Colour comes from CSS
     (currentColor), so every theme and the OBS chat paint them their own way. -->
${symbols.join('\n')}
</svg>
`;

const table = `const GLYPH_BOXES = {\n${Object.entries(boxes).map(([name, box]) => `  ${name}: '${box}',`).join('\n')}\n};`;
const js = readFileSync(jsPath, 'utf8');
const pattern = /const GLYPH_BOXES = \{[\s\S]*?\n\};/;
if (!pattern.test(js)) throw new Error('GLYPH_BOXES not found in badges.js');
const newJs = js.replace(pattern, table);

if (process.argv.includes('--check')) {
  const stale = [[svgPath, svg], [jsPath, newJs]].filter(([path, text]) => readFileSync(path, 'utf8') !== text).map(([path]) => path);
  if (stale.length) {
    console.error(`Out of date, run node scripts/badges.mjs: ${stale.join(', ')}`);
    process.exit(1);
  }
} else {
  writeFileSync(svgPath, svg);
  writeFileSync(jsPath, newJs);
  console.log(`badges.svg: ${Object.keys(GLYPHS).length} symbols`);
}
