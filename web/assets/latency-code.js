// Time code drawn into the picture so latency can be read from any video player.
// Layout: start guard, 32 bits of Unix milliseconds, CRC-8, end guard.

export const COLUMNS = 48;
export const BAND_TOP = 0.44;
export const BAND_HEIGHT = 0.12;
const START = [1, 0, 1, 0];
const END = [0, 1, 0, 1];
const WRAP = 2 ** 32;
const MIN_CONTRAST = 48;
const MAX_LATENCY_MS = 120000;

export function crc8(bytes) {
  let crc = 0;
  for (const byte of bytes) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit += 1) crc = crc & 0x80 ? ((crc << 1) ^ 0x07) & 0xff : (crc << 1) & 0xff;
  }
  return crc;
}

function bytesOf(ms) {
  const low = Math.floor(ms) % WRAP;
  return [Math.floor(low / 2 ** 24) & 255, Math.floor(low / 2 ** 16) & 255, Math.floor(low / 2 ** 8) & 255, low & 255];
}

/** Returns one 0 or 1 for every column. */
export function encodeCells(ms) {
  const bytes = bytesOf(ms);
  const bits = [...bytes, crc8(bytes)].flatMap((byte) => Array.from({ length: 8 }, (_, index) => (byte >> (7 - index)) & 1));
  return [...START, ...bits, ...END];
}

/** Reads the low 32 bits of the time from column brightness, or null when the code is not valid. */
export function decodeCells(values) {
  if (values.length !== COLUMNS) return null;
  const low = Math.min(...values);
  const high = Math.max(...values);
  if (high - low < MIN_CONTRAST) return null;
  const threshold = (low + high) / 2;
  const bits = values.map((value) => (value > threshold ? 1 : 0));
  if (START.some((bit, index) => bits[index] !== bit) || END.some((bit, index) => bits[COLUMNS - END.length + index] !== bit)) return null;
  const bytes = [];
  for (let index = 0; index < 5; index += 1) {
    bytes.push(bits.slice(START.length + index * 8, START.length + (index + 1) * 8).reduce((sum, bit) => sum * 2 + bit, 0));
  }
  if (crc8(bytes.slice(0, 4)) !== bytes[4]) return null;
  return bytes.slice(0, 4).reduce((sum, byte) => sum * 256 + byte, 0);
}

/** Averages brightness of the middle of every column in an RGBA picture of the band. */
export function columnsFromPixels(data, width, height) {
  const values = [];
  const rows = [Math.floor(height * 0.35), Math.floor(height * 0.5), Math.floor(height * 0.65)];
  for (let column = 0; column < COLUMNS; column += 1) {
    const center = Math.floor(((column + 0.5) * width) / COLUMNS);
    let sum = 0;
    let count = 0;
    for (const row of rows) {
      for (let x = Math.max(0, center - 1); x <= Math.min(width - 1, center + 1); x += 1) {
        const at = (row * width + x) * 4;
        sum += 0.2126 * data[at] + 0.7152 * data[at + 1] + 0.0722 * data[at + 2];
        count += 1;
      }
    }
    values.push(sum / count);
  }
  return values;
}

/** Turns a decoded value into latency at the moment `nowMs`, or null when it is implausible. */
export function latencyFrom(nowMs, low) {
  const age = ((Math.floor(nowMs) - low) % WRAP + WRAP) % WRAP;
  return age <= MAX_LATENCY_MS ? age : null;
}
