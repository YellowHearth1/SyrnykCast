# «Вручну» (Manually) and «Скопіювати опис для ШІ» (Copy a description for AI)

[Українською](manual-and-ai.uk.md)

Every setting has two ways side by side (В-757). The easy way does everything itself: the `syrnykcast setup` wizard, a
ready script, automatic detection of addresses and ports. The manual way opens with the **«Вручну»** (Manually) button
for each card or step on its own, not with one switch for the whole site: on a server you run yourself, you are its
administrator.

## The «Ручне налаштування» (Manual setup) panel

Press **«Вручну»** (Manually) under a card. A panel with four parts opens:

1. **What the easy way set up**: the values the wizard chose (domain, ports, addresses), the files it wrote, the commands
   it runs, and the programs and services the card depends on. Each command and path has a **Copy** button.
2. **State now**: what is happening right now, for example whether the tunnel is connected and when the state last
   changed.
3. **Checks**: check results, marked OK, Attention, Action needed or Note.
4. **Change it by hand**: what to change and where, when the easy way does not fit or something breaks later.

The panel is most useful when something set up the easy way stops working: it shows exactly what the wizard did and
where to look for the difference.

Where it is already (first slice, 14.12.2026):

- **Owner panel → «Домен і мережа»** (Domain and network): the cards «Як глядачі дістаються сайту» (How viewers reach the
  site: Caddy, domain, ports, data folder), «Cloudflare Tunnel», «Динамічний DNS» (Dynamic DNS) and «Тунель до VPS»
  (Tunnel to the VPS: the WireGuard interface, the folder with the scripts, the check commands
  `ip address show wg-syrnyk` and `sudo wg show wg-syrnyk`).
- **Owner panel → Broadcast → «Етер на Twitch, YouTube й інші сервіси»** (Stream to Twitch and YouTube, 18.12.2026): for each
  platform, the ingest server, quality, sound, the end of the stream key, the FFmpeg check (`ffmpeg -version`) and how to
  send the stream to the platform with OBS alone or the obs-multi-rtmp plugin, if forwarding through the server does not
  suit you.
- **Owner panel → Broadcast → «Хто робить якості для глядачів»** (Who makes the qualities for viewers): who makes the
  qualities, the encoder, the chosen qualities, the path to FFmpeg, the `ffmpeg -hide_banner -encoders` command and the
  graphics card checks (`nvidia-smi`, `vainfo`), the network buffer size and the commands to enlarge it.
- **Owner panel → Broadcast → «Підключення OBS»** (Connecting OBS): the WHIP service and the server address, where to
  change it (the `base_url` line in the settings file), the video UDP port from the `[media]` section and what to do when
  OBS does not connect.
- **Owner panel → Connections → Donatello**: the account and the page, how the server learns about donations, the last
  successful check, the `scripts/donatello.sh` script (and `--off` to disconnect) and «Copy a description for AI» when
  the key does not work.
- **Owner panel → Broadcast → «Записи етерів»** (Stream recordings): the recordings folder, quality, how long to keep and
  the space limits, FFmpeg, the `ffmpeg -hide_banner -encoders`, `du` and `df` commands, how to move recordings to
  another disk and «Copy a description for AI» when there is no FFmpeg or recording stopped.
- **Owner panel → Moving the site → «Архів цього сайту»** (This site's archive): what moves, the check through
  `MANIFEST.json`, the data folder and `secret.key`, the `tar` and `syrnykcast check-archive` commands, moving without
  the panel, checking the sums by hand, going back to the data from `before-import-…` and «Copy a description for AI»
  when the site did not accept the archive.
- **Owner panel → Sign-in → each service with keys** (Twitch, YouTube, GitHub, GitLab, Forgejo and others): the Client
  ID, the return addresses, where the keys are kept (a `provider:…` record in the `secrets` table, encrypted with
  `secret.key`), the `scripts/login/<service>.sh` script, how to make the app on the service by hand, replace the secret
  or turn sign-in off, and «Copy a description for AI» when the service did not accept the keys or they could not be
  saved.
- **Creator's panel → Сповіщення** (Alerts) and **Сцена для OBS** (the scene for OBS): the address, the size of the source,
  what to add to the address for separate sources, how to get the sound into the OBS mixer. Under each address for OBS
  the panel says whether the page is open now, and when it is not, what to check and “Copy the description for AI”.
- **The setup wizard**: step 1 (the settings file and the data folder) and step 3, Applying (the settings file, the
  network plan, the Caddyfile, the command with administrator rights and the result of each step).

The other screens get «Manually» in the next slices (the plan is in `docs/ROADMAP.md`, the В-757 line).

## The «Скопіювати опис для ШІ» (Copy a description for AI) button

Every error and failed check has a **Copy a description for AI** button (В-758). It prepares a text to paste into any AI
chat assistant, so that it explains the problem in plain words.

What is in the text:

- where the problem happened (for example, «Owner panel → Domain and network → Cloudflare Tunnel») and what you were
  trying to do;
- what should have happened and what happens instead;
- the check results and a short log excerpt;
- the versions of SyrnykCast, the system and the browser.

How it works:

1. Press the button. The description goes to **your own server**, which removes tokens, keys, passwords, cookies, stream
   keys, IP addresses (private and public), email addresses, hardware addresses of network cards and the user name in
   file paths. A label such as «[secret removed]» stands in their place.
2. The site's domain stays, because it often helps to find the problem. To remove it too, tick **Remove the site's domain
   too**.
3. Read the whole text: it is exactly what will be copied. Press **Copy the text**.
4. Paste it into an assistant of your choice.

SyrnykCast sends this text nowhere and contacts no AI service: the text only goes to the clipboard. The removal rules are
deliberately cautious, so now and then something harmless, such as a long version number, disappears along with a
secret. If anything personal is still left in the text, delete it before pasting.

## In the terminal

The installation scripts give a description for AI too (second slice, 17.12.2026):

- `deploy/container/start.sh` (SyrnykCast in Docker in one command): under every error it stops on, with the step, what
  happened, what the script advised and, when the server did not start, the last lines of its log;
- `scripts/check-host.sh` (the VPS check before building): at the end, when a check failed.

The description stands between the lines **«----- Опис для ШІ …»** and **«----- Кінець опису для ШІ -----»**. Select
everything between them with the mouse, copy it (**Ctrl+Shift+C** in most terminals) and paste it into an assistant of
your choice.

The SyrnykCast program itself removes the secrets from the description, with the same rules as the site, so the
description appears only once the program exists: installed, built in the `target/` folder or, for Docker, built into
the image, which then runs without a network. Until then, for example at the first VPS check, the script says in one line
that the description will appear later: it never shows an uncleaned text. The site's domain stays in the description.

By hand: write a description into a file and pass it through the program, which prints it already cleaned.

```bash
syrnykcast ai-report < description.txt
```

`--lang en` writes the labels and the request in English, and `--hide-domain stream.example.ua` removes that domain too,
together with its zone `example.ua`.
