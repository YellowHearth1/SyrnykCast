# The SyrnykCast app for computers and Android

[Українською](APPS.uk.md)

The `apps/syrnykcast-app` folder. The app is written in Rust and [Tauri 2](https://v2.tauri.app/). For Android it is being
rewritten in Kotlin with Jetpack Compose and Material 3 (В-775…В-779, stage 11 in [ROADMAP.md](ROADMAP.md) (in
Ukrainian), description in [APPS-ANDROID.md](APPS-ANDROID.md)); the Tauri build for Android stays until the new app can do
the same. The logic of the channel list, stream checks and notifications lives in the `crates/syrnyk-client` library,
which ordinary tests check.

## What it can do

- A list of followed channels: the address of any SyrnykCast site, for example `stream.example.ua`.
- Once a minute it asks each site for `/api/v1/status`: whether a stream is on, how many viewers, what game. It contacts
  nothing else.
- A notification when a stream **starts**. A stream that was already on when the app started gives no notification.
- **On Android notifications arrive even when the app is closed**, through [UnifiedPush](https://unifiedpush.org). It
  needs a distributor app, for example [ntfy](https://ntfy.sh) from F-Droid or Google Play, or NextPush for Nextcloud.
  When you turn on «Notify» for a SyrnykCast channel, the app asks the distributor for an address for the channel's site
  (if there are several distributors, Android asks which one to use). The site sends a code to it, the app returns it to
  the site, and from then on the site reports a stream start itself. There are no Google services here. While the app is
  open, it does not duplicate such notifications with its own polling. Without a distributor everything works as before:
  polling once a minute while the app runs. Code: the `plugins/unifiedpush` plugin (Kotlin, the
  [android-connector](https://codeberg.org/UnifiedPush/android-connector) 3.3.6 library, Apache-2.0).
- The look, in the «Syrnyk» colours:
  - on a computer, a left panel «Відстежувані канали» (Followed channels) with a live mark and the viewer count, «Зараз в
    етері» (Live now) and «Не в етері» (Offline) cards, the «Відстежується» (Following), «Етер» (Live) and «Канали»
    (Channels) tabs;
  - on a phone, cards in rows, tabs at the top and a bottom menu «Головна» (Home), «+», «Канали» (Channels).
- A channel page opens in the whole window. On a computer the top has a **«Канали»** (Channels) menu: «Усі канали» (All
  channels, Alt+Home) and all followed channels, live ones first. The **«Етер»** (Stream) menu: «Дивитися» (Watch), «Чат
  окремо» (Chat separately), «Студія» (Studio), «Оновити сторінку» (Reload the page, F5).
- «Chat separately» opens the channel's `/chat` in a separate window, handy for a second monitor. For Twitch it is their
  separate chat.
- «Міні-вікно» (Mini window) opens the stream in a small window on top of the others, a picture-in-picture on a computer.
- «Studio» opens `/studio` for the channel's owner and moderators (В-267).
- **Overview**: the shared feed of all SyrnykCast streamers: «Live now», «New streamers» (the first 30 days) and «All
  streamers», with a «+ Follow» button.
- **Twitch and YouTube channels** are added with the same field: `twitch.tv/name`, `youtube.com/@name` or
  `youtube.com/channel/UC…`. They open as ordinary pages of these services, with their ads, sign-in, Twitch points and
  rewards. The app blocks and changes nothing in them.
- A removed channel can be brought back with the «Повернути» (Undo) button within 8 seconds, without an «Are you sure?»
  dialog.

## A shared feed without a server of our own

Every SyrnykCast site with a public `https://` address whose owner turned the feed on sends one signed record about itself to open Nostr relays
(`wss://relay.damus.io`, `wss://nos.lol`, `wss://relay.primal.net`) every 10 minutes during a stream and on every change.
The format is NIP-53, «live activity», tagged `syrnykcast`. Other people run the relays, so neither the owner nor we have
to keep a server running around the clock.

The app reads the records from the relays, checks the BIP-340 signature and asks the site itself (`/api/v1/directory`)
whether it really is its key. Without this confirmation a channel does not get into the feed, so someone else's channel
cannot be faked. The record holds only what is visible on the channel page anyway. The record is public: other Nostr
apps for live streams can show it too. A new site stays out of the feed until the owner ticks the box in «Сайт» →
«Загальна стрічка SyrnykCast» (Site → The shared SyrnykCast feed).

Why the channel page does not stand next to the list: Tauri on Linux puts several pages in one window only one under
another, not side by side (`tauri-runtime-wry`, `WebviewKind::WindowChild` uses `gtk::Box`). The «Channels» menu replaces
a side panel: switching channels takes one click.

## Security

- Channel pages are ordinary sites. They have no access to the app's commands: permissions are given only to its own list
  page (`capabilities/main.json`), and every command is in the permission list (`build.rs`).
- The app opens only the addresses of channels from the list, not addresses a page passes.
- Only `https://` addresses are accepted. Plain `http://` is allowed only for `localhost`, to check your own server.
- Addresses with a login and password inside are rejected, answers are limited to 64 KiB, redirects are off.

## Building on a computer

It needs the WebKitGTK packages. On Arch or Artix:

```bash
sudo pacman -S --needed webkit2gtk-4.1 gtk3 libayatana-appindicator librsvg
```

Building:

```bash
cd apps/syrnykcast-app
```

```bash
cargo build --release
```

The finished program: `apps/syrnykcast-app/target/release/syrnykcast-app`. The channel list is kept in
`~/.local/share/ua.syrnykcast.app/channels.json`.

## Everything with one script

```bash
scripts/install-everything.sh
```

The script installs what is missing itself and explains each step:

1. **RustTheater in OBS.** Replaces RewardsTheater with RustTheater in OBS-Legacy's plugin choice (the old settings stay
   next to it in `settings.env.before-rusttheater-…`) and runs «Встановити OBS» (Install OBS).
2. **Android.** Packages, rustup and the Android targets, the Android SDK licences, the Tauri CLI and building the APK. If
   chaotic-aur again serves a broken NDK, the script removes it from the cache, tries again, and then builds the NDK from
   the AUR.

Only one part: `scripts/install-everything.sh obs` or `scripts/install-everything.sh android`. To see what would be done
without changing anything: `scripts/install-everything.sh --dry-run`.

The script asks for the sudo password itself when needed. Answer «y» to the question about the `rustup` and `rust`
conflict, and read and accept the Android SDK licences. Each step is written to `logs/install-<time>.log`, and at the end
`logs/install-<time>-report.txt` sums up what worked and what did not, with the last lines of each error. The `logs/`
folder is not in git and is sent nowhere.

## Building for Android

The script says what is missing. It installs nothing itself, but prints ready commands for this very computer:

```bash
scripts/android.sh
```

Checked on 19 November 2026 on the test computer. JDK 17 is already installed in `/usr/lib/jvm/java-17-openjdk`: the
system Java 8 does not need changing, the build script takes JDK 17 itself. What is missing (package names checked
against the AUR the same day):

1. Packages: `rustup`, `android-sdk-cmdline-tools-latest` (23.0), `android-sdk-build-tools` (37.0.0), `android-platform`
   (API 37), `android-ndk` (r30). `rustup` replaces the system `rust`: answer «y» to the question about the conflict.

   ```bash
   paru -S --needed rustup android-sdk-cmdline-tools-latest android-sdk-build-tools android-platform android-ndk
   ```

2. Rust through rustup and the Android targets:

   ```bash
   rustup default stable
   ```

   ```bash
   rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
   ```

3. The Android SDK licences. The owner reads and accepts them; without them Gradle does not build:

   ```bash
   sudo /opt/android-sdk/cmdline-tools/latest/bin/sdkmanager --licenses
   ```

4. Tauri CLI:

   ```bash
   cargo install tauri-cli --version '^2' --locked
   ```

5. Build the APK for phones (arm64). The script sets `JAVA_HOME`, `ANDROID_HOME` and `NDK_HOME` itself, and the first time
   creates the Android project (`cargo tauri android init`):

   ```bash
   scripts/android.sh build
   ```

**Checked on 19 November 2026:** `scripts/android.sh build` built a test APK
`apps/syrnykcast-app/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk` (197 MB, signed with the
Android Debug test key, `apksigner verify` passed), and `scripts/android.sh release` an unsigned release one (12.5 MB). Not
checked on a phone yet. Gradle 9 and the Tauri libraries ask for platform 36 and Build-Tools 36, while 37 is installed:
the script tells all modules to take the installed ones (`finalizeDsl` in `gen/android/build.gradle.kts`), so Gradle
downloads nothing into `/opt/android-sdk` and asks for no licences. `sdkmanager --licenses` in Command-line Tools 23.0
does nothing more.

The code is ready for Android: the library has `crate-type = ["staticlib", "cdylib", "rlib"]`, the entry point is marked
`tauri::mobile_entry_point`, and on a phone the channel page opens in the same window, and the «Back» gesture returns.

## How the app introduces itself to sites (User-Agent)

At the bottom of the «Channels» tab you can choose which browser the app calls itself to sites: «Як є» (As is, the
built-in engine), Firefox on Linux or Windows, Chrome on Windows, Chrome on an Android phone, or your own string. The
ready strings match Firefox 160 and Chrome 159; the versions were checked on 19 November 2026 on Mozilla's and Google's
sites.

On Linux open pages reload with the new string at once. On Android the string applies to new pages and after restarting
the app (not checked, because Android has not been built yet).

## Browser extensions in the app

Checked on 19 November 2026. The app shows pages with the system's built-in engine: on Linux that is WebKitGTK, on Android
Android System WebView. Neither runs Firefox or Chrome extensions, so any extension can only be reproduced with our own
code.

- **[uBlock Origin](https://github.com/gorhill/uBlock)** (GPL-3.0). uBlock itself does not run in the app, and its code
  cannot be copied: the app is under the Apache-2.0 licence. Blocking could be written anew: WebKitGTK has content
  filters, and Android intercepts requests. But the owner decided that Twitch and YouTube in the app go with ads and
  without breaking their terms (В-307). YouTube explicitly forbids blocking ads. And blocking Twitch trackers (for example
  `spade.twitch.tv`) may break points and drops (В-308): Twitch counts viewing through those same requests. So nothing has
  been done here without the owner's decision. SyrnykCast's own pages have no trackers anyway. Whoever wants uBlock can
  open the channel in Firefox with the extension.
- **[unwanted-twitch](https://github.com/kwaschny/unwanted-twitch)** (MIT) hides unwanted channels, categories and tags on
  the Twitch site. The most reliable way is to do the same in the app's own lists («Overview», «Following»): everything
  there is ours, and changes on the Twitch site break nothing. Cards could be hidden right on twitch.tv pages with an
  injected script. But Twitch changes its pages often, and the extension's last update came out on 7 November 2025, so its
  rules may be out of date already. Done in the app's own list (24.12.2026): every Discover card has «Hide» for the
  channel, its game or a topic; what is hidden is listed above the cards with «Show», and the list stays in the app's
  settings on the device. «Following» hides nothing, as it holds only channels the person added. twitch.tv pages are
  left alone.

## What was checked

- `cargo clippy` without warnings, the tests of the library and the app.
- The real app on a virtual X11 screen with a SyrnykCast test server and a test stream: the cards, the left panel, the
  «LIVE» mark with the title and the game, the error for an address without `https://`, opening a channel page, the
  «Channels» menu, returning with Alt+Home, a narrow window with the bottom menu, a separate chat window, an attempt to
  show a stream start notification.

## Picture-in-picture and listening with the screen off on Android

It needs an own Tauri module in Kotlin: a foreground service with a media session, so that Android does not stop the
sound, and switching to picture-in-picture mode. That is the next step once the computer has the Android tools.

The services' terms limit what can be done:

- **YouTube** allows background playback only through its own Premium subscription, so there will be no background sound
  for YouTube in the app.
- **Twitch** has an «audio only» mode in its own app. The ads in the wrapper stay, points accrue as on an ordinary page.
  The app will not press «claim bonus» automatically: Twitch may consider that botting.
- **SyrnykCast's own streams** can be listened to in the background without limits.

## What was not checked

- Android: not built, because there are no tools (see above).
- UnifiedPush on a phone: checked neither on a real phone nor with the ntfy distributor. Only checked that the debug APK
  for aarch64 builds (`scripts/android.sh build`, 20.11.2026) and that its manifest has the `StreamPushService` service.
  The server is checked by an end-to-end test.
- Reading the feed from real relays was checked only on an empty result: no site has sent a record yet. Sending was
  checked against an imitation relay; no test record was sent to real relays, because that is a publication.
- Channel pictures on a test server without `https://`: WebKit does not show them on the app's secure page. On real sites
  with `https://` they should show.
- Notifications on a real desktop: the test had no notification service; only the attempt is visible.
- Wayland: checked on X11. The app starts on Wayland too, but it was not looked at separately.
