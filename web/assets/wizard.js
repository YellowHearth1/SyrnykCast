// Local setup wizard. The access token stays in the address fragment and is never sent as a link.
import { el, $ } from './common.js';
import { aiReportButton } from './ai-report.js';
import { manualPanel } from './manual-setup.js';
import { fill, language, t } from './i18n.js';

// The page's texts follow the browser's language (В-744): each element marked data-i18n takes its
// string from the dictionary, so the HTML's Ukrainian is only what shows before the script runs.
document.documentElement.lang = language;
document.querySelectorAll('[data-i18n]').forEach((node) => { node.textContent = t(node.dataset.i18n); });

// Technical words get explanations for newcomers (В-495, В-496).
// The glossary (В-496) loads after the page's own code, so the page shows first; it marks the
// words already there and every word added later.
import('./glossary.js').then(({ watchTerms }) => watchTerms());

const token = location.hash.slice(1);
const LEVELS = { ok: ['ok', 'checkOk'], warn: ['bad', 'checkWarn'], error: ['bad', 'checkBad'], info: ['', 'checkNote'] };
let lastChecks = [];
// Checks (by the server's `id`) about fields that wait under «Додатково».
const ADVANCED_CHECKS = new Set(['app_port_busy', 'media_port_busy', 'input_invalid']);
// Where the wizard writes what it sets up, for the «Вручну» panels (В-757).
let paths = {};

async function call(path, body) {
  const response = await fetch(`/api/${path}`, {
    method: body === undefined ? 'GET' : 'POST',
    headers: { 'Content-Type': 'application/json', 'X-Wizard-Token': token },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const data = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(data.error || t('wzCallFailed'));
  return data;
}

const mode = () => document.querySelector('input[name=mode]:checked').value;
const isLocal = () => mode() === 'local';
// Cloudflare Tunnel (В-738): the site goes through Cloudflare, so the owner must accept the warning.
const isTunnel = () => mode() === 'cloudflare';
// The owner's VPS forwards everything, video included, over WireGuard (В-738).
const isRelay = () => mode() === 'vps';
// Dynamic DNS (В-738) applies to a domain reached directly, never beside a tunnel.
const isDyndns = () => mode() === 'domain' && $('#dyndns-on').checked;
// Where each DNS service hands out the token the server needs.
const DYNDNS_HINTS = {
  cloudflare: 'wzDnsHintCloudflare',
  desec: 'wzDnsHintDesec',
};
// The tunnel delivers visitors two ports after the server's own (`Config::tunnel_address`).
const tunnelPort = () => (Number($('#app-port').value) || 8080) + 2;

/**
 * The domain alone, however it was pasted: «https://Stream.Example.ua/watch» becomes
 * «stream.example.ua», so nobody has to know which part of an address is the domain.
 */
function domainOf(text) {
  return text.trim().replace(/^[a-z][a-z0-9+.-]*:\/\//i, '').replace(/[/?#].*$/, '').replace(/\.$/, '').toLowerCase();
}

/** Writes the cleaned domain back, so the person sees what is checked. */
function cleanDomain() {
  $('#domain').value = domainOf($('#domain').value);
}

/** The domain saved by an earlier run, and the old one that leads to it. */
const saved = { domain: '', previous: '' };

/** Another domain than the saved one means a move: the saved one is offered as the old one, which leads on. */
function offerOldDomain() {
  const typed = domainOf($('#domain').value);
  const old = $('#previous');
  const moved = saved.domain && typed && typed !== saved.domain;
  if (moved && [saved.previous, ''].includes(domainOf(old.value))) { old.value = saved.domain; $('#advanced').open = true; }
  else if (!moved && domainOf(old.value) === saved.domain) old.value = saved.previous;
}

function choice() {
  return {
    domain: domainOf($('#domain').value), previous_domain: domainOf($('#previous').value) || null,
    https_port: Number($('#https-port').value) || 443, app_port: Number($('#app-port').value) || 8080,
    media_port: Number($('#media-port').value) || 3478, local_only: isLocal(), external_checks: $('#external').checked,
    tunnel: isTunnel(), tunnel_token: $('#tunnel-token').value, accept_cloudflare: $('#accept-cloudflare').checked,
    dyndns: isDyndns() ? $('#dyndns-provider').value : '', dyndns_token: $('#dyndns-token').value,
    relay: isRelay(), vps_address: $('#vps-address').value.trim(),
    // The site's main language follows the owner's browser; «Сайт» in the studio changes it (В-743).
    language: (navigator.language || '').toLowerCase().startsWith('uk') ? 'uk' : 'en',
  };
}

function updateMode() {
  $('#domain-fields').hidden = isLocal();
  $('#external-row').hidden = isLocal();
  $('#domain-advanced').hidden = isLocal();
  $('#cloudflare-fields').hidden = !isTunnel();
  $('#vps-fields').hidden = !isRelay();
  $('#dyndns-fields').hidden = mode() !== 'domain';
  $('#dyndns-details').hidden = !isDyndns();
  $('#dyndns-hint').textContent = t(DYNDNS_HINTS[$('#dyndns-provider').value]);
  $('#service-url').textContent = fill('wzServiceUrl', { url: `http://localhost:${tunnelPort()}` });
}

function showChecks(checks) {
  $('#report').replaceChildren(...checks.map((item) => {
    const [style, label] = LEVELS[item.level];
    const failed = item.level === 'warn' || item.level === 'error';
    return el('div', { class: 'list-row' }, el('span', { class: `pill ${style}`, text: t(label) }),
      el('div', { class: 'grow stack' }, el('b', { text: item.title }), el('p', { class: 'note', text: item.detail }), item.fix ? el('p', { text: item.fix }) : null,
        failed ? report(t('wizardStepChecks'), t('wizardChecksDoing'), t('wizardChecksExpected'), fill('wizardCheckHappened', { title: item.title }), checks) : null));
  }));
  const failedTitles = checks.filter((item) => item.level === 'warn' || item.level === 'error').map((item) => item.title).join('; ');
  $('#report-ai').replaceChildren(report(t('wizardStepChecks'), t('wizardChecksDoing'), t('wizardChecksExpected'), failedTitles, checks));
  $('#report-box').hidden = false;
  // The checks found a public address that changes: dynamic DNS is the path, so it is ticked
  // for the owner, who then only picks the service and pastes its token.
  if (mode() === 'domain' && !$('#dyndns-on').checked && checks.some((item) => item.id === 'dyndns_advised')) {
    $('#dyndns-on').checked = true;
    updateMode();
  }
  $('#apply-box').hidden = checks.some((item) => item.id === 'input_invalid');
  // A busy port or a refused entry opens «Додатково», where the ports and the old domain live.
  if (checks.some((item) => ADVANCED_CHECKS.has(item.id))) $('#advanced').open = true;
}

async function diagnose(event) {
  event.preventDefault();
  $('#fatal').hidden = true;
  cleanDomain();
  const button = $('#form button[type=submit]');
  button.disabled = true;
  button.textContent = t('wzChecking');
  try {
    lastChecks = (await call('diagnose', choice())).checks;
    showChecks(lastChecks);
    $('#report-box').scrollIntoView({ behavior: 'smooth' });
  } catch (error) { fail(error); } finally { button.disabled = false; button.textContent = t('wzCheck'); }
}

function fail(error) {
  $('#fatal').textContent = error.message;
  $('#fatal').hidden = false;
  $('#fatal-ai').replaceChildren(report('', t('wizardErrorDoing'), t('wizardErrorExpected'), error.message, lastChecks));
}

/**
 * «Скопіювати опис для ШІ» (В-758). The wizard's server removes secrets and addresses; the domains
 * typed here are hidden too when the person ticks the box.
 */
function report(step, doing, expected, happened, checks, log) {
  return aiReportButton({
    problem: () => ({ place: fill('wizardPlace', { step }).replace(/\s*→\s*$/, ''), doing, expected, happened, checks, log }),
    send: (body) => call('ai-report', body),
    domains: () => [domainOf($('#domain').value), domainOf($('#previous').value)].filter(Boolean),
  });
}

/** «Вручну» for step 1: the values saved now and the file the wizard writes them to. */
function whereManual(current) {
  $('#where-manual').replaceChildren(manualPanel({
    did: [[t('netDomain'), current.local_only ? '' : current.domain], [t('netHttpsPort'), current.https_port], [t('netMediaPort'), current.media_port]],
    files: [paths.config, paths.data].filter(Boolean),
    change: [t('wizardWhereChange')],
  }));
}

/** «Вручну» for step 3: the files, the command and the result of each step. */
function applyManual(command, steps = []) {
  $('#apply-manual').replaceChildren(manualPanel({
    files: [paths.config, paths.plan, paths.caddyfile].filter(Boolean),
    commands: command ? [command] : [],
    services: ['Caddy'],
    checks: steps.map((step) => ({ level: step.ok ? 'ok' : 'error', title: step.title, detail: step.detail })),
    change: [t('wizardApplyChange')],
  }));
}

function showCommand(command) {
  $('#apply-result').append(el('p', { text: t('wzRunCommand') }), el('div', { class: 'code', text: command }));
}

/** The VPS path: one script for the VPS and two commands for this computer, ready to copy. */
function showRelay(box, relay) {
  const script = el('textarea', { readOnly: true, rows: 8, spellcheck: false, 'aria-label': t('wzVpsScript') });
  script.value = relay.vps_script;
  const copy = el('button', { type: 'button', text: t('wzCopyScript'), onclick: () => navigator.clipboard.writeText(relay.vps_script).then(() => { copy.textContent = t('wzCopied'); }) });
  box.append(
    el('h3', { text: t('wzVpsTunnel') }),
    el('p', { text: t('wzVpsStep1') }),
    script, copy,
    el('p', { text: t('wzVpsStep2') }),
    ...relay.home_commands.map((command) => el('div', { class: 'code', text: command })),
    el('p', { class: 'note', text: fill('wzVpsStep3', { https: choice().https_port, media: choice().media_port, folder: relay.folder }) }));
}

async function save() {
  const box = $('#apply-result');
  box.replaceChildren();
  try {
    const saved = await call('save', choice());
    box.append(el('p', { class: 'good', text: t('wzSaved') }));
    if (saved.relay) showRelay(box, saved.relay);
    $('#launch-box').hidden = false;
    applyManual(saved.command);
    if (!saved.command) return;
    box.append(el('p', { class: 'note', text: t('wzWaitingAdmin') }));
    const applied = await call('apply', {});
    for (const step of Array.isArray(applied.steps) ? applied.steps : []) {
      box.append(el('div', { class: 'list-row' }, el('span', { class: `pill ${step.ok ? 'ok' : 'bad'}`, text: step.ok ? t('wzStepDone') : t('wzStepError') }), el('b', { class: 'grow', text: step.title }), el('span', { class: 'note', text: step.detail })));
    }
    const steps = Array.isArray(applied.steps) ? applied.steps : [];
    applyManual(saved.command, steps);
    if (!applied.ok) {
      const detail = applied.detail || t('wzNotAllApplied');
      box.append(el('p', { class: 'err', text: detail }));
      showCommand(saved.command);
      const results = steps.map((step) => ({ level: step.ok ? 'ok' : 'error', title: step.title, detail: step.detail }));
      box.append(report(t('wizardStepApply'), t('wizardApplyDoing'), t('wizardApplyExpected'), detail, results, steps.map((step) => `${step.ok ? 'ok' : 'error'}: ${step.title} ${step.detail || ''}`)));
    }
  } catch (error) { fail(error); }
}

async function launch() {
  const box = $('#launch-result');
  box.replaceChildren(el('p', { class: 'note', text: t('wzStarting') }));
  try {
    const result = await call('launch', {});
    const code = result.setup_code?.trim();
    // The link carries the one-time code in its fragment, which never leaves the browser: the
    // setup page fills it in, so nobody copies 32 letters by hand.
    const href = code ? `${result.owner_url}/setup#code=${encodeURIComponent(code)}` : `${result.owner_url}/setup`;
    box.replaceChildren(el('p', { class: 'good', text: t('wzStarted') }), el('a', { class: 'button primary', href, target: '_blank', rel: 'noreferrer', text: code ? t('wzCreateOwner') : t('wzOpenSite') }));
    if (code) {
      box.append(el('p', { class: 'note', text: t('wzCodeNote') }),
        el('div', { class: 'code', text: code }));
    }
    if (!isLocal()) box.append(el('p', { class: 'note', text: fill('wzOutsideCheck', { site: result.site }) }));
    box.append(el('p', { class: 'note', text: t('wzNext') }));
  } catch (error) { fail(error); }
}

async function main() {
  if (!token) { fail(new Error(t('wzNoToken'))); return; }
  document.querySelectorAll('input[name=mode]').forEach((input) => input.addEventListener('change', updateMode));
  $('#app-port').addEventListener('input', updateMode);
  $('#dyndns-on').addEventListener('change', updateMode);
  $('#dyndns-provider').addEventListener('change', updateMode);
  $('#domain').addEventListener('change', offerOldDomain);
  $('#form').addEventListener('submit', diagnose);
  $('#save').addEventListener('click', save);
  $('#launch').addEventListener('click', launch);
  $('#stop').addEventListener('click', () => call('stop', {}).then(() => $('#launch-result').replaceChildren(el('p', { class: 'note', text: t('wzStopped') }))).catch(fail));
  try {
    const state = await call('state');
    const current = state.current;
    paths = state.paths || {};
    whereManual(current);
    applyManual('');
    $('#domain').value = current.domain || '';
    saved.domain = current.domain || '';
    $('#previous').value = saved.previous = current.previous_domain || '';
    $('#https-port').value = current.https_port || 443;
    $('#app-port').value = current.app_port || 8080;
    $('#media-port').value = current.media_port || 3478;
    if (current.local_only && !current.domain) document.querySelector('input[value=domain]').checked = true;
    if (current.tunnel) { document.querySelector('input[value=cloudflare]').checked = true; $('#accept-cloudflare').checked = true; }
    if (current.tunnel_token_saved) $('#tunnel-token').placeholder = t('wzTokenSaved');
    if (current.dyndns) { $('#dyndns-on').checked = true; $('#dyndns-provider').value = current.dyndns; }
    if (current.vps_address) { document.querySelector('input[value=vps]').checked = true; $('#vps-address').value = current.vps_address; }
    if (current.dyndns_token_saved) $('#dyndns-token').placeholder = t('wzTokenSaved');
    updateMode();
    $('#port-buttons').append(...state.media_ports.map((item) => el('button', { type: 'button', disabled: !item.free, onclick: () => { $('#media-port').value = item.port; }, text: `${item.port}: ${item.free ? (language === 'uk' ? item.why : item.why_en) : t('wzPortBusy')}` })));
    $('#launch-box').hidden = !state.server_running;
  } catch (error) { fail(error); }
}

main();
