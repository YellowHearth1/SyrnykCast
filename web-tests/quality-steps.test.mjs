import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BLIND_LOOKS, blindLooks, CUSHION_LOOKS, nextStep, STABLE_CHECKS_TO_STEP_UP, DECODER_REST_CHECKS, LONGEST_WAIT, chosenAmong } from '../web/assets/quality-steps.js';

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

// 720p, 480p and 240p, on a browser that tells of stutters and can hold the picture back.
const rates = { cap: 0, last: 2, kbps: [2500, 1200, 400], cushions: true };
/** One look after another; tells the steps after each. */
function walk(state, seen) {
  const steps = [];
  for (const look of seen) { ({ state } = nextStep(state, rates, look)); steps.push(state.step); }
  return { state, steps };
}
/** A look at a network that loses this share of whatever is sent, at the quality of this step. */
const lossy = (step, lossRatio, hurt = false) => ({ lossRatio, hurt, kbps: rates.kbps[step] * (1 - lossRatio), bufferMs: 180 });

test('packets that came again in time cost nothing, so the quality stays', () => {
  const { state, steps } = walk(fresh(), Array(40).fill(lossy(0, 0.08)));
  assert.deepEqual([...new Set(steps)], [0]);
  assert.equal(state.cushion, 0, 'and nothing waits without a stutter');
});

test('a network that loses packets at any quality gets time for them and its quality back', () => {
  const { state, steps } = walk(fresh(), [lossy(0, 0.1, true), lossy(1, 0.1), lossy(1, 0.1), ...Array(20).fill(lossy(0, 0.1))]);
  assert.deepEqual(steps.slice(0, 4), [1, 1, 0, 0]);
  assert.equal(state.step, 0);
  assert.equal(state.cushion, CUSHION_LOOKS);
  assert.equal(state.held, 200);
  // One stutter is bad luck, the second in a row gives them more time, and two more take a lighter quality.
  assert.equal(walk(state, [lossy(0, 0.1, true), lossy(0, 0.1), lossy(0, 0.1, true)]).state.held, 200);
  const worse = walk(state, [lossy(0, 0.1, true), lossy(0, 0.1, true)]);
  assert.deepEqual([worse.steps, worse.state.held], [[0, 0], 400]);
  assert.deepEqual(walk(worse.state, [lossy(0, 0.1, true), lossy(0, 0.1, true)]).steps, [0, 1]);
  // Two minutes without losses, and the picture comes at once again.
  assert.equal(walk(worse.state, Array(CUSHION_LOOKS).fill(calm)).state.held, 0);
});

test('a narrow connection gets what comes through, and every failed try waits longer', () => {
  const jam = { lossRatio: 0.4, hurt: true, kbps: 600, bufferMs: 300 };
  // The look right after a step down still shows what was sent before it; then straight to what fits.
  let { state, steps } = walk(fresh(), [jam, jam, jam]);
  assert.deepEqual(steps, [1, 1, 2]);
  const enough = walk(fresh(), [{ ...jam, kbps: 1500 }, jam, calm, calm]).state;
  assert.deepEqual([enough.step, enough.held], [1, 0], 'one step was enough, and nothing to wait for');
  const waits = [];
  for (let tries = 0; tries < 6; tries += 1) {
    let looks = 0;
    for (; state.step === 2; looks += 1) ({ state } = nextStep(state, rates, calm));
    waits.push(looks / STABLE_CHECKS_TO_STEP_UP);
    ({ state } = nextStep(state, rates, jam));
    assert.equal(state.step, 2);
  }
  assert.deepEqual(waits, [1, 2, 4, 8, 16, LONGEST_WAIT]);
  // A quality that held on for a while starts the count anew.
  for (; state.step === 2;) ({ state } = nextStep(state, rates, calm));
  for (let looks = 0; looks < 10; looks += 1) ({ state } = nextStep(state, rates, calm));
  assert.equal(state.wait, 1);
});

test('no video at all is not a calm network', () => {
  let state = fresh(1);
  for (let index = 0; index < STABLE_CHECKS_TO_STEP_UP * 2; index += 1) ({ state } = nextStep(state, rates, { ...calm, silent: true }));
  assert.equal(state.step, 1);
});

test('a chosen quality that goes for a while gives way to the nearest lighter one', () => {
  const values = ['auto', 'h:720', 'h:360', 'h:240', 'audio'];
  assert.equal(chosenAmong(values, 'h:360'), 'h:360');
  assert.equal(chosenAmong(values, 'audio'), 'audio');
  assert.equal(chosenAmong(values, 'h:480'), 'h:360');
  // Nothing as light is left: the lightest one there is.
  assert.equal(chosenAmong(values, 'h:144'), 'h:240');
  // Between broadcasts the menu has no heights, and a plain name means nothing among heights.
  assert.equal(chosenAmong(['auto', 'high', 'medium', 'low', 'audio'], 'h:480'), 'auto');
  assert.equal(chosenAmong(values, 'medium'), 'auto');
});

test('video that never becomes a picture is noticed, and only then', () => {
  let looks = 0;
  for (let index = 0; index < BLIND_LOOKS; index += 1) looks = blindLooks(looks, { packets: 300, frames: 0 });
  assert.equal(looks, BLIND_LOOKS);
  // A quiet look says nothing: the broadcast may be waiting for OBS.
  assert.equal(blindLooks(2, { packets: 0, frames: 0 }), 2);
  // One picture is enough to know that the decoder is there.
  assert.equal(blindLooks(3, { packets: 300, frames: 1 }), 0);
  // The player asks only while nothing was shown, so a browser that does not count is no better.
  assert.equal(blindLooks(3, { packets: 300, frames: undefined }), 4);
});
