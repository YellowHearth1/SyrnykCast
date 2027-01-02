// The page's live connection to the site, which comes back by itself, also when it died without a word.
// A router that reconnects, a phone that slept or a network that changed leaves a connection that looks
// open and brings nothing: the chat stood still, alerts did not come to OBS, and what was typed into the
// chat vanished. The server therefore says «beat» every 25 s (`PING_INTERVAL` in `http/chat.rs`), and a
// page that hears nothing at all for longer opens a new connection.
const DIED_EVENT = 'connections-died';
/** Another part of the page lost its connection, as the player does (`player.js`). */
const DOUBT_EVENT = 'connection-doubted';
const FIRST_RECONNECT_MS = 1000;
const MAX_RECONNECT_MS = 15_000;
/** Without a word for this long the connection is gone: two beats and some more did not come. */
export const SILENCE_MS = 60_000;
/** The server answers whatever the page sends; without a word for this long it did not get it. */
export const ANSWER_MS = 10_000;
/** The same when there is a reason to doubt: the network changed, or the video lost its connection. */
export const DOUBT_MS = 4000;
/** A connection that does not open for this long is tried anew; each next one gets twice the time. */
const OPENS_MS = 8000;
const OPENS_AT_MOST_MS = 60_000;
/** Heard from longer ago than this, the connection of a page that is seen again is asked. */
const BEAT_MS = 25_000;
/** How often a page that can be seen looks for silence. */
const LOOK_MS = 15_000;

/**
 * Tells the server which pages for OBS this one shows, and whether OBS shows it: the panel says under each
 * address where the page is open (`admin-obs-pages.js`). A page of samples is not on the stream.
 */
export function tellPages(connection, pages) {
  if (new URLSearchParams(location.search).get('demo') === '1') return;
  connection.send({ t: 'here', pages, obs: Boolean(window.obsstudio) || navigator.userAgent.includes('OBS/') });
}

/**
 * Opens the connection and keeps it. `opened()` runs each time it is there, `heard(event)` for every
 * event of the server, `closed()` when it is gone, `beat(at)` with the server's time (ms) at every beat,
 * of which the first comes at once. `spread` lets many pages that lost the server at once come back over a few seconds. Returns
 * `send(event)`, which tells whether the event went out, and `isOpen()`.
 */
export function steadySocket({ opened, heard, closed, beat, spread = false }) {
  let socket = null;
  let delay = FIRST_RECONNECT_MS;
  let patience = OPENS_MS;
  let heardAt = 0;
  let end = null;
  // An older server says no «beat», and its silence means nothing.
  let beats = false;

  function connect() {
    let wasOpen = false;
    const mine = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/v1/ws`);
    socket = mine;
    beats = false;
    // Begun while the network was away, it may wait for minutes after the network came back.
    const slow = setTimeout(() => { if (socket === mine) { patience = Math.min(patience * 2, OPENS_AT_MOST_MS); leave(mine); end(); } }, patience);
    mine.onopen = () => {
      wasOpen = true;
      clearTimeout(slow);
      delay = FIRST_RECONNECT_MS;
      patience = OPENS_MS;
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
      clearTimeout(slow);
      socket = null;
      closed?.();
      const wait = wasOpen ? FIRST_RECONNECT_MS : delay;
      setTimeout(connect, spread ? wait * (wasOpen ? 1 + Math.random() * 2 : 0.75 + Math.random() * 0.5) : wait);
      if (!wasOpen) delay = Math.min(delay * 2, MAX_RECONNECT_MS);
    };
  }

  const isOpen = () => socket?.readyState === WebSocket.OPEN;

  // A farewell to a network that is gone may take a minute, so nobody waits for it.
  function leave(gone) {
    Object.assign(gone, { onopen: null, onmessage: null, onclose: null });
    gone.close();
  }

  /** Gives the connection up when nothing was heard since `moment`. */
  function giveUpUnlessHeard(moment) {
    if (!isOpen() || !beats || heardAt >= moment) return;
    leave(socket);
    // Whatever else the page had open to the site went the same way (`common.js`).
    window.dispatchEvent(new Event(DIED_EVENT));
    end();
  }

  /** Sends something the server answers, and gives the connection up when the answer does not come. */
  function ask(event, waitMs) {
    const [sentTo, sentAt] = [socket, Date.now()];
    sentTo.send(JSON.stringify(event));
    setTimeout(() => { if (socket === sentTo) giveUpUnlessHeard(sentAt); }, waitMs);
  }

  // Whatever moved the network or broke the video may have ended this connection too, without a word.
  let asked = -Infinity;
  function doubt() {
    if (!isOpen() || !beats || Date.now() - asked < DOUBT_MS) return;
    asked = Date.now();
    ask({ t: 'beat' }, DOUBT_MS);
  }

  // The clock of the day, not of the page: it goes on while the computer sleeps.
  const look = () => giveUpUnlessHeard(Date.now() - SILENCE_MS);
  // A hidden page looks when it is seen again; a network that came back is a reason to look at once.
  let timer = 0;
  const watch = () => {
    clearInterval(timer);
    if (document.hidden) return;
    look();
    if (Date.now() - heardAt > BEAT_MS) doubt();
    timer = setInterval(look, LOOK_MS);
  };
  document.addEventListener('visibilitychange', watch);
  window.addEventListener('online', doubt);
  window.addEventListener(DOUBT_EVENT, doubt);
  watch();
  connect();

  return {
    isOpen,
    send(event) {
      if (!isOpen()) return false;
      ask(event, ANSWER_MS);
      return true;
    },
  };
}
