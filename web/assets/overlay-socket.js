// The connection of the pages for OBS: one for everything on the page, however many parts of the scene
// listen to it (В-706). After the server or the network was away, each part reads again what it may
// have missed.
import { api } from './common.js';
import { steadySocket, tellPages } from './steady-socket.js';

/** Messages missed longer ago than this are not shown any more: an alert an hour late only confuses. */
const TOO_LATE_MS = 10 * 60_000;
/** A message of another platform may come a little later than its own time says. */
const COMES_LATE_MS = 30_000;
/** So many messages are remembered, more than the history holds. */
const REMEMBERED = 200;

const parts = new Set();
let connection = null;
/** Ids of the messages heard lately, so that none is shown twice. */
const known = new Set();
/** Those of them that `missed` handed over: the same message may still come the usual way. */
const caught = new Set();
/** The server's time at the first beat of this page and at the last one, and whether the connection is new since then. */
let began = 0;
let lastBeat = 0;
let anew = false;

function remember({ id }) {
  known.add(id);
  if (known.size > REMEMBERED) known.delete(known.values().next().value);
}

/** Hands the parts that ask for it the chat's history and what of it came while nobody listened. */
async function catchUp(from, now) {
  const asking = [...parts].filter((part) => part.missed);
  if (!asking.length) return;
  const history = await api('/api/v1/chat/history?limit=100').catch(() => null);
  if (!history) return;
  const since = Math.max(began, from - COMES_LATE_MS, now - TOO_LATE_MS);
  const missed = history.filter((message) => message.sent_at_ms > since && !known.has(message.id));
  caught.clear();
  for (const message of missed) { remember(message); caught.add(message.id); }
  for (const part of asking) part.missed(missed, history);
}

/**
 * Hands every event of the server to `handle(event)`; `page` names the part, as the server knows it
 * (`obs_pages.rs`). `opened()` runs each time the connection is
 * there, the first time included, to read what may have changed meanwhile. `missed(messages, history)`
 * runs after a break, with the chat messages that came in it and the whole history.
 */
export function listen(page, handle, opened, missed) {
  parts.add({ page, handle, opened, missed });
  const tell = () => tellPages(connection, [...parts].map((part) => part.page));
  if (connection?.isOpen()) { tell(); opened?.(); }
  connection ??= steadySocket({
    opened: () => { anew = true; tell(); for (const part of parts) part.opened?.(); },
    beat: (at) => {
      const from = lastBeat;
      lastBeat = at;
      began ||= at;
      if (anew && from) catchUp(from, at);
      anew = false;
    },
    heard: (event) => {
      const twice = event.t === 'message' && caught.delete(event.message.id);
      if (event.t === 'message') remember(event.message);
      for (const part of parts) {
        if (twice && part.missed) continue;
        // A part that fails on an event leaves the others working.
        try { part.handle(event); } catch (error) { console.error(error); }
      }
    },
  });
}
