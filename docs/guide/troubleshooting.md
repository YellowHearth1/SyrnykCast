# Common problems

[Українською](troubleshooting.uk.md)

## Forgot the owner password

Run the command on the server computer. In Docker, in the folder with the compose file:

```bash
docker compose exec syrnykcast syrnykcast reset-password --env
```

A plain program with a service:

```bash
sudo -u syrnykcast syrnykcast reset-password --config /etc/syrnykcast/config.toml
```

The command shows a new random password and ends all the owner's sessions. Sign in with it at
<http://localhost:8081/admin> and change it in the «Безпека» (Security) section.

## The server does not start after going back to an old version

The log says that a newer version has already changed the database. Nothing is broken: the old program knows nothing of the
new tables and leaves the database alone so as not to spoil it. Install the newer version again, or run the command from
the log that brings back the backup made before the update. In detail:
[Updating and rolling back](update.md#rolling-back-in-docker).

## Lost the phone with the codes

First try a recovery code. If you don't have those either:

```bash
docker compose exec syrnykcast syrnykcast reset-2fa --env
```

Without Docker:

```bash
sudo -u syrnykcast syrnykcast reset-2fa --config /etc/syrnykcast/config.toml
```

Then turn two-factor sign-in on again straight away.

## The `/setup` page shows nothing on the internet

That is how it should be. The owner is created only on the server computer: <http://localhost:8081/setup>.

## The admin panel says it works only on the server computer

Owner sign-in over the internet is closed. Open <http://localhost:8081/admin> on the server itself. For a remote server,
open a tunnel from your own computer, replacing the address:

```bash
ssh -L 8081:127.0.0.1:8081 user@server-address
```

While the tunnel is open, the address `http://localhost:8081` works in your browser.

## OBS does not connect

OBS says only that it cannot connect, and the site shows the reason: open the **studio** and start streaming in OBS.
In a few seconds the card **“OBS did not connect”** appears there; the owner and the helpers see it.

- **A wrong key.** Paste the key again, without spaces. If you were not starting anything at that time, it was a
  stranger: without the right key they start no stream, and there is nothing to do.
- **The video did not reach the server.** The card names the UDP port. Open it in the firewall of the server, and at home
  forward it on the router too. In Docker it is UDP 8189.
- **The encrypted connection was not made.** Start streaming again, update OBS to version 30 or newer, and turn off a VPN
  or an antivirus while you check.

If there is no card, OBS did not reach the site at all:

- Check that the service in OBS is exactly **WHIP**, and the address ends with `/whip`.
- Paste the key again, without spaces. If you made a new one, the old one no longer works.
- Look at the server log: `docker compose logs --tail 50 syrnykcast`.

## Alerts, the chat or the scene do not show in OBS

Under each address for OBS the panel says whether the page is open now: **«В OBS»** (in OBS), **«Лише в браузері»** (only in
a browser) or **«Не відкрито»** (not open). Not open means that OBS does not show it, whatever the settings of its look:

1. There is no source yet: in OBS **Sources → + → Browser**, paste the address from the panel.
2. There is a source: double-click it, compare the address and press “Refresh cache of current page” at the bottom.
3. “Shutdown source when not visible” is ticked in its properties: then the page is open only while a scene with it is
   shown.
4. An address with `localhost` works only in OBS on the server's computer. When OBS is on another computer and the site on a
   VPS or a separate server at home, paste the second address of the same card, **«Для OBS на іншому комп'ютері, ніж
   сервер»** (for OBS on another computer than the server).

Come back from OBS to the panel: it checks again by itself. When the page is open from another network than the panel, it
says so: usual with a VPS, and with a server at home it may not be your OBS, because these pages are open to everyone.

It says «В OBS», and the stream shows nothing: the source is behind another one, hidden with the eye, or on another scene.

## Viewers don't see the video

Open `/check` from a phone without Wi-Fi.

- **HTTPS does not work:** the domain does not point to your address, or TCP 80 and 443 are not open.
- **The chat does not work:** something between the browser and the server breaks the WebSocket, usually the proxy
  settings.
- **The video does not work:** the router does not let the UDP port through. In Docker it is UDP 8189.
- **The video works for most viewers but not on one network** (an office, a school, some mobile networks): that network
  blocks UDP. Open the video port over TCP too, on the router and in the firewall: the site then sends the video over
  TCP to such viewers by itself.
- **The viewer's network closes both the UDP and the TCP video port, or the browser has no WebRTC:** after three failed
  tries the page shows the stream the backup way, through the site's own address, a few seconds later, with a line
  about it over the video. The backup way takes the newest pieces of the clip buffer, so it works while the buffer is
  not switched off in «Записи» (Recordings), 90 seconds by default.
- **One viewer hears the sound and sees no picture:** their browser has no H.264 decoder, or does not take the format of
  your stream live (Firefox: the main and high profiles). Firefox downloads the decoder by itself a few minutes after its
  first start. The site notices this within 8 seconds and shows the stream the backup way, a few
  seconds later; if the browser cannot do that either, a line over the video says what to do. Reloading the page a
  little later helps, and on Linux so does FFmpeg from the system's packages. For everybody to see the direct stream,
  choose the **baseline** profile in OBS or let the server make the qualities ([how](obs.md)).
- **The video stopped for everybody after an update, while the chat works:** since 27 December 2026 the server hands a
  viewer's packets to the system in batches (UDP GSO) where the system says it can. A network card that cannot split
  them is noticed and gets them one by one, but if the picture still does not come, start the server with the
  environment variable `SYRNYK_MEDIA_NO_GSO=1` (for systemd: `Environment=SYRNYK_MEDIA_NO_GSO=1` in the service, then
  restart it), and tell us which network card the computer has.
- **The picture falls apart for a moment or the sound crackles for all viewers at once:** data is lost between OBS and
  the server. The server asks OBS for what was lost, but when a lot is lost that is not enough: connect the computer with
  OBS by cable instead of Wi-Fi and lower the bitrate in OBS (the bottom of the OBS window shows how many frames were
  dropped because of the network).

If the address on the router's page differs from the one an outside service shows, the provider probably uses CGNAT. Ask
for a separate public address or rent a VPS.

## A viewer has slow internet

At first nothing needs doing: the «Auto» quality adapts by itself to a narrow connection and to a network that loses
data ([how](obs.md#several-qualities-who-makes-them)). If the picture still stops often:

The viewer opens Look (the palette icon at the top of the page) → Page → Economy mode. The automatic quality then stays
at the lightest (a higher one can still be picked in the quality menu), and chat avatars, link pictures and animations
are not loaded. When the browser or the phone saves data, economy mode turns on by itself until the viewer chooses
otherwise.

## A viewer's internet was gone

Nothing needs doing. The page notices by itself that the connection has died, even when nobody said so: the router
reconnected, the phone slept, the network changed from Wi-Fi to mobile. The video returns a few seconds after the network
does, also when the viewer has another address now. The chat comes back and reads what it missed. A message that did not
get through stays in the box with an explanation, so it can be sent again.

## A service does not accept the keys

The «Зберегти й перевірити» (Save and check) button says what exactly is wrong:

| Message | What to do |
|---|---|
| The service does not know this Client ID | Copy the Client ID again. |
| The Client ID is right, but the secret is not | Make a new secret and paste it. |
| The service did not accept the Client ID or the secret | Copy both values. |
| The service does not know this return address | Add the address from the service card to the app. |
| The service gave no clear answer | Check the server address or try again in a minute. |

GitHub, GitLab, Google, Twitch and Fluxer check the return address only during a real sign-in. If the keys are right but
the service talks about `redirect_uri`, compare the address in the app with the address in the card: every character
matters.

## The bot does not connect

- Open the settings exactly as `http://localhost:8081`, not `127.0.0.1`.
- Add the second return address from the service card to the Twitch or Google app.
- Twitch requires the bot's account to have moderator rights in your chat: write `/mod bot_name` there.
- The YouTube bot disconnected after 7 days: the Google app stayed in Testing mode. Publish it and connect the bot again.

## A viewer cannot sign in

Check that the service in the «Вхід» (Sign-in) section shows that the keys are saved and the check passes. The site
address in the app must start with `https://` and match the domain.

## Where to look at the logs

Docker:

```bash
docker compose logs --tail 100 syrnykcast
```

The dinit service writes to the file `/var/log/syrnykcast.log`. Before showing a log to others, look through it: it may
contain your address.
