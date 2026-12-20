# Desktop programs in Rust + iced

[Українською](APPS-ICED.uk.md)

A plan for two programs (В-371, В-372, В-378, В-379, В-386, В-387). The order follows
В-377: the site first, then these programs, Android last. The Tauri app (`apps/syrnykcast-app`) stays the base only for
Android.

## What exists already and what we take from it

- **The RustTheater window** (`crates/rusttheater-settings` in the RustTheater repository): iced 0.14 with tiny-skia (no
  graphics card), design tokens, tiles, a colour picker, Nerd Fonts icons, texts in both languages, screenshots on Xvfb
  for checking. From there: the style and the techniques.
- **Connecting a program by the site's address** (`app_pairing.rs`): the owner opens the requests window and types in a
  code, and the program gets a token itself. The streamer's program connects the same way.
- **`crates/syrnyk-client`**: addresses, the channel list, the shared feed (NIP-53), the Twitch and YouTube stream state,
  for the viewer's program.
- **Font:** the site's main font, by the owner's decision, is Ubuntu Sans, with Ukrainian and Latin letters and ₴;
  icons are Nerd Fonts (В-383).

## The shared base: `crates/syrnyk-ui`

The theme (colour and size tokens, dark and light, a contrast check by a test), the Ubuntu Sans fonts and Nerd Fonts
icons built into the program, texts in Ukrainian and English (`ru*` → Ukrainian), shared widgets: a channel card, a chat
line with the name in colour and platform badges, buttons with icons. Both programs draw on the processor (tiny-skia),
like the RustTheater window: fewer dependencies, a smaller size, works without a graphics card.

## The viewer's program: `apps/syrnyk-viewer`

A browser-like program, but only for streams:

- an address bar: paste the address of any SyrnykCast site or a Twitch or YouTube channel;
- tabs and «Back» / «Forward» history, bookmarks («Following»), the shared feed of SyrnykCast channels;
- a channel page: the video, the chat, «About the channel», the rules;
- little space: one program without a built-in browser engine.

**Video without a browser.** The site serves the stream over WebRTC (WHEP: one HTTP answer with SDP, then UDP). Options:

1. **str0m** (WebRTC in pure Rust, already in the Cargo cache) + an H.264 decoder (`openh264`) and Opus + sound through
   `cpal`, frames through `image::Handle::from_rgba` in iced. Entirely our own, a small size. The chosen way.
2. GStreamer `webrtcbin` (in the system, gst-plugins-bad) with our own WHEP signalling, or `whepsrc` from gst-plugins-rs
   (not installed on this computer). Less code, but a dependency on system modules and their versions.

Twitch and YouTube in the viewer's program are a separate stage (В-354…В-357): their video is not WebRTC but HLS, and the
platforms' terms have to be checked before doing anything.

**First steps (stage 1 of the viewer's program):**

1. `crates/syrnyk-ui` with the theme, fonts, texts and a window screenshot on Xvfb.
2. `apps/syrnyk-viewer`: an address bar, a channel list from the shared feed, a channel page with the chat through
   `/api/v1/ws` (reading; writing after sign-in).
3. Video: a WHEP client on str0m and decoding; a check on a test server with an FFmpeg stream, as in `web-tests/e2e.mjs`.
4. Viewer sign-in from the program: through the system browser with a return to the program (no password in the
   program).

## The streamer's program: `apps/syrnyk-studio`

- **Connecting to your own site**, as RustTheater does: the address, a code in the owner panel, the token by itself. It
  needs a new `studio` program token scope (there is only `rewards` now): reading the chat of all platforms, moderating
  (delete, timeout, ban, the «Removed by the filter» queue), managing the stream (title, game, OBS keys), the site
  settings. The server checks the scope on every route; the owner sees and revokes the token in the panel.
- **The main screen:** the shared chat from all the stream's platforms with a platform mark and the person card (as in
  the site's studio), the state of the stream and the platforms, the filter queue, rewards.
- **Sections:** the same as in the owner panel (in a left menu), step by step: the stream, chat and moderation, bots and
  platforms (buttons that run the same steps as `scripts/bot`), alerts, the site.

## Checking

Each step: `cargo clippy`, logic tests without a window, window screenshots on Xvfb in both languages and in a narrow
window, and for video, a real stream on a test server. «Works» is said only of what was checked (CLAUDE.md).
