// Which qualities of the broadcast a browser is asked to play, for browsers with different decoders.
import assert from 'node:assert/strict';
import { test } from 'node:test';

/** The module as a browser with these WebRTC codecs loads it. */
async function browserWith(...codecs) {
  globalThis.RTCRtpReceiver = { getCapabilities: () => ({ codecs: codecs.map(([mimeType, sdpFmtpLine]) => ({ mimeType, sdpFmtpLine })) }) };
  return import(`../web/assets/codecs.js?${encodeURIComponent(JSON.stringify(codecs))}`);
}

const high = { height: 1080, kbps: 6000, codec: 'h264', profile: 'high' };
const light = { height: 480, kbps: 1200, codec: 'h264', profile: 'baseline' };
const live = (...layers) => ({ live: true, layers });

test('a browser gets only the qualities it plays, strongest first', async () => {
  const { playableLayers } = await browserWith(['video/H264', 'profile-level-id=42e01f']);
  assert.deepEqual(playableLayers(live(high, light)), { layers: [light], sized: true, reason: null });
});

test('when it plays none, the page can say why', async () => {
  const baseline = await browserWith(['video/H264', 'profile-level-id=42e01f']);
  assert.deepEqual(baseline.playableLayers(live(high)).reason, { codec: 'H.264 High', lacking: false });
  const none = await browserWith(['video/VP8']);
  assert.deepEqual(none.playableLayers(live(high, light)).reason, { codec: 'H.264 High', lacking: true });
});

test('B-frames are shown in jerks, so such a quality is the last resort', async () => {
  const { playableLayers } = await browserWith(['video/H264', 'profile-level-id=42e01f']);
  const jerky = { ...light, height: 720, b_frames: true };
  assert.deepEqual(playableLayers(live(jerky, light)), { layers: [light], sized: true, reason: null });
  assert.deepEqual(playableLayers(live(jerky)).reason, { codec: 'H.264', lacking: false, jerky: true });
});

test('a quality of an unknown height leaves the menu without numbers, and an offline channel has none', async () => {
  const { playableLayers } = await browserWith(['video/H264', 'profile-level-id=640c1f'], ['video/AV1']);
  assert.deepEqual(playableLayers(live(high, { codec: 'av1' })), { layers: [high, { codec: 'av1' }], sized: false, reason: null });
  assert.deepEqual(playableLayers({ live: false, layers: [high] }), { layers: [], sized: false, reason: null });
});
