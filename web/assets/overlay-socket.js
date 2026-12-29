// The socket of the pages for OBS: one for everything on the page, however many parts of the scene
// listen to it (В-706). It comes back by itself after the server or the network was away, waiting
// longer after each failure, and each part reads again what it may have missed.
const MAX_RECONNECT_MS = 15000;
const FIRST_RECONNECT_MS = 1000;
const parts = new Set();
let socket = null;

function connect(delay = FIRST_RECONNECT_MS) {
  socket = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/v1/ws`);
  let opened = false;
  socket.onopen = () => {
    opened = true;
    for (const part of parts) part.opened?.();
  };
  socket.onmessage = (frame) => {
    let event;
    try { event = JSON.parse(frame.data); } catch { return; }
    // A part that fails on an event leaves the others working.
    for (const part of parts) try { part.handle(event); } catch (error) { console.error(error); }
  };
  socket.onclose = () => setTimeout(() => connect(opened ? FIRST_RECONNECT_MS : Math.min(delay * 2, MAX_RECONNECT_MS)), opened ? FIRST_RECONNECT_MS : delay);
}

/**
 * Hands every event of the server to `handle(event)`. `opened()` runs each time the connection is
 * there, the first time included, to read what may have changed meanwhile.
 */
export function listen(handle, opened) {
  parts.add({ handle, opened });
  if (!socket) connect();
  else if (socket.readyState === WebSocket.OPEN) opened?.();
}
