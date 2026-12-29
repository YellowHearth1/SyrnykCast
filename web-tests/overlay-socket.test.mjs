// The socket of the pages for OBS: one for every part of the page, back by itself after a break.
// Run: node --test overlay-socket.test.mjs
import assert from 'node:assert/strict';
import { mock, test } from 'node:test';

const made = [];
class FakeSocket {
  static OPEN = 1;
  readyState = 0;
  constructor(address) { this.address = address; made.push(this); }
  open() { this.readyState = 1; this.onopen(); }
  say(event) { this.onmessage({ data: typeof event === 'string' ? event : JSON.stringify(event) }); }
  drop() { this.readyState = 3; this.onclose(); }
}
Object.assign(globalThis, { WebSocket: FakeSocket, location: { protocol: 'https:', host: 'stream.example.ua' } });
const { listen } = await import('../web/assets/overlay-socket.js');

test('parts share one socket, and one that fails leaves the others working', () => {
  mock.timers.enable({ apis: ['setTimeout'] });
  const complaints = mock.method(console, 'error', () => {});
  const heard = { chat: [], goals: [] };
  const opened = { chat: 0, goals: 0 };
  listen(() => { throw new Error('broken part'); });
  listen((event) => heard.chat.push(event.t), () => { opened.chat += 1; });
  assert.equal(made.length, 1);
  assert.equal(made[0].address, 'wss://stream.example.ua/api/v1/ws');
  made[0].open();
  // A part that comes later is told at once that the connection is there.
  listen((event) => heard.goals.push(event.t), () => { opened.goals += 1; });
  assert.equal(made.length, 1);
  made[0].say({ t: 'message' });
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
  made[3].open();
  made[3].say({ t: 'goal' });
  assert.deepEqual(heard.goals, ['message', 'goal']);
  assert.deepEqual(opened, { chat: 2, goals: 2 }, 'every part reads again what it missed');
  mock.timers.reset();
});
