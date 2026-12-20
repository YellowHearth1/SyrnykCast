# Translating SyrnykCast

[Українською](TRANSLATING.uk.md)

SyrnykCast ships in Ukrainian and English. Anyone can add another language: every interface
language is one file, and a script checks it before you send it. You need a text editor, Git and
[Node.js](https://nodejs.org/) 20 or newer. Rust is needed only to see the translation in a running
site.

> **No muscovite translation.** muscovy is waging a war against Ukraine, and SyrnykCast serves no
> muscovite interface. A translation into the muscovite language (`ru`) will never be part of an
> official SyrnykCast release, and a pull request that adds one is closed. Browsers set to that
> language are refused (see «Region policy» in [AGENTS.md](../AGENTS.md)).

## Which files to translate

| What | File | Notes |
|---|---|---|
| The site's interface | `web/assets/locales/en.js` | The reference. Copy it to `web/assets/locales/xx.js`. |
| The privacy page | `web/privacy.html` | One `<article data-language="…">` per language. Copy the English one and set `data-language="xx"`. |

`xx` is your language's code from [BCP 47](https://www.rfc-editor.org/info/bcp47): `pl`, `de`, `cs`,
or a code with a region such as `pt-BR`. Belarusian is `be`; until it has its own file, browsers set
to Belarusian see the Ukrainian interface.

Not every string is in a language file yet. These parts still keep their Ukrainian and English text
in the code and are moved one by one ([docs/ROADMAP.md](ROADMAP.md), requirement В-744):

- the owner's settings (`/admin`) and the studio, which are in Ukrainian only;
- the recordings page and the recordings settings, the «Appearance» window, the look constructor,
  the link warnings in the chat and the shared glossary (tooltips);
- the warning page before a link to another site (`/go`) and other messages of the server;
- the app for Linux and Android (`apps/syrnykcast-app/ui/app.js`);
- the owner's guide (`docs/guide/`), which is in Ukrainian only.

## How a language file works

Open `web/assets/locales/en.js`. The comment at its top explains the format; in short:

- Each line is `key: 'text',`. Translate the text only. Keep the key, the quotes and the comma.
  Text with an apostrophe is written in double quotes: `"Don't"`.
- Words in braces, such as `{name}` or `{count}`, are filled in by the site. Keep each one exactly as
  it is, in Latin letters, once. Move it wherever your sentence needs it. The comment above the line
  says what it holds.
- «Button: at most N characters» is the longer of the current Ukrainian and English texts. A longer
  label may wrap onto a second line on a phone; keep it short and check it at phone width.
- A word that follows a number has three keys: `xOne`, `xFew` and `xMany`. The site picks one by
  your language's plural rules (`Intl.PluralRules` of the browser): «one» → `xOne`, «few» → `xFew`,
  any other category → `xMany`. Languages with one form for every number use the same word three
  times.
- `streakOrdinals` is a comma-separated list of ordinal words starting from 0, such as
  `,,Second,Third`. Leave it empty to show the digits with English endings (2nd, 3rd).
- Sections follow the screens of the site, so neighbouring strings appear together.

Write the way the English and Ukrainian texts do: short, plain and exact, so that a newcomer
understands each sentence. Buttons say what happens («Save», «Remove the pack»). Do not add the
name «SyrnykCast» or «Syrnyk» where the English text does not have it: each site has its own name.

Some data has only Ukrainian and English versions and is shown in English in a new language: the
names of the built-in themes, the names of the site's own emoji, the names of the channel's
currency, and the reasons in the list of blocked sites. Ask in your pull request if your language
needs them.

## Add the language to the site

The site has no language menu: it shows the first language in the visitor's browser settings that
it has a file for, and English when none matches. Your language joins that list in three places:

1. `web/assets/i18n.js`: an import line next to the others, and the code in `STRINGS`:

   ```js
   import pl from './locales/pl.js';
   const STRINGS = { uk, en, pl };
   ```

2. `web/sw.js`: `'/assets/locales/pl.js'` in the `SHELL` list, so the offline page works in your
   language. Raise the number in `VERSION` by one.
3. `web/index.html`: `<link rel="modulepreload" href="/assets/locales/pl.js">` next to the other two,
   so the main page loads it without a delay.

## Check your translation

Run the check from the repository's folder:

```bash
node scripts/locales.mjs
```

It says «site: every language has the keys and variables of English» when everything is in place.
Otherwise, it lists each problem with its key: a missing or extra key, an empty text, a changed
`{variable}`, a file that is not added to `i18n.js`, `sw.js` or `index.html`.

To see the translation in a running site you need Rust 1.91 or newer (see «Quick start» in the
[README](../README.md)):

```bash
cargo run -p syrnykcast -- setup
```

Finish the setup wizard in local mode and open <http://localhost:8081/>. A debug build reads the
files of `web/` from the disk, so a page reload shows your changes without building again.

Put your language first in the browser's settings (Firefox: Settings → General → Language →
Choose; Chromium: Settings → Languages), or start Chromium with `--lang=pl`. Then look at the
viewer page, the chat, the sign-in window, the «Subscribe» window and the menus of the chat. In the
browser's developer tools, switch on the device toolbar and check a phone width of 360 pixels:
buttons should not wrap or be cut.

If you can run the whole project check, `scripts/check.sh --browser` also starts the browser tests.

## Send a pull request

1. Fork the repository on GitHub and create a branch, for example `translation-pl`.
2. Commit `web/assets/locales/pl.js`, the lines in `i18n.js`, `sw.js` and `index.html`, and the
   privacy page article if you translated it.
3. Run `node scripts/locales.mjs` once more.
4. Open the pull request. Write the language, whether you are a native speaker, what you looked at
   in the browser, and any string you were not sure about. Screenshots at phone width help.

When the English file changes later, `node scripts/locales.mjs` lists the keys your file lacks and
the strings whose variables changed. A pull request that changes English strings updates every language file in the same
change, at least by copying the English text; translators then replace it.
