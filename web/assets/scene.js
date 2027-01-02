// The whole scene in one browser source for OBS (В-705, В-709): the chat, the goals, the poll, the wall
// of emoji and the alerts, each where the constructor in the panel («Сцена для OBS») put it. The streamer
// adds one address, /scene, instead of one for each of them.
//
// Every part is the code of its own page, loaded only when the part is on (В-706); all of them share
// one socket. A place is counted on 1920×1080, and a source of another size grows or shrinks it all.
// /scene?demo=1 shows sample messages and alerts, /scene?sound=0 keeps the alerts silent.
import { api } from './common.js';
import { standAt } from './alert-place.js';
import { listen } from './overlay-socket.js';
import { PARTS, partBox, sizePart } from './scene-parts.js';

const PAGES = {
  chat: () => import('./chat-overlay.js'),
  goals: () => import('./goals-overlay.js'),
  votes: () => import('./votes-overlay.js'),
};
/** What covers the whole scene and has no place of its own here. */
const LAYERS = { emotes: () => import('./emote-wall.js'), alerts: () => import('./alerts.js') };

const scene = document.getElementById('scene');
const standing = new Map();
const running = new Set();

/** Puts everything where the settings say; what was switched on is loaded, what was off is not. */
async function apply() {
  const settings = await api('/api/v1/scene/settings').catch(() => null);
  if (!settings) return;
  const wanted = (name) => (name in LAYERS ? settings[name] : settings.widgets[name].on);
  // A page cannot unload a part that already runs, so switching one off starts the page anew.
  if ([...running].some((name) => !wanted(name))) { location.reload(); return; }
  const loading = [];
  for (const name of PARTS.filter(wanted)) {
    const stand = settings.widgets[name];
    if (standing.has(name)) {
      const { box, spot } = standing.get(name);
      sizePart(box, stand);
      spot.move(stand.place);
      continue;
    }
    const { box } = partBox(name);
    sizePart(box, stand);
    const spot = standAt(scene, box, stand.place);
    standing.set(name, { box, spot });
    scene.append(spot.box);
    spot.settle();
    running.add(name);
    loading.push(PAGES[name]());
  }
  for (const name of Object.keys(LAYERS)) {
    if (!wanted(name) || running.has(name)) continue;
    running.add(name);
    loading.push(LAYERS[name]());
  }
  // One part that fails to load leaves the others on the stream.
  for (const result of await Promise.allSettled(loading)) if (result.status === 'rejected') console.error(result.reason);
}

// One after another, so an older answer never puts things back after a newer one.
let turn = Promise.resolve();
const follow = () => { turn = turn.then(apply).catch((error) => console.error(error)); return turn; };

await follow();
scene.dataset.ready = 'true';
listen('scene', (event) => { if (event.t === 'scene_changed') follow(); }, follow);
