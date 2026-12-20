// Fonts of on-screen pages: a font of the computer with OBS, a generic family, or a font file the
// streamer uploaded to this server. Shared by the alerts and the chat overlay.

/** Generic families CSS knows; they are written without quotes. */
export const GENERIC = ['serif', 'sans-serif', 'monospace', 'cursive', 'fantasy', 'system-ui', 'ui-serif', 'ui-sans-serif', 'ui-monospace', 'ui-rounded', 'math', 'emoji'];

const loadedFonts = new Map();
/** The family name of the look's font, loading an uploaded font file first. */
export async function fontFamily(look) {
  if (look.font_file) {
    const name = `SyrnykFont${look.font_file.slice(0, 12)}`;
    if (!loadedFonts.has(name)) {
      const face = new FontFace(name, `url(/avatars/${look.font_file})`);
      loadedFonts.set(name, face.load().then((loaded) => { document.fonts.add(loaded); return true; }).catch(() => false));
    }
    if (await loadedFonts.get(name)) return `"${name}"`;
  }
  if (!look.font) return '';
  return GENERIC.includes(look.font) ? look.font : `"${look.font}"`;
}
