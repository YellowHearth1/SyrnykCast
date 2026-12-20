#!/usr/bin/env node
// Checks the interface translations (В-744): every language file has exactly the keys of the
// English reference, each string keeps the same {variables}, nothing is left empty, and every file
// is registered where the program chooses its language. docs/TRANSLATING.md tells translators how
// to run it.
//
// A file for the muscovite language (ru, ru-RU…) is refused: SyrnykCast ships no muscovite
// interface («Region policy» in AGENTS.md).
//
// Usage: node scripts/locales.mjs
import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');

/** Every set of language files: the folder, the module that imports each file, other lists of them. */
export const SETS = [
  {
    name: 'site',
    folder: 'web/assets/locales',
    registry: 'web/assets/i18n.js',
    // The offline cache needs every file, and the main page preloads them so they come at once.
    mentions: [
      { file: 'web/sw.js', text: (tag) => `'/assets/locales/${tag}.js'` },
      { file: 'web/index.html', text: (tag) => `<link rel="modulepreload" href="/assets/locales/${tag}.js">` },
    ],
  },
];

const REFERENCE = 'en';
/** A language file name: a language tag such as `uk`, `pl` or `pt-BR`, then `.js`. */
const FILE_NAME = /^([a-z]{2,3}(?:-[A-Za-z0-9]{2,8})*)\.js$/;

/** Whether a language tag is muscovite: the primary subtag decides, as in region-gate.js. */
export const isMuscovite = (tag) => tag.toLowerCase().split('-')[0] === 'ru';

/** The {variables} of a string, sorted, with repeats: `{name}` and `{нік}` alike. */
export const placeholders = (text) => [...text.matchAll(/\{([^{}\s]+)\}/gu)].map((match) => match[1]).sort();

const kind = (value) => (Array.isArray(value) ? 'list' : value === null ? 'null' : typeof value);

/**
 * Compares one translation with the reference and returns its problems as plain sentences.
 * Nested objects are sections; lists hold word forms and must keep their length.
 */
export function compare(reference, translation, path = []) {
  const problems = [];
  const where = (key) => [...path, key].join('.');
  for (const [key, expected] of Object.entries(reference)) {
    if (!Object.hasOwn(translation, key)) {
      problems.push(`${where(key)}: missing (English: ${JSON.stringify(expected)})`);
      continue;
    }
    const actual = translation[key];
    if (kind(actual) !== kind(expected)) {
      problems.push(`${where(key)}: is a ${kind(actual)}, English has a ${kind(expected)}`);
    } else if (kind(expected) === 'object') {
      problems.push(...compare(expected, actual, [...path, key]));
    } else if (kind(expected) === 'list') {
      if (actual.length !== expected.length) problems.push(`${where(key)}: ${actual.length} forms, English has ${expected.length}`);
      expected.forEach((form, index) => problems.push(...compareText(form, actual[index], `${where(key)}[${index}]`)));
    } else if (kind(expected) === 'string') {
      problems.push(...compareText(expected, actual, where(key)));
    } else {
      problems.push(`${where(key)}: only text, lists of text and sections are allowed`);
    }
  }
  for (const key of Object.keys(translation)) {
    if (!Object.hasOwn(reference, key)) problems.push(`${where(key)}: not in English; remove it or add it to en.js first`);
  }
  return problems;
}

function compareText(expected, actual, where) {
  if (typeof actual !== 'string') return [`${where}: is not text`];
  if (expected !== '' && actual.trim() === '') return [`${where}: empty`];
  const list = (names) => (names.length ? names.map((name) => `{${name}}`).join(' ') : 'none');
  const want = list(placeholders(expected));
  const have = list(placeholders(actual));
  return want === have ? [] : [`${where}: variables ${have}, English has ${want}`];
}

/** Loads a language file the way a browser does: an ES module whose default export is the strings. */
export async function load(file) {
  const source = readFileSync(file, 'utf8');
  const module = await import(`data:text/javascript;base64,${Buffer.from(source).toString('base64')}`);
  if (kind(module.default) !== 'object') throw new Error('the file must `export default { … }`');
  return module.default;
}

/** The language files a registry module imports, such as `import uk from './locales/uk.js'`. */
export function registered(registrySource) {
  return new Set([...registrySource.matchAll(/^import \w+ from '\.\/locales\/([^']+)\.js';$/gmu)].map((match) => match[1]));
}

/** Checks one set of language files; returns its problems, each starting with the file. */
export async function checkSet({ folder, registry, mentions = [] }, root = ROOT) {
  const problems = [];
  const dir = join(root, folder);
  const files = readdirSync(dir).filter((name) => name.endsWith('.js')).sort();
  const name = (file) => relative(root, join(dir, file));
  const tags = [];
  for (const file of files) {
    const tag = file.match(FILE_NAME)?.[1];
    if (!tag) problems.push(`${name(file)}: the name must be a language code such as uk.js or pt-BR.js`);
    else if (isMuscovite(tag)) problems.push(`${name(file)}: SyrnykCast ships no muscovite interface («Region policy» in AGENTS.md); remove the file`);
    else tags.push(tag);
  }
  if (!tags.includes(REFERENCE)) return [...problems, `${folder}: ${REFERENCE}.js, the reference, is missing`];
  const reference = await load(join(dir, `${REFERENCE}.js`));
  for (const tag of tags) {
    if (tag === REFERENCE) continue;
    try {
      problems.push(...compare(reference, await load(join(dir, `${tag}.js`))).map((problem) => `${name(`${tag}.js`)}: ${problem}`));
    } catch (error) {
      problems.push(`${name(`${tag}.js`)}: cannot be read: ${error.message}`);
    }
  }
  const imported = registered(readFileSync(join(root, registry), 'utf8'));
  for (const tag of tags) if (!imported.has(tag)) problems.push(`${registry}: does not import ./locales/${tag}.js, so the language is never shown`);
  for (const tag of imported) if (!tags.includes(tag)) problems.push(`${registry}: imports ./locales/${tag}.js, which does not exist`);
  for (const { file, text } of mentions) {
    const source = readFileSync(join(root, file), 'utf8');
    for (const tag of tags) if (!source.includes(text(tag))) problems.push(`${file}: add ${text(tag)} (see docs/TRANSLATING.md)`);
  }
  return problems;
}

async function main() {
  let failed = false;
  for (const set of SETS) {
    const problems = await checkSet(set);
    if (problems.length) {
      failed = true;
      console.error(`Translations of the ${set.name} (${set.folder}):`);
      for (const problem of problems) console.error(`  ${problem}`);
    } else {
      console.log(`${set.name}: every language has the keys and variables of English`);
    }
  }
  if (failed) process.exit(1);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) await main();
