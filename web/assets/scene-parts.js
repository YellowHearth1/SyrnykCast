// The boxes of the scene for OBS (В-705): shared by the page (scene.js) and the constructor
// (admin-scene-editor.js). What a box holds is drawn by the code of the separate pages.

/** What can be placed on the scene, bottom to top; the server knows the same names (scene.rs). */
export const PARTS = ['chat', 'goals', 'votes'];

/** The element each page draws into, as in its own HTML. */
const ROOTS = { chat: ['chat-overlay', 'co-root'], goals: ['goals', 'go-root'], votes: ['votes', 'go-root'] };

/** The box of one part with the element its page draws into. */
export function partBox(name) {
  const [id, className] = ROOTS[name];
  const root = Object.assign(document.createElement('div'), { id, className });
  root.setAttribute('aria-live', 'polite');
  const box = Object.assign(document.createElement('div'), { className: `scene-part scene-${name}` });
  box.append(root);
  return { box, root };
}

/** Gives the box the width and the height set for it, in pixels of the scene. */
export function sizePart(box, stand) {
  box.style.setProperty('--part-width', `${stand.width}px`);
  if (stand.height) box.style.setProperty('--part-height', `${stand.height}px`);
  else box.style.removeProperty('--part-height');
}
