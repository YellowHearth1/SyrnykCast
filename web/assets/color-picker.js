// A colour picker that looks and works the same in every browser (В-524): a
// square for saturation and brightness, a strip for the hue, and the colour's code for those who
// know it. The whole range of colours can be chosen; pages still make the name readable on their
// theme. Mouse, touch and the arrow keys all work.
import { el } from './common.js';

const clamp = (value, low, high) => Math.min(high, Math.max(low, value));

/** HSV (hue 0–360, saturation and value 0–1) to `#rrggbb`. */
export function hsvToHex(hue, saturation, value) {
  const channel = (n) => {
    const k = (n + hue / 60) % 6;
    const level = value - value * saturation * Math.max(0, Math.min(k, 4 - k, 1));
    return Math.round(level * 255).toString(16).padStart(2, '0');
  };
  return `#${channel(5)}${channel(3)}${channel(1)}`;
}

/** `#rrggbb` to HSV; anything else gives a warm yellow. */
export function hexToHsv(hex) {
  const match = /^#([0-9a-f]{6})$/i.exec(hex || '');
  const number = match ? parseInt(match[1], 16) : 0xe8c24a;
  const [r, g, b] = [(number >> 16) & 255, (number >> 8) & 255, number & 255].map((part) => part / 255);
  const max = Math.max(r, g, b);
  const delta = max - Math.min(r, g, b);
  let hue = 0;
  if (delta) {
    if (max === r) hue = 60 * (((g - b) / delta) % 6);
    else if (max === g) hue = 60 * ((b - r) / delta + 2);
    else hue = 60 * ((r - g) / delta + 4);
  }
  return [(hue + 360) % 360, max ? delta / max : 0, max];
}

/**
 * The picker. `onChange` gets `#rrggbb` whenever the person changes the colour (not at the
 * start); `labels` names the square, the hue strip and the code field for screen readers.
 */
export function colorPicker(start, onChange, labels) {
  let [hue, saturation, value] = hexToHsv(start);
  const knob = el('span', { class: 'cp-knob' });
  const square = el('div', { class: 'cp-square', tabindex: '0', role: 'slider', 'aria-label': labels.square }, knob);
  const strip = el('input', { type: 'range', class: 'cp-hue', min: '0', max: '359', value: String(Math.round(hue)), 'aria-label': labels.hue });
  const code = el('input', { class: 'cp-code', maxLength: 7, spellcheck: false, autocomplete: 'off', 'aria-label': labels.code });
  const swatch = el('span', { class: 'cp-swatch', 'aria-hidden': 'true' });
  const paint = (changed, fromCode = false) => {
    const hex = hsvToHex(hue, saturation, value);
    square.style.backgroundColor = `hsl(${hue} 100% 50%)`;
    knob.style.left = `${saturation * 100}%`;
    knob.style.top = `${(1 - value) * 100}%`;
    swatch.style.backgroundColor = hex;
    square.setAttribute('aria-valuetext', hex);
    if (!fromCode) code.value = hex;
    if (changed) onChange(hex);
  };
  const pick = (event) => {
    const box = square.getBoundingClientRect();
    saturation = clamp((event.clientX - box.left) / box.width, 0, 1);
    value = 1 - clamp((event.clientY - box.top) / box.height, 0, 1);
    paint(true);
  };
  square.addEventListener('pointerdown', (event) => { square.setPointerCapture(event.pointerId); pick(event); });
  square.addEventListener('pointermove', (event) => { if (square.hasPointerCapture(event.pointerId)) pick(event); });
  square.addEventListener('keydown', (event) => {
    const step = event.shiftKey ? 0.1 : 0.02;
    const moves = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, step], ArrowDown: [0, -step] };
    const move = moves[event.key];
    if (!move) return;
    event.preventDefault();
    saturation = clamp(saturation + move[0], 0, 1);
    value = clamp(value + move[1], 0, 1);
    paint(true);
  });
  strip.addEventListener('input', () => { hue = Number(strip.value); paint(true); });
  code.addEventListener('input', () => {
    if (!/^#[0-9a-f]{6}$/i.test(code.value)) return;
    [hue, saturation, value] = hexToHsv(code.value);
    strip.value = String(Math.round(hue));
    paint(true, true);
  });
  paint(false);
  const node = el('div', { class: 'color-picker stack-tight' }, square, strip, el('div', { class: 'row' }, swatch, code));
  node.value = () => hsvToHex(hue, saturation, value);
  return node;
}
