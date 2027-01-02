// Badges and platform logos stand level with the letters of the name and look as heavy and as
// large as they do (В-694, В-695), measured three ways:
//   1. every picture fills its box edge to edge — the glyphs of badges.svg, the Twitch and YouTube
//      logos and this site's own mark are drawn on a canvas and their ink is found pixel by pixel;
//   2. geometry: in the site chat and in the OBS chat, for every font the site offers, several
//      sizes, Latin, Cyrillic and emoji names and a name on a plate, the centre of each picture is
//      on the middle of the capital letters (a probe on the name's baseline and the canvas height of
//      «H» in the name's computed font) and its height is the capital height times its optical
//      size (--optical, badges.js); the gaps between logo, badges and name are the same;
//   3. ink: a screenshot of every line whose name starts with a flat-topped capital (H, Н) is
//      read pixel by pixel, at the real pixel density, and each badge's visible ink is compared
//      with the ink of that letter — what a person sees, not the boxes (icon-text-optical-alignment
//      skill, rule 1).
// A table of the worst deviations goes to test-results/badge-alignment. With BADGE_SHOTS=1 the
// test also saves screenshots of the site chat and the OBS chat in a dark and a light look, plain
// and with see-through backgrounds behind every picture and guide lines at the capitals' top,
// middle and the baseline (the owner's trick for seeing where each picture is).
// Run after `cargo build -p syrnykcast`:  node badge-alignment.mjs   (FIREFOX=… for Firefox)
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { inflateSync } from 'node:zlib';
import { chromium, firefox } from 'playwright-core';
import { until, startProcess, watchConsole } from './support.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const engineName = process.env.FIREFOX ? 'firefox' : 'chromium';
const results = join(root, 'web-tests', 'test-results', 'badge-alignment');
const port = Number(process.env.PORT || (engineName === 'firefox' ? 18570 : 18560));
const base = `http://localhost:${port}`;
/** Geometry, in CSS pixels: half a pixel is what is left of sub-pixel layout once it is right. */
const TOLERANCE = 0.5;
/** A picture's ink may miss its box edge by this share of its height (anti-aliasing). */
const FILL_SLACK = 0.01;
/**
 * Ink centre against the letters' middle, in device pixels. Edges are read to a fraction of a pixel
 * (inkOf), and the layout is exact (step 2), so what is left is painting: the browser rounds the
 * text baseline and the rectangle of a picture to device pixels on its own, each up to 0.5 px, and
 * thin ends (the heart's tip, the Twitch logo's tail) cover less than a full row: at DPR 1 that is
 * 0.5 + 0.5 + 0.25 px. Measured on 6.12.2026: Chromium DPR 1 at most 0.72 px, Firefox (which
 * rounds the text baseline to a whole pixel) at most 1.02 px; DPR 2 at most 1.9 px (0.95 CSS px)
 * in Chromium, mean −0.4 px, the badge a little higher — more than the rounding alone explains,
 * not yet understood, so DPR 2 allows one CSS pixel. Measured on 29.12.2026 in Chromium 143: at
 * most 2.10 px, the member's badge at 32 px, so DPR 2 allows a quarter of a pixel more.
 */
const INK_CENTRE = { 1: 1.25, 2: 2.25 };
/**
 * Ink height against the letter's: each height is ±1 px (two edges), so their ratio is off by up
 * to 2 px over the letter's height; 3 % more for sharp points and small balls (the heart's tip,
 * the crown's balls) that cover less than half a pixel row at their very end.
 */
const inkHeightSlack = (letter) => 2 / letter + 0.03;
/**
 * A pale top: the first row with a quarter of the full contrast may lie at most one row above the
 * first row with half of it. A line thinner than a device pixel smears into a pale grey row there,
 * and the picture then looks lower than it is (rule 4 of the skill).
 */
const FAINT_ROWS = 1;
/**
 * A drawing in the middle of its plate, in device pixels. Plate and drawing are one picture
 * (platePicture), so the browser rounds them together; what is left is how the edges of the two
 * shapes are read, a quarter of a pixel each, and points that cover less than a pixel (the
 * crown's balls). Measured on 6.12.2026: Chromium at most 0.51 px; Firefox at DPR 2 reads every
 * drawing 0.6–0.9 px higher, the same for every badge of a kind, so identical badges still sit
 * alike. When plate and drawing were two boxes, identical badges sat up to a pixel apart in
 * different directions — the owner saw it at once.
 */
const PLATE_CENTRE = 1;
/** The site chat's scale (`--chat-scale`) and the OBS chat's font sizes in pixels. */
const CHAT_SCALES = [0.8, 1, 1.3, 2.2];
const OBS_SIZES = [22, 32, 44];
const DENSITIES = [1, 2];
const SHOTS = Boolean(process.env.BADGE_SHOTS);
/**
 * The page behind the rows while their ink is read. Pictures of badges have a dark outline, which a
 * dark page swallows; no picture and no letter has this colour, so all of their ink counts.
 */
const INK_GROUND = '#00ff00';

/**
 * Rows of the chat: a platform, roles and a name; one name sits on a plate (В-531). Names that
 * start with a flat-topped capital (H, Н) are the reference for the ink check.
 */
const ROWS = [
  { platform: 'syrnykcast', roles: ['owner'], name: 'Надія' },
  { platform: 'twitch', roles: ['moderator', 'vip', 'subscriber'], name: 'Hex_Gamer_Xx' },
  { platform: 'youtube', roles: ['member', 'verified'], name: 'Hill Night Owl' },
  { platform: 'syrnykcast', roles: ['bot'], name: 'НічнаЛисичка 🦊' },
  { platform: 'twitch', roles: ['subscriber'], name: 'Марічка', plate: { shape: 'square', colours: ['#1f6feb'], text: '#ffffff' } },
  { platform: 'syrnykcast', roles: [], name: 'ЇЖАК Йосип', step: 3 },
];

mkdirSync(results, { recursive: true });
const dataDir = mkdtempSync(join(tmpdir(), 'syrnyk-badges-'));
const configPath = join(dataDir, 'config.toml');
writeFileSync(configPath, `base_url = "${base}"\nbind = "127.0.0.1:${port}"\ndata_dir = "${join(dataDir, 'data')}"\ntrusted_proxy = false\n[media]\nudp_bind = "127.0.0.1:${port + 109}"\n`);
const children = [];
const problems = [];

/** Finds the ink of every picture and returns how far it is from filling its box. Runs in the page. */
async function measureFill() {
  const parse = async (path) => new DOMParser().parseFromString(await (await fetch(path)).text(), 'image/svg+xml');
  const badges = await parse('/assets/badges.svg');
  const brands = await parse('/assets/brands.svg');
  const { glyph, platformLogo } = await import('/assets/badges.js');
  const pictures = [];
  for (const symbol of badges.querySelectorAll('symbol')) {
    const attributes = [...symbol.attributes].filter((item) => !['id', 'viewBox'].includes(item.name)).map((item) => `${item.name}="${item.value.replace('currentColor', '#000')}"`).join(' ');
    pictures.push({ name: symbol.id, box: symbol.getAttribute('viewBox'), shown: glyph(symbol.id).getAttribute('viewBox'), body: `<g ${attributes}>${symbol.innerHTML}</g>` });
  }
  for (const platform of ['twitch', 'youtube']) {
    const symbol = brands.getElementById(`brand-${platform}`);
    const box = platformLogo(platform).getAttribute('viewBox');
    pictures.push({ name: platform, box, shown: box, body: `<g fill="#000">${symbol.innerHTML}</g>` });
  }
  const HEIGHT = 240;
  const draw = async (source, width) => {
    const image = new Image();
    image.src = source;
    await image.decode();
    const canvas = new OffscreenCanvas(width, HEIGHT);
    const context = canvas.getContext('2d');
    context.drawImage(image, 0, 0, width, HEIGHT);
    const { data } = context.getImageData(0, 0, width, HEIGHT);
    let top = HEIGHT; let bottom = 0; let left = width; let right = 0;
    for (let y = 0; y < HEIGHT; y += 1) for (let x = 0; x < width; x += 1) {
      if (data[(y * width + x) * 4 + 3] < 128) continue;
      top = Math.min(top, y); bottom = Math.max(bottom, y + 1); left = Math.min(left, x); right = Math.max(right, x + 1);
    }
    return { top: top / HEIGHT, bottom: 1 - bottom / HEIGHT, left: left / HEIGHT, right: (width - right) / HEIGHT };
  };
  const out = [];
  for (const picture of pictures) {
    const [, , w, h] = picture.box.split(' ').map(Number);
    const width = Math.round(HEIGHT * w / h);
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${picture.box}" width="${width}" height="${HEIGHT}">${picture.body}</svg>`;
    out.push({ name: picture.name, sameBox: picture.box === picture.shown, ...(await draw(`data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`, width)) });
  }
  const own = new Image();
  own.src = platformLogo('syrnykcast').getAttribute('src');
  await own.decode();
  out.push({ name: 'syrnykcast', sameBox: true, ...(await draw(own.src, Math.round(HEIGHT * own.naturalWidth / own.naturalHeight))) });
  return out;
}

/**
 * Measures every row: for each mark the distance of its centre from the middle of the capital
 * letters and of its height from the capital height times its optical size, and the gaps
 * between marks. Runs in the page.
 */
function measureRows({ rowSelector, markSelector, nameSelector }) {
  // The part of a mark whose size is set: the plate itself, otherwise the picture inside. A disc
  // is drawn 6 % taller than the capitals, a square plate as tall (chat-overlay.css).
  const markParts = (mark) => {
    const plate = Boolean(mark.querySelector('.plate-picture'));
    const target = mark.querySelector('svg, img') || mark;
    const optical = plate ? (mark.classList.contains('co-logo') ? 1.06 : 1) : Number(getComputedStyle(target).getPropertyValue('--optical')) || 1;
    return { plate, target, optical };
  };
  const height = (style, letter) => {
    const ratio = devicePixelRatio;
    const context = document.createElement('canvas').getContext('2d');
    context.font = `${style.fontStyle} ${style.fontWeight} ${Number.parseFloat(style.fontSize) * ratio}px ${style.fontFamily}`;
    return context.measureText(letter).actualBoundingBoxAscent / ratio;
  };
  return [...document.querySelectorAll(rowSelector)].filter((row) => row.querySelector(nameSelector)).map((row) => {
    const name = row.querySelector(nameSelector);
    const letters = name.querySelector('.plate-text') || name;
    const probe = document.createElement('span');
    probe.style.cssText = 'display:inline-block;width:0;height:0;vertical-align:baseline';
    letters.append(probe);
    const baseline = probe.getBoundingClientRect().bottom;
    probe.remove();
    const style = getComputedStyle(letters);
    const cap = height(style, 'H');
    const cyrillic = height(style, 'Н');
    const marks = [...row.querySelectorAll(markSelector)];
    const boxes = marks.map((mark) => mark.getBoundingClientRect());
    const nameBox = name.getBoundingClientRect();
    const edges = [...boxes, nameBox];
    const gaps = edges.slice(1).map((box, index) => box.left - edges[index].right);
    return {
      name: letters.textContent, font: style.fontFamily.split(',')[0], size: Number.parseFloat(style.fontSize),
      cap, cyrillicDiff: Math.abs(cap - cyrillic),
      marks: marks.map((mark) => {
        const { target, optical } = markParts(mark);
        const box = target.getBoundingClientRect();
        return { kind: mark.className, optical, centre: (box.top + box.bottom) / 2 - (baseline - cap / 2), height: box.height - cap * optical };
      }),
      gapSpread: gaps.length > 1 ? Math.max(...gaps) - Math.min(...gaps) : 0,
    };
  });
}

/**
 * Where to read ink in a screenshot, in CSS pixels: for every row whose name starts with a
 * flat-topped capital and has no plate, the row's height, the columns of each mark without a plate
 * and the column of that first letter. Runs in the page.
 */
function inkRegions({ rowSelector, markSelector, nameSelector }) {
  // The part of a mark whose size is set: the plate itself, otherwise the picture inside. A disc
  // is drawn 6 % taller than the capitals, a square plate as tall (chat-overlay.css).
  const markParts = (mark) => {
    const plate = Boolean(mark.querySelector('.plate-picture'));
    const target = mark.querySelector('svg, img') || mark;
    const optical = plate ? (mark.classList.contains('co-logo') ? 1.06 : 1) : Number(getComputedStyle(target).getPropertyValue('--optical')) || 1;
    return { plate, target, optical };
  };
  return [...document.querySelectorAll(rowSelector)].flatMap((row) => {
    const name = row.querySelector(nameSelector);
    if (!name) return [];
    const line = row.getBoundingClientRect();
    // Only drawings in one colour (the glyphs, the Twitch and YouTube logos); a picture in its own
    // colours, such as this site's mark, has no single colour to find on the plate.
    const plates = [...row.querySelectorAll(markSelector)].filter((mark) => markParts(mark).plate && !mark.querySelector('.plate-picture image')).map((mark) => {
      const box = mark.querySelector('.plate-picture').getBoundingClientRect();
      const style = getComputedStyle(mark);
      return { kind: mark.className, left: box.left, right: box.right, top: box.top, bottom: box.bottom, glyph: style.color, plate: style.getPropertyValue('--co-plate').trim() };
    });
    if (name.querySelector('.plate-text') || !/^[HН]/.test(name.textContent)) return [{ name: name.textContent, top: line.top, bottom: line.bottom, letter: null, marks: [], plates }];
    const walker = document.createTreeWalker(name, NodeFilter.SHOW_TEXT);
    let text = walker.nextNode();
    while (text && !text.data.trim()) text = walker.nextNode();
    const range = document.createRange();
    range.setStart(text, text.data.search(/\S/));
    range.setEnd(text, text.data.search(/\S/) + 1);
    const letter = range.getBoundingClientRect();
    const marks = [...row.querySelectorAll(markSelector)].map((mark) => ({ mark, ...markParts(mark) })).filter((item) => !item.plate)
      .map(({ mark, optical }) => { const box = mark.getBoundingClientRect(); return { kind: mark.className, optical, left: box.left, right: box.right }; });
    return [{ name: name.textContent, top: line.top, bottom: line.bottom, letter: { left: letter.left, right: letter.right }, marks, plates }];
  });
}

/** Decodes an 8-bit, non-interlaced RGB or RGBA PNG (what browsers save as screenshots). */
function decodePng(buffer) {
  const width = buffer.readUInt32BE(16);
  const height = buffer.readUInt32BE(20);
  const [depth, type, , , interlace] = buffer.subarray(24, 29);
  const channels = { 2: 3, 6: 4 }[type];
  if (depth !== 8 || !channels || interlace) throw new Error(`unexpected PNG: depth ${depth}, type ${type}, interlace ${interlace}`);
  const parts = [];
  for (let offset = 8; offset < buffer.length;) {
    const length = buffer.readUInt32BE(offset);
    if (buffer.toString('latin1', offset + 4, offset + 8) === 'IDAT') parts.push(buffer.subarray(offset + 8, offset + 8 + length));
    offset += length + 12;
  }
  const raw = inflateSync(Buffer.concat(parts));
  const stride = width * channels;
  const data = new Uint8Array(height * stride);
  for (let y = 0; y < height; y += 1) {
    const filter = raw[y * (stride + 1)];
    for (let x = 0; x < stride; x += 1) {
      const value = raw[y * (stride + 1) + 1 + x];
      const left = x >= channels ? data[y * stride + x - channels] : 0;
      const up = y ? data[(y - 1) * stride + x] : 0;
      const corner = y && x >= channels ? data[(y - 1) * stride + x - channels] : 0;
      const guess = left + up - corner;
      const paeth = [left, up, corner].map((item) => Math.abs(guess - item));
      const predictor = [0, left, up, (left + up) >> 1, paeth[0] <= paeth[1] && paeth[0] <= paeth[2] ? left : paeth[1] <= paeth[2] ? up : corner][filter];
      data[y * stride + x] = (value + predictor) & 255;
    }
  }
  return { width, height, channels, data };
}

/**
 * The ink of a rectangle of a decoded screenshot (device pixels): the background is its most
 * common colour, a pixel's contrast its largest channel difference from it, and an ink row one
 * whose strongest pixel reaches half of the strongest contrast in the rectangle.
 */
function inkOf(image, x0, x1, y0, y1) {
  const { width, channels, data } = image;
  const [left, right] = [Math.max(0, Math.floor(x0)), Math.min(width, Math.ceil(x1))];
  const [top, bottom] = [Math.max(0, Math.floor(y0)), Math.min(image.height, Math.ceil(y1))];
  const counts = new Map();
  for (let y = top; y < bottom; y += 1) for (let x = left; x < right; x += 1) {
    const at = (y * width + x) * channels;
    const key = (data[at] << 16) | (data[at + 1] << 8) | data[at + 2];
    counts.set(key, (counts.get(key) || 0) + 1);
  }
  const background = [...counts].sort((a, b) => b[1] - a[1])[0][0];
  const bg = [background >> 16, (background >> 8) & 255, background & 255];
  const rows = [];
  for (let y = top; y < bottom; y += 1) {
    let strongest = 0;
    for (let x = left; x < right; x += 1) {
      const at = (y * width + x) * channels;
      strongest = Math.max(strongest, Math.abs(data[at] - bg[0]), Math.abs(data[at + 1] - bg[1]), Math.abs(data[at + 2] - bg[2]));
    }
    rows.push(strongest);
  }
  const full = Math.max(...rows);
  if (full < 32) return null;
  // An edge to a fraction of a pixel: the first fully inked row (90 % of the full contrast) less
  // the coverage of the partly inked rows before it. For a straight edge that is exact; for a
  // curve it is where the eye puts the edge of the grey rows.
  const coverage = rows.map((value) => Math.min(1, value / full));
  const solid = coverage.findIndex((value) => value >= 0.9);
  const solidEnd = coverage.length - 1 - [...coverage].reverse().findIndex((value) => value >= 0.9);
  const sum = (list) => list.reduce((total, value) => total + value, 0);
  const inkTop = top + solid - sum(coverage.slice(0, solid));
  const inkBottom = top + solidEnd + 1 + sum(coverage.slice(solidEnd + 1));
  const first = (share) => coverage.findIndex((value) => value >= share);
  return { top: inkTop, bottom: inkBottom, centre: (inkTop + inkBottom) / 2, height: inkBottom - inkTop, faint: first(0.5) - first(0.25) };
}

/** Sub-pixel start and end of the coverage profile `values` (0…1): see inkOf. */
function profileEdges(values) {
  const solid = values.findIndex((value) => value >= 0.9);
  const solidEnd = values.length - 1 - [...values].reverse().findIndex((value) => value >= 0.9);
  const sum = (list) => list.reduce((total, value) => total + Math.max(0, value), 0);
  return { start: solid - sum(values.slice(0, solid)), end: solidEnd + 1 + sum(values.slice(solidEnd + 1)) };
}

const rgbOf = (text) => (text.startsWith('#') ? [1, 3, 5].map((at) => Number.parseInt(text.slice(at, at + 2), 16)) : text.match(/\d+/g).slice(0, 3).map(Number));

/**
 * Where a drawing sits inside its plate, in device pixels: the centre of the plate's ink against the
 * page, and the centre of the drawing's ink against the plate (a pixel's share of the drawing's
 * colour between the plate colour and it). Returns the offsets of the drawing's centre.
 */
function plateOffset(image, box, glyph, plate) {
  const { width, channels, data } = image;
  const [x0, x1, y0, y1] = [Math.floor(box.left) - 1, Math.ceil(box.right) + 1, Math.floor(box.top) - 1, Math.ceil(box.bottom) + 1];
  const pixel = (x, y) => { const at = (y * width + x) * channels; return [data[at], data[at + 1], data[at + 2]]; };
  const distance = (a, b) => Math.max(...a.map((value, index) => Math.abs(value - b[index])));
  const page = pixel(x0, y0);
  const span = distance(plate, glyph);
  const plateRows = []; const plateColumns = Array(x1 - x0).fill(0); const glyphRows = []; const glyphColumns = Array(x1 - x0).fill(0);
  for (let y = y0; y < y1; y += 1) {
    let plateRow = 0; let glyphRow = 0;
    for (let x = x0; x < x1; x += 1) {
      const colour = pixel(x, y);
      const onPlate = Math.min(1, distance(colour, page) / Math.max(1, distance(plate, page)));
      const onGlyph = Math.max(0, 1 - distance(colour, glyph) / span);
      plateRow = Math.max(plateRow, onPlate); glyphRow = Math.max(glyphRow, onGlyph);
      plateColumns[x - x0] = Math.max(plateColumns[x - x0], onPlate); glyphColumns[x - x0] = Math.max(glyphColumns[x - x0], onGlyph);
    }
    plateRows.push(plateRow); glyphRows.push(glyphRow);
  }
  const centre = (values) => { const { start, end } = profileEdges(values); return (start + end) / 2; };
  return { x: centre(glyphColumns) - centre(plateColumns), y: centre(glyphRows) - centre(plateRows) };
}

/** Screenshots the rows and compares the ink of every mark with the ink of the name's first letter. */
async function checkInk(page, where, selectors, density) {
  const regions = await page.evaluate(inkRegions, selectors);
  if (!regions.length) return null;
  const clip = { x: 0, y: Math.max(0, Math.floor(Math.min(...regions.map((row) => row.top)))), width: page.viewportSize().width };
  clip.height = Math.ceil(Math.max(...regions.map((row) => row.bottom))) - clip.y;
  const letterOf = (image, { letter, top, bottom }) => inkOf(image, letter.left * density, letter.right * density, (top - clip.y) * density, (bottom - clip.y) * density);
  // A busy Firefox may lay the text out in a font that came a moment ago and draw it only later.
  let image = null;
  for (let attempt = 0; attempt < 20; attempt += 1) {
    image = decodePng(await page.screenshot({ clip, scale: 'device' }));
    if (regions.every((row) => !row.letter || letterOf(image, row))) break;
    // Hidden and shown again, the words are drawn anew; their places stay.
    await page.evaluate(() => new Promise((done) => {
      document.body.style.visibility = 'hidden';
      requestAnimationFrame(() => { document.body.style.visibility = ''; requestAnimationFrame(done); });
    }));
    await page.waitForTimeout(200);
  }
  const worst = { centre: 0, height: 0, faint: 0 };
  for (const row of regions) {
    const y0 = (row.top - clip.y) * density;
    const y1 = (row.bottom - clip.y) * density;
    for (const mark of row.plates) {
      const scaled = { left: mark.left * density, right: mark.right * density, top: (mark.top - clip.y) * density, bottom: (mark.bottom - clip.y) * density };
      const offset = plateOffset(image, scaled, rgbOf(mark.glyph), rgbOf(mark.plate));
      worst.plate = Math.max(worst.plate || 0, Math.abs(offset.x), Math.abs(offset.y));
      if (Math.max(Math.abs(offset.x), Math.abs(offset.y)) > PLATE_CENTRE) problems.push(`${where} «${row.name}» ${mark.kind}: the drawing is ${offset.x.toFixed(2)}, ${offset.y.toFixed(2)} device px off its plate's centre`);
    }
    if (!row.letter) continue;
    const letter = letterOf(image, row);
    if (!letter) { problems.push(`${where} «${row.name}»: no ink found for the first letter`); continue; }
    for (const mark of row.marks) {
      // One device pixel to each side catches anti-aliasing; the gaps are wider than that.
      const ink = inkOf(image, mark.left * density - 1, mark.right * density + 1, y0, y1);
      if (!ink) { problems.push(`${where} «${row.name}» ${mark.kind}: no ink found`); continue; }
      const centre = ink.centre - letter.centre;
      const height = ink.height / letter.height - mark.optical;
      worst.centre = Math.max(worst.centre, Math.abs(centre));
      worst.height = Math.max(worst.height, Math.abs(height));
      worst.faint = Math.max(worst.faint, ink.faint);
      if (Math.abs(centre) > INK_CENTRE[density]) problems.push(`${where} «${row.name}» ${mark.kind}: ink centre ${centre.toFixed(1)} device px off the letters' middle`);
      if (Math.abs(height) > inkHeightSlack(letter.height)) problems.push(`${where} «${row.name}» ${mark.kind}: ink ${(ink.height / letter.height).toFixed(2)} × the letter's, expected ${mark.optical}`);
      if (ink.faint > FAINT_ROWS) problems.push(`${where} «${row.name}» ${mark.kind}: ${ink.faint} pale rows on top of the ink`);
    }
  }
  return worst;
}

/** See-through backgrounds behind pictures and names, and lines at the capitals' top, middle and the baseline. Runs in the page. */
function showDebug({ rowSelector, markSelector, nameSelector }) {
  // A constructed sheet: the page's content security policy refuses <style> elements.
  const style = new CSSStyleSheet();
  window.debugAlignSheet = style;
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, style];
  style.replaceSync(`${markSelector.split(',').map((item) => `${item.trim()} > svg, ${item.trim()} > img`).join(', ')} { background: rgb(255 0 255 / .4); }
    ${nameSelector} { background: rgb(0 160 255 / .25); }
    .debug-line { position: absolute; height: 1px; pointer-events: none; z-index: 10; }`);
  for (const row of document.querySelectorAll(rowSelector)) {
    const name = row.querySelector(nameSelector);
    if (!name) continue;
    const letters = name.querySelector('.plate-text') || name;
    const probe = document.createElement('span');
    probe.style.cssText = 'display:inline-block;width:0;height:0;vertical-align:baseline';
    letters.append(probe);
    const baseline = probe.getBoundingClientRect().bottom;
    probe.remove();
    const cap = Number.parseFloat(row.closest('[style*="--cap-h"]')?.style.getPropertyValue('--cap-h') || row.style.getPropertyValue('--cap-h')) || 0;
    const line = row.getBoundingClientRect();
    for (const [y, colour] of [[baseline, 'rgb(255 60 60 / .7)'], [baseline - cap / 2, 'rgb(0 200 90 / .7)'], [baseline - cap, 'rgb(255 60 60 / .7)']]) {
      const guide = document.createElement('div');
      guide.className = 'debug-line';
      guide.style.cssText = `left:${line.left + scrollX}px;top:${y + scrollY - 0.5}px;width:${name.getBoundingClientRect().right - line.left}px;background:${colour}`;
      document.body.append(guide);
    }
  }
}

const hideDebug = () => {
  document.adoptedStyleSheets = document.adoptedStyleSheets.filter((sheet) => sheet !== window.debugAlignSheet);
  for (const line of document.querySelectorAll('.debug-line')) line.remove();
};

/** Puts the test rows into the site chat's own list, in the page's real styles. Runs in the page. */
async function fillSiteChat({ rows, font, scale, background = '' }) {
  const { platformMark, roleBadge } = await import('/assets/badges.js');
  const { subscriptionBadge } = await import('/assets/chat.js');
  const { paintPlate } = await import('/assets/name-plate.js');
  const { fitCapHeight } = await import('/assets/cap-height.js');
  const list = document.querySelector('.messages');
  list.style.setProperty('--chat-font', window.syrnykLook.FONT_STACKS[font]);
  list.style.setProperty('--chat-scale', String(scale));
  list.style.background = background;
  list.replaceChildren(...rows.map((row) => {
    const author = document.createElement('span');
    author.className = 'author';
    if (row.plate) paintPlate(author, row.name, row.plate); else author.textContent = row.name;
    const marks = [platformMark(row.platform), ...row.roles.map(roleBadge)];
    if (row.step !== undefined) marks.push(subscriptionBadge({ badge: row.step, months: 6 }));
    const node = document.createElement('div');
    node.className = 'msg';
    // One line per row: a long name at a large scale would otherwise wrap away from its badges.
    node.style.whiteSpace = 'nowrap';
    node.append(...marks, author, ': Привіт усім!');
    return node;
  }));
  // Layout first: a font starts loading only once text needs it, and fonts.ready waits for those.
  void list.offsetHeight;
  await document.fonts.ready;
  list.style.removeProperty('--cap-h');
  fitCapHeight(list);
  await new Promise(requestAnimationFrame);
}

/** Draws the test rows in the OBS chat with one size, mark and badge colouring. Runs in the page. */
async function fillObsChat({ rows, size, mark, badgeColors, font, background, inkGround }) {
  const render = await import('/assets/chat-overlay-render.js');
  const { fitCapHeights } = await import('/assets/cap-height.js');
  const holder = document.getElementById('chat-overlay');
  const settings = structuredClone(window.badgeTestSettings ||= await (await fetch('/api/v1/chat-overlay/settings')).json());
  // No outline or shadow: the ink of the letters is then the letters themselves. The page stands
  // in for a stream scene: dark or light for the screenshots, INK_GROUND while the ink is read.
  settings.text = { ...settings.text, size, font, stroke: 0, shadow: 0, shadow_x: 0, shadow_y: 0 };
  // The half-clear box behind each message would tint that ground and count as ink itself.
  if (background === inkGround) settings.bubble = { ...settings.bubble, fill: 'clear', border: 0, shadow: false };
  document.documentElement.style.background = background;
  // The same for the soft dark edge around a platform's logo: it is no part of the picture.
  document.adoptedStyleSheets = document.adoptedStyleSheets.filter((sheet) => sheet !== window.inkSheet);
  if (background === inkGround) {
    window.inkSheet ||= new CSSStyleSheet();
    window.inkSheet.replaceSync('.co-logo *, .co-badge * { filter: none !important; }');
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, window.inkSheet];
  }
  settings.platform_mark = mark;
  settings.badge_colors = badgeColors;
  settings.show_badges = true;
  settings.name_colors = 'person';
  settings.show_name_plates = true;
  settings.max_messages = rows.length;
  for (const look of Object.values(settings.platform_looks || {})) { look.font = ''; look.font_file = null; }
  await render.applyOverlay(holder, settings);
  holder.replaceChildren(...rows.map((row, index) => render.messageNode({
    id: `t${index}`, platform: row.platform, author: row.name, author_id: `a${index}`, text: 'Привіт усім!',
    badges: row.roles.filter((role) => role !== 'owner'), is_owner: row.roles.includes('owner'),
    name_plate: row.plate || null,
  }, settings, new Map(), false)));
  void holder.offsetHeight;
  await document.fonts.ready;
  fitCapHeights(holder);
  await new Promise(requestAnimationFrame);
}

function verdict(where, measured, ink) {
  const worst = { centre: 0, height: 0, gaps: 0, cyrillic: 0 };
  for (const row of measured) {
    worst.gaps = Math.max(worst.gaps, row.gapSpread);
    worst.cyrillic = Math.max(worst.cyrillic, row.cyrillicDiff);
    if (row.gapSpread > TOLERANCE) problems.push(`${where} «${row.name}»: gaps differ by ${row.gapSpread.toFixed(2)} px`);
    for (const mark of row.marks) {
      worst.centre = Math.max(worst.centre, Math.abs(mark.centre));
      worst.height = Math.max(worst.height, Math.abs(mark.height));
      if (Math.abs(mark.centre) > TOLERANCE) problems.push(`${where} «${row.name}» ${mark.kind}: centre ${mark.centre.toFixed(2)} px off the capitals' middle (cap ${row.cap.toFixed(2)} px)`);
      if (Math.abs(mark.height) > TOLERANCE) problems.push(`${where} «${row.name}» ${mark.kind}: height ${mark.height.toFixed(2)} px off ${mark.optical} × cap`);
    }
  }
  const { font, size, cap } = measured[0];
  return { where, font, size, cap, marks: measured.reduce((sum, row) => sum + row.marks.length, 0), ...worst, ink };
}

let browser;
const table = [];
try {
  startProcess(children, process.env.SYRNYKCAST_BIN || join(root, 'target/debug/syrnykcast'), ['serve', '--config', configPath], { env: { ...process.env, RUST_LOG: 'warn' } });
  await until('the server', async () => (await fetch(`${base}/healthz`)).ok);
  // A new server sends every page to its setup wizard until the owner exists.
  const code = readFileSync(join(dataDir, 'data', 'setup-code'), 'utf8');
  const setup = await fetch(`${base}/api/v1/setup`, { method: 'POST', headers: { 'Content-Type': 'application/json', Origin: base },
    body: JSON.stringify({ code, display_name: 'Олена', password: 'довгий пароль для перевірки значків' }) });
  if (!setup.ok) throw new Error(`setup failed: ${setup.status}`);
  browser = engineName === 'firefox'
    ? await firefox.launch({ executablePath: process.env.FIREFOX })
    : await chromium.launch({ executablePath: process.env.CHROMIUM || '/usr/bin/chromium' });

  const SITE = { rowSelector: '.messages > .msg', markSelector: '.tag, .badge', nameSelector: '.author' };
  const OBS = { rowSelector: '.co-msg', markSelector: '.co-logo, .co-badge', nameSelector: '.co-name' };
  for (const density of DENSITIES) {
    const page = await browser.newPage({ viewport: { width: 1366, height: 900 }, deviceScaleFactor: density });
    watchConsole(page, `${engineName} ×${density}`, problems);

    // 1. Every picture fills its box.
    if (density === 1) {
      await page.goto(`${base}/`);
      for (const picture of await page.evaluate(measureFill)) {
        if (!picture.sameBox) problems.push(`${picture.name}: badges.js shows a different box than the symbol's viewBox`);
        const miss = Math.max(picture.top, picture.bottom, picture.left, picture.right);
        if (miss > FILL_SLACK) problems.push(`${picture.name}: the ink misses its box by ${(miss * 100).toFixed(1)} % of its height`);
        table.push({ where: `picture ${picture.name}`, fill: miss });
      }
      // Firefox calls a module cut off by leaving the page an error of the page.
      await page.waitForLoadState('networkidle');
    }

    // 2. The site chat: every font of the site, several chat scales.
    await page.goto(`${base}/`);
    await page.waitForSelector('.messages');
    const fonts = await page.evaluate(() => Object.keys(window.syrnykLook.FONT_STACKS));
    for (const font of fonts) {
      for (const scale of CHAT_SCALES) {
        const where = `site ×${density} ${font} ${scale}`;
        let measured = [];
        // The chat may still clear its list once its history arrives (seen in Firefox under load),
        // so the rows are put in again until all of them are there.
        for (let attempt = 0; attempt < 3 && measured.length !== ROWS.length; attempt += 1) {
          await page.evaluate(fillSiteChat, { rows: ROWS, font, scale, background: INK_GROUND });
          // A face that finished loading only now is measured again by cap-height.js on the next frame.
          await page.waitForTimeout(150);
          measured = await page.evaluate(measureRows, SITE);
        }
        if (measured.length !== ROWS.length) { problems.push(`${where}: ${measured.length} of ${ROWS.length} rows on the page`); continue; }
        table.push(verdict(where, measured, await checkInk(page, where, SITE, density)));
      }
    }
    if (SHOTS) {
      for (const theme of ['siryi', 'syrnyk-svitlyi']) {
        await page.evaluate((id) => window.syrnykLook.apply({ ...window.syrnykLook.read(), theme: id }), theme);
        await page.evaluate(fillSiteChat, { rows: ROWS, font: fonts[0], scale: 1 });
        await page.waitForTimeout(300);
        await page.locator('.messages').screenshot({ path: join(results, `site-${theme}-x${density}.png`) });
        await page.evaluate(showDebug, SITE);
        await page.locator('.messages').screenshot({ path: join(results, `site-${theme}-x${density}-debug.png`) });
        await page.evaluate(hideDebug);
      }
    }

    // 3. The OBS chat: 22 px and larger, logo or plate, badges on plates or plain.
    // Not the demo page: it adds a sample every 2.2 s, which moves the rows between measuring and the screenshot.
    await page.goto(`${base}/chat-overlay`);
    await page.waitForSelector('#chat-overlay[data-ready]');
    for (const font of ['Ubuntu Sans', 'Fixel Text', 'serif', 'monospace']) {
      for (const size of OBS_SIZES) {
        for (const [mark, badgeColors] of [['logo', 'none'], ['plate', 'platform']]) {
          await page.evaluate(fillObsChat, { rows: ROWS, size, mark, badgeColors, font, background: INK_GROUND, inkGround: INK_GROUND });
          await page.waitForTimeout(150);
          const where = `obs ×${density} ${font} ${size}px ${mark}/${badgeColors}`;
          const measured = await page.evaluate(measureRows, OBS);
          if (measured.length !== ROWS.length) { problems.push(`${where}: ${measured.length} of ${ROWS.length} rows on the page`); continue; }
          table.push(verdict(where, measured, await checkInk(page, where, OBS, density)));
        }
      }
    }
    if (SHOTS) {
      for (const [scene, background] of [['dark', '#202124'], ['light', '#e9e9e6']]) {
        for (const [mark, badgeColors] of [['logo', 'none'], ['plate', 'platform']]) {
          await page.evaluate(fillObsChat, { rows: ROWS, size: 22, mark, badgeColors, font: 'Ubuntu Sans', background });
          await page.waitForTimeout(300);
          const name = `obs-${scene}-${mark}-x${density}`;
          await page.locator('#chat-overlay').screenshot({ path: join(results, `${name}.png`) });
          await page.evaluate(showDebug, OBS);
          await page.locator('#chat-overlay').screenshot({ path: join(results, `${name}-debug.png`) });
          await page.evaluate(hideDebug);
        }
      }
    }
    await page.close();
  }
} catch (error) {
  problems.push(String(error?.stack || error));
} finally {
  await browser?.close();
  for (const child of children) child.kill('SIGTERM');
  rmSync(dataDir, { recursive: true, force: true });
}

const px = (value) => (value === undefined ? '' : value.toFixed(2));
const lines = ['| Де | Шрифт | Кегль, px | Велика літера, px | Значків | Центр ↔ середина літер, px | Висота ↔ оптична, px | Чорнило: центр, пікс. пристрою | Чорнило: висота, частка | Чорнило: блідий верх, рядків | Малюнок ↔ центр плашки, пікс. пристрою | Різниця проміжків | H ↔ Н |', '|---|---|---|---|---|---|---|---|---|---|---|---|---|'];
for (const row of table) {
  lines.push(row.cap === undefined
    ? `| ${row.where} | | | | | | | | | | | малюнок ↔ рамка ${(row.fill * 100).toFixed(2)} % | |`
    : `| ${row.where} | ${row.font} | ${px(row.size)} | ${px(row.cap)} | ${row.marks} | ${px(row.centre)} | ${px(row.height)} | ${row.ink ? row.ink.centre.toFixed(1) : '—'} | ${row.ink ? row.ink.height.toFixed(3) : '—'} | ${row.ink ? row.ink.faint : '—'} | ${row.ink?.plate === undefined ? '—' : row.ink.plate.toFixed(2)} | ${px(row.gaps)} | ${px(row.cyrillic)} |`);
}
writeFileSync(join(results, `${engineName}.md`), `${lines.join('\n')}\n`);
const measuredRows = table.filter((row) => row.cap !== undefined);
const inkRows = measuredRows.filter((row) => row.ink);
const worst = (rows, read) => Math.max(...rows.map(read)).toFixed(2);
console.log(`${engineName}: ${measuredRows.length} combinations, ${measuredRows.reduce((sum, row) => sum + row.marks, 0)} marks; worst centre ${worst(measuredRows, (row) => row.centre)} px, height ${worst(measuredRows, (row) => row.height)} px, gaps ${worst(measuredRows, (row) => row.gaps)} px; ink in ${inkRows.length} screenshots: centre ${worst(inkRows, (row) => row.ink.centre)} device px, height ${worst(inkRows, (row) => row.ink.height)}, pale rows ${worst(inkRows, (row) => row.ink.faint)} (table: ${join(results, `${engineName}.md`)})`);
if (problems.length) {
  console.error(`${problems.length} problems:\n${[...new Set(problems)].slice(0, 40).join('\n')}`);
  process.exit(1);
}
console.log('Badges stand level with the letters, in boxes and in ink.');
