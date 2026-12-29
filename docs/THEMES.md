# Themes and look

[Українською](THEMES.uk.md)

The streamer sets how the site looks for everyone. Each viewer can change that for themselves or turn the streamer's
design off completely. Requirements В-158…В-164 are in [REQUIREMENTS.md](REQUIREMENTS.md).

## For the streamer

Admin panel → «Вигляд» (Look):

- 36 built-in themes, among them 13 light ones, 2 high-contrast ones, «Нічник» (Night light) with less blue and «Чіткі
  кольори» (Clear colours) for colour blindness. The default theme «Сирник з чорницею» (Syrnyk with blueberries) is in the
  colours of the badges and the logo by the artist BuffyHunter21; its light pair is «Сметана» (Sour cream)
  ([THEME-BADGES.md](THEME-BADGES.md), В-780). A site where a theme was never chosen (the old default «Сіра» (Grey)
  without own colours) gets the new default theme once after the update; the program does not change a theme the
  streamer chose.
- Themes that show how different the site can be (25 December 2026): the four «Catppuccin» flavours (Latte, Frappé,
  Macchiato, Mocha, from Catppuccin's MIT palette), «SyrnykCast98» in the manner of the desktops of 1998 (raised grey
  edges, sunken fields, a navy title bar) and «Сучасна» (Modern), dark with rounded panels and no lines between them.
  The last two also change shapes: their rules come from `preset_extra_css` in `look.rs`, for the viewer's pick in
  `/themes.css` and for the streamer's in `/theme.css`.
- Own colours: 10 colours, a «Підібрати решту» (Pick the rest) button and a readability check by WCAG 2.2. Poor
  combinations can be saved, but the admin panel shows exactly what is hard to read.
- Font, interface size, chat size, corner rounding, spacing between messages.
- Chat to the right or left of the video, and the chat's width on a wide screen.
- A preview before saving.
- A theme's description can be copied and pasted on another SyrnykCast site.
- Own CSS and HTML stay. CSS does not apply in the admin panel, on the first setup page or on the access check, so that a
  broken style does not lock the streamer out of the settings.

## For the viewer

The «Aa» button at the top of the stream page and the studio opens the «Appearance» window:

- Theme: as the streamer has it, as on the device (light or dark by the system setting), any of the 36 built-in ones, or
  own colours.
- Separate switches: the streamer's font and sizes, the streamer's CSS, the streamer's HTML blocks. A «Don't apply the
  streamer's design» button turns everything off at once.
- Interface size and, separately, chat size up to 220 %, font, spacing between messages, rounding.
- Chat on the left or right, and its width.
- What to show in the chat: avatars, platform badges, owner and moderator marks, coloured names, message times. Name
  colours are adjusted automatically to read on any background.
- Accessibility: less motion (the system setting counts too), underlined links, a visible focus frame.

- Chat position: on the right (the default), under the video with tabs, over the video as a semi-transparent layer, on
  the left, or hidden. For chat over the video you can choose the opacity. On a phone held upright the chat is always
  under the video.
- More options: emoji size up to 300 %, stripes or lines between messages, highlighting messages with your name, a
  compact page without the channel row, hiding the game plate, all 10 colours of an own theme and own CSS.
- **My design:** a name, a code, a `.json` file and a `/#design=…` link. The link sends nothing to the server: the design
  lives in the part of the address after `#`. Before applying it the site asks permission and warns if the design has
  CSS. You can also paste the streamer's theme from the admin panel.

The viewer's own CSS is attached through `adoptedStyleSheets`, so the CSP is not weakened. It applies only on the stream
pages and in the studio, not in the admin panel. It cannot load anything from the internet: the CSP allows pictures and
fonts only from the site itself.

The choice is kept only in the viewer's browser (`localStorage`, key `syrnyk-look-v1`). If the browser forbids storing,
the window says so, and the choice lasts until the page is closed. Syncing through the account is described below (В-164).

Fonts come from the device. The site downloads no fonts, so the CSP and the «no outside fonts» rule are not weakened.

## How it works

| File | What it does |
|---|---|
| `crates/syrnyk-core/src/look.rs` | The theme table, the contrast check, fonts, sizes. An automated test does not let through a theme with poor contrast |
| `/themes.css` | All built-in themes, generated from the table |
| `/theme.css` | The streamer's colours, font and sizes as CSS variables. A colour is accepted only as `#rrggbb` |
| `/custom.css` | The streamer's own CSS as a separate file, so that the viewer can turn exactly it off |
| `web/assets/look.js` | A plain script in `<head>`: applies the viewer's choice before the page is shown, so themes don't flicker |
| `web/assets/look-panel.js` | The «Appearance» window |

## The viewer's design format

```json
{ "syrnykcast_design": 1, "name": "Forest", "theme": "custom",
  "custom": { "light": false, "bg": "#101014", "panel": "#1a1a20", "text": "#f0f0f2", "accent": "#7ed957", "muted": "#a3b8aa" },
  "chatSide": "overlay", "overlayOpacity": 60, "chatScale": 140, "emoteScale": 200, "zebra": true, "css": ".brand { letter-spacing: 3px; }" }
```

Unknown fields are dropped, colours are accepted only as `#rrggbb`, numbers are clipped to the allowed bounds, CSS to 64
KiB. The check is `sanitize` in `web/assets/look.js`. The link is the same JSON in base64url after `#design=`.

## The viewer's look in the account: `/api/v1/me/appearance` (В-164)

A signed-in person has the same look on all devices and in the app. `GET` returns
`{ "prefs": { …design format fields… } | null, "updated_at": 1734500000000 }`; `PUT` with the body `{ "prefs": { … } }`
saves and returns the same. The server checks the fields with the same rules as `sanitize` in `look.js`
(`syrnyk_core::viewer_look`; a test compares the field lists), and `updated_at` grows after every save. The window state
(`theatre`, `chatCollapsed`) stays on the device.

How the site decides whose copy is newer (`web/assets/look-sync.js`): the browser remembers the `updated_at` of the last
copy it saw, and a «changed here» mark. On a new device the account's copy wins; after that the latest change wins: a
change here goes to the server 1.5 s after the last one, and the page takes a newer copy from another device when it
opens and when the tab becomes visible again. The «Однаковий вигляд на всіх моїх пристроях» (Same look on all my devices)
box in the «Appearance» window detaches this device.

## The look description for apps: `GET /api/v1/look`

The Android app (stage 11) and a separate chat app take the streamer's theme from here. Fields are only added; existing
ones do not change.

```json
{
  "version": 1,
  "channel": {
    "theme": "syrnyk",
    "custom_colours": false,
    "palette": { "light": false, "bg": "#0e0e10", "panel": "#18181b", "raised": "#26262c", "line": "#2f2f35",
                 "text": "#efeff1", "muted": "#adadb8", "accent": "#ffc83d", "danger": "#ff5c5c", "ok": "#4fd18b", "live": "#eb0400" },
    "tokens": { "bg": "#0e0e10", "on-accent": "#000000", "on-live": "#ffffff", "...": "all colours, derived ones included" },
    "layout": { "font": "system", "text_scale": 100, "chat_scale": 100, "radius": 0, "density": "normal", "chat_side": "right", "chat_width": 350 },
    "has_custom_css": false,
    "has_custom_html": false,
    "has_own_fonts": false,
    "has_chat_background": false
  },
  "presets": [{ "id": "syrnyk", "name_uk": "Сирник", "name_en": "Syrnyk", "high_contrast": false, "palette": { "...": "..." } }],
  "auto": { "dark": "chornytsia", "light": "smetana" },
  "fonts": [{ "id": "system", "stack": "system-ui, …" }],
  "minimum_contrast": 4.5,
  "designs": [{ "name": "Нічний", "code": "eyJzeXJueWtjYXN0X2Rlc2lnbiI6MX0" }]
}
```

Rules for an app (В-162, В-163, В-164):

1. By default the app draws the channel in the colours of `channel.tokens` and the sizes of `channel.layout`.
2. A «Don't apply outside styling» switch in the app's settings: then it takes the user's own theme from the same
   `presets` or own colours, like the «Appearance» window on the site.
3. A `layout` value the app does not know must be skipped, not break it.
4. `has_own_fonts` and `has_chat_background` say whether the streamer uploaded their own font or put a background under
   the chat (their rules are in `/theme.css`). The «Appearance» window shows the viewer switches for them only when they
   exist. The places of badges before names that the streamer moved are in `/theme.css` alone, too.
5. The streamer's own CSS and HTML do not reach the app: a native interface does not run them.
6. The own look of a signed-in person the app takes from `/api/v1/me/appearance` by the same rules as the site, and saves
   its changes there (В-164). Fields the app cannot show (for example, `css`) it leaves as they are.
7. `designs` are viewer designs the streamer offers (В-173): `code` is the same text as after `#design=` in a design
   link. The «Appearance» window lists them, and a press applies one like a pasted link.
