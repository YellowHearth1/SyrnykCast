import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BLIND_LOOKS, blindLooks, nextStep, STABLE_CHECKS_TO_STEP_UP, DECODER_REST_CHECKS } from '../web/assets/quality-steps.js';

const fresh = (step = 0) => ({ step, stable: 0, limit: -1, rest: 0 });
const bounds = { cap: 0, last: 3 };
const calm = { lossRatio: 0, droppedRatio: 0, bufferMs: 80 };

/** Runs `looks` calm looks and returns the state. */
function calmFor(state, looks) {
  for (let index = 0; index < looks; index += 1) ({ state } = nextStep(state, bounds, calm));
  return state;
}

test('losses step down and a calm half minute steps back up', () => {
  let { state, reason } = nextStep(fresh(), bounds, { lossRatio: 0.1 });
  assert.equal(state.step, 1);
  assert.equal(reason, 'loss');
  state = calmFor(state, STABLE_CHECKS_TO_STEP_UP - 1);
  assert.equal(state.step, 1);
  ({ state, reason } = nextStep(state, bounds, calm));
  assert.equal(state.step, 0);
  assert.equal(reason, 'up');
});

test('a growing jitter buffer steps down even without losses', () => {
  const { state, reason } = nextStep(fresh(), bounds, { lossRatio: 0, bufferMs: 1200 });
  assert.equal(state.step, 1);
  assert.equal(reason, 'buffer');
});

test('a decoder that drops frames closes the stronger steps for a while', () => {
  let { state, reason } = nextStep(fresh(), bounds, { droppedRatio: 0.3 });
  assert.equal(reason, 'decoder');
  assert.equal(state.step, 1);
  state = calmFor(state, STABLE_CHECKS_TO_STEP_UP * 4);
  assert.equal(state.step, 1, 'no climbing back while the decoder rests');
  state = calmFor(state, DECODER_REST_CHECKS);
  assert.equal(state.step, 0, 'the limit lifts after its rest');
});

test('a wobble restarts the calm count, and nothing goes past the weakest or the screen\'s need', () => {
  let state = calmFor(nextStep(fresh(), bounds, { lossRatio: 0.1 }).state, STABLE_CHECKS_TO_STEP_UP - 2);
  ({ state } = nextStep(state, bounds, { lossRatio: 0.01 }));
  assert.equal(state.stable, 0);
  state = calmFor(state, STABLE_CHECKS_TO_STEP_UP);
  assert.equal(state.step, 0);
  assert.equal(nextStep(fresh(3), bounds, { lossRatio: 0.5 }).state.step, 3);
  assert.equal(calmFor(fresh(2), STABLE_CHECKS_TO_STEP_UP * 3).step, 0);
  // A small player needs no more than step 2, so calm looks never climb past it.
  let small = fresh(2);
  for (let index = 0; index < STABLE_CHECKS_TO_STEP_UP * 2; index += 1) ({ state: small } = nextStep(small, { cap: 2, last: 3 }, calm));
  assert.equal(small.step, 2);
});

test('video that never becomes a picture is noticed, and only then', () => {
  let looks = 0;
  for (let index = 0; index < BLIND_LOOKS; index += 1) looks = blindLooks(looks, { packets: 300, frames: 0 });
  assert.equal(looks, BLIND_LOOKS);
  // A quiet look says nothing: the broadcast may be waiting for OBS.
  assert.equal(blindLooks(2, { packets: 0, frames: 0 }), 2);
  // One picture is enough to know that the decoder is there.
  assert.equal(blindLooks(3, { packets: 300, frames: 1 }), 0);
  // A browser that does not count pictures is not called blind.
  assert.equal(blindLooks(3, { packets: 300, frames: undefined }), 0);
});
