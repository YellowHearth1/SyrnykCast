// Subscriber badges by months paid (В-694). As on Twitch, every subscriber has one badge by
// default, the first month's; the site's owner may give any step a picture of their own. A step
// without a picture shows the picture of the nearest lower step that has one, or the default
// badge when none has. No DOM here: the chat, the studio and the tests share this module.

/** The months from which each step starts. */
export const SUB_STEP_MONTHS = [1, 2, 3, 6, 9, 12, 18, 24];

/** The picture a subscriber of `step` shows: the step's own, the nearest lower step's, or null for the default badge. */
export function stepPicture(images, step) {
  for (let index = Math.min(step, SUB_STEP_MONTHS.length - 1); index >= 0; index -= 1) {
    if (images?.[index]) return images[index];
  }
  return null;
}
