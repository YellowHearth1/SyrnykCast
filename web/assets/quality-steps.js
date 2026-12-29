// How the automatic quality moves (В-22, В-45), apart from the player so it can be tested in Node.
// Every two seconds the player hands in what the browser measured for the video since the last
// look: packets lost, frames the device dropped, and how long the jitter buffer holds frames.
// Steps are indices into the broadcast's qualities, 0 being the strongest.

/** More than this share of packets lost: the network cannot carry the quality. */
export const LOSS_TO_STEP_DOWN = 0.04;
/** More than this share of frames dropped by the device: its decoder cannot keep up. */
export const DROPPED_TO_STEP_DOWN = 0.15;
/** A jitter buffer holding frames longer than this, in ms: the network is falling behind. */
export const BUFFER_TO_STEP_DOWN = 800;
/** Looks in a row without trouble before trying one step stronger (about 30 s). */
export const STABLE_CHECKS_TO_STEP_UP = 15;
/**
 * After the decoder fell behind, the steps above stay closed this many looks (about 4 min): a
 * device does not get faster, and climbing back would stutter again soon.
 */
export const DECODER_REST_CHECKS = 120;

/**
 * What a viewer gets for the quality they chose, among the menu's `values` («auto», «h:480», «audio»…).
 * A quality may go for a while: OBS returns after a break, or the server leaves out one the computer
 * cannot make in time (В-706). Then the nearest lighter one stands in, for a stronger one may be too much
 * for the viewer's connection, and the chosen one comes back by itself.
 */
export function chosenAmong(values, wish) {
  if (values.includes(wish)) return wish;
  const height = (value) => (/^h:\d+$/.test(value) ? Number(value.slice(2)) : 0);
  const wanted = height(wish);
  const offered = values.map(height).filter((value) => value > 0).sort((a, b) => b - a);
  if (!wanted || !offered.length) return 'auto';
  return `h:${offered.find((value) => value <= wanted) ?? offered.at(-1)}`;
}

/** Looks in a row with packets of video and not one picture: this browser cannot decode them (8 s). */
export const BLIND_LOOKS = 4;

/**
 * How many looks in a row brought video that did not become a picture. Firefox downloads its H.264
 * decoder some minutes after its first start; until then the connection works, the sound plays, and the
 * picture never comes. `packets` came since the last look, `frames` were decoded since the start.
 * The player asks only while no picture was shown yet, so a browser that does not count frames is as
 * blind as one that counted none.
 */
export function blindLooks(before, { packets, frames }) {
  if (frames > 0) return 0;
  return packets > 0 ? before + 1 : before;
}

/**
 * The next state. `state` holds `step`, `stable` (calm looks in a row), `limit` (the strongest
 * step the decoder allows, or -1) and `rest` (looks left before that limit lifts). `cap` is the
 * strongest step the screen needs and `last` the weakest step. `seen` is what was measured:
 * `lossRatio`, `droppedRatio` and `bufferMs`, each optional.
 */
export function nextStep(state, { cap, last }, seen) {
  let { step, stable, limit, rest } = state;
  const loss = seen.lossRatio ?? 0;
  const dropped = seen.droppedRatio ?? 0;
  const buffer = seen.bufferMs ?? 0;
  if (rest > 0 && --rest === 0) limit = -1;
  let reason = null;
  if (dropped > DROPPED_TO_STEP_DOWN && step < last) {
    step += 1;
    stable = 0;
    limit = step;
    rest = DECODER_REST_CHECKS;
    reason = 'decoder';
  } else if ((loss > LOSS_TO_STEP_DOWN || buffer > BUFFER_TO_STEP_DOWN) && step < last) {
    step += 1;
    stable = 0;
    reason = loss > LOSS_TO_STEP_DOWN ? 'loss' : 'buffer';
  } else if (loss === 0 && dropped <= DROPPED_TO_STEP_DOWN / 3 && buffer <= BUFFER_TO_STEP_DOWN / 2
    && step > Math.max(cap, limit) && ++stable >= STABLE_CHECKS_TO_STEP_UP) {
    step -= 1;
    stable = 0;
    reason = 'up';
  } else if (loss > 0 || buffer > BUFFER_TO_STEP_DOWN / 2) {
    // A wobble restarts the count, so the step up comes only after a calm half minute.
    stable = 0;
  }
  return { state: { step, stable, limit, rest }, reason };
}
