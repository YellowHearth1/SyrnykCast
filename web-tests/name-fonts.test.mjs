// The name fonts a subscriber may choose (В-587): the page's list is the server's, and every
// font has its two files and its rule in app.css.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const read = (path) => readFileSync(`${root}${path}`, 'utf8');

test('the page offers the fonts the server knows, each with its files and rule', async () => {
  const server = [...read('crates/syrnyk-core/src/name_font.rs').matchAll(/id: "([a-z-]+)"/g)].map((match) => match[1]);
  const source = read('web/assets/name-style-editor.js');
  const page = JSON.parse(/export const NAME_FONTS = (\[[^\]]*\]);/.exec(source)[1].replaceAll("'", '"'));
  assert.deepEqual(page, server);
  const css = read('web/assets/app.css');
  for (const id of server) {
    assert.ok(css.includes(`[data-name-font="${id}"]`), `${id} has no rule`);
  }
  for (const file of [...css.matchAll(/\/assets\/fonts\/names\/([A-Za-z]+-(?:cyrillic|latin)\.woff2)/g)].map((match) => match[1])) {
    assert.ok(existsSync(`${root}web/assets/fonts/names/${file}`), `${file} is missing`);
  }
});
