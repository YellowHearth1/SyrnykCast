// The shared chat alone, for a second monitor, an OBS dock or the desktop application.
import { api, $ } from './common.js';
import { Chat, chatMarkup } from './chat.js';
import { guardRegion } from './region-gate.js';

// A browser set to the muscovite language is refused first (В-648).
guardRegion();

const root = $('#chat');
root.innerHTML = chatMarkup();
const me = await api('/api/v1/me').catch(() => ({ viewer: null }));
// The viewer's own look from their account (В-164), as on the main page.
if (me.viewer) import('./look-sync.js').then((sync) => sync.startLookSync()?.sync()).catch(() => {});
if (me.viewer) import('./favourites-sync.js').then((sync) => sync.startFavouritesSync()?.sync()).catch(() => {});
await new Chat({ root, viewer: me.viewer, rules: me.chat_rules, admission: me.chat_admission }).start();
