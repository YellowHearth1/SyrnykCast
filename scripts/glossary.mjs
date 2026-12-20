// Writes docs/guide/glossary.md (English) and docs/guide/glossary.uk.md (Ukrainian) from
// web/assets/glossary.js, the dictionary the site shows as tooltips (В-495, В-496), so the guide
// and the site explain words the same way.
// `node scripts/glossary.mjs` rewrites the files; `--check` only fails when one is out of date.
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const { TERMS } = await import(new URL('../web/assets/glossary.js', import.meta.url));

const PAGES = {
  en: {
    file: 'docs/guide/glossary.md',
    head: `# Glossary

[Українською](glossary.uk.md)

Explanations of words found in the settings and the guide. On the site these words are marked: point at a word with the
mouse, move to it with the Tab key or tap it, and the same explanation appears.

The file is built by \`scripts/glossary.mjs\` from the site's dictionary \`web/assets/glossary.js\`; change the dictionary
there.`,
  },
  uk: {
    file: 'docs/guide/glossary.uk.md',
    head: `# Словник

[English](glossary.md)

Пояснення слів, які трапляються в налаштуваннях і посібнику. На сайті ці слова виділено: наведіть на слово мишу,
перейдіть до нього клавішею Tab або торкніться його, і з'явиться те саме пояснення.

Файл зібрано скриптом \`scripts/glossary.mjs\` зі словника сайту \`web/assets/glossary.js\`; змінюйте словник там.`,
  },
};

let stale = false;
for (const [language, page] of Object.entries(PAGES)) {
  // The explanation starts with the word itself: «VPS (…) — …». It becomes the entry's name.
  const sorted = TERMS.map((term) => {
    const [name, ...rest] = term[language].text.split(' — ');
    return { name, text: rest.join(' — ') };
  }).sort((a, b) => a.name.localeCompare(b.name, language));
  const text = `${page.head}

${sorted.map(({ name, text: body }) => `**${name}** — ${body}`).join('\n\n')}
`;
  const target = `${root}${page.file}`;
  if (process.argv.includes('--check')) {
    let current = '';
    try { current = readFileSync(target, 'utf8'); } catch { /* missing counts as out of date */ }
    if (current !== text) {
      console.error(`${page.file} differs from web/assets/glossary.js: run node scripts/glossary.mjs`);
      stale = true;
    }
  } else {
    writeFileSync(target, text);
  }
}
if (stale) process.exit(1);
