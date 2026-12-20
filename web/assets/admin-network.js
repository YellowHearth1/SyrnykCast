// Cards of «Домен і мережа» in the creator's panel (В-738): how visitors reach the site, and
// whether Cloudflare Tunnel's connector, the dynamic DNS updater or the tunnel to the owner's VPS
// is keeping it reachable. Each card has its own «Вручну» panel (В-757) with what the setup wizard
// set up and how to change it by hand, and a problem comes with «Скопіювати опис для ШІ» (В-758).
import { api, el } from './common.js';
import { card } from './admin-ui.js';
import { fill, language, t } from './i18n.js';
import { codeLine, manualPanel } from './manual-setup.js';
import { aiReportButton } from './ai-report.js';

const PATHS = ['direct', 'dynamic_dns', 'vps_relay', 'cloudflare_tunnel'];
// Each state: the style of the line ('good', 'err' or 'note').
const TUNNEL = { no_token: 'err', not_installed: 'err', starting: 'note', connected: 'good', stopped: 'err' };
const DYNDNS = { no_token: 'err', waiting: 'note', current: 'good', no_public_address: 'err', failed: 'err' };
const LEVEL = { good: 'ok', err: 'error', note: 'info' };

const when = (ms) => new Date(ms).toLocaleString(language, { dateStyle: 'short', timeStyle: 'short' });

/** «Скопіювати опис для ШІ» for a card whose part is not working. */
function aiButton(title, key, happened, checks, log) {
  return aiReportButton({
    problem: () => ({ place: fill('netPlace', { card: title }), doing: t(`net${key}Doing`), expected: t(`net${key}Expected`), happened, checks, log }),
    send: (body) => api('/api/v1/admin/ai-report', { method: 'POST', body }),
  });
}

/** The state line of a part, its details, and the AI button when it is broken. */
function stateBlock(title, key, style, text, detail) {
  const check = { level: LEVEL[style], title: text, detail };
  return {
    check,
    nodes: [el('p', { class: style, role: 'status', text }), detail ? el('p', { class: 'note', text: detail }) : null,
      style === 'err' ? aiButton(title, key, text, [check], detail) : null],
  };
}

function pathCard(state, manual) {
  const title = t('netPathTitle');
  const caddy = state.path !== 'cloudflare_tunnel';
  const port = manual.https_port;
  const caddyCheck = caddy && stateBlock(title, 'Direct', manual.caddy_answers ? 'good' : 'err', fill(manual.caddy_answers ? 'netCaddyUp' : 'netCaddyDown', { port }), '');
  return card(title,
    el('p', { text: PATHS.includes(state.path) ? t(`netPath_${state.path}`) : state.path }),
    el('p', { class: 'note', text: t('netPathNote') }),
    ...(caddyCheck && !manual.caddy_answers ? caddyCheck.nodes : []),
    manualPanel({
      did: [[t('netDomain'), state.domain], [t('netHttpsPort'), caddy ? port : null], [t('netAppAddress'), manual.app_address],
        [t('netMediaPort'), manual.media_port], [t('netDataDir'), manual.data_dir]],
      files: caddy ? [manual.caddyfile] : [],
      commands: ['syrnykcast setup', ...(caddy ? [`caddy validate --config ${manual.caddyfile}`] : [])],
      services: caddy ? ['Caddy', 'syrnykcast'] : ['cloudflared', 'syrnykcast'],
      checks: caddyCheck ? [caddyCheck.check] : [],
      change: [fill('netDirectChange', { caddyfile: manual.caddyfile })],
    }));
}

function tunnelCard(tunnel, manual) {
  const title = 'Cloudflare Tunnel';
  const style = TUNNEL[tunnel.phase] || 'note';
  const text = TUNNEL[tunnel.phase] ? t(`netTunnel_${tunnel.phase}`) : tunnel.phase;
  const block = stateBlock(title, 'Tunnel', style, text, tunnel.detail);
  return card(title, ...block.nodes,
    el('p', { class: 'note', text: fill('netSince', { when: when(tunnel.since_ms) }) }),
    manualPanel({
      did: [[t('netTunnelService'), manual.tunnel_service], [t('netTokenFile'), manual.tunnel_token_file]],
      commands: ['cloudflared --version'],
      services: ['cloudflared'],
      state: [[t('netState'), text], [t('netChanged'), when(tunnel.since_ms)]],
      checks: [block.check],
      change: [t('netTunnelRuns'), codeLine('cloudflared tunnel --no-autoupdate run'), fill('netTunnelChange', { service: manual.tunnel_service })],
    }));
}

function dyndnsCard(dyndns, domain, manual) {
  const title = t('netDyndnsTitle');
  const style = DYNDNS[dyndns.phase] || 'note';
  const text = DYNDNS[dyndns.phase] ? t(`netDyndns_${dyndns.phase}`) : dyndns.phase;
  const block = stateBlock(title, 'Dyndns', style, text, dyndns.detail);
  const address = dyndns.address ? `${fill('netDyndnsAddress', { address: dyndns.address })} ` : '';
  return card(title, ...block.nodes,
    el('p', { class: 'note', text: address + fill('netDyndnsChecked', { domain, minutes: manual.dyndns_every_minutes, when: when(dyndns.checked_ms) }) }),
    el('p', { class: 'note', text: t('netDyndnsRestart') }),
    manualPanel({
      did: [[t('netDyndnsService'), manual.dyndns_provider], [t('netDyndnsRecord'), `A ${domain}`],
        [t('netDyndnsEvery'), manual.dyndns_every_minutes], [t('netTokenFile'), manual.dyndns_token_file]],
      state: [[t('netState'), text], [t('netDetail'), dyndns.detail], [t('netExternalAddress'), dyndns.address]],
      checks: [block.check],
      change: [fill('netDyndnsChange', { domain })],
    }));
}

function vpsCard(vps, manual) {
  const title = t('netVpsTitle');
  const style = vps.tunnel_up ? 'good' : 'err';
  const block = stateBlock(title, 'Vps', style, t(vps.tunnel_up ? 'netVpsUp' : 'netVpsDown'), '');
  return card(title, ...block.nodes,
    el('p', { class: 'note', text: `${vps.address ? `${fill('netVpsAddress', { address: vps.address })} ` : ''}${t('netVpsPorts')}` }),
    manualPanel({
      did: [[t('netVpsAddressLabel'), vps.address], [t('netVpsInterface'), manual.relay_interface], [t('netVpsPort'), manual.relay_port]],
      files: [manual.relay_folder],
      commands: [manual.relay_command, `ip address show ${manual.relay_interface}`, `sudo wg show ${manual.relay_interface}`],
      services: ['WireGuard', manual.relay_interface],
      state: [[t('netState'), t(vps.tunnel_up ? 'netVpsUp' : 'netVpsDown')]],
      checks: [block.check],
      change: [t('netVpsChange')],
    }));
}

/** The path visitors take, and the state of the part that keeps it working. */
export async function networkStatusCards() {
  const state = await api('/api/v1/admin/network');
  const manual = state.manual || {};
  const cards = [pathCard(state, manual)];
  if (state.path === 'cloudflare_tunnel') cards.push(tunnelCard(state.tunnel, manual));
  if (state.path === 'dynamic_dns') cards.push(dyndnsCard(state.dyndns, state.domain, manual));
  if (state.path === 'vps_relay' && state.vps) cards.push(vpsCard(state.vps, manual));
  return cards;
}
