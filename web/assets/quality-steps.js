// How the automatic quality moves (В-22, В-45), apart from the player so it can be tested in Node.
// Every two seconds the player hands in what the browser measured for the video since the last
// look: packets lost, frames the device dropped, and how long the jitter buffer holds frames.
// Steps are indices into the broadcast's qualities, 0 being the strongest.

/** More than this share of packets lost, and the picture stuttered: the network cannot carry the quality. */
export const LOSS_TO_STEP_DOWN = 0.04;
/**
 * So many are too many even without a stutter. Up to here lost packets that were sent again in time
 * cost nothing: a mobile network loses a few whatever the quality, and a lighter one would lose them too.
 */
export const LOSS_REPAIRED = 0.2;
/**
 * A stutter with more than this share lost: the lost packets came again too late. A picture held back
 * a little gives them time, and at 10 % lost it ended the stutters that a lighter quality left.
 */
export const LOSS_TO_CUSHION = 0.01;
/** How long the picture and the sound then wait, in ms; the second when the first is not enough. */
export const CUSHIONS_MS = [200, 400];
/** Looks with almost nothing lost before the picture comes at once again (2 min). */
export const CUSHION_LOOKS = 60;
/** Losses within this many looks before a stutter: the network loses packets anyway, whatever comes. */
const LATELY = 5;
/** Less than this share of the quality's rate came: the connection is narrower than that. */
const NARROW = 0.8;
/** More than this share of frames dropped by the device: its decoder cannot keep up. */
export const DROPPED_TO_STEP_DOWN = 0.15;
/** A jitter buffer holding frames longer than this, in ms: the network is falling behind. */
export const BUFFER_TO_STEP_DOWN = 800;
/** Looks in a row without trouble before trying one step stronger (about 30 s). */
export const STABLE_CHECKS_TO_STEP_UP = 15;
/** Trouble within this many looks after a step up (16 s): that quality is too heavy for the network. */
export const PROVED_AFTER = 8;
/**
 * Then the next try waits twice as long, up to this many half-minutes. On a narrow connection every
 * try costs a stutter of a few seconds, and it used to come every half a minute.
 */
export const LONGEST_WAIT = 16;
/** Trouble again within this many looks after a step down: one step was not enough. */
const STILL_FALLING = 4;
/** A quality fits when it takes no more than this share of what comes: the sound needs room too. */
const FITS_IN = 0.9;
/** With more lost than this the look right after a step down counts too. */
const LOSS_NO_PATIENCE = 0.5;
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
 * step the decoder allows, or -1), `rest` (looks left before that limit lifts), `wait` (how many
 * half-minutes of calm the next step up takes), `risen` (looks since a step up that has not proved
 * itself yet), `fallen` (looks since a step down for the network), `from` (the step before it),
 * `cushion` (looks left with the picture held back), `held` (by how many ms) and `shook` (the last look
 * stuttered).
 * `cap` is the strongest step the screen needs, `last` the weakest step, `kbps` the rate of every step,
 * when known, and `cushions` tells whether this browser can hold the picture back. `seen` is what was measured since the last look, each part
 * optional: `lossRatio`, `droppedRatio`, `bufferMs`, `hurt` (the picture stuttered; a browser that cannot
 * tell leaves it out), `kbps` (what came) and `silent` (no video came at all).
 */
export function nextStep(state, { cap, last, kbps = [], cushions = false }, seen) {
  let { step, stable = 0, limit = -1, rest = 0, wait = 1, risen = 0, fallen = 0, from = step, cushion = 0, held = 0, shook = false } = state;
  const { hurt, silent = false, lossRatio: loss = 0, droppedRatio: dropped = 0, bufferMs: buffer = 0, kbps: came = 0 } = seen;
  if (rest > 0 && --rest === 0) limit = -1;
  if (risen > 0 && ++risen > PROVED_AFTER) { risen = 0; wait = 1; }
  if (fallen > 0 && ++fallen > STILL_FALLING) fallen = 0;
  const strongest = Math.max(cap, limit);
  // The look right after a step down shows mostly what was sent before it.
  const mixed = fallen === 2;
  const known = came > 0 && kbps[step] > 0;
  const whole = known && !mixed && came >= kbps[step] * NARROW;
  // While a network that loses packets anyway brings the whole quality, one stutter is bad luck, and the
  // second in a row asks for more time first.
  const longer = hurt && shook && held < CUSHIONS_MS[1];
  const unlucky = cushion > CUSHION_LOOKS - LATELY && whole && (!shook || longer);
  const losing = loss > LOSS_REPAIRED || (loss > LOSS_TO_STEP_DOWN && hurt !== false && !unlucky);
  shook = hurt === true;
  if (cushion > 0) {
    // Holding the picture back longer is a stutter of its own: the next look does not count it.
    if (unlucky && longer && loss > LOSS_TO_CUSHION) { held = CUSHIONS_MS[1]; shook = false; }
    cushion = loss > LOSS_TO_CUSHION ? CUSHION_LOOKS : cushion - 1;
    // A lighter quality that loses nothing: the connection was too narrow, and waiting is of no use.
    if (fallen === STILL_FALLING && loss === 0) cushion = 0;
    if (cushion === 0) held = 0;
  } else if (cushions && loss > LOSS_TO_CUSHION && (hurt ?? losing)) {
    cushion = CUSHION_LOOKS;
    held = CUSHIONS_MS[0];
  }
  const troubled = (!mixed || loss >= LOSS_NO_PATIENCE) && (losing || buffer > BUFFER_TO_STEP_DOWN);
  let reason = null;
  if (dropped > DROPPED_TO_STEP_DOWN && step < last) {
    step += 1;
    limit = step;
    rest = DECODER_REST_CHECKS;
    risen = 0;
    reason = 'decoder';
  } else if (troubled && fallen > 0 && whole) {
    // The lighter quality comes whole and loses as much: one lighter still would do no better.
    stable = 0;
  } else if (troubled && step < last) {
    reason = losing ? 'loss' : 'buffer';
    if (risen > 0) wait = Math.min(wait * 2, LONGEST_WAIT);
    from = step;
    // The first time one step: a short break is no measure of the network. The second time in a row
    // straight to what comes through.
    if (fallen > 0 && known) {
      const fits = kbps.findIndex((rate, index) => index > step && rate > 0 && rate <= came * FITS_IN);
      step = fits < 0 ? last : fits;
    } else step += 1;
    risen = 0;
    fallen = 1;
  } else if (fallen > 2 && wait === 1 && cushion > 0 && hurt === false && loss > LOSS_TO_CUSHION && from >= strongest && from < step) {
    // The lighter quality loses packets as well, so the network was not too narrow: the time given to
    // them to come again is the cure, and the quality returns.
    step = from;
    fallen = 0;
    risen = 1;
    reason = 'up';
  } else if (!silent && !troubled && (loss === 0 || hurt === false) && dropped <= DROPPED_TO_STEP_DOWN / 3 && buffer <= BUFFER_TO_STEP_DOWN / 2) {
    if (step > strongest && ++stable >= STABLE_CHECKS_TO_STEP_UP * wait) {
      step -= 1;
      risen = 1;
      reason = 'up';
    }
  } else {
    // A wobble restarts the count, so the step up comes only after a calm half minute.
    stable = 0;
  }
  if (reason) stable = 0;
  return { state: { step, stable, limit, rest, wait, risen, fallen, from, cushion, held, shook }, reason };
}
