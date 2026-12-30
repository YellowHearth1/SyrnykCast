// The page's live connection to the site, which comes back by itself, also when it died without a word.
// A router that reconnects, a phone that slept or a network that changed leaves a connection that looks
// open and brings nothing: the chat stood still, alerts did not come to OBS, and what was typed into the
// chat vanished. The server therefore says «beat» every 25 s (`PING_INTERVAL` in `http/chat.rs`), and a
// page that hears nothing at all for longer opens a new connection.
const DIED_EVENT = 'connections-died';
const FIRST_RECONNECT_MS = 1000;
const MAX_RECONNECT_MS = 15_000;
/** Without a word for this long the connection is gone: two beats and some more did not come. */
export const SILENCE_MS = 60_000;
/** The server answers whatever the page sends; without a word for this long it did not get it. */
export const ANSWER_MS = 10_000;
/** How often a page that can be seen looks for silence. */
const LOOK_MS = 15_000;

/**
 * Opens the connection and keeps it. `opened()` runs each time it is there, `heard(event)` for every
 * event of the server, `closed()` when it is gone, `beat(at)` with the server's time (ms) at every beat,
 * of which the first comes at once. `spread` lets many pages that lost the server at once come back over a few seconds. Returns
 * `send(event)`, which tells whether the event went out, and `isOpen()`.
 */
export function steadySocket({ opened, heard, closed, beat, spread = false }) {
  let socket = null;
  let delay = FIRST_RECONNECT_MS;
  let heardAt = 0;
  let end = null;
  // An older server says no «beat», and its silence means nothing.
  let beats = false;

  function connect() {
    let wasOpen = false;
    const mine = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/v1/ws`);
    socket = mine;
    beats = false;
    mine.onopen = () => {
      wasOpen = true;
      delay = FIRST_RECONNECT_MS;
      heardAt = Date.now();
      opened?.();
    };
    mine.onmessage = (frame) => {
      heardAt = Date.now();
      let event;
      try { event = JSON.parse(frame.data); } catch { return; }
      if (event.t === 'beat') { beats = true; beat?.(event.at); } else heard(event);
    };
    mine.onclose = () => { if (socket === mine) end(); };
    end = () => {
      socket = null;
      closed?.();
      const wait = wasOpen ? FIRST_RECONNECT_MS : delay;
      setTimeout(connect, spread ? wait * (wasOpen ? 1 + Math.random() * 2 : 0.75 + Math.random() * 0.5) : wait);
      if (!wasOpen) delay = Math.min(delay * 2, MAX_RECONNECT_MS);
    };
  }

  const isOpen = () => socket?.readyState === WebSocket.OPEN;

  /** Gives the connection up when nothing was heard since `moment`. */
  function giveUpUnlessHeard(moment) {
    if (!isOpen() || !beats || heardAt >= moment) return;
    const dead = socket;
    dead.onmessage = null;
    // A farewell to a network that is gone may take a minute, so nobody waits for it.
    dead.close();
    // Whatever else the page had open to the site went the same way (`common.js`).
    window.dispatchEvent(new Event(DIED_EVENT));
    end();
  }

  // The clock of the day, not of the page: it goes on while the computer sleeps.
  const look = () => giveUpUnlessHeard(Date.now() - SILENCE_MS);
  // A hidden page looks when it is seen again; a network that came back is a reason to look at once.
  let timer = 0;
  const watch = () => {
    clearInterval(timer);
    if (document.hidden) return;
    look();
    timer = setInterval(look, LOOK_MS);
  };
  document.addEventListener('visibilitychange', watch);
  window.addEventListener('online', () => giveUpUnlessHeard(Date.now() - SILENCE_MS / 2));
  watch();
  connect();

  return {
    isOpen,
    send(event) {
      if (!isOpen()) return false;
      const [sentTo, sentAt] = [socket, Date.now()];
      sentTo.send(JSON.stringify(event));
      setTimeout(() => { if (socket === sentTo) giveUpUnlessHeard(sentAt); }, ANSWER_MS);
      return true;
    },
  };
}
