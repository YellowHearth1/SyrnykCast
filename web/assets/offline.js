// Shown by the service worker when the streamer's server is switched off.
import { el, $ } from './common.js';

const RETRY_MS = 30000;

async function serverIsBack() {
  try { return (await fetch('/healthz', { cache: 'no-store' })).ok; } catch { return false; }
}

async function retry() { if (await serverIsBack()) location.href = '/'; }

async function main() {
  $('#retry').addEventListener('click', retry);
  setInterval(retry, RETRY_MS);
  let channel = {};
  try { channel = await (await fetch('/api/v1/channel')).json(); } catch { /* the page still explains the situation */ }
  if (channel.banner) { const banner = $('#banner'); banner.hidden = false; banner.style.backgroundImage = `url(/avatars/${channel.banner})`; }
  if (channel.site_name) { $('#name').textContent = channel.site_name; $('#tagline').textContent = channel.tagline || ''; }
  if (channel.next_stream_at_ms || channel.next_stream_note) {
    $('#next').hidden = false;
    if (channel.next_stream_at_ms) $('#next-time').textContent = new Intl.DateTimeFormat('uk-UA', { dateStyle: 'full', timeStyle: 'short' }).format(new Date(channel.next_stream_at_ms));
    $('#next-note').textContent = channel.next_stream_note || '';
  }
  if (channel.social_links?.length) {
    $('#social').hidden = false;
    $('#links').append(...channel.social_links.map((link) => el('a', { href: link.url, text: link.title, rel: 'me noopener noreferrer', target: '_blank' })));
  }
}

main();
