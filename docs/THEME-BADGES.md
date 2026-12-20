# The «Syrnyk with blueberries» and «Sour cream» themes (В-780)

[Українською](THEME-BADGES.uk.md)

SyrnykCast's default look comes from the drawings of [BuffyHunter21](https://buffyhunter21.neocities.org/) (CC BY 4.0):
the role badges and the syrnyk logo in `art/`. The drawings are flat, with a thick black outline (about 5 % of a badge's
width), without gradients or highlights: the yellow badge field, a caramel crust, cream-coloured sour cream, a blue
blueberry, a red berry.

## Colours from the drawings (measured on the originals)

| Colour | Value | Where in the drawings |
|---|---|---|
| Yellow field | `#ffc339` | background of every badge |
| Caramel | `#c76b2b` | heart, sword, bot |
| Crust | `#e07318`, `#ab4f0f` | coin and the side of the syrnyk |
| Sour cream | `#ffd0ab` | top of the logo |
| Blueberry | `#1a50b2` | the berry on the logo |
| Berry | `#c91203` | red berries |
| Ink | `#000000` | outline |

## The themes as CSS variables

| Variable | «Syrnyk with blueberries» (dark, default) | «Sour cream» (light pair) |
|---|---|---|
| `--bg` | `#19110a` — ink, warm towards the crust | `#fff3e2` — sour cream |
| `--panel` | `#22170d` | `#fffaf3` |
| `--raised` | `#352414` | `#fbe5c6` |
| `--line` | `#5a3d22` | `#e3c39b` |
| `--text` | `#fff0dc` — sour cream | `#1b1209` — ink |
| `--muted` | `#c8a67d` | `#6b4a2a` |
| `--accent` | `#ffc339` — the yellow badge field | `#1a50b2` — blueberry |
| `--danger` | `#ff8f7a` | `#b3261e` |
| `--ok` | `#7cd89c` | `#1e6b3a` |
| `--live` | `#c91203` — berry | `#c91203` |

The test `every_built_in_theme_is_readable` (`crates/syrnyk-core/src/look.rs`) checks WCAG 2.2 AA contrast; the lowest
values: dark — `muted` on `raised` 6.5:1 and above, text on the background 16.7:1, white on `--live` 5.9:1; light —
`muted` on `raised` 6.5:1, `--accent` on the background 6.8:1. The test
`the_default_pair_keeps_the_colours_of_the_badges` keeps the yellow, the blueberry and the berry exactly as in the
drawings.

## Role badges

Badges are square plates with a drawing inside, so in a chat line they are slightly taller than capital letters
(`plate: 1.4` in `OPTICAL_SIZE`, `web/assets/badges.js`) and are centred on the middle of the capitals, like the other
badges (В-695). Copies of 32 and 64 px are in `web/assets/badges/`; the browser takes the second on double-density screens.
