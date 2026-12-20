# SyrnykCast on Windows: research and plan

[Українською](WINDOWS.uk.md)

> **Nobody has checked the Windows builds or the Docker image on real Windows.** The project has neither a computer nor
> a virtual machine with Windows. So everything about Windows is even more experimental than the program itself, which
> is in alpha anyway. The README will say the same as soon as a Windows build appears (part 7).

State as of 5 December 2026. This is only research for requirements В-617…В-620: no code was changed and nothing was
built for Windows. Linux stays the main system. Windows will be **even more experimental** than Linux (В-617), and the
README and the guide must say so.

In short:

- The server **will not build** for Windows now. The modules `std::os::unix`, `tokio::signal::unix`, `rustix::fs` and the
  Landlock sandbox are wired in without `cfg` conditions. The errors are predicted by reading the code: the Windows target
  is not installed on this computer, so `cargo check` for Windows was not run (see «Checking the Windows build»).
- The Docker Desktop way is almost ready, but has one serious flaw. Docker Desktop replaces the visitor's address with its
  own, and then refusal by country (`[geo]`), bans and limits by address don't work. So on Windows Caddy has to run
  outside the container, as an ordinary Windows program.
- A full installation needs Windows services, Windows firewall rules, our own isolation instead of Landlock, and an
  installer. In total that is 100–140 points of the five-hour window (9 parts, each up to 25 points).

## 1. What in the code is tied to Linux or Unix

Found by searching for `cfg(unix|target_os)`, `std::os::unix`, `libc`, `rustix`, `/proc`, `/etc`, `/dev`, `/sys`, `/usr`,
`/var`, `XDG_`, `Command::new` across `crates/`, `apps/`, `deploy/`, `packaging/`, `scripts/`. The «Risk» column says how
hard the replacement is and what may break.

### Server (`crates/syrnykcast`)

| Place | What is there | Replacement on Windows | What the person loses | Risk |
|---|---|---|---|---|
| `Cargo.toml:53` | the `landlock` dependency | only for `cfg(target_os = "linux")` | — | low |
| `Cargo.toml:55` | `rustix` with `fs` | only for Unix; `windows-sys` on Windows | — | low |
| `src/sandbox.rs:7–107`, `src/main.rs:44–58`, `src/probe_helper.rs:202` | the Landlock sandbox for the server and the check helper | off on Windows. Instead, a service under a separate virtual account (`NT SERVICE\SyrnykCast`) and access to the data folder only for it (ACL). Later AppContainer could be tried | protection when the server is broken into: an attacker sees what the service account sees, not just the data folder. The admin panel honestly shows «Landlock isolation is not available on Windows» | high (security) |
| `src/main.rs:283` | the `sandbox-check` command | on Windows explains that there is no Landlock isolation | — | low |
| `src/crypto.rs:13, 140` | the key file with mode 0600 | a shared «private file» function: 0600 on Unix, a file in a folder closed by ACL on Windows | — | medium: an ACL mistake would open the keys to other users of the computer |
| `src/db.rs:5, 74, 79` | the SQLite database and journals with 0600 | the same | — | medium |
| `src/server.rs:15, 80, 100` | private files and the data folder 0700 | the same; the data folder gets an ACL during installation | — | medium |
| `src/server.rs:303` | `tokio::signal::unix` (SIGTERM) | `tokio::signal::windows::ctrl_close`/`ctrl_shutdown` and the «Stop» signal from the Windows service | — | low |
| `src/wizard.rs:22, 122, 129` | modes 0700/0600 in the wizard | the shared «private file» function | — | medium |
| `src/wizard.rs:97–108` | `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `HOME` | `%ProgramData%\SyrnykCast` for the service; `%APPDATA%`/`%LOCALAPPDATA%` when run as a user | — | low |
| `src/config.rs:119` | the default data folder `/var/lib/syrnykcast` | `%ProgramData%\SyrnykCast\data` | — | low |
| `src/wizard.rs:356, 371` | looking for `caddy` and `ffmpeg` in `PATH` | first next to `syrnykcast.exe`, then in `PATH` | — | low |
| `src/wizard.rs:466` | `getent hosts` (reverse DNS: whether the address is a home and dynamic one) | a PTR query in Rust, or skip the check on Windows | without a replacement, only the «looks like a dynamic address» hint is lost | low |
| `src/wizard.rs:479`, `src/http/local.rs:87–109` | the gateway from `/proc/net/route` | needed only in a container; off on Windows (`cfg(target_os = "linux")`) | — | low |
| `src/wizard.rs:646–660` | `pkexec` for the network step | a UAC prompt (`ShellExecuteExW` with the `runas` verb); on the normal path the installer does this step | — | medium |
| `src/wizard.rs:834` | `xdg-open` for the browser | `ShellExecuteW` or `explorer.exe <address>` | — | low |
| `src/wizard.rs:870–871` | a root check through `/proc/self` | an administrator rights check with the process token | — | low |
| `src/netplan.rs:15–21` | `/etc/caddy/Caddyfile`, `/etc/syrnykcast/network-plan.json` | `%ProgramData%\Caddy\Caddyfile`, `%ProgramData%\SyrnykCast\network-plan.json` | — | low |
| `src/netplan.rs:205–321, 463–521` | firewall: ufw, firewalld, nftables, iptables | Windows firewall rules through `netsh advfirewall firewall add rule` by the full path `System32\netsh.exe` | — | medium |
| `src/netplan.rs:372–439` | `caddy validate/reload`; starting Caddy through dinit, OpenRC, runit, systemd | Caddy as a Windows service (`sc.exe create caddy start= auto binPath= "…\caddy.exe run"`, per Caddy's documentation); started with `sc.exe start caddy` | — | medium |
| `src/netplan.rs:530, 552–555` | programs only from `/usr/bin`, `/usr/sbin`, `/bin`, `/sbin` | full paths in `%SystemRoot%\System32` and the program folder | — | low |
| `src/disk.rs:10, 17` | `statvfs` (free space and disk size) | `GetDiskFreeSpaceExW` | — | low |
| `src/storage.rs:59–97, 185–187` | `/etc/fstab`, `/proc/self/mountinfo`: whether the data disk is mounted | a check that the drive root (`E:\`) exists. A service does not see network drives with a letter, so that is a separate warning | the «disk not mounted» check is simplified | low |
| `src/memorial.rs:18, 59` | `/usr/share/zoneinfo/Europe/Kyiv` | nothing needed: without the file the built-in EU rule applies, which Kyiv follows too | — | low |
| `src/nudity.rs:157` | the model `/usr/share/syrnykcast/nudenet/320n.onnx` | a `nudenet` folder next to `syrnykcast.exe` | — | low |

No Unix code: `owner_link.rs` (writes files through `server.rs`), `images.rs:503, 579` (only the FFmpeg path),
`moving.rs:206–217` (tar archive modes are portable), `tract-onnx` and `str0m` (pure Rust).

### Video (`crates/syrnyk-media`)

| Place | What is there | Replacement on Windows | What the person loses | Risk |
|---|---|---|---|---|
| `Cargo.toml:20` | `rustix` with `fs` and `net` | `fs` only on Unix; `net` works on Windows too | — | low |
| `src/transcode.rs:19, 789–792, 900–925` | FIFO named pipes (`mkfifoat`, `O_NONBLOCK`, `fcntl`) between the server and FFmpeg | Windows named pipes (`\\.\pipe\syrnykcast-…`) through `tokio::net::windows::named_pipe`; FFmpeg opens them as files | — | **high**: a different pipe model (server-client), new tests needed |
| `src/transcode.rs:197`, `src/probe.rs:366–379, 404` | VA-API: `/dev/dri/renderD128`, `/sys/class/drm` | Windows has no VA-API or Vulkan nodes. Encoders: `h264_nvenc`, `h264_qsv`, `h264_amf` (AMD on Windows works without a separate package), `h264_mf` (Media Foundation). The choice is made by the existing test encoding (`benchmark`) | — | medium |
| `src/probe.rs:396` | `nvidia-smi` | exists on Windows too (in `System32` with the driver) | — | low |
| `src/relay.rs:182–188` | the UDP buffer size; halving is a Linux quirk | halving only under `cfg(target_os = "linux")` | without the replacement Windows would show half the buffer | low |

`restream.rs:610` and `probe.rs` start `ffmpeg` without a shell, which works on Windows with `ffmpeg.exe`.
`syrnyk-core/src/zip.rs:102` (`python3`) is only in a test. `syrnyk-bridge` and `syrnyk-client` have no Unix ties.

### The app (`apps/syrnykcast-app`)

| Place | What is there | Replacement on Windows | Risk |
|---|---|---|---|
| `src/lib.rs:68–90`, `ui/app.js:38–43` | the system language only on Linux (from `LANG` and so on); elsewhere empty, and `navigator.languages` is used | WebView2 usually reports the Windows interface language, but that is not guaranteed. For the safeguard (В-620): `GetUserPreferredUILanguages` | **medium**: В-620 depends on it |
| `ui/app.js:280–307` | the `guardRegion` safeguard | works by itself when the language is detected correctly; to check on Windows with a muscovite interface | medium |
| `src/menu.rs:31–32` | the menu language from `LANGUAGE`/`LANG` | Windows has no such variables, and an English system would get a Ukrainian menu; take the language from the same Windows function | low |
| `src/lib.rs:345–362` | User-Agent only for WebKitGTK | WebView2: `ICoreWebView2Settings2::put_UserAgent` through `with_webview` | low |
| `tauri.conf.json` (`bundle.active: false`) | packaging is off | the Tauri NSIS installer for Windows | low |
| `src/push.rs`, `plugins/unifiedpush` | Android only | no changes | — |

### Deployment, packages, scripts

| Place | What is there | On Windows |
|---|---|---|
| `deploy/dinit/`, `deploy/openrc/`, `deploy/systemd/`, `deploy/polkit/`, `packaging/arch/` | services, a polkit rule, the Arch package | stay for Linux. On Windows they are replaced by services the installer registers, UAC and the installer itself |
| `deploy/container/start.sh:94–132` | `pacman`, `dinitctl`, `systemctl`, `usermod` hints | a launcher program for Windows (section 2) |
| `deploy/container/start.sh:221–222` | busy ports through `ss` | trying to open the port in Rust |
| `deploy/container/start.sh:355–361` | `xdg-open`, `EUID`, `DISPLAY` | `ShellExecuteW` |
| `deploy/container/compose.yaml` | the same image; `SYRNYKCAST_TRUSTED_PROXIES` | works in Docker Desktop. For Caddy outside the container, a separate compose file without the `caddy` service and with the Docker Desktop gateway address trusted |
| `scripts/login/*.sh`, `scripts/bot/*.sh`, `scripts/donatello.sh`, `scripts/lib/session.sh` | bash, `curl`, `jq`, `docker`, `xdg-open` | not portable. On Windows these steps have to be buttons in the admin panel (В-610 requires that too). The admin panel already has sign-in key cards; whether it has the same for the bot and Donatello still has to be checked |
| `scripts/check.sh`, `android.sh`, `install-everything.sh`, `fix-permissions.sh`, `check-dinit.sh` | developer and owner tools | stay Linux-only |

## 2. The Docker Desktop way

**What works as is.** The `deploy/container/Containerfile` image is a Linux image, and Docker Desktop with WSL 2 runs it
unchanged. The same goes for `compose.yaml` with the `syrnykcast_data` volume, the health check, the
`syrnykcast setup-link` command and `docker exec syrnykcast …` from the guide. Docker Desktop supports publishing TCP and
UDP ports.

**What does not work as is.**

- `start.sh` is written in bash for Linux. On Windows bash exists only inside WSL or with Git for Windows, so a newcomer
  does not have it. A PowerShell script does not fit either: on ordinary Windows scripts are forbidden by the default
  policy (`Restricted`), and a double click opens a `.ps1` in Notepad. So a **small launcher program in Rust**
  (`syrnykcast-docker.exe`) with the same steps as `start.sh` is needed.
- **The visitor's address.** According to reports on the Docker forum and in the `docker/for-win` tracker, Docker Desktop
  does not keep the client's address on published ports. The reason: the engine runs in a virtual machine behind NAT.
  WSL's mirrored mode does not fix this. Then Caddy in the container sees the gateway's address, not the visitor's, and
  refusal by country (`[geo]`), bans and limits by address don't work. The solution: on Windows Caddy runs **outside the
  container**, as a Windows service. It sees the real address, passes it in the `X-Forwarded-For` header to the server's
  published port `127.0.0.1:8081`, and the server trusts the Docker Desktop gateway address. UDP for WebRTC does not need
  the visitor's address. Whether WebRTC itself with many viewers passes through the Docker Desktop proxy has not been
  checked.
- **The image.** Building on the computer takes about 14 min and 8 GB (measured on Linux), longer on Windows through WSL.
  The owner's decision (5 December 2026): when the release comes, a ready image is published in the project repository's
  registry. The publication itself goes with the release and only after the owner's «yes» to the release. Until then the
  launcher builds the image itself.
- **Graphics card.** In Docker Desktop on WSL 2 only NVIDIA is available (`--gpus all`, `gpu.compose.yaml`). There is no
  Intel or AMD encoding in the container. Not checked.
- **The Docker Desktop licence.** Free for personal use, education, non-commercial open-source projects and small
  companies (fewer than 250 employees and less than 10 million dollars of revenue a year). Bigger companies pay. The guide
  should say so.
- **When it works.** Docker Desktop starts after the user signs in, so the site works while the person is signed in. For
  SyrnykCast, which is mostly turned on for the time of a stream, that is enough.

**Ports.** Caddy on Windows listens on TCP 80 and 443, Docker publishes UDP 8189 (or a free one nearby). The owner pages
open only on `127.0.0.1`. Windows has no «privileged» ports, so 80 and 443 need no administrator rights. But port 80 is
sometimes taken by the system's `http.sys` (IIS and so on), so the launcher checks the ports by trying to open them and
explains what to do.

**The data folder.** The data stays in the Docker volume, inside the Docker Desktop virtual machine's disk. This volume is
not visible as an ordinary Windows folder. A Windows folder cannot be mounted for SQLite: the file system between Windows
and WSL is slow and its locks are unreliable. Backups are made by the export from the admin panel (`syrnykcast export`), as
on Linux. The `.env` file and the `Caddyfile` are in `%LOCALAPPDATA%\SyrnykCast\docker`.

**Step by step for a newcomer (as it should be):**

1. Install Docker Desktop: the «Download for Windows» button on docker.com, then «Next» to the end. The installer turns on
   WSL 2 itself and asks to restart the computer. If virtualization is off in the BIOS, Docker Desktop says so, and the
   guide shows where to turn it on.
2. Download `SyrnykCast-Docker.zip`, unpack it and double-click `syrnykcast-docker.exe`. Without code signing Windows shows
   «Windows protected your PC» → «More info» → «Run anyway».
3. The program checks whether Docker Desktop is installed and running (starts it if needed). Then it checks free ports and
   that `http.sys` has not taken port 80.
4. The person enters only the domain. The program cleans a full address and checks the A record, like `start.sh`.
5. The program asks for administrator rights once (a UAC «Yes» window): it installs Caddy as a Windows service and adds
   firewall rules for TCP 80/443 and the video UDP port.
6. The program gets the ready image or builds it, starts the container and waits for the health check.
7. The browser opens with the first setup page, with the code already in it (`syrnykcast setup-link`). Next to it the
   program says which ports to forward on the router.
8. Running the same program again updates the server and opens the admin panel.

## 3. A full installation on the computer

**What is installed.** One program, `syrnykcast.exe`: the site's pages are built in (`rust-embed`), no separate site files
are needed. Next to it are `caddy.exe`, `ffmpeg.exe` and the `nudenet` model. The program files are in
`C:\Program Files\SyrnykCast`.

**Data.** Settings, the database, keys and uploads are in `C:\ProgramData\SyrnykCast`. By default the `ProgramData`
folder gives reading to all users of the computer, so the installer breaks the inheritance of rights. Access stays only
with `SYSTEM`, administrators and the service account. Without this step anyone on this computer could read the keys and
tokens.

**Starting with the system.** Two Windows services: `SyrnykCast` (under the virtual account `NT SERVICE\SyrnykCast`,
start type «Automatic (Delayed Start)») and `Caddy` (as Caddy's documentation advises). Whether NVENC, QSV and AMF encoding
works from a service (session 0) has to be checked on a real computer. If not, the fallback: the server starts as the user
at sign-in, through Task Scheduler.

**Firewall.** A service cannot show the «Allow access?» window, and the firewall silently blocks incoming connections. So
the installer adds the rules: TCP 80 and 443 for `caddy.exe` and the video UDP port for `syrnykcast.exe`. The owner pages
on `127.0.0.1` need no rules.

**Installer: what to choose.**

| | NSIS | MSI (WiX) | winget |
|---|---|---|---|
| What it is | an installer program `.exe` | a Windows Installer package | a Microsoft catalogue that installs someone's `.exe`/`.msi` by a link |
| Building | Tauri can do it itself; possible from Linux (`makensis`) | only on Windows (WiX); `wixl` on Linux can do little | a manifest in the public `winget-pkgs` repository, a public release is needed |
| Services and firewall | with commands (`sc.exe`, `netsh`) in Tauri hooks | built in (`ServiceInstall`, the Firewall extension), with rollback | — |
| For a newcomer | 2 clicks + «Yes» in UAC | the same | one command, but it is the command line |

Recommendation: **NSIS built by the Tauri bundler**, one installer with two parts: «The SyrnykCast app» and «The server for
your own site». MSI is needed only if companies ever install the project. winget after a public release, as a second road
for those who like commands.

**Step by step for a newcomer (as it should be):**

1. Download `SyrnykCast-setup.exe` and double-click it. Without a signature: «More info» → «Run anyway».
2. Keep the «App» and «Server» boxes, press «Install», and «Yes» in the UAC window.
3. The installer puts in the files, the services, the rights on the data folder and the firewall rules. At the end it
   opens the setup wizard in the browser (`syrnykcast setup`), where the person enters only the domain.
4. The wizard checks the domain, the ports, the certificate and starts Caddy. Then the first setup page with the code
   opens, as on Linux.
5. Uninstalling goes through «Settings → Apps». The installer asks whether to keep the site's data (it keeps it by
   default).

### Code signing and SmartScreen

The owner's decision (5 December 2026): we don't buy paid certificates.

- **A free option for free software: [SignPath Foundation](https://signpath.org/).** The terms are taken from
  [signpath.org/terms](https://signpath.org/terms) through a search on 5 December 2026; the full text was not checked, read
  it again before applying:
  - only open code under an OSI-approved licence in a public repository; no closed parts except system libraries;
  - a fully automated build (CI), so that the program comes straight from the code in the repository;
  - all participants turn on two-factor sign-in both in SignPath and on GitHub;
  - the publisher in the signature is SignPath Foundation, and next to the release goes the line «Free code signing
    provided by SignPath.io, certificate by SignPath Foundation»;
  - the application is at [signpath.org/apply.html](https://signpath.org/apply.html); the project publishes its signing
    policy.
- For SyrnykCast this is possible only once the repository is open and there is a Windows build in CI. Not checked:
  whether the project's licence fits and what to do with someone else's `caddy.exe` and `ffmpeg.exe` in the installer (by
  the terms, outside libraries must be signed by their authors).
- No other free options were found. Signing from Microsoft (Azure Trusted Signing) and commercial certificate authorities'
  certificates for open software are paid; this is from memory, not checked.
- **Without a signature** Windows shows the blue SmartScreen window «Windows protected your PC» at launch, with one «Don't
  run» button. The guide explains with a screenshot: press «More info», then «Run anyway». It also says that the warning
  means only «the program is new and unsigned», not «a threat was found», and shows how to compare the file's SHA-256
  checksum with the release. The browser may also warn during the download, and the guide shows how to keep the file. The
  button names in Ukrainian Windows were not checked.
- Even with a signature SmartScreen may warn until the program gains reputation (not checked).

## 4. Checking the Windows build

This computer has no Windows target for Rust (`rustup target list --installed` shows only Linux, Android and `wasm32`).
There is no MinGW compiler and no `cargo-xwin` either, so `cargo check` for Windows was **not run**. The owner allowed
installing these tools (5 December 2026). The installation and the first run are a separate task:

```bash
rustup target add x86_64-pc-windows-gnu
```

```bash
sudo pacman -S --needed mingw-w64-gcc nasm
```

```bash
cargo check --workspace --locked --target x86_64-pc-windows-gnu
```

MinGW is needed because `cargo check` builds the parts of dependencies written in C: SQLite (`rusqlite` with `bundled`) and
`aws-lc-sys`. `aws-lc-sys` may need NASM on x86_64. The Tauri app is a separate workspace in `apps/syrnykcast-app`; it is
better checked for the `-msvc` target through `cargo-xwin` or on real Windows.

**Expected errors by cause** (from reading the code, not from the compiler):

1. No Unix modules: `std::os::unix` in `crypto.rs:13`, `db.rs:5`, `server.rs:15`, `wizard.rs:22, 870`, `transcode.rs:19`;
   `tokio::signal::unix` in `server.rs:303`.
2. `rustix::fs` does not exist for Windows: `disk.rs:10, 17`, `transcode.rs:789–925`.
3. The `landlock` dependency most likely will not build outside Linux, because it makes Linux system calls.
4. The rest (`/proc`, `/etc`, `pkexec`, `xdg-open`) builds, but on Windows only returns a runtime error.

## 5. Order of work and estimates

The estimates are in points of the Pro plan's five-hour window. It is a rough scale by similar tasks in this repository,
not a measurement. Each part fits in 25 points and ends with a checked commit.

| № | Part | What is ready at the end | Estimate |
|---|---|---|---|
| 0 | Preparation | the Windows target and MinGW installed (5 December 2026, a separate task), `cargo check` for Windows run, errors written down | 3–5 |
| 1 | The Windows build | Unix code behind `cfg`; a shared «private file» function (0600 on Unix, ACL on Windows); Windows paths; `disk.rs` through `GetDiskFreeSpaceExW`; Windows signals; Landlock only on Linux; `cargo check` for Windows without errors; `check.sh` green on Linux | 15–20 |
| 2 | Video on Windows | Windows named pipes instead of FIFO, Windows encoders (NVENC, QSV, AMF, MF), detecting the graphics card without `/sys`; pipe tests | 15–20 |
| 3 | Wizard and network | Caddy and the Windows firewall in `netplan`, UAC instead of `pkexec`, opening the browser, finding `caddy.exe`/`ffmpeg.exe` nearby; admin panel buttons instead of the bot and Donatello scripts, if there are none | 15–20 |
| 4 | Installer | NSIS through Tauri: files, services, the data folder ACL, firewall rules, the wizard at the end, uninstalling while keeping data | 20–25 |
| 5 | The Docker way | `syrnykcast-docker.exe`: checks of Docker Desktop, ports and DNS, `.env`, Caddy as a Windows service, compose without Caddy, a link with the code; the ready image in the project repository's registry together with the release | 12–18 |
| 6 | The app for Windows | the language from `GetUserPreferredUILanguages` for the safeguard (В-620) and the menu, User-Agent in WebView2, notifications, an NSIS build | 8–12 |
| 7 | Documentation | a note in the README (В-617): Windows is even more experimental than Linux, and the Windows builds and image were not checked on real Windows and are even more experimental than the program itself; the guide `docs/guide/install-windows.md` for both ways; the words WSL 2, UAC, SmartScreen in the glossary; LanguageTool | 6–8 |
| 8 | Automated checks instead of real Windows | building and Clippy for the Windows target on a Linux PC in `check.sh`; a smoke test of `syrnykcast.exe` in Wine (start, health check, link with the code); optionally CI on GitHub with Windows once the repository is open. There will be no real check on Windows | 6–10 |

In total 100–140 points, that is about 4–6 five-hour windows. Parts 1→2→3→4 go in turn. Parts 5 and 6 do not depend on 1–4
and can go in parallel or earlier. Part 7 is written together with the others, part 8 goes last. Wine on Linux is good only
for a smoke test of `syrnykcast.exe` and does not replace Windows.

**The owner's decisions (5 December 2026):**

1. There is no computer or virtual machine with Windows and there will be none. No part can be called «works on Windows»;
   the README and the guide say plainly that the Windows builds and image were not checked (part 7).
2. The ready Docker image is published in the project repository's registry when the release comes, together with it and
   after the owner's «yes» to the release.
3. We don't buy paid signing certificates; the free option is SignPath Foundation once the repository is open (the «Code
   signing and SmartScreen» section).
4. The Rust target for Windows and MinGW may be installed on the PC: decided. The installation, the first `cargo check` and
   part 1 wait for a separate task.

**Outside this plan.** RustTheater is a separate repository. Its OBS build for Windows and the `region.rs` safeguard there
are a separate task (В-620 concerns it too).
