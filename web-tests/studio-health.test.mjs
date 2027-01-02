// The studio's health card names only real problems (`web/assets/studio-health.js`).
import { test } from 'node:test';
import assert from 'node:assert/strict';

globalThis.document = { querySelector: () => null };
const { healthProblems } = await import('../web/assets/studio-health.js');

const live = (more) => ({ live: true, live_since_ms: 0, audio_kbps: 128, layers: [{ height: 1080, fps: 60, kbps: 6000, codec: 'h264' }], ...more });

test('a good broadcast has no problems, and an offline one none either', () => {
  assert.deepEqual(healthProblems(live(), 60_000), []);
  assert.deepEqual(healthProblems({ live: false, audio_kbps: 0, layers: [] }, 60_000), []);
});

test('missing sound counts only after the first seconds', () => {
  assert.deepEqual(healthProblems(live({ audio_kbps: 0 }), 5_000), []);
  assert.match(healthProblems(live({ audio_kbps: 0 }), 15_000)[0], /Звук не надходить/);
});

test('a silent OBS is the only problem named', () => {
  const problems = healthProblems(live({ returning: true, audio_kbps: 0, layers: [{ height: 720, fps: 3, kbps: 0, codec: 'av1' }] }), 60_000);
  assert.equal(problems.length, 1);
  assert.match(problems[0], /нічого не надходить/);
});

test('few frames and a codec not every browser plays are named', () => {
  const [frames, codec] = healthProblems(live({ layers: [{ height: 720, fps: 12, kbps: 2000, codec: 'av1' }] }), 60_000);
  assert.match(frames, /Лише 12 кадрів/);
  assert.match(codec, /AV1/);
});

test('rare keyframes are named with the place in OBS to change them', () => {
  assert.match(healthProblems(live({ layers: [{ height: 1080, fps: 30, kbps: 6000, codec: 'h264', keyframe_s: 8 }] }), 60_000)[0], /раз на 8 с.*Інтервал ключових кадрів/);
});

test('B-frames come first, with what viewers see instead', () => {
  const layer = { height: 1080, fps: 30, kbps: 6000, codec: 'h264', b_frames: true };
  assert.match(healthProblems(live({ layers: [layer] }), 60_000)[0], /B-кадри.*запасний шлях/);
  assert.match(healthProblems(live({ layers: [layer, { ...layer, height: 480, b_frames: false }] }), 60_000)[0], /B-кадри.*якості, які робить сервер/);
});
