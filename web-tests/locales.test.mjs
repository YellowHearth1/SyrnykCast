// The translation check (scripts/locales.mjs, В-744) finds every kind of mistake it promises.
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { checkSet, compare, isMuscovite, placeholders } from '../scripts/locales.mjs';

const reference = { send: 'Send', hello: 'Hello, {name}!', viewersOne: 'viewer', ordinals: '', look: { theme: 'Theme {n}' } };

test('a complete translation passes', () => {
  assert.deepEqual(compare(reference, { send: 'Wyślij', hello: 'Cześć, {name}!', viewersOne: 'widz', ordinals: '', look: { theme: 'Motyw {n}' } }), []);
});

test('missing, extra, empty and changed variables are reported', () => {
  const problems = compare(reference, { send: ' ', hello: 'Cześć, {imie}!', ordinals: 'x', look: { theme: 'Motyw', extra: 'x' }, more: 'x' });
  assert.deepEqual(problems, [
    'send: empty',
    'hello: variables {imie}, English has {name}',
    'viewersOne: missing (English: "viewer")',
    'look.theme: variables none, English has {n}',
    'look.extra: not in English; remove it or add it to en.js first',
    'more: not in English; remove it or add it to en.js first',
  ]);
});

test('a variable used twice is not the same as once', () => {
  assert.deepEqual(compare({ a: '{n} of {n}' }, { a: '{n}' }), ['a: variables {n}, English has {n} {n}']);
});

test('variables may have Cyrillic names that the bot understands', () => {
  assert.deepEqual(placeholders('{нік} або {name}'), ['name', 'нік']);
});

test('a muscovite file is refused and every file must be registered', async () => {
  assert.ok(isMuscovite('ru') && isMuscovite('ru-BY') && !isMuscovite('be') && !isMuscovite('uk'));
  const root = mkdtempSync(join(tmpdir(), 'locales-'));
  mkdirSync(join(root, 'locales'));
  writeFileSync(join(root, 'locales/en.js'), "export default { send: 'Send' };\n");
  writeFileSync(join(root, 'locales/pl.js'), "export default { send: 'Wyślij' };\n");
  writeFileSync(join(root, 'locales/ru.js'), "export default { send: 'x' };\n");
  writeFileSync(join(root, 'i18n.js'), "const FILES = { en: () => import('./locales/en.js') };\nimport de from './locales/de.js';\n");
  writeFileSync(join(root, 'sw.js'), "const SHELL = ['/x/en.js'];\n");
  const mentions = [{ file: 'sw.js', text: (tag) => `'/x/${tag}.js'` }];
  assert.deepEqual(await checkSet({ folder: 'locales', registry: 'i18n.js', mentions }, root), [
    'locales/ru.js: SyrnykCast ships no muscovite interface («Region policy» in AGENTS.md); remove the file',
    'i18n.js: does not import ./locales/pl.js, so the language is never shown',
    'i18n.js: imports ./locales/de.js, which does not exist',
    "sw.js: add '/x/pl.js' (see docs/TRANSLATING.md)",
  ]);
});
