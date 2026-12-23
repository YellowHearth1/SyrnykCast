// The site's interface language and its strings. Every language has one file of its own in
// ./locales/ (В-744); docs/TRANSLATING.md explains how to translate one and add it here.
//
// The language follows the browser: the first language it lists that has a file here, Belarusian
// (be, be-BY, be-tarask…) shown in Ukrainian, English when nothing matches. A browser that lists the
// muscovite language (ru, ru-RU, ru-BY…) gets no interface at all: the server and region-gate.js
// refuse it («Region policy» in AGENTS.md), and no file here is ever chosen for it.
/**
 * Every interface language by its primary language subtag. English is the reference. Only the
 * chosen language's file is loaded: each is about 100 KiB, and `scripts/locales.mjs` checks that
 * every file has every key of English, so no second file is needed for missing words.
 */
const FILES = { uk: () => import('./locales/uk.js'), en: () => import('./locales/en.js') };
/** Languages without a file of their own that read another one. */
const READS_AS = { be: 'uk' };

function chooseLanguage() {
  for (const tag of navigator.languages || [navigator.language || 'uk']) {
    const primary = tag.toLowerCase().split('-')[0];
    const chosen = FILES[primary] ? primary : READS_AS[primary];
    if (chosen) return chosen;
  }
  return 'en';
}

export const language = chooseLanguage();
const strings = (await FILES[language]()).default;
export const t = (key) => strings[key] ?? key;

/** A string with its {variables} filled in: fill('netSince', { when: '…' }). */
export const fill = (key, values) => Object.entries(values).reduce((text, [name, value]) => text.replaceAll(`{${name}}`, String(value ?? '')), t(key));

const plurals = new Intl.PluralRules(language);
const PLURAL_KEYS = { one: 'One', few: 'Few', many: 'Many', other: 'Many' };

/** «1 глядач», «3 глядачі», «5 глядачів»: the word follows the number by the language's rules. */
export const count = (number, key) => `${number} ${t(`${key}${PLURAL_KEYS[plurals.select(number)] || 'Many'}`)}`;

/** «Друга», «11-та», «2nd»: the place of a stream in a watch streak (В-501…В-503). */
export function ordinal(number) {
  const word = t('streakOrdinals').split(',')[number];
  if (word) return word;
  if (language === 'uk') {
    // Ukrainian spelling adds the end of the ordinal word to the digits: 21-ша, 22-га, 23-тя, 27-ма, 40-ва.
    const lastTwo = number % 100;
    const last = number % 10;
    const ending = lastTwo >= 11 && lastTwo <= 19 ? 'та' : last === 1 ? 'ша' : last === 2 ? 'га' : last === 3 ? 'тя'
      : last === 7 || last === 8 ? 'ма' : lastTwo === 40 ? 'ва' : number % 1000 === 0 ? 'на' : 'та';
    return `${number}-${ending}`;
  }
  const lastTwo = number % 100;
  const suffix = lastTwo >= 11 && lastTwo <= 13 ? 'th' : ({ 1: 'st', 2: 'nd', 3: 'rd' })[number % 10] || 'th';
  return `${number}${suffix}`;
}

/** «50 сирників», «1 coin»: the channel's own currency, named by the streamer. */
export function money(number, currency) {
  if (language !== 'uk') return `${number} ${number === 1 ? currency.name_en_one : currency.name_en_other}`;
  const form = plurals.select(number);
  return `${number} ${form === 'one' ? currency.name_one : form === 'few' ? currency.name_few : currency.name_many}`;
}
document.documentElement.lang = language;
