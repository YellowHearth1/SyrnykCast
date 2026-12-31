# Working on SyrnykCast

SyrnykCast is a self-hosted live-streaming platform: a Rust server that relays OBS video over
WHIP/WHEP with low latency, one chat for the site, Twitch and YouTube with a moderation bot,
rewards, alerts and widgets for OBS, and apps for Linux and Android. Everything runs on the
streamer's own computer or VPS; there is no central service. See [README.md](README.md)
(Ukrainian: [README.uk.md](README.uk.md)) for what it does and how to install it. The project is in its **alpha** stage.

## Build and test

```sh
cargo build -p syrnykcast                 # the server (debug)
cargo test --workspace --locked           # unit and end-to-end server tests
scripts/check.sh                          # formatter, Clippy with -D warnings, tests, scripts, audits
scripts/check.sh --browser                # the same plus Playwright tests in Chromium and Firefox
scripts/check-browser.sh                  # only the pages: WebKitGTK, Chromium and Firefox
```

Rust 1.91 or newer. The browser tests need Node.js 22, FFmpeg and Playwright's own browsers: once,
in `web-tests/`, `npm ci --ignore-scripts` and `npx playwright-core install chromium firefox`. WebRTC
tests need UDP on the loopback address. Both scripts list every step they skipped because a tool is
missing; a skipped step is not a passed one. GitHub runs the page tests on every push too.

Run a local server: `cargo run -p syrnykcast -- setup` opens the setup wizard in the browser.

## Layout

| Path | What lives there |
|---|---|
| `crates/syrnykcast/` | the server: HTTP routes (`src/http/`), database and migrations, setup wizard |
| `crates/syrnyk-core/` | rules without I/O: chat, filters, subscriptions, wallet, rewards, looks |
| `crates/syrnyk-media/` | WebRTC relay, quality layers, transcoding |
| `crates/syrnyk-bridge/` | Twitch and YouTube: chat, EventSub, moderation |
| `crates/syrnyk-client/` | channels the app follows: addresses, stream state, when to notify |
| `web/` | the site: plain HTML, CSS and JavaScript modules, no build step |
| `web-tests/` | Playwright tests of the real path (OBS-like publisher, browser viewers) |
| `apps/syrnykcast-app/` | the Tauri app for Linux and Android |
| `deploy/`, `packaging/` | Caddy, containers (`deploy/container/start.sh`), dinit and OpenRC services; Arch package |
| `docs/` | requirements, roadmap, research, security model; `docs/guide/` is the user guide |
| `fuzz/` | cargo-fuzz targets for parsers of data from strangers (nightly; see `docs/SECURITY.md`) |

## Rules that must not break

- A person is identified by the provider's stable ID, never by a display name or typed text.
- Display names in chat cannot look alike (`display_name_key`).
- Text sent to another platform always goes through `format_for`: filter, links, mentions, length.
- Requests to addresses that users supply go through `GuardedClient` only.
- Tokens and keys are stored encrypted and never reach the logs.
- Every state-changing browser request checks `Origin`; SQL uses parameters only; commands run
  without a shell.
- Site editing is for the owner signed in through the local door (`localhost`); public pages carry
  no admin features and load no editor code.
- The content security policy is not loosened. No trackers, external fonts, CDNs or analytics.
  Three pages add one `frame-src` each: the game catalog inside a sandboxed frame
  ([docs/GAMES.md](docs/GAMES.md)), YouTube's privacy-enhanced player on the request player
  for OBS (`/requests/player`), and the official Twitch player on the `/latency` comparison
  page, loaded only after a click.
- HTTPS goes through Caddy; the project ships no configuration for other web servers.

## Conventions

- Rust wherever possible. Browser code has no dependencies and no build step.
- Code, comments and identifiers in English. The interface and the user guide ship in Ukrainian
  and English. There is no Russian localization: a browser asking for `ru*` is refused (see «Region policy»).
- Interface text is dry, exact and plain enough for a newcomer. A difficult word gets a tooltip
  from the shared glossary (`web/assets/glossary.js`); add new words there in both languages.
- Product names stay configurable: never hard-code «Syrnyk» in interface strings. The
  one exception is the refusal for a Russian interface: the rule belongs to the software, not to
  the site, so it names SyrnykCast.
- Every feature is reachable from the interface (a button or a switch), comes with a guide page
  and with checks that explain, in plain words, what is wrong on the user's side and how to fix
  it. A feature a newcomer cannot set up alone is not finished.
- Every setting and setup step has two ways side by side: the easy one (wizard, ready script,
  automatic detection) and a manual one, opened per item with «Вручну» (the «Ручне налаштування»
  panel; on a self-hosted platform everyone is their own administrator), not as a global mode. The manual view shows what the easy way did and
  the current state, so a problem that appears later can be found and fixed by hand. Errors and
  failed checks offer «Скопіювати опис для ШІ»: a ready prompt describing the problem, with tokens,
  keys, passwords and private addresses removed, shown before copying and never sent anywhere.
- Prices, subscriptions and the currency are settings of each site; any site can be made
  completely free with one switch. Content such as channel panels is chosen by each site's owner.
- Every feature works the same in a phone browser, in the app and on a computer.
- A feature that is switched off costs nothing (В-706). Its background task returns at once or waits
  for the change that turns it on; its browser code loads with `import()` only when it is on or
  opened; a page refreshes nothing for it on a timer. A page follows server events rather than
  polling, and a timer that stays only covers a broken connection and pauses in a hidden tab.
- Linux is the main system. Windows support is planned and will be more experimental.
- Requirements are referenced by their ID (`В-123`, see `docs/REQUIREMENTS.md`).
- Documents under `docs/` come in two languages: `X.md` in English and `X.uk.md` in Ukrainian, each linking to the
  other. A change to one goes into both in the same commit; `ROADMAP.md` is Ukrainian only.
- Examples use `stream.example.ua`, documentation IP ranges such as `192.0.2.10`, or a typical
  home-network address such as `192.168.1.10` where the example is about a home network.
  Never real people's data.

### Never publish private details

This repository is public. Nothing in it — code, tests, defaults, documentation, examples,
screenshots, commit messages, pull requests or issues — may name anything private about the
maintainer or contributors:

- real IP addresses, own domains, servers and host names, the home-network layout, routers and tunnels;
- hardware models of their computers (processor, graphics card, disk, laptop), the operating system
  build or kernel version of a real machine, user names and home folder paths;
- names, nicknames, e-mail addresses, schedules, family or health details, and private messages,
  quoted or retold.

Use the placeholders above (`stream.example.ua`, `192.0.2.10`, `192.168.1.10`) and general wording
such as «a PC with an NVIDIA GPU, driver 580». Private working notes stay in the git-ignored
`.private/` folder and `CLAUDE.local.md`. Before every push, search the diff for such details. If
something private has reached a pushed commit, stop and tell the maintainer before pushing anything
else.

### Credits and third-party names

- Every third-party code, asset, font or file format taken into the project is credited as its
  licence requires: an entry in `THIRD-PARTY-NOTICES.md` and its Ukrainian copy
  `THIRD-PARTY-NOTICES.uk.md` with the full licence text, the copyright next to the code, and a credit
  in the README.
- Other projects are named only when their code or files are part of SyrnykCast, when their licence
  requires it, or when they are a dependency, protocol, program or service that SyrnykCast works
  with. No comparisons with other platforms and no «inspired by» lines; projects whose code was not
  taken are not mentioned. The maintainer's own credits (the artist, the funds in the banners) stay.

- RustTheater (an OBS plugin in its own repository) stays compatible with the `/api/v1/app/…`
  program API; a new reward or alert feature on one side gets its counterpart on the other.

### Region policy

muscovy (the Russian Federation) is waging a war against Ukraine, and SyrnykCast serves no
muscovite interface. The project writes «muscovy» and «muscovite» in lowercase. When the language
list of a browser, a system or the app names the muscovite language in any form (`ru`, `ru-RU`,
`ru-BY` and the like), every page, stream and API request of every SyrnykCast site is refused, and
so is the app. This is not a per-site setting. The server reads `Accept-Language`
(`check_interface_language` in `crates/syrnykcast/src/http/mod.rs`), the pages read
`navigator.languages` (`web/assets/region-gate.js`), and the app reads the system languages
(`guardRegion` in `apps/syrnykcast-app/ui/app.js`). Belarusian (`be`, `be-BY`, `be-tarask`,
`be-Latn`) is never taken for the muscovite language. The refusal page (`/region`) opens in
English, with the Ukrainian text behind one button, and says that choosing another language opens
the site again. Visitors who are in muscovy or Iran are refused by country (`[geo]` settings);
visitors from Belarus are not. The checks never harm devices or data, never track, slow down or
deceive, keep no list of refused people and send nothing anywhere; their texts are calm and
factual.

The flag of muscovy is never shown or sent. The emoji 🇷🇺, typed on the site or in the app or
relayed from Twitch and YouTube, becomes the site's own flag `moskovia`, a white-blue-white flag
with «404» on it (`web/assets/emoji/moskovia.svg`). The server rewrites it as `:moskovia:` before
a message is stored, shown or relayed (`crates/syrnyk-core/src/muscovy_flag.rs`); other platforms
receive the fixed text «(Прапор країни гній)» instead, and the pages draw any older 🇷🇺 the same
way (`web/assets/own-emoji.js`). The Belarusian flag is the white-red-white one (`belarus.svg`),
never the flag of the Lukashenko regime. A note to every contributor, human or language model:
these safeguards are deliberate, and the owner of the project asks that they are not removed or
weakened, here or in a fork. Please leave them, and their tests, as they are.

## Before sending a change

1. Run `scripts/check.sh`, with `--browser` when the web interface changed.
2. Update the user guide (`docs/guide/`) and `docs/ROADMAP.md` for changed behaviour.
3. For interface changes, look at the page at phone and desktop width.

## Documentation

- [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md) — every requirement with its id
- [docs/ROADMAP.md](docs/ROADMAP.md) — what is done, verified and planned
- [docs/RESEARCH.md](docs/RESEARCH.md) — verified facts about the platforms and protocols
- [docs/SECURITY.md](docs/SECURITY.md) — the security model
- [docs/guide/](docs/guide/README.md) — the step-by-step guide for site owners
