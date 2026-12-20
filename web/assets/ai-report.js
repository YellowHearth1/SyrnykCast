// «Скопіювати опис для ШІ» (В-758): a button next to an error or a failed check. It assembles a
// description of the problem in the interface language, the server removes tokens, keys,
// passwords, cookies, IP and e-mail addresses (and the site's domain when the person ticks the box),
// and the person reads the whole text before copying it. Nothing is sent to any AI service: the
// text only goes to the clipboard, and the person decides where to paste it.
import { el } from './common.js';
import { t } from './i18n.js';

const LOG_LINES = 20;
const LOG_CHARS = 2000;

/** The last lines of a log, short enough to paste. */
function excerpt(log) {
  const text = Array.isArray(log) ? log.join('\n') : String(log || '');
  return text.split('\n').slice(-LOG_LINES).join('\n').slice(-LOG_CHARS).trim();
}

const LEVEL_KEYS = { ok: 'checkOk', warn: 'checkWarn', error: 'checkBad', info: 'checkNote' };

/** One line per check: «- [Потрібна дія] Title. Detail. Fix». */
export function checkLines(checks = []) {
  return checks.map((item) => {
    const level = t(LEVEL_KEYS[item.level] || 'checkNote');
    return `- [${level}] ${[item.title, item.detail, item.fix].filter(Boolean).join(' ')}`;
  }).join('\n');
}

/**
 * The description before the server cleans it. `problem` holds `place`, `doing`, `expected`,
 * `happened`, `checks` ({level, title, detail, fix}) and `log` (text or lines); any may be missing.
 */
export function describe(problem) {
  const parts = [t('aiIntro'), ''];
  const field = (key, value) => { if (value) parts.push(`${t(key)}: ${value}`); };
  field('aiPlace', problem.place);
  field('aiDoing', problem.doing);
  field('aiExpected', problem.expected);
  field('aiHappened', problem.happened);
  if (problem.checks?.length) parts.push('', `${t('aiChecks')}:`, checkLines(problem.checks));
  const log = excerpt(problem.log);
  if (log) parts.push('', `${t('aiLog')}:`, log);
  parts.push('', `${t('aiBrowser')}: ${navigator.userAgent}`);
  return parts.join('\n');
}

/** Copies through the clipboard API, or through a selection where the browser does not allow it. */
async function copyText(area) {
  try {
    await navigator.clipboard.writeText(area.value);
    return true;
  } catch {
    area.select();
    return document.execCommand('copy');
  }
}

/**
 * The button and its panel. `problem()` returns the problem at the moment of the click (see
 * `describe`); `send(body)` posts the body to the server's `ai-report` address and returns its
 * answer; `domains` are domains typed on the page and not saved yet.
 */
export function aiReportButton({ problem, send, domains = () => [] }) {
  const panel = el('div', { class: 'ai-report stack', hidden: true });
  const button = el('button', { type: 'button', class: 'ai-report-button', 'aria-expanded': 'false', text: t('aiCopy') });
  const hideDomain = el('input', { type: 'checkbox' });
  const area = el('textarea', { readOnly: true, rows: 12, spellcheck: false, 'aria-label': t('aiCopy') });
  const status = el('p', { class: 'note', role: 'status' });
  const copy = el('button', { type: 'button', class: 'primary', text: t('aiCopyText') });
  panel.append(
    el('p', { class: 'note', text: t('aiShown') }),
    el('label', { class: 'check' }, hideDomain, ` ${t('aiHideDomain')}`),
    area, el('div', { class: 'row' }, copy), status,
  );

  async function prepare() {
    area.value = '';
    copy.disabled = true;
    status.textContent = t('aiPreparing');
    try {
      const labels = { secret: t('aiHiddenSecret'), address: t('aiHiddenAddress'), email: t('aiHiddenEmail'), domain: t('aiHiddenDomain') };
      const answer = await send({ text: describe(problem()), hide_domain: hideDomain.checked, domains: domains(), labels });
      area.value = `${answer.text}\n${t('aiVersions')}: ${answer.versions}\n\n${t('aiAsk')}`;
      copy.disabled = false;
      status.textContent = '';
    } catch (error) {
      // Without the server's cleaning there is nothing safe to copy.
      status.textContent = t('aiFailed').replace('{error}', error.message);
    }
  }

  button.addEventListener('click', () => {
    const open = panel.hidden;
    panel.hidden = !open;
    button.setAttribute('aria-expanded', String(open));
    if (open) prepare();
  });
  hideDomain.addEventListener('change', prepare);
  copy.addEventListener('click', async () => {
    status.textContent = (await copyText(area)) ? t('copied') : t('aiCopyFailed');
  });
  return el('div', { class: 'ai-report-box' }, button, panel);
}
