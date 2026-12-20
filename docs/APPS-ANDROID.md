# The SyrnykCast Android app in Kotlin

[Українською](APPS-ANDROID.uk.md)

The `apps/syrnykcast-android` folder. A new Android app in Kotlin with Jetpack Compose and stock Material 3
(В-775…В-779). It will replace the Tauri build for Android once it can do the same; until then both install side by side:
the new one has the identifier `ua.syrnykcast.app.kotlin`. Why: [RESEARCH.md](RESEARCH.md), the
«Android app: Kotlin and Material 3» section.

## What it can do now

- A list of followed channels: a SyrnykCast site address, `twitch.tv/name`, `youtube.com/@name` or
  `youtube.com/channel/UC…`. The same address rules as in the Tauri app: only `https://` (plain `http://` only for
  `localhost`), no name or password in the address, Twitch and YouTube channels in one form.
- Sites from the list of blocked sites that comes with the program are not added (В-736). The list is the same file as
  for the server: `crates/syrnyk-core/data/blocked-sites.toml`.
- Once a minute, while the app is on screen, it asks each SyrnykCast site for `/api/v1/status` and shows «LIVE», the
  stream title, the game and the viewer count. It contacts nothing else. Redirects are off, answers up to 64 KiB. If a site
  did not answer, the row says «No connection», with the last thing it said next to it.
- A channel opens with a tap in the phone's browser. A «Remove» button with «Undo» at the bottom of the screen, without an
  «Are you sure?» dialog.
- Colours from the wallpaper (Material You) on Android 12 and newer, the stock Material 3 scheme on older ones; light and
  dark themes by the system setting. The owner chooses their own main colour for old phones.
- The list is saved through `AtomicFile`: an interrupted save does not spoil the old file. A damaged list, or one written
  by a newer version, is not overwritten, and the screen shows an explanation instead of the list.
- Ukrainian and English; English for other languages, as on the site.
- A refusal for a muscovite interface (AGENTS.md, «Region policy»): if the system languages include muscovite in any form,
  the app shows only an explanation in English with Ukrainian text behind a button, and reads nothing and contacts
  nothing. Belarusian passes.

Not yet there (they are in the Tauri app): stream start notifications and UnifiedPush, an overview of all streamers,
channel pictures, an own player, a separate chat and studio, choosing the User-Agent, the streamer's theme. The order is
stage 11 in [ROADMAP.md](ROADMAP.md) (in Ukrainian).

## How it is built

- `core`: the client rules in pure Kotlin without Android: addresses (`Address.kt`), the channel list (`Channels.kt`, the
  same JSON format as the Tauri app's `channels.json`), the site's answers (`Status.kt`), requests (`SiteClient.kt`, a
  plain `HttpURLConnection`), blocked sites (`BlockedSites.kt`), the refusal for a muscovite interface (`Region.kt`), the
  streamer's theme from `/api/v1/look` (`Look.kt`: colours only `#rrggbb`, sizes within the server's bounds, a WCAG
  contrast check with the same pairs as `look.rs`; an unreadable theme leaves the app its own). The tests repeat the tests
  of `crates/syrnyk-client`, so that both apps accept and reject the same things.
- `app`: three Compose screens: the channel list, the channel screen and the settings. Only ready Material 3 components
  (`Scaffold`, `TopAppBar`, `ListItem`, `Switch`, `Button`, `FloatingActionButton`, `AlertDialog`, `SnackbarHost`)
  without custom animations (В-777). Between screens there is plain state and the system «Back» gesture, without a
  navigation library: the depth is at most two screens. The state, the add dialog included, is held by
  `ChannelsViewModel`, so rotating the phone does not interrupt adding. The screens take ready state and actions, so they
  show in Preview without sites.
- The channel screen is drawn in the streamer's colours and text size from `/api/v1/look` (`ChannelTheme`): the colours
  only fill the roles of Material 3's `ColorScheme`, and only pairs the server checks meet (the background is `panel`,
  only text on `raised`). The status bar icons follow the channel's background. The «Не застосовувати зовнішнє
  оформлення» (Don't apply outside styling) switch in the settings keeps the app's colours and size (В-162, В-163). The
  stream and the chat open in the browser for now. The streamer's text size multiplies the system's linearly, so on
  Android 14 and newer, with a very large system font, headings grow a little more than they would by themselves.
- No Hilt, Room or Retrofit: the list is one small JSON file, the settings are `SharedPreferences`, there are three
  requests. Fewer libraries mean a faster cold start (В-776).

## Building

You need JDK 17 or newer and the Android SDK with platform 37 and Build-Tools 37.0.0 (as for the Tauri build, see
[APPS.md](APPS.md)). The owner reads and accepts the Android SDK licences.

```bash
cd apps/syrnykcast-android
```

```bash
./gradlew :app:assembleDebug
```

The finished APK: `app/build/outputs/apk/debug/app-debug.apk`. Only the rule tests, without the Android SDK:

```bash
./gradlew -Psyrnyk.coreOnly=true :core:test
```

`scripts/check.sh` runs these tests itself if `gradle` and `java` are there.

Library versions are in `gradle/libs.versions.toml`. The Kotlin and kotlinx versions were checked against Maven Central on
17 December 2026; the Android versions (AGP, Compose, AndroidX) could not be checked from the agent's environment,
because Google Maven is unreachable from there: AGP is the one already used for the Tauri build, and the rest are known
releases worth raising after the first build.

## What was checked

- 21 tests of the `core` module on the JVM (addresses, the list, the site's answers, blocked sites, requests to a test
  server with a redirect and an oversized answer, the refusal for a muscovite interface, the streamer's theme and
  contrast), 17 December 2026.

A separate agent reviewed the code of the `app` module twice (В-778): for home-made substitutes of Material 3
components, one thing done in different ways, animations and errors a compiler would catch. All remarks were fixed.

## What was not checked

- The `app` module has never been built yet: the agent's environment has no Android SDK. The first build may need small
  fixes of versions or imports.
- The app has not been run on an emulator or a phone; the В-776 speed limits have not been measured yet.
- There is no Baseline Profile or Macrobenchmark module for the В-776 measurements yet; that is the next item of stage
  11. At the same time it is worth checking whether the window background flickers before the first frame.
