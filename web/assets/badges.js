// What stands before a name in the chat: the platform's logo and the person's roles. The role
// glyphs come from one set drawn for this project (badges.svg, written by scripts/badges.mjs), the
// logos of Twitch and YouTube from the brand set, this site's from its own picture. Shared by the
// site chat, the user card, the look editor's preview and the OBS chat, so a badge looks the same
// everywhere. Every picture is cut to its ink, so its box is the drawing (В-695).
//
// Placing (app.css, chat-overlay.css): the centre of every picture is on the middle of the
// capital letters of the name, and its height is the capital height times its optical size —
// the same height does not look the same size for every shape (icon-text-optical-alignment skill,
// rule 3): a wide logo at full height looks big and heavy, a pointed or round one looks short.
import { el } from './common.js';
import { t } from './i18n.js';

const SVG = 'http://www.w3.org/2000/svg';

export const PLATFORM_NAMES = { syrnykcast: 'SyrnykCast', twitch: 'Twitch', youtube: 'YouTube' };

/**
 * Role → glyph. The shapes are the site's own (В-694), so none is taken for a Twitch or YouTube
 * badge: a VIP has a ticket, not Twitch's diamond; a moderator a shield, not Twitch's sword or
 * YouTube's wrench; subscribers of Twitch and members of YouTube a heart, not Twitch's star.
 * The owner, moderator, subscriber, follower and bot badges are BuffyHunter21's drawings (В-780,
 * CC BY 4.0, web/assets/badges/NOTICE): a value ending in .svg or .png is a picture in
 * web/assets/ (own colours, transparent background, cut to its drawing) shown as it is. A YouTube
 * member pays like a subscriber, so wears the same coin; VIP and verified keep the drawn glyphs
 * until the artist draws them.
 */
export const ROLE_GLYPHS = {
  owner: 'badges/owner.png', moderator: 'badges/moderator.png', vip: 'ticket', subscriber: 'badges/subscriber.png',
  member: 'badges/subscriber.png', follower: 'badges/follower.png', verified: 'verified', bot: 'badges/bot.png',
};

/** The artist's badges: square plates with a copy at twice the size for sharp screens. */
const PLATE_BADGE = /^badges\/[a-z]+\.png$/;

/** Role → its name in the reader's language. */
export const roleTitle = (role) => t({ owner: 'ownerBadge', moderator: 'moderatorBadge' }[role] || `badge_${role}`);

/**
 * The ink of each glyph in its own grid: the viewBox of its symbol in badges.svg (both are written
 * by scripts/badges.mjs). The picture is shown whole, so the box holds nothing but the drawing.
 */
const GLYPH_BOXES = {
  crown: '1.2 2.3 13.6 10.3',
  shield: '2.5 1.75 11 12.5',
  ticket: '2.25 3.5 11.5 9',
  heart: '1.95 2.55 12.1 11.55',
  verified: '1.5 1.5 13 13',
  bot: '2 1.6 12 12.4',
};

/** The ink of the platform logos inside their 24-unit symbols of brands.svg. */
const LOGO_BOXES = { twitch: '1.714 0 20.572 24', youtube: '0 3.545 24 16.91' };

/**
 * Optical size: the picture's height as a share of the capital height. Pointed shapes carry
 * little ink at their points and round ones touch the line only at one point, so both are drawn
 * a little taller, like the letters O and A overshoot H; wide shapes cover more area, so they
 * are drawn smaller. The values were set by eye on the debug screenshots of
 * web-tests/badge-alignment.mjs and are checked there on the pixels. A picture not listed here
 * (an uploaded or drawn one) is shown at the capital height.
 */
export const OPTICAL_SIZE = {
  crown: 1.1, shield: 1.04, ticket: 0.94, heart: 1.06, verified: 1.06, bot: 1.04,
  // The site's own mark is the artist's syrnyk (В-780), about 4:3 and outlined: at the capital
  // height its berries vanish, so it stands a little taller than the letters.
  twitch: 1, youtube: 0.86, syrnykcast: 1.1,
  // A filled plate with a small drawing inside: at the capital height the drawing is too small to
  // read on a 1x screen, so the plate stands a little above and below the letters, centred on them.
  plate: 1.4,
};

/** Hands a picture its optical size; the CSS reads it as --optical. */
function sized(node, name) {
  if (OPTICAL_SIZE[name]) node.style.setProperty('--optical', String(OPTICAL_SIZE[name]));
  return node;
}

/** An inline SVG showing `box` (x y w h) of a symbol, placed so the symbol keeps its own units. */
function symbolPicture(href, box, symbolSize, className) {
  const svg = document.createElementNS(SVG, 'svg');
  svg.setAttribute('class', className);
  svg.setAttribute('viewBox', box);
  svg.setAttribute('aria-hidden', 'true');
  const use = document.createElementNS(SVG, 'use');
  use.setAttribute('href', href);
  if (symbolSize) {
    use.setAttribute('width', String(symbolSize));
    use.setAttribute('height', String(symbolSize));
  } else {
    const [x, y, width, height] = box.split(' ');
    Object.entries({ x, y, width, height }).forEach(([name, value]) => use.setAttribute(name, value));
  }
  svg.append(use);
  return svg;
}

/**
 * One glyph of badges.svg, its colour the text colour of its holder; or a picture from
 * web/assets/ when `name` is a file name (the artist's badges keep their own colours).
 */
export function glyph(name) {
  if (PLATE_BADGE.test(name)) {
    return sized(el('img', { class: 'glyph-picture', src: `/assets/${name}`, srcset: `/assets/${name.replace(/\.png$/, '@2x.png')} 2x`, alt: '' }), 'plate');
  }
  if (/\.(svg|png)$/.test(name)) return el('img', { class: 'glyph-picture', src: `/assets/${name}`, alt: '' });
  return sized(symbolPicture(`/assets/badges.svg#${name}`, GLYPH_BOXES[name] || '0 0 16 16', 0, 'glyph'), name);
}

/** The site's own mark: its picture and the picture's size in pixels. */
const OWN_MARK = { src: '/assets/syrnyk-mark.png', width: 169, height: 128 };

/**
 * A badge or a platform logo on a plate, drawn as one picture on a 100-unit grid: a rounded square
 * (`square`) or a disc (`circle`) in the plate colour (--co-plate) with the drawing centred inside
 * it in the text colour. Plate and drawing are rounded to pixels together, so the drawing stays in
 * the middle of its plate wherever the plate lands. A plate as a background with the picture in its
 * own box inside was rounded twice, each box on its own, and moved identical badges by up to a
 * pixel in different directions.
 */
export function platePicture(name, shape) {
  const make = (tag, attributes) => {
    const node = document.createElementNS(SVG, tag);
    for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, String(value));
    return node;
  };
  const svg = make('svg', { class: 'plate-picture', viewBox: '0 0 100 100', 'aria-hidden': 'true' });
  svg.append(shape === 'circle'
    ? make('circle', { class: 'plate-shape', cx: 50, cy: 50, r: 50 })
    : make('rect', { class: 'plate-shape', width: 100, height: 100, rx: 22 }));
  // The drawing fits a centred square: 68 units on a square plate, 60 in a disc.
  const room = shape === 'circle' ? 60 : 68;
  const place = (box) => {
    const [, , width, height] = box.split(' ').map(Number);
    const scale = room / Math.max(width, height);
    return { x: 50 - (width * scale) / 2, y: 50 - (height * scale) / 2, width: width * scale, height: height * scale, viewBox: box };
  };
  let inner;
  if (name === 'syrnykcast' || /\.(svg|png)$/.test(name)) {
    const own = name === 'syrnykcast';
    inner = make('svg', own ? place(`0 0 ${OWN_MARK.width} ${OWN_MARK.height}`) : { x: 50 - room / 2, y: 50 - room / 2, width: room, height: room });
    inner.append(make('image', own ? { href: OWN_MARK.src, width: OWN_MARK.width, height: OWN_MARK.height } : { href: `/assets/${name}`, width: '100%', height: '100%' }));
  } else if (LOGO_BOXES[name]) {
    inner = make('svg', { ...place(LOGO_BOXES[name]), fill: 'currentColor' });
    inner.append(make('use', { href: `/assets/brands.svg#brand-${name}`, width: 24, height: 24 }));
  } else {
    const box = GLYPH_BOXES[name] || '0 0 16 16';
    const [x, y, width, height] = box.split(' ');
    inner = make('svg', { ...place(box), fill: 'currentColor' });
    inner.append(make('use', { href: `/assets/badges.svg#${name}`, x, y, width, height }));
  }
  svg.append(inner);
  return svg;
}

/** The logo of a platform: Twitch and YouTube from the brand set, this site its own picture. */
export function platformLogo(platform, className = 'co-logo-icon') {
  if (platform === 'syrnykcast') return sized(el('img', { class: `${className} co-logo-own`, src: OWN_MARK.src, alt: '' }), platform);
  return sized(symbolPicture(`/assets/brands.svg#brand-${platform}`, LOGO_BOXES[platform] || '0 0 24 24', 24, className), platform);
}

/** The platform mark before a name in the site chat; read aloud as the platform's name. */
export function platformMark(platform) {
  const name = t(`platform_${platform}`);
  return el('span', { class: `tag ${platform}`, title: name, role: 'img', 'aria-label': name }, platformLogo(platform, 'tag-logo'));
}

/** A role badge of the site chat: the glyph alone, tinted by the role (app.css). */
export function roleBadge(role) {
  const title = roleTitle(role);
  return el('span', { class: `badge ${role}`, title, role: 'img', 'aria-label': title }, glyph(ROLE_GLYPHS[role]));
}
