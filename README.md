<p align="center">
  <a href="https://standforukraine.com/"><img src="docs/img/stand-with-ukraine.webp" alt="Stand with Ukraine" width="520"></a><br>
  <sub>Drawing by <a href="https://buffyhunter21.neocities.org/">BuffyHunter21</a>, <a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>, scaled down</sub>
</p>

<p align="center">
  <b>Ukraine is defending itself against muscovy's full-scale invasion.</b><br>
  Support the Armed Forces of Ukraine and humanitarian aid through vetted funds and charities:<br>
  <a href="https://www.sternenkofund.org/en"><b>Sternenko Community Fund</b></a> ·
  <a href="https://prytulafoundation.org/en/"><b>Serhiy Prytula Charity Foundation</b></a> ·
  <a href="https://standforukraine.com/"><b>standforukraine.com</b></a>
</p>

---

<div align="center">

<img src="docs/img/syrnyk-logo.png" alt="SyrnykCast" width="200">

# SyrnykCast

**English** · [Українська](README.uk.md)

**Self-hosted low-latency live streaming with one chat for your site, Twitch and YouTube**

<img alt="Rust 1.91+" src="https://img.shields.io/badge/Rust-1.91%2B-B7410E?style=for-the-badge&logo=rust&logoColor=white">
<img alt="WebRTC" src="https://img.shields.io/badge/WebRTC-WHIP%20%C2%B7%20WHEP-3645FF?style=for-the-badge">
<img alt="Artix | Arch Linux" src="https://img.shields.io/badge/Artix%20%7C%20Arch-Linux-10A0CC?style=for-the-badge&logo=artixlinux&logoColor=white">

<img alt="init: dinit, OpenRC, runit, s6, systemd" src="https://img.shields.io/badge/init-dinit%20%C2%B7%20OpenRC%20%C2%B7%20runit%20%C2%B7%20s6%20%C2%B7%20systemd-4E9A06?style=for-the-badge">
<img alt="systemd: optional" src="https://img.shields.io/badge/systemd-optional-CC0000?style=for-the-badge">

<a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-1E5AA8?style=for-the-badge"></a>
<a href="README.uk.md"><img alt="UI: English, Українська" src="https://img.shields.io/badge/UI-English%20%C2%B7%20%D0%A3%D0%BA%D1%80%D0%B0%D1%97%D0%BD%D1%81%D1%8C%D0%BA%D0%B0-0057B7?style=for-the-badge"></a>
<img alt="Written by Claude (AI)" src="https://img.shields.io/badge/written%20by-Claude%20(AI)-D97757?style=for-the-badge&logo=claude&logoColor=white">
<img alt="Vibecoded from scratch" src="https://img.shields.io/badge/vibecoded-from%20scratch-8A2BE2?style=for-the-badge">
<img alt="Stage: alpha" src="https://img.shields.io/badge/stage-alpha-E0A400?style=for-the-badge">

</div>

> [!CAUTION]
> **SyrnykCast is still in development and is not ready for use.** Not all of its features are
> implemented yet, so proper testing has not started and many real-world situations are not
> covered. Please do not run it for a real audience or rely on it for anything important. Sites
> that run it today are not official and may lose data, break or be insecure.

> [!WARNING]
> **This software was written entirely by artificial intelligence.**
> All of its code and documentation were written by [Claude](https://claude.com/product/claude-code),
> a large language model made by [Anthropic](https://www.anthropic.com), at the request of the
> repository owner. Models used: **Claude Opus 5.5 (claude-opus-5-5)**, **Claude Opus 5.6 (claude-opus-5-6)**.
> Nobody has independently reviewed the code or audited it for security. Use it at your own risk
> and expect mistakes.

> [!NOTE]
> **Who made what.** The code is Claude's work: the owner did not write it and does not claim to
> have. The idea, the decisions about how everything should look and behave, and the testing
> belong to the owner, [YellowHearth1](https://github.com/YellowHearth1). The logo and the role badges
> are drawn by [BuffyHunter21](https://buffyhunter21.neocities.org/).

> [!CAUTION]
> **This is an experimental project in its alpha stage.** It is run by a person who is not a
> programmer and cannot check the code by reading it — only by trying the program out. Things may
> break, change or disappear between versions (the current one is 0.0.1, the first public build is
> an alpha test). The project stays in alpha until its owner has learned the languages of the code
> or a community of developers has reviewed and improved it. There is no warranty of any kind;
> see [LICENSE](LICENSE).

## What it is

SyrnykCast is a live streaming server for Linux that runs on a VPS or simply on your own computer. OBS sends video over WHIP and viewers watch over WebRTC. The server does not transcode, so latency stays low and legacy NVIDIA drivers do not get in its way.

The built-in bot joins SyrnykCast, Twitch and YouTube chats, censors forbidden words separately for each platform and lets you moderate everyone from one place.

A fresh site starts in the «Syrnyk with blueberries» theme (its light pair is «Sour cream»), with nothing of anyone's brand: you pick a theme, a name and a picture, and build your own look from there. What you get:

- **Watching:** WebRTC video in the browser, quality layers from OBS simulcast and an **audio only** mode that stops video traffic entirely; theatre mode, chat on any side, a viewer's own design. Where a network blocks WebRTC, the stream plays through the site itself, a few seconds behind.
- **OBS as it is:** WHIP is the main way in, and an older RTMP setup works too once the owner opens the RTMP door in the panel; the studio warns when viewers get no sound, too few frames or B-frames ([guide](docs/guide/obs.md)).
- **One chat for three platforms:** the bot relays messages between your site, Twitch and YouTube, deletes, times out and bans on the platform the person wrote from, and keeps a filter queue. Its account is always a separate one, never your channel.
- **Twitch and YouTube without a plugin:** OBS sends one broadcast to your site and the server forwards it to Twitch and YouTube over RTMPS, and to Kick or any other service that takes RTMP, so «Stop Streaming» in OBS ends it everywhere. Stream keys stay encrypted on the server and never reach FFmpeg or the logs ([guide](docs/guide/restream.md)).
- **Alerts and widgets for OBS:** follows, subscriptions, raids, Super Chats and redemptions with dozens of effects, your own fonts and sounds (free CC0 jingles included), a chat overlay and an emote wall. All of it can be one browser source, arranged on a scene in the panel.
- **Points, rewards and achievements,** an OBS plugin, RustTheater (a separate project, not published yet), that plays rewards on stream, paired with the site by a code the owner types.
- **Polls, bets and tomatoes:** polls and channel-point bets above the chat or over the video, folded away with «Later»; during a stream a viewer can throw a tomato at the spot of the picture they aim at, for the channel currency, and everyone on the site sees it land.
- **Donations with [Donatello](https://donatello.to),** a Ukrainian service: donations show up in chat, a "they supported the channel" board can hide a donor, and a channel wallet lets viewers pay for subscription tiers with a personal code in the donation message. Top-ups of your own **monobank jar** show up the same way, with the jar's progress under the stream, and Ko-fi and Buy Me a Coffee donations reach the chat too. Transfers to a **ПриватБанк sole-trader account** marked as donations count the same way, and a **ПриватБанк envelope** gets a card with its link and QR code. Subscribers can get a one-time invite to the streamer's **Fluxer community** and its subscriber role while they pay.
- **Viewer requests:** a YouTube video or song, or just the part of it a viewer picks, plays on stream through a player page in OBS, paid with subscription minutes or the channel currency; a **film night** where viewers order films from [Wikidata](https://www.wikidata.org) and full-length anime from [Kitsu](https://kitsu.app), open databases that need no keys.
- **Stickers:** big pictures and GIFs from the channel's own set, sent to chat for a little of the channel currency or free with a subscription tier. Emoji and stickers are compressed losslessly first, so drawings stay sharp.
- **Stream notifications:** followers press a bell and their browser tells them when a stream starts, even with the site closed. The notice is encrypted for their browser (Web Push, RFC 8291), so the browser maker's push service cannot read it. Apps can get the same notices through [UnifiedPush](https://unifiedpush.org), without Google services.
- **Sign-in for viewers** through Twitch, Google, GitHub, GitLab, Codeberg, Forgejo, Gitea, Fluxer, Steam, Bluesky, the Fediverse and PeerTube. Scripts in `scripts/login` and `scripts/bot` walk you through creating every app key and linking the bots; the Twitch bot can also be linked with a code on twitch.tv/activate.
- **Ukrainian first:** Ukrainian and English interface, Ukrainian typography rules for alerts, a word filter that tells muscovite apart from Ukrainian and Belarusian, and no muscovite localisation. Under the stream a «Support Ukraine's defence» card starts with banners for the Sternenko Community's fundraisers (Rusoriz FPV drones, Shahedoriz interceptors) and Stand for Ukraine; the streamer removes or moves them in one click and adds Come Back Alive, UNITED24, the Serhiy Prytula Foundation or any other fund. On sites whose main language is Ukrainian the bot reminds the chat of the national minute of silence at 9:00 Kyiv time.
- **Your own site under the stream:** a card with its preview and the sections read from its sitemap.

## Screenshots

The same viewer page in eight of the 36 built-in themes, each picture 1280×800. The chat badges are drawn by
[BuffyHunter21](https://buffyhunter21.neocities.org/) (CC BY 4.0), the Catppuccin colours come from
[Catppuccin](https://github.com/catppuccin/palette) (MIT). The channel, the names and the messages are invented examples.
The pictures are made by `web-tests/readme-shots.mjs`.

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/themes/en/chornytsia.png" alt="The viewer page in the «Syrnyk with blueberries» theme: the player, the channel line and the chat on the right" width="100%"><br><b>Syrnyk with blueberries</b>: the default theme, in the colours of the logo and the badges</td>
    <td width="50%"><img src="docs/screenshots/themes/en/smetana.png" alt="The viewer page in the «Sour cream» theme: the player, the channel line and the chat on the right" width="100%"><br><b>Sour cream</b>: its light pair</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/themes/en/catppuccin-latte.png" alt="The viewer page in the «Catppuccin Latte» theme: the player, the channel line and the chat on the right" width="100%"><br><b>Catppuccin Latte</b>: light</td>
    <td width="50%"><img src="docs/screenshots/themes/en/catppuccin-frappe.png" alt="The viewer page in the «Catppuccin Frappé» theme: the player, the channel line and the chat on the right" width="100%"><br><b>Catppuccin Frappé</b>: dark, soft</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/themes/en/catppuccin-macchiato.png" alt="The viewer page in the «Catppuccin Macchiato» theme: the player, the channel line and the chat on the right" width="100%"><br><b>Catppuccin Macchiato</b>: dark</td>
    <td width="50%"><img src="docs/screenshots/themes/en/catppuccin-mocha.png" alt="The viewer page in the «Catppuccin Mocha» theme: the player, the channel line and the chat on the right" width="100%"><br><b>Catppuccin Mocha</b>: the darkest</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/themes/en/retro.png" alt="The viewer page in the «SyrnykCast98» theme: the player, the channel line and the chat on the right" width="100%"><br><b>SyrnykCast98</b>: raised grey edges and a navy title bar, in the manner of 1998</td>
    <td width="50%"><img src="docs/screenshots/themes/en/suchasna.png" alt="The viewer page in the «Modern» theme: the player, the channel line and the chat on the right" width="100%"><br><b>Modern</b>: dark, rounded panels without lines between them</td>
  </tr>
</table>

## Project status

Version 0.0.1 is ready for testing, not for public use.

| Part | State |
|---|---|
| WHIP, WHEP, video in the browser | Tested with FFmpeg, NVENC on an older NVIDIA card and Chromium. About 0.1 s of latency on a local network |
| Unified chat, bans, word filter, roles | Covered by automated tests |
| Twitch | Tested against an imitation of the API, not on a real account yet |
| YouTube | Logic partly tested, not on a real account yet |
| Themes and appearance | 36 themes with checked contrast («Syrnyk with blueberries» by default and its light pair «Sour cream», in the style of BuffyHunter21's drawings; «Embroidery», «Blue and yellow», «Newspaper», «Terminal» among them), Ubuntu Sans and other fonts, an Appearance window for viewers with chat positions and shareable designs, a theme editor for the streamer |
| Donatello, subscriptions, channel wallet | Covered by automated tests against an imitation of the Donatello API; not tried on a real account yet |
| monobank jar | Covered by automated tests against an imitation of the monobank API, and with files of donations made for the tests; not tried with a real token or a real bank yet |
| ПриватБанк sole-trader account, envelope | Covered by automated tests against an imitation of the bank's API; not tried on a real account yet |
| Fluxer community for subscribers | Covered by automated tests against an imitation of the Fluxer API; not tried on a real community yet |
| Phone width | The viewer page, the owner's panel and the studio are checked in WebKitGTK at a narrow width, in both languages |
| Linking the Twitch bot with a code | Covered by automated tests; waits for the shared public Twitch application to be registered |
| RTMP from OBS | Tested with FFmpeg sending H.264 and AAC: viewers get the picture and Opus sound; in WebKitGTK the backup way through the site plays it |
| Audio only | Tested with an FFmpeg stream in Chromium: no video bytes reach the viewer, sound keeps playing |
| Firefox | The viewer page, video, chat positions and designs are tested automatically in Firefox 159 |
| Setup wizard | Local mode tested. Applying Caddy and firewall changes tested only against a simulated system |
| Points and rewards | Covered by automated tests and checked in a browser |
| Current game | The page comes from the game catalogue's own site; SyrnykCast keeps only a short summary. See [docs/GAMES.md](docs/GAMES.md) |
| YouTube music and video requests, movie night, Web Push | Not built yet |
| Desktop apps on iced | Planned: [docs/APPS-ICED.md](docs/APPS-ICED.md) |
| Android app in Kotlin and Material 3 | Started: the client rules are tested; the app itself is written but not built yet. See [docs/APPS-ANDROID.md](docs/APPS-ANDROID.md) |

Full plan (in Ukrainian): [docs/ROADMAP.md](docs/ROADMAP.md).

## Quick start

You need Rust 1.91 or newer, CMake and Clang. FFmpeg is needed for quality advice and emoji compression.

```bash
cargo build --release -p syrnykcast
```

```bash
target/release/syrnykcast setup
```

The command opens a setup wizard in your browser.

Arch packaging and Docker or Podman containers are described in [docs/CONTAINERS.md](docs/CONTAINERS.md). The step-by-step owner guide starts at [docs/guide](docs/guide/README.md).

## Translating

The interface ships in Ukrainian and English, and every language is one file. To add yours, follow [docs/TRANSLATING.md](docs/TRANSLATING.md): which files to translate, how to check them and how to send a pull request. A muscovite translation will never be part of an official release.

## Security

The server runs without root, and Landlock prevents it from reading your home folder. Stored keys are encrypted. GPU tests and image processing run in a separate process with no TCP network access. One address may keep only a limited number of connections open (a whole IPv6 /64 counts as one), so a single visitor cannot use up the server; your own computer and home network are not limited. See [docs/SECURITY.md](docs/SECURITY.md).

The encryption of the Lystuvalka messaging protocol is built from known open protocols and libraries. Where each
piece comes from, its version, licence, standard and audits are listed in
[docs/LYSTUVALKA-SOURCES.md](docs/LYSTUVALKA-SOURCES.md).

## Contributing

Bugs and ideas go to Issues. How to send a change and what to check first: [CONTRIBUTING.md](CONTRIBUTING.md).
Report a vulnerability privately, as [SECURITY.md](SECURITY.md) describes.

## Built on

Video travels from OBS to the viewers through [str0m](https://github.com/algesten/str0m), a WebRTC library in Rust
(MIT or Apache-2.0). The other Rust dependencies are listed in the `Cargo.toml` of each crate.

## Drawings and third-party files

The syrnyk logo and the role badges in the chat are drawn by **[BuffyHunter21](https://buffyhunter21.neocities.org/)**,
licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/); the originals and the notice are in `art/`.
The Stand with Ukraine banner is hers too, under the same licence, scaled down.
The Apache-2.0 licence of the code does not cover the drawings.

The alert jingles are by [Kenney](https://kenney.nl) (CC0), and the brand logos come from
[Simple Icons](https://simpleicons.org) (CC0). Fonts, icons and other third-party files shipped with the code, and their
licences, are listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

