// Badges and platform logos before a name are exactly as tall as the name's capital letters as the
// browser draws them: the bottom on the baseline, the top level with the top of «H» (В-695).
//
// CSS `1cap` alone does not get there. It is the font's own figure, while a screen without
// high pixel density snaps the letters to whole pixels: Ubuntu Sans Bold at 16 px has 1cap =
// 11.08 px but a drawn «H» of 12 px, so a badge of 1cap would stand a pixel short of the letters.
// Some fonts also carry a wrong figure. A canvas draws text the way the page does (checked in
// Chromium and Firefox for every font the site offers, 13…44 px, pixel densities 1 and 2), so the
// height is measured there once per font, size and pixel density and handed to CSS as --cap-h.
// Until then, and where measuring is impossible, app.css falls back to 1cap, or .7em in browsers
// without the unit (OBS before CEF 118).

/** Elements whose badges share one font, and where their letters are. */
const HOLDERS = '.messages, .co-msg, .cap-fit';
const LETTERS = '.author, .co-name, .co-notice-line b';

const heights = new Map();
let context = null;

/** The drawn height of capital letters, in CSS pixels, for the font of a computed style. */
export function capHeight(style) {
  const ratio = globalThis.devicePixelRatio || 1;
  const size = Number.parseFloat(style.fontSize);
  const key = `${style.fontStyle} ${style.fontWeight} ${size} ${style.fontFamily} ${ratio}`;
  if (!heights.has(key)) {
    context ||= document.createElement('canvas').getContext('2d');
    // Measured at the size in device pixels: that is the size the letters are snapped at.
    context.font = `${style.fontStyle} ${style.fontWeight} ${size * ratio}px ${style.fontFamily}`;
    heights.set(key, context.measureText('H').actualBoundingBoxAscent / ratio);
  }
  return heights.get(key);
}

/** Sets --cap-h on `holder` from the letters inside it (or its own text when there are none). */
export function fitCapHeight(holder) {
  const letters = holder.querySelector(LETTERS) || holder;
  if (!letters.isConnected) return;
  const height = capHeight(getComputedStyle(letters));
  if (!(height > 0)) return;
  const value = `${height}px`;
  if (holder.style.getPropertyValue('--cap-h') !== value) holder.style.setProperty('--cap-h', value);
}

/** Fits every holder under `root`, and `root` itself when it is one. */
export function fitCapHeights(root = document) {
  if (root.matches?.(HOLDERS)) fitCapHeight(root);
  for (const holder of root.querySelectorAll(HOLDERS)) fitCapHeight(holder);
}

let watching = false;

/**
 * Measures again when it can change: a web font has loaded, the page was zoomed (the pixel
 * density changes with it) or the viewer changed the look.
 */
export function watchCapHeights() {
  if (watching) return;
  watching = true;
  let pending = 0;
  const refit = () => {
    cancelAnimationFrame(pending);
    pending = requestAnimationFrame(() => fitCapHeights());
  };
  document.fonts?.addEventListener('loadingdone', () => { heights.clear(); refit(); });
  window.addEventListener('resize', refit);
  document.addEventListener('syrnyk-look-change', refit);
  refit();
}
