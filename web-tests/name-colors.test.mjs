// Name and badge colours of the chat (web/assets/name-colors.js): every colour of the set reads at
// 4.5:1 on the bg, panel and raised colours of every built-in theme, and a colour a person chose is
// limited to a readable one without losing its hue.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { MIN_CONTRAST, NAME_HUES, badgeTints, contrast, hexToOklch, namePalette, readableColor } from '../web/assets/name-colors.js';

/** The built-in themes from syrnyk-core: id, light or dark, and the bg, panel and raised colours. */
function presets() {
  const source = readFileSync(new URL('../crates/syrnyk-core/src/look.rs', import.meta.url), 'utf8');
  const found = [...source.matchAll(/preset\(\s*"([^"]+)"[\s\S]*?palette\(\s*(DARK|LIGHT),\s*\[([^\]]+)\]/g)];
  return found.map(([, id, kind, colours]) => {
    const [bg, panel, raised] = colours.split(',').map((value) => value.trim()).filter(Boolean).map((value) => `#${value.replace('0x', '')}`);
    return { id, light: kind === 'LIGHT', surfaces: [bg, panel, raised] };
  });
}

const hueDistance = (a, b) => Math.min(Math.abs(a - b), 360 - Math.abs(a - b));

test('the theme list is read from look.rs', () => {
  const themes = presets();
  assert.ok(themes.length >= 20, `only ${themes.length} themes found`);
  assert.ok(themes.some((theme) => theme.light) && themes.some((theme) => !theme.light));
});

test('every name colour reads at 4.5:1 on every built-in theme', () => {
  for (const { id, light, surfaces } of presets()) {
    for (const colour of namePalette(light)) {
      for (const surface of surfaces) {
        const ratio = contrast(colour, surface);
        assert.ok(ratio >= MIN_CONTRAST, `${colour} on ${surface} (${id}): ${ratio.toFixed(2)}:1`);
      }
    }
  }
});

test('every badge colour reads on every built-in theme', () => {
  for (const { id, light, surfaces } of presets()) {
    for (const [name, colour] of Object.entries(badgeTints(light, surfaces))) {
      const wanted = ['twitch', 'youtube'].includes(name) ? 3 : MIN_CONTRAST;
      for (const surface of surfaces) assert.ok(contrast(colour, surface) >= wanted, `${name} ${colour} on ${surface} (${id})`);
    }
  }
});

test('the set has one lightness and distinct hues', () => {
  for (const light of [false, true]) {
    const tones = namePalette(light).map(hexToOklch);
    const lightness = tones.map(([value]) => value);
    assert.ok(Math.max(...lightness) - Math.min(...lightness) < 0.01, `lightness spread ${lightness}`);
    tones.forEach(([, , hue], index) => assert.ok(hueDistance(hue, NAME_HUES[index]) < 3, `hue ${hue} drifted from ${NAME_HUES[index]}`));
  }
  const sorted = [...NAME_HUES].sort((a, b) => a - b);
  sorted.forEach((hue, index) => assert.ok(hueDistance(hue, sorted[(index + 1) % sorted.length]) >= 25, `hues ${hue} and its neighbour are too close`));
});

test('a chosen colour that does not read is moved in lightness only', () => {
  const cases = [['#1a1a80', '#1e1e21'], ['#ffff00', '#ffffff'], ['#000000', '#000000'], ['#ff0033', '#ff0033']];
  for (const [chosen, panel] of cases) {
    const shown = readableColor(chosen, [panel]);
    assert.ok(contrast(shown, panel) >= MIN_CONTRAST, `${chosen} → ${shown} on ${panel}`);
    const [, chroma, hue] = hexToOklch(chosen);
    const [, , shownHue] = hexToOklch(shown);
    if (chroma > 0.05 && !['#000000', '#ffffff'].includes(shown)) assert.ok(hueDistance(hue, shownHue) < 8, `${chosen} → ${shown} changed hue`);
  }
});

test('a colour that already reads is left as chosen', () => {
  assert.equal(readableColor('#ffd87a', ['#1e1e21']), '#ffd87a');
  assert.equal(readableColor('#1e6b3a', ['#ffffff', '#f0e8d2']), '#1e6b3a');
});

test('malformed colours are passed through untouched', () => {
  assert.equal(readableColor('red', ['#ffffff']), 'red');
  assert.equal(readableColor('#abcdef', ['oklch(0.5 0 0)']), '#abcdef');
});
