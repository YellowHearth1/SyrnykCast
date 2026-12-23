// Applies the viewer's own look before the page is drawn, so there is no flash of another theme.
// This is a classic script, loaded in <head> after the stylesheets; the «Вигляд» window
// (look-panel.js), the admin editor and the chat reuse it through window.syrnykLook.
// Choices live in this browser's storage; for a viewer who signed in, look-sync.js also keeps them in
// the account (В-164). The page works the same when storage is blocked.
(() => {
  'use strict';

  const KEY = 'syrnyk-look-v1';
  /** Set when this browser changed the look; look-sync.js sends it to the account and clears it. */
  const CHANGED = `${KEY}-changed`;
  const MIN_CONTRAST = 4.5;
  /** Version of the shareable design format; see docs/THEMES.md. */
  const DESIGN_VERSION = 1;
  const MAX_DESIGN_CSS = 64 * 1024;

  /** Must match FontChoice::stack in crates/syrnyk-core/src/look.rs (a test compares them). */
  const FONT_STACKS = {
    fixel: '"Fixel Text", system-ui, -apple-system, "Segoe UI", Roboto, "Noto Sans", sans-serif',
    ubuntu: '"Ubuntu Sans", system-ui, -apple-system, "Segoe UI", Roboto, "Noto Sans", sans-serif',
    system: 'system-ui, -apple-system, "Segoe UI", Roboto, "Noto Sans", sans-serif',
    classic: '"Liberation Sans", Arial, Helvetica, "DejaVu Sans", sans-serif',
    rounded: 'ui-rounded, Nunito, "Varela Round", Quicksand, Comfortaa, system-ui, sans-serif',
    serif: 'ui-serif, "Noto Serif", "DejaVu Serif", Georgia, serif',
    mono: 'ui-monospace, "JetBrains Mono", "Fira Code", "DejaVu Sans Mono", monospace',
    readable: '"Atkinson Hyperlegible", Lexend, OpenDyslexic, Verdana, "DejaVu Sans", sans-serif',
  };
  /** Must match Density::spacing in look.rs: padding in pixels and line height. */
  const DENSITY = { compact: [0, '1.3'], normal: [2, '1.42'], roomy: [6, '1.55'] };
  /** Must match ChatSide in look.rs. */
  const CHAT_PLACES = ['right', 'below', 'overlay', 'left'];
  const BASE_COLOURS = ['bg', 'panel', 'text', 'accent'];
  const EXTRA_COLOURS = ['raised', 'line', 'muted', 'danger', 'ok', 'live'];

  /** `null` in a layout field means «as the streamer set it». */
  const DEFAULTS = Object.freeze({
    name: '',
    theme: 'streamer',
    custom: { light: false, bg: '#101014', panel: '#1a1a20', text: '#f0f0f2', accent: '#ffc83d' },
    streamerLayout: true, streamerCss: true, streamerHtml: true, streamerFonts: true, streamerChatBg: true,
    font: null, fontName: '', textScale: null, chatScale: null, radius: null, density: null, chatSide: null, chatWidth: null,
    emoteScale: null, overlayOpacity: null,
    avatars: true, platformTags: true, badges: true, nameColors: true, timestamps: false,
    zebra: false, separators: false, mentions: true,
    compactPage: false, hideGameStrip: false,
    // Economy (В-486): null follows the browser's «save data»; true or false is the viewer's own choice.
    economy: null,
    reduceMotion: false, underlineLinks: false, strongFocus: false,
    css: '',
    theatre: false, chatCollapsed: false,
  });

  /** What a shared design may carry, and how each value is checked. Unknown keys are dropped. */
  const SCHEMA = {
    name: ['text', 60], theme: ['theme'], custom: ['colours'],
    streamerLayout: ['bool'], streamerCss: ['bool'], streamerHtml: ['bool'], streamerFonts: ['bool'], streamerChatBg: ['bool'],
    font: ['choice', Object.keys(FONT_STACKS)], fontName: ['fontname'], textScale: ['number', 80, 160], chatScale: ['number', 80, 220],
    radius: ['number', 0, 16], density: ['choice', Object.keys(DENSITY)], chatSide: ['choice', CHAT_PLACES],
    chatWidth: ['number', 260, 520], emoteScale: ['number', 100, 300], overlayOpacity: ['number', 20, 100],
    avatars: ['bool'], platformTags: ['bool'], badges: ['bool'], nameColors: ['bool'], timestamps: ['bool'],
    zebra: ['bool'], separators: ['bool'], mentions: ['bool'], compactPage: ['bool'], hideGameStrip: ['bool'], economy: ['bool'],
    reduceMotion: ['bool'], underlineLinks: ['bool'], strongFocus: ['bool'], css: ['text', MAX_DESIGN_CSS],
  };

  const PALETTE_VARS = ['bg', 'panel', 'raised', 'line', 'text', 'muted', 'accent', 'on-accent', 'danger', 'ok', 'on-ok', 'live', 'on-live', 'own', 'on-own'];
  const LAYOUT_VARS = ['font', 'chat-font', 'ui-scale', 'chat-scale', 'radius', 'msg-pad', 'msg-line', 'chat-width', 'emote-scale', 'chat-overlay'];

  function parse(hex) {
    const match = /^#([0-9a-f]{6})$/i.exec(hex || '');
    if (!match) return null;
    const value = Number.parseInt(match[1], 16);
    return [(value >> 16) & 255, (value >> 8) & 255, value & 255];
  }

  const toHex = (rgb) => `#${rgb.map((channel) => Math.round(channel).toString(16).padStart(2, '0')).join('')}`;

  function luminance(hex) {
    const rgb = parse(hex) || [0, 0, 0];
    const [r, g, b] = rgb.map((value) => {
      const c = value / 255;
      return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  }

  /** WCAG contrast ratio, the same formula as the server uses. */
  function contrast(a, b) {
    const [first, second] = [luminance(a), luminance(b)];
    return (Math.max(first, second) + 0.05) / (Math.min(first, second) + 0.05);
  }

  const readableOn = (hex) => (contrast('#000000', hex) >= contrast('#ffffff', hex) ? '#000000' : '#ffffff');

  /** Mixes `share` (0…1) of colour `b` into colour `a`. */
  function mix(a, b, share) {
    const [first, second] = [parse(a) || [0, 0, 0], parse(b) || [0, 0, 0]];
    return toHex(first.map((value, index) => value + (second[index] - value) * share));
  }

  /** Moves `colour` towards `towards` until it reads well on every surface. */
  function readable(colour, surfaces, towards, minimum = MIN_CONTRAST) {
    let result = colour;
    for (let step = 0; step < 12 && surfaces.some((surface) => contrast(result, surface) < minimum); step += 1) {
      result = mix(result, towards, 0.15);
    }
    return result;
  }

  /** Builds a whole palette from the four main colours; colours set by hand replace derived ones. */
  function derivePalette(colours) {
    const { light, bg, panel, text, accent } = colours;
    const raised = parse(colours.raised) ? colours.raised : mix(panel, text, light ? 0.08 : 0.1);
    const surfaces = [bg, panel, raised];
    const own = (key, fallback) => (parse(colours[key]) ? colours[key] : fallback());
    return {
      light: Boolean(light), bg, panel, raised, text, accent,
      line: own('line', () => mix(panel, text, light ? 0.18 : 0.16)),
      muted: own('muted', () => readable(mix(text, panel, 0.38), surfaces, text)),
      danger: own('danger', () => readable(light ? '#b3261e' : '#ff6b6b', surfaces, text)),
      ok: own('ok', () => readable(light ? '#1e6b3a' : '#4fd18b', surfaces, text)),
      live: own('live', () => (light ? '#c40000' : '#eb0400')),
    };
  }

  /** Every CSS colour of a palette, including the derived text colours. */
  function paletteTokens(palette) {
    return {
      bg: palette.bg, panel: palette.panel, raised: palette.raised, line: palette.line, text: palette.text, muted: palette.muted,
      accent: palette.accent, 'on-accent': readableOn(palette.accent), danger: palette.danger, ok: palette.ok, 'on-ok': readableOn(palette.ok),
      live: palette.live, 'on-live': readableOn(palette.live), own: palette.accent, 'on-own': readableOn(palette.accent),
    };
  }

  /** Pairs that are harder to read than the guidelines allow, as [text, surface, ratio]. */
  function problems(palette) {
    const pairs = [['text', 'bg'], ['text', 'panel'], ['text', 'raised'], ['muted', 'bg'], ['muted', 'panel'], ['muted', 'raised'],
      ['accent', 'bg'], ['accent', 'panel'], ['danger', 'panel'], ['danger', 'raised'], ['ok', 'panel'], ['ok', 'raised']];
    const found = pairs.map(([front, back]) => [front, back, contrast(palette[front], palette[back])]).filter(([, , ratio]) => ratio < MIN_CONTRAST);
    const onAccent = contrast(readableOn(palette.accent), palette.accent);
    if (onAccent < MIN_CONTRAST) found.push(['on-accent', 'accent', onAccent]);
    return found.map(([front, back, ratio]) => [front, back, Math.round(ratio * 100) / 100]);
  }

  /** Puts palette colours on an element as CSS custom properties. */
  function setPalette(target, palette) {
    target.style.setProperty('color-scheme', palette.light ? 'light' : 'dark');
    for (const [name, value] of Object.entries(paletteTokens(palette))) target.style.setProperty(`--${name}`, value);
  }

  function clearPalette(target) {
    target.style.removeProperty('color-scheme');
    for (const name of PALETTE_VARS) target.style.removeProperty(`--${name}`);
  }

  /** Puts layout values on an element; `null` fields are left to the stylesheets. */
  function setLayout(target, layout) {
    for (const name of LAYOUT_VARS) target.style.removeProperty(`--${name}`);
    const set = (name, value) => { if (value !== null && value !== undefined) target.style.setProperty(`--${name}`, value); };
    // The viewer's own font wins over the streamer's, in the chat too.
    const own = validFontName(layout.fontName) ? `"${layout.fontName.trim()}", ${FONT_STACKS.system}` : FONT_STACKS[layout.font];
    if (own) { set('font', own); set('chat-font', own); }
    if (Number.isFinite(layout.textScale)) set('ui-scale', String(layout.textScale / 100));
    if (Number.isFinite(layout.chatScale)) set('chat-scale', String(layout.chatScale / 100));
    if (Number.isFinite(layout.radius)) set('radius', `${layout.radius}px`);
    if (DENSITY[layout.density]) { set('msg-pad', `${DENSITY[layout.density][0]}px`); set('msg-line', DENSITY[layout.density][1]); }
    if (Number.isFinite(layout.chatWidth)) set('chat-width', `${layout.chatWidth}px`);
    if (Number.isFinite(layout.emoteScale)) set('emote-scale', String(layout.emoteScale / 100));
    if (Number.isFinite(layout.overlayOpacity)) set('chat-overlay', `${layout.overlayOpacity}%`);
  }

  /** A font name of the viewer's device, safe inside CSS: letters, digits, spaces and . _ - only. */
  function validFontName(name) {
    return typeof name === 'string' && /^[\p{L}\p{N} ._-]{1,64}$/u.test(name.trim());
  }

  /**
   * The plain, comfortable look one press away (В-322…В-325): the device's colours and font,
   * nothing of the streamer's fonts, backgrounds, styles or blocks, ordinary sizes. Everything can
   * still be changed later.
   */
  const COMFORT = Object.freeze({
    theme: 'auto', streamerLayout: false, streamerCss: false, streamerHtml: false, streamerFonts: false, streamerChatBg: false,
    font: 'system', fontName: '', textScale: null, chatScale: null, radius: null, density: null, chatSide: null, chatWidth: null,
    emoteScale: null, overlayOpacity: null, css: '',
  });

  /** Checks one value against the schema; returns undefined when it does not fit. */
  function checked(rule, value) {
    const [kind, first, second] = rule;
    if (value === null) return kind === 'number' || kind === 'choice' ? null : undefined;
    switch (kind) {
      case 'bool': return typeof value === 'boolean' ? value : undefined;
      case 'number': return Number.isFinite(value) ? Math.min(second, Math.max(first, Math.round(value))) : undefined;
      case 'choice': return first.includes(value) ? value : undefined;
      case 'text': return typeof value === 'string' ? value.slice(0, first) : undefined;
      case 'fontname': return value === '' || validFontName(value) ? value.trim() : undefined;
      case 'theme': return typeof value === 'string' && /^[a-z][a-z-]{0,39}$/.test(value) ? value : undefined;
      case 'colours': {
        if (!value || typeof value !== 'object') return undefined;
        const out = { light: Boolean(value.light) };
        for (const key of BASE_COLOURS) { if (!parse(value[key])) return undefined; out[key] = value[key].toLowerCase(); }
        for (const key of EXTRA_COLOURS) if (parse(value[key])) out[key] = value[key].toLowerCase();
        return out;
      }
      default: return undefined;
    }
  }

  /** Keeps only known, valid settings from untrusted data, such as a design from another viewer. */
  function sanitize(data) {
    const out = {};
    if (!data || typeof data !== 'object') return out;
    for (const [key, rule] of Object.entries(SCHEMA)) {
      if (!(key in data)) continue;
      const value = checked(rule, data[key]);
      if (value !== undefined) out[key] = value;
    }
    return out;
  }

  /** Converts a theme saved in a streamer's admin page into a viewer design. */
  function fromStreamerTheme(data) {
    const layout = data.layout || {};
    const design = {
      theme: data.theme, font: layout.font, textScale: layout.text_scale, chatScale: layout.chat_scale, radius: layout.radius,
      density: layout.density, chatSide: layout.chat_side, chatWidth: layout.chat_width,
    };
    if (data.palette) { design.theme = 'custom'; design.custom = data.palette; }
    return sanitize(design);
  }

  /** The current choices as a shareable design. Window state such as theatre mode stays private. */
  function exportDesign(prefs) {
    const design = { syrnykcast_design: DESIGN_VERSION };
    for (const key of Object.keys(SCHEMA)) if (prefs[key] !== DEFAULTS[key] || key === 'theme') design[key] = prefs[key];
    return design;
  }

  /** Reads a design from text: a viewer design, a streamer theme or a link with #design=. */
  function readDesign(text) {
    let source = String(text || '').trim();
    const marker = source.indexOf('#design=');
    if (marker >= 0) source = decodeLink(source.slice(marker + 8));
    const data = JSON.parse(source);
    if (data?.syrnykcast_design === DESIGN_VERSION) return sanitize(data);
    if (data?.syrnykcast_look === 1) return fromStreamerTheme(data);
    throw new Error('not a SyrnykCast design');
  }

  function encodeLink(design) {
    const bytes = new TextEncoder().encode(JSON.stringify(design));
    let binary = '';
    for (const byte of bytes) binary += String.fromCharCode(byte);
    return btoa(binary).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');
  }

  function decodeLink(code) {
    const binary = atob(code.replaceAll('-', '+').replaceAll('_', '/'));
    return new TextDecoder().decode(Uint8Array.from(binary, (char) => char.charCodeAt(0)));
  }

  function read() {
    try {
      const stored = JSON.parse(localStorage.getItem(KEY) || 'null');
      if (stored && typeof stored === 'object') {
        const valid = sanitize(stored);
        return { ...DEFAULTS, ...valid, custom: { ...DEFAULTS.custom, ...(valid.custom || {}) }, theatre: stored.theatre === true, chatCollapsed: stored.chatCollapsed === true };
      }
    } catch { /* Storage blocked or damaged: the streamer's look is used. */ }
    return { ...DEFAULTS, custom: { ...DEFAULTS.custom } };
  }

  /** Keeps the look here; `fromAccount` marks a copy that came from the account, so it is not sent back. */
  function save(prefs, { fromAccount = false } = {}) {
    try {
      localStorage.setItem(KEY, JSON.stringify(prefs));
      if (!fromAccount) localStorage.setItem(CHANGED, '1');
    } catch { return false; }
    if (!fromAccount) document.dispatchEvent(new CustomEvent('syrnyk-look-saved'));
    return true;
  }

  /** True when this browser lets the page keep settings. */
  function canStore() {
    try { localStorage.setItem(`${KEY}-probe`, '1'); localStorage.removeItem(`${KEY}-probe`); return true; } catch { return false; }
  }

  function reset() {
    try {
      localStorage.removeItem(KEY);
      localStorage.setItem(CHANGED, '1');
    } catch { /* Nothing stored. */ }
    document.dispatchEvent(new CustomEvent('syrnyk-look-saved'));
    return read();
  }

  let viewerSheet = null;

  /** The viewer's own CSS, only on viewer pages: settings pages must stay usable whatever it says. */
  function applyViewerCss(css) {
    if (!document.querySelector('link[href="/custom.css"]') || !('adoptedStyleSheets' in document)) return;
    if (!css && !viewerSheet) return;
    if (!viewerSheet) {
      viewerSheet = new CSSStyleSheet();
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, viewerSheet];
    }
    try { viewerSheet.replaceSync(css || ''); } catch { viewerSheet.replaceSync(''); }
  }

  function apply(prefs, root = document.documentElement) {
    const custom = prefs.theme === 'custom';
    root.dataset.theme = custom ? 'custom' : prefs.theme || 'streamer';
    if (custom) setPalette(root, derivePalette(prefs.custom)); else clearPalette(root);
    if (prefs.streamerLayout) delete root.dataset.streamerLayout; else root.dataset.streamerLayout = 'off';
    if (prefs.streamerFonts !== false) delete root.dataset.streamerFonts; else root.dataset.streamerFonts = 'off';
    if (prefs.streamerChatBg !== false) delete root.dataset.streamerChatBg; else root.dataset.streamerChatBg = 'off';
    const streamerChat = CHAT_PLACES.includes(root.dataset.streamerChat) ? root.dataset.streamerChat : 'right';
    root.dataset.chat = prefs.chatSide || (prefs.streamerLayout ? streamerChat : 'right');
    const sheet = document.querySelector('link[href="/custom.css"]');
    if (sheet) sheet.disabled = !prefs.streamerCss;
    setLayout(root, prefs);
    const economy = prefs.economy ?? Boolean(navigator.connection?.saveData);
    const classes = {
      'hide-avatars': !prefs.avatars, 'hide-tags': !prefs.platformTags, 'hide-badges': !prefs.badges, 'plain-names': !prefs.nameColors,
      'show-time': prefs.timestamps, 'chat-zebra': prefs.zebra, 'chat-lines': prefs.separators, 'no-mentions': !prefs.mentions,
      'compact-page': prefs.compactPage, 'hide-game': prefs.hideGameStrip,
      economy, 'reduce-motion': prefs.reduceMotion || economy, 'underline-links': prefs.underlineLinks,
      'strong-focus': prefs.strongFocus, 'hide-streamer-html': !prefs.streamerHtml,
      theatre: prefs.theatre, 'chat-collapsed': prefs.chatCollapsed,
    };
    for (const [name, on] of Object.entries(classes)) root.classList.toggle(name, Boolean(on));
    applyViewerCss(prefs.css);
    const meta = document.querySelector('meta[name="theme-color"]');
    const panel = getComputedStyle(root).getPropertyValue('--panel').trim();
    if (meta && parse(panel)) meta.content = panel;
    document.dispatchEvent(new CustomEvent('syrnyk-look-change'));
  }

  window.syrnykLook = Object.freeze({
    KEY, CHANGED, DEFAULTS, COMFORT, FONT_STACKS, DENSITY, CHAT_PLACES, MIN_CONTRAST, MAX_DESIGN_CSS,
    read, save, reset, apply, canStore, parse, contrast, readableOn, mix, readable, derivePalette, paletteTokens, problems,
    setPalette, clearPalette, setLayout, sanitize, exportDesign, readDesign, encodeLink,
  });
  apply(read());
})();
