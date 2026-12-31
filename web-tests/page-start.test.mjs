// The first page names every file its code needs, so a browser far from the server asks for all of them at once
// instead of learning about them one import after another.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';

const web = new URL('../web/', import.meta.url).pathname;

/** The module and everything it imports before it runs; `import()` comes later and is not counted. */
function needed(file, found = new Set()) {
  if (found.has(file)) return found;
  found.add(file);
  const code = readFileSync(join(web, file), 'utf8');
  for (const [, path] of code.matchAll(/^(?:import|export)\s[^;]*?from\s+'(\.[^']+)'|^import\s+'(\.[^']+)'/gm)) needed(join(dirname(file), path), found);
  return found;
}

for (const [page, start] of [['index.html', 'assets/viewer.js'], ['embed.html', 'assets/embed.js']]) {
  test(`${page} names the modules it needs`, () => {
    const html = readFileSync(join(web, page), 'utf8');
    const named = [...html.matchAll(/<link rel="modulepreload" href="\/([^"]+)">/g)].map((match) => match[1]);
    const modules = [...needed(start)].filter((file) => file !== start);
    assert.deepEqual([...named].sort(), [...modules, 'assets/locales/{{LOCALE}}.js'].sort());
    assert.ok(html.includes(`<script type="module" src="/${start}"></script>`));
  });
}
