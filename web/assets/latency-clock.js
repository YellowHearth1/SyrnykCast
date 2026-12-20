// Aligns this device with the server, so a phone can measure latency too.
const SAMPLES = 6;

export async function serverClockOffset() {
  let best = null;
  for (let index = 0; index < SAMPLES; index += 1) {
    const sent = Date.now();
    const { now_ms: server } = await (await fetch('/api/v1/time', { cache: 'no-store' })).json();
    const received = Date.now();
    const roundTrip = received - sent;
    if (!best || roundTrip < best.roundTrip) best = { roundTrip, offset: server - (sent + received) / 2 };
  }
  return best.offset;
}
