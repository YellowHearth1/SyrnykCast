# Own sticker and emoji packs, the GIF library

[Українською](PACKS.uk.md)

A plan made at a request of 20.11.2026 (requirements В-450…В-458). **State as of 20.11.2026:** done are the channel
sticker set, sharp compression (В-455), the nudity filter (В-454) and subscribers' own packs with sharing (В-450…В-452,
В-457, В-458; `packs.rs`, migrations 0018–0019, `packs-dialog.js`, the guide [guide/stickers.md](guide/stickers.md)).
Saving a sticker from the chat for yourself is done too (В-453, migration 0020 `saved_stickers`, up to 200 per person).
Not done: viewers' reports about a picture.

## Requirements

- Subscribers upload **their own packs** of stickers and emoji for themselves (В-450).
- A pack **goes through the owner's moderation or appears at once**, a choice in the settings; for now at once by default
  (В-451).
- A pack can be **shared** with other people (В-452).
- **Any GIF or sticker from the chat** can be added to one's library and sent again (В-453).
- A **filter** that keeps images of genitals out of emoji, stickers and GIFs (В-454), because under Ukrainian law
  pornography on a site is a risk for its owner.

## How it will work

### Data

- `packs`: `id`, `person_id` (the author), `name`, `kind` (`stickers` or `emoji`), `shared`, `state` (`ready`, `review`,
  `refused`), time.
- `pack_items`: `pack_id`, `name`, `hash` (the picture in the site's storage), `animated`, `bytes`, `state` (as for the
  pack: a single picture can also wait for review).
- `library`: `person_id`, `pack_id`: other people's packs a person added for themselves.
- `saved_pictures`: `person_id`, `name`, `hash`, `animated`: stickers and GIFs saved from the chat.

### Who and how much

- People with an active subscription of a tier marked «Наліпки й GIF» (Stickers and GIFs) can upload; the streamer can
  allow everyone.
- The self-hoster sets the limits in the panel (`PackLimits`): by default 50 stickers and 150 emoji, 25 MB, 20 other people's packs in the menu, 200 in «Favourites». The number of packs is not limited
  separately: there is only a safeguard, no more packs than stickers and emoji together, so that nobody makes thousands of
  empty ones. The card in the panel shows the free disk space and warns if the limits would exceed it.
- Sending your own stickers costs the same as the channel's stickers (the same price, the same subscription perks).

### Moderation

- A setting «New subscriber packs: at once / after review». «At once» by default.
- A picture the filter finds suspicious the site **never shows at once**: it waits for the owner's decision whatever the
  setting.
- A «Packs under review» queue in the panel: allow, reject, block the author from uploading.
- Viewers can report a picture in the chat; a report hides it until a moderator decides, if there are several reports.

### Emoji from own packs in text

The page shows the channel's emoji by the channel's list. For own emoji, the server finds `:name:` in the author's packs
while sending and adds a `{name, hash}` list to the message; the page looks in this list first, then in the channel's
list. So other people's browsers show own emoji without downloading other people's packs.

### Library

- Next to a sticker in the chat, an «Add to favourites» button: the picture is already in the site's storage, so only a
  link is kept.
- In the sticker menu, the «Favourites» and «Channel stickers» sections and own and added packs (the «Favourites»,
  «Emoji», «Stickers», «Media» tabs: stage 5f).
- Sharing a pack: a `/packs/<id>` link; whoever opens it sees the pack and an «Add to mine» button.

### Nudity filter (В-454)

It needs a recognition model that runs on the server without outside services. Options, checked on 20.11.2026:

| Model | What it can do | Size | Licence |
|---|---|---|---|
| [NudeNet](https://github.com/notAI-tech/NudeNet) 320n | finds exactly exposed genitals, breasts, buttocks, anus (YOLOv8n) | 12 MB ONNX | AGPL-3.0 (the repository), the PyPI package is marked MIT |
| [GantMan nsfw_model](https://github.com/GantMan/nsfw_model) | the classes «porn», «hentai», «drawings», «neutral», «sexy» | 100+ MB Keras, no ONNX | not stated explicitly |

NudeNet matches the requirements most closely, but its AGPL-3.0 licence does not match SyrnykCast's Apache-2.0. **The
owner's decision: NudeNet as a separate file.** Done (`nudity.rs`): the server downloads the model from the official
release with a button in the panel, checks its SHA-256 and only then uses it; the guide is
[guide/stickers.md](guide/stickers.md). The model runs with the `tract` library in Rust (no Python and no outside
services); several frames of a GIF are checked. No filter is free of mistakes, so anything suspicious goes to a person for
review, not simply rejected.
