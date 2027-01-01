// «OBS не під'єднався» in the Studio: OBS itself only says that it could not connect, and the server
// knows why. The card appears by itself, and goes once OBS came or the trouble is an old one.
import { api, el, $ } from './common.js';
import { fill, language, t } from './i18n.js';
import { aiReportButton } from './ai-report.js';

/** The server forgets a trouble after the same time (`obs_door.rs`). */
const SHOWN_MS = 10 * 60_000;

let timer = null;

/** What happened and what to do about it, each a paragraph. */
export function obsAdvice(trouble) {
  // It is minutes old at most, so the day says nothing.
  const values = { time: new Date(trouble.at).toLocaleTimeString(language, { hour: '2-digit', minute: '2-digit' }), port: trouble.port };
  if (trouble.why === 'key') return [fill('obsWrongKey', values)];
  if (trouble.why === 'port') return [fill('obsNoVideo', values), fill('obsNoVideoFix', values)];
  return [fill('obsNoHandshake', values), fill('obsNoHandshakeFix', values)];
}

/** Shows why OBS did not come on air, or hides the card when `trouble` is null. */
export function showObsTrouble(trouble, viewer) {
  const card = $('#obs-door');
  clearTimeout(timer);
  const left = trouble ? trouble.at + SHOWN_MS - Date.now() : 0;
  card.hidden = left <= 0;
  if (card.hidden) { card.replaceChildren(); return; }
  const [happened, ...fixes] = obsAdvice(trouble);
  card.replaceChildren(el('h2', { text: t('obsTitle') }), el('p', { class: 'err', role: 'alert', text: happened }),
    ...fixes.map((text) => el('p', { text })));
  // The server that hides keys and addresses in the text answers the owner only.
  if (viewer.roles.includes('owner')) {
    card.append(aiReportButton({
      problem: () => ({ place: t('obsPlace'), doing: t('obsDoing'), expected: t('obsExpected'), happened: [happened, ...fixes].join(' ') }),
      send: (body) => api('/api/v1/admin/ai-report', { method: 'POST', body }),
    }));
  }
  timer = setTimeout(() => showObsTrouble(null, viewer), left);
}
