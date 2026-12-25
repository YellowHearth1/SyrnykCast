# SyrnykCast site design

[Українською](DESIGN.uk.md)

This file is the shared language of all pages. A new page takes these values rather than inventing its own.

## Where it comes from

The site belongs to a Ukrainian streamer. The layout is familiar to viewers of live streams: video, chat on the right,
the channel row under the video. The name gives the site its own face: a **syrnyk** — a ruddy crust, a creamy middle,
golden edges. Hence the warm crust-coloured background, cream text and a yellow accent. The owner likes yellow with
black, so these are the same colours, only its own.

The default look comes from the drawings of the artist BuffyHunter21 (role badges and the logo, CC BY 4.0): flat fills,
a thick black outline, the yellow badge field, caramel, sour cream, blueberry and a red berry. How the colours were
measured on the drawings and what contrast they give is in [THEME-BADGES.md](THEME-BADGES.md).

## Colours of the default theme «Syrnyk with blueberries» (В-780)

| Role | Colour | Where |
|---|---|---|
| Background | `#19110a` | page, channel row |
| Panels | `#22170d` | chat, header, cards |
| Buttons | `#352414` | ordinary buttons, message field |
| Text | `#fff0dc` | main text |
| Secondary | `#c8a67d` | captions, counters |
| Accent | `#ffc339` | main buttons, links, the game plate (the yellow badge field) |
| Live | `#c91203` | only the live mark (the red berry of the logo) |

The light pair is «Sour cream»: a cream background, ink-coloured text, a blueberry accent `#1a50b2`. «Like the device»
takes it when the device asks for a light theme. All 36 themes pass a WCAG 2.2 contrast check in the automated tests
(`crates/syrnyk-core/src/look.rs`).

## Font

[Fixel](https://github.com/MacPaw/Fixel) by MacPaw, 400, 600 and 700, built into the site. The main size is 14 px, the
channel name 20 px on a wide screen, card headings 15 px. Digits without `tabular-nums`: in Fixel that feature gives
slanted digits.

## Shape

- Rounding depends on the level: buttons and fields `--radius` (6 px), cards and dialogs `--radius-lg`, marks 4 px,
  counters fully round.
- Icons are [Material Design Icons](https://pictogrammers.com/library/mdi/), the same as in Nerd Fonts, in one file
  `/assets/icons.svg`. No emoji in place of icons.
- Only what lies on top of the page has a shadow: the emoji menu, dialogs, the «New messages» button.

## Motion

One deliberate motion: the dot in the «live» mark slowly glows, like an ember. Everything else reacts only to a
person's action: the player controls appear when the mouse hovers or the video is touched. `prefers-reduced-motion` and
the «Less motion» switch turn everything off.

## Viewer page

```
┌ header: mark and name ───────────────── look · account ┐
│ ┌ video ─────────────────────────────┐ ┌ Stream chat ────┐ │
│ │ LIVE  👤 12                        │ │ messages        │ │
│ │                controls at bottom  │ │                 │ │
│ └────────────────────────────────────┘ │                 │ │
│ ▌Now playing: game        About the game│                 │ │
│ (avatar) Channel name      viewers  time│ [field     ☺]  │ │
│          Stream title           Share   │ ⚙         Send │ │
│ «About the channel» cards               └─────────────────┘ │
```

Offline: instead of a black rectangle, a card with the avatar, the name, the state and the time of the next stream on
the channel banner.
