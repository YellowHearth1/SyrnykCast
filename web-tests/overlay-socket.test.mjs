// The live connection of the pages: back by itself after a break, also when it died without a word, and
// one for every part of a page for OBS.
// Run: node --test overlay-socket.test.mjs
import assert from 'node:assert/strict';
import { afterEach, beforeEach, mock, test } from 'node:test';

const made = [];
class FakeSocket {
  static OPEN = 1;
  readyState = 0;
  sent = [];
  constructor(address) { this.address = address; made.push(this); }
  open() { this.readyState = 1; this.onopen?.(); }
  say(event) { this.onmessage?.({ data: typeof event === 'string' ? event : JSON.stringify(event) }); }
  drop() { this.readyState = 3; this.onclose?.(); }
  send(text) { this.sent.push(JSON.parse(text)); }
  // A farewell nobody answers: `onclose` does not come by itself.
  close() { this.readyState = 2; }
}
const page = { document: new EventTarget(), window: new EventTarget() };
page.document.hidden = false;
Object.assign(globalThis, { ...page, WebSocket: FakeSocket, location: { protocol: 'https:', host: 'stream.example.ua' } });
const { listen } = await import('../web/assets/overlay-socket.js');
const { ANSWER_MS, DOUBT_MS, SILENCE_MS, steadySocket } = await import('../web/assets/steady-socket.js');

beforeEach(() => { made.length = 0; mock.timers.enable({ apis: ['setTimeout', 'setInterval', 'Date'], now: 1_000_000 }); });
afterEach(() => mock.timers.reset());

/** A page with a connection that is open and has heard the first beat. */
function openPage() {
  // The connections of the tests before listen to a page of their own.
  Object.assign(globalThis, { document: new EventTarget(), window: new EventTarget() });
  document.hidden = false;
  const seen = { heard: [], opened: 0, closed: 0 };
  const connection = steadySocket({ opened: () => { seen.opened += 1; }, heard: (event) => seen.heard.push(event.t), closed: () => { seen.closed += 1; } });
  made[0].open();
  made[0].say({ t: 'beat' });
  return { connection, seen };
}

test('a connection that died without a word is noticed and replaced', () => {
  const { connection, seen } = openPage();
  // While the site says that it is there, a quiet chat is only quiet.
  for (let beats = 0; beats < 10; beats += 1) { mock.timers.tick(25_000); made[0].say({ t: 'beat' }); }
  assert.deepEqual([made.length, seen], [1, { heard: [], opened: 1, closed: 0 }]);
  mock.timers.tick(SILENCE_MS + 15_000);
  assert.equal(seen.closed, 1);
  assert.equal(connection.isOpen(), false);
  mock.timers.tick(1000);
  assert.equal(made.length, 2);
  made[1].open();
  // The old one says its farewell at last, and some event reaches it: nobody listens any more.
  made[0].say({ t: 'message' });
  made[0].drop();
  made[1].say({ t: 'message' });
  mock.timers.tick(10_000);
  assert.deepEqual([made.length, seen], [2, { heard: ['message'], opened: 2, closed: 1 }]);
});

test('what was sent and never answered shows at once that the connection is gone', () => {
  const { connection, seen } = openPage();
  assert.equal(connection.send({ t: 'send', text: 'Привіт' }), true);
  mock.timers.tick(200);
  made[0].say({ t: 'sent' });
  mock.timers.tick(ANSWER_MS);
  assert.equal(seen.closed, 0);
  connection.send({ t: 'send', text: 'Хто тут?' });
  mock.timers.tick(ANSWER_MS);
  assert.equal(seen.closed, 1);
  assert.equal(connection.send({ t: 'send', text: 'Агов' }), false, 'and nothing goes into it any more');
});

test('a page that was hidden looks at once', () => {
  const { seen } = openPage();
  document.hidden = true;
  document.dispatchEvent(new Event('visibilitychange'));
  mock.timers.tick(SILENCE_MS * 10);
  assert.equal(seen.closed, 0, 'nothing is looked at in a hidden tab');
  document.hidden = false;
  document.dispatchEvent(new Event('visibilitychange'));
  assert.equal(seen.closed, 1);
  mock.timers.tick(1000);
  made[1].open();
  made[1].say({ t: 'beat' });
  // Away for half a minute: too short to be sure, long enough to ask.
  document.hidden = true;
  document.dispatchEvent(new Event('visibilitychange'));
  mock.timers.tick(30_000);
  document.hidden = false;
  document.dispatchEvent(new Event('visibilitychange'));
  assert.deepEqual(made[1].sent, [{ t: 'beat' }]);
  mock.timers.tick(DOUBT_MS);
  assert.equal(seen.closed, 2);
});

test('a network that changed or a video that broke is a reason to ask at once', () => {
  const { seen } = openPage();
  mock.timers.tick(1000);
  window.dispatchEvent(new Event('connection-doubted'));
  window.dispatchEvent(new Event('online'));
  assert.deepEqual(made[0].sent, [{ t: 'beat' }], 'one question at a time');
  mock.timers.tick(100);
  made[0].say({ t: 'beat' });
  mock.timers.tick(DOUBT_MS);
  assert.equal(seen.closed, 0, 'it answered');
  window.dispatchEvent(new Event('online'));
  mock.timers.tick(DOUBT_MS);
  assert.equal(seen.closed, 1);
  mock.timers.tick(1000);
  assert.equal(made.length, 2);
});

test('a connection begun while the network was away does not hold the page up', () => {
  const { seen } = openPage();
  made[0].drop();
  mock.timers.tick(1000);
  assert.equal(made.length, 2);
  // It neither opens nor fails.
  mock.timers.tick(8000);
  mock.timers.tick(1000);
  assert.equal(made.length, 3);
  made[1].open();
  assert.equal(seen.opened, 1, 'the one given up is not listened to');
  // The next one gets twice the time, for a network that is only slow.
  mock.timers.tick(15_000);
  assert.equal(made.length, 3);
  made[2].open();
  mock.timers.tick(60_000);
  assert.deepEqual([made.length, seen.opened], [3, 2]);
});

test('an older server that says no beat is left in peace', () => {
  const seen = { closed: 0 };
  const connection = steadySocket({ heard: () => {}, closed: () => { seen.closed += 1; } });
  made[0].open();
  connection.send({ t: 'send', text: 'Привіт' });
  mock.timers.tick(SILENCE_MS * 10);
  assert.equal(seen.closed, 0);
});

/** The connection that the parts of the page have in the end. */
let alive;

test('parts share one socket, and one that fails leaves the others working', () => {
  const complaints = mock.method(console, 'error', () => {});
  const heard = { chat: [], goals: [] };
  const opened = { chat: 0, goals: 0 };
  listen('emotes', () => { throw new Error('broken part'); });
  listen('chat', (event) => heard.chat.push(event.t), () => { opened.chat += 1; });
  assert.equal(made.length, 1);
  assert.equal(made[0].address, 'wss://stream.example.ua/api/v1/ws');
  made[0].open();
  assert.deepEqual(made[0].sent, [{ t: 'here', pages: ['emotes', 'chat'], obs: false }], 'the server knows what is open');
  // A part that comes later is told at once that the connection is there.
  listen('goals', (event) => heard.goals.push(event.t), () => { opened.goals += 1; });
  assert.equal(made.length, 1);
  assert.deepEqual(made[0].sent.at(-1).pages, ['emotes', 'chat', 'goals']);
  made[0].say({ t: 'message', message: { id: 'first' } });
  made[0].say('not JSON');
  assert.deepEqual(heard, { chat: ['message'], goals: ['message'] });
  assert.deepEqual(opened, { chat: 1, goals: 1 });
  assert.equal(complaints.mock.callCount(), 1);

  // The server went away: the page comes back after a second, then waits longer after each failure.
  made[0].drop();
  mock.timers.tick(999);
  assert.equal(made.length, 1);
  mock.timers.tick(1);
  assert.equal(made.length, 2);
  made[1].drop();
  mock.timers.tick(1000);
  assert.equal(made.length, 3);
  made[2].drop();
  mock.timers.tick(1999);
  assert.equal(made.length, 3, 'the wait grows');
  mock.timers.tick(1);
  assert.equal(made.length, 4);
  window.obsstudio = {};
  made[3].open();
  assert.deepEqual(made[3].sent, [{ t: 'here', pages: ['emotes', 'chat', 'goals'], obs: true }], 'and that it is OBS');
  made[3].say({ t: 'goal' });
  assert.deepEqual(heard.goals, ['message', 'goal']);
  assert.deepEqual(opened, { chat: 2, goals: 2 }, 'every part reads again what it missed');
  alive = made[3];
});

test('messages of a break are handed over once, and those too old are not', async () => {
  const now = Date.now();
  const history = [];
  const say = (id, sent_at_ms) => { const message = { id, sent_at_ms }; history.push(message); return { t: 'message', message }; };
  globalThis.fetch = async (path) => { assert.equal(path, '/api/v1/chat/history?limit=100'); return { ok: true, text: async () => JSON.stringify(history) }; };
  const live = [];
  const missed = [];
  listen('alerts', (event) => live.push(event.message?.id), null, (messages, all) => missed.push([messages.map(({ id }) => id), all.length]));
  const settle = async () => { for (let turn = 0; turn < 20; turn += 1) await null; };
  const first = alive;
  first.say({ t: 'beat', at: now });
  await settle();
  assert.deepEqual(missed, [], 'a page just opened has missed nothing');
  say('before', now - 5000);
  first.say(say('heard', now + 1000));
  first.say({ t: 'beat', at: now + 25_000 });
  first.drop();
  const late = say('missed', now + 40_000);
  mock.timers.tick(1000);
  made.at(-1).open();
  made.at(-1).say({ t: 'beat', at: now + 60_000 });
  await settle();
  assert.deepEqual(missed, [[['missed'], 3]], 'nor what was said before the page opened');
  made.at(-1).say(late);
  assert.deepEqual(live, ['heard'], 'the same message is not shown twice');
  // A break of half an hour: what was said in its first twenty minutes stays in the past.
  made.at(-1).drop();
  say('old', now + 10 * 60_000);
  say('new', now + 25 * 60_000);
  mock.timers.tick(1000);
  made.at(-1).open();
  made.at(-1).say({ t: 'beat', at: now + 30 * 60_000 });
  await settle();
  assert.deepEqual(missed[1], [['new'], 5]);
  assert.deepEqual(live, ['heard']);
});
