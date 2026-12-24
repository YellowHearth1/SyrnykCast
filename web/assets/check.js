// Tests the site from a visitor's point of view; only an outside network proves the ports are open.
import { el, $ } from './common.js';
import { t } from './i18n.js';

document.title = document.title.replace(/^[^·]+/, `${t('checkTitle')} `);
$('h1').textContent = t('checkTitle');
$('main > p.note').textContent = t('checkIntro');
$('#again').textContent = t('checkAgain');

// Technical words get explanations for newcomers (В-495, В-496).
// The glossary (В-496) loads after the page's own code, so the page shows first; it marks the
// words already there and every word added later.
import('./glossary.js').then(({ watchTerms }) => watchTerms());

const WAIT_MS = 8000;

function row(title, ok, detail) {
  $('#results').append(el('div', { class: 'list-row' }, el('b', { class: 'grow', text: title }),
    el('span', { class: `pill ${ok ? 'ok' : 'bad'}`, text: t(ok ? 'checkWorks' : 'checkFails') }), el('p', { class: 'note', text: detail })));
}

function checkSocket() {
  return new Promise((resolve) => {
    const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
    const socket = new WebSocket(`${scheme}://${location.host}/api/v1/ws`);
    const finish = (value) => { socket.close(); resolve(value); };
    socket.onopen = () => finish(true);
    socket.onerror = () => finish(false);
    setTimeout(() => finish(false), WAIT_MS);
  });
}

/** Whether the video port answers; `null` when this browser has no WebRTC to try it with. */
async function checkVideoPort() {
  if (typeof RTCPeerConnection === 'undefined') return null;
  const pc = new RTCPeerConnection();
  try {
    pc.addTransceiver('video', { direction: 'recvonly' });
    await pc.setLocalDescription(await pc.createOffer());
    const response = await fetch('/whep', { method: 'POST', headers: { 'Content-Type': 'application/sdp' }, body: pc.localDescription.sdp });
    if (!response.ok) return false;
    const resource = response.headers.get('Location');
    await pc.setRemoteDescription({ type: 'answer', sdp: await response.text() });
    const connected = await new Promise((resolve) => {
      pc.onconnectionstatechange = () => { if (pc.connectionState === 'connected') resolve(true); if (pc.connectionState === 'failed') resolve(false); };
      setTimeout(() => resolve(false), WAIT_MS);
    });
    fetch(resource, { method: 'DELETE' }).catch(() => {});
    return connected;
  } catch { return false; } finally { pc.close(); }
}

async function run() {
  $('#results').replaceChildren(el('p', { class: 'note', text: t('checkRunning') }));
  const https = location.protocol === 'https:';
  const socket = await checkSocket();
  const video = await checkVideoPort();
  $('#results').replaceChildren();
  row('HTTPS', https, t(https ? 'checkHttpsOk' : 'checkHttpsNo'));
  row(t('checkChat'), socket, t(socket ? 'checkChatOk' : 'checkChatNo'));
  if (video === null) {
    row(t('checkVideo'), false, t('checkVideoNoWebrtc'));
  } else {
    row(t('checkVideo'), video, t(video ? 'checkVideoOk' : 'checkVideoNo'));
  }
}

$('#again').addEventListener('click', run);
run();
