// The places of the cards under the stream (В-575): their order, and the free grid of twelve columns
// when the streamer gave any card a size or a place. The page and the constructor in the panel lay
// the cards out with the same code. The grid itself is in app.css (`.panels.is-tiled`).

/** Columns of the free grid. */
export const COLUMNS = 12;
/** Columns of a card without a size of its own: three in a row. */
export const USUAL_WIDTH = 4;
/** Narrower cards could not hold a line of text. */
export const MIN_WIDTH = 3;
/** «Підтримайте оборону України» stands first or last by its own setting. */
export const FIXED = 'support_ukraine';

/** Which card a node is; the first class that fits. */
const CARD_CLASSES = [['support-ukraine', FIXED], ['cinema-card', 'cinema'], ['fund-goal-card', 'fund_goal'], ['channel-goals-card', 'channel_goals'],
  ['subscribers-card', 'subscribers'], ['site-qr-card', 'site_qr'], ['jar-card', 'jar'], ['envelope-card', 'envelope'], ['goal-archive-card', 'goal_archive'],
  ['own-site', 'own_site'], ['latest-card', 'latest'], ['about-ratings', 'ratings'], ['about-intro', 'intro'], ['about-rules', 'rules'], ['support-board', 'support_board']];
/** Cards that stand with another one until they get a place of their own; panels go with the description. */
const WITH = { jar: 'support_board', envelope: 'support_board', goal_archive: 'support_board' };

export const cardId = (node) => node.dataset.tile || CARD_CLASSES.find(([name]) => node.classList.contains(name))?.[1] || 'channel';

/** Where the card goes among the others; cards with one place keep the order they were added in. */
export function placeInOrder(id, order, atEnd = false) {
  if (id === FIXED) return atEnd ? 1000 : -1;
  const own = order.indexOf(id);
  if (own >= 0) return own;
  const shared = order.indexOf(WITH[id] || 'channel');
  return shared < 0 ? order.length : shared;
}

/** The card's columns on the free grid: `width`, and `start` that is 0 when it follows the card before it. */
export function columnsOf(tile, wide) {
  const width = tile?.width || (wide ? COLUMNS : USUAL_WIDTH);
  const start = tile?.start && tile.start + width - 1 <= COLUMNS ? tile.start : 0;
  return { width, start };
}

/** Cards that take the whole row unless the streamer says otherwise. */
const isWide = (node) => ['is-wide', 'about-intro', 'about-owner-hint'].some((name) => node.classList.contains(name));

/** Puts one card on the free grid, or back on the usual one. */
export function placeTile(node, tile, tiled) {
  if (!tiled) {
    for (const name of ['--tile-column', '--tile-half', '--tile-above']) node.style.removeProperty(name);
    return;
  }
  const { width, start } = columnsOf(tile, isWide(node));
  node.style.setProperty('--tile-column', start ? `${start} / span ${width}` : `span ${width}`);
  // On a narrower page: half of the row or all of it.
  node.style.setProperty('--tile-half', `span ${width <= COLUMNS / 2 ? COLUMNS / 2 : COLUMNS}`);
  node.style.setProperty('--tile-above', `${tile?.above || 0}px`);
}

/** Lays out every card inside `panels` as the streamer placed them. */
export function layOut(panels, { order = [], tiles = {} } = {}) {
  const tiled = Object.keys(tiles).length > 0;
  panels.classList.toggle('is-tiled', tiled);
  panels.parentElement?.classList.toggle('has-tiles', tiled);
  for (const card of panels.children) {
    const id = cardId(card);
    card.style.order = String(placeInOrder(id, order, card.classList.contains('at-end')));
    placeTile(card, tiles[id], tiled);
  }
}
