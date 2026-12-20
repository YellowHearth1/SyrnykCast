// The refusal for a muscovite interface (В-648…В-650).
//
// muscovy is waging a war against Ukraine, and SyrnykCast serves no muscovite interface. The server
// refuses every request whose Accept-Language names muscovite; this gate covers what that header
// does not show, such as a cached page. When any language the browser lists is muscovite (ru, ru-RU,
// ru-BY and the like), the page leaves for /region, which says how to open the site again.
// Belarusian (be, be-BY, be-tarask, be-Latn) is never taken for muscovite. Nothing is stored or sent
// anywhere. Pages for OBS do not load this gate.

/** Whether one language tag is muscovite: the primary subtag decides, so `be-BY` passes and `ru-BY` does not. */
export function isRussianTag(tag) {
  return String(tag || '').trim().toLowerCase().split(/[-_.@]/)[0] === 'ru';
}

/** Whether any language the browser lists is muscovite. */
export function russianInterface(languages = navigator.languages?.length ? navigator.languages : [navigator.language]) {
  return Array.from(languages || []).some(isRussianTag);
}

/** Leaves for /region at once when the browser speaks muscovite in any form. */
export function guardRegion() {
  if (russianInterface()) location.replace('/region');
}
