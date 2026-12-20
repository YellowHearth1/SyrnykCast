# First start

[Українською](first-run.uk.md)

## 1. Open the page with the setup code

The server creates a one-time code so that nobody else becomes the owner. You do not need to copy it by hand:

- the `deploy/container/start.sh` script for Docker opens the first-setup page in the browser itself, with the code
  already filled in;
- the `syrnykcast setup` wizard does the same with the «Create the owner's account» button.

Then go to step 2. If Docker was started without the script, a command on the server's computer shows the link with
the code:

```bash
docker exec syrnykcast syrnykcast setup-link
```

Open the link it printed. Once the owner exists, the same command shows the address of the site's settings.

The code itself is in the `setup-code` file in the server's data folder. A `%` sign that zsh sometimes adds after the
code does no harm: the site drops it.

## 2. Create the owner

The page opens **only on the same computer where the server runs**:

- in Docker: the address the script printed, by default <http://localhost:8081/setup>;
- with the dinit service: <http://localhost:8081/setup>;
- in the «Only on this computer» mode: the address the wizard showed.

The owner cannot be created over the internet, even if someone knows the site's address. This is protection, not a
bug. For a server on a VPS without a screen, run `ssh -L 8081:localhost:8081 user@your-domain` on your own computer and
open the link in your own browser. The Docker script shows this command itself when you work over SSH.

If the code was not filled in by itself, type it. Then enter your name in the chat and a long password, at least 12
characters. Several random words work best.

## 3. Go through the «Що зробити спершу» (What to do first) list

After sign-in a tab with a list of steps opens. The server ticks a step itself once what is needed is set up. There is
no need to press «done».

![The list of first steps](../img/guide/first-steps.webp)

**Needed for the site to work:**

1. **Two-factor sign-in.** You need an app with codes, for example Aegis. Keep the recovery codes off this computer.
2. **Channel name.** The [«Канал» (Channel)](admin.md#канал-channel) section (in Ukrainian).
3. **OBS.** The shortest way is to connect [RustTheater](obs.md#the-simplest-way-rusttheater-sets-up-obs-itself) (in
   Ukrainian): it enters the server and the stream key into OBS itself. Without it — the
   [«Трансляція» (Stream)](admin.md#трансляція-broadcast) section and the
   [separate instructions](obs.md#the-address-and-the-key-by-hand). The «Перевірити» (Check) button tells whether
   the server has seen OBS.

**Optional:**

4. **Avatar and banner.** In the same [«Канал» (Channel)](admin.md#канал-channel) section. The site works without them too.
   The step shows how many of the two pictures are already added.
5. **Viewer sign-in.** Steam and sign-in with a code in the profile work at once. The rest need
   [keys](README.md#sign-in-and-platforms).
6. **Twitch.** Chat, bot and moderation: [instructions](platforms/twitch.md).
7. **YouTube.** The same for YouTube: [instructions](platforms/youtube.md).
8. **Emoji.** The [«Емоджі» (Emoji)](admin.md#емоджі-emoji) section (in Ukrainian).
9. **Site theme.** The [«Вигляд» (Look)](admin.md#вигляд-look) section (in Ukrainian).

SyrnykCast is built for streaming on three platforms at once: Twitch, YouTube and your site. You can skip whatever you
do not need.

Once the first three steps are done, the settings open straight on the «Трансляція» (Stream) tab. The list stays the
first tab.

## 4. Check the site from a phone

Turn off Wi-Fi on the phone and open `https://your-domain/check`. The page shows whether HTTPS, the chat and the video
port work. A check from the home network proves nothing: the router may let its own devices in and keep others out.

## Where to manage the site later

By default the settings open only on the server's computer: <http://localhost:8081/admin>. The owner's sign-in over the
internet is closed. It can be allowed in the «Безпека» (Security) section after two-factor sign-in is turned on.
