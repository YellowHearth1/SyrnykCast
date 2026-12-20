# Login scripts: each service with one script

[Українською](login-scripts.uk.md)

For viewers to sign in to your site through Twitch, Google, GitHub and other services, you create an **application** on
each service and give the site two values: the **Client ID** and the **secret**. The scripts in the `scripts/login`
folder lead you through it by the hand and save the keys on the server themselves. You do not need to fill in the card
in the creator's panel.

Create a **new** application on each service, just for this site. Do not take the keys of an application that another
site or program of yours already uses (for example, RustTheater in OBS). A separate application can be switched off or
replaced without breaking anything elsewhere. The script warns you if you paste a key that is already set on the site
or in RustTheater.

## What you need

- The SyrnykCast server running on **this** computer (in Docker or as a program), with the first start done.
- The `curl` and `jq` programs. If they are missing, the script prints the install command itself:

  ```bash
  sudo pacman -S --needed curl jq
  ```

## How to run

Open a terminal in the SyrnykCast folder and run the script of the service you need, for example for Twitch:

```bash
cd ~/SyrnykCast && scripts/login/twitch.sh
```

| Service | Script |
|---|---|
| Twitch | `scripts/login/twitch.sh` |
| Google | `scripts/login/google.sh` |
| YouTube (bot) | `scripts/login/youtube.sh` |
| GitHub | `scripts/login/github.sh` |
| GitLab | `scripts/login/gitlab.sh` |
| Codeberg | `scripts/login/codeberg.sh` |
| Forgejo | `scripts/login/forgejo.sh` |
| Gitea | `scripts/login/gitea.sh` |
| Fluxer | `scripts/login/fluxer.sh` |

Steam, Bluesky, Fediverse and PeerTube work without keys; they need no script.

The chat bots connect with separate scripts, **after** the sign-in keys: `scripts/bot/twitch.sh` and
`scripts/bot/youtube.sh`. How they work is in the [guide about bots](bots.md#the-simplest-way-with-a-script).

## What the script does, step by step

The scripts talk in Ukrainian for now; the messages below are given with their meaning in English.

1. **Finds the server.** First the `syrnykcast` Docker container, then the `syrnykcast` program on the computer.
2. **Checks the owner's local address** `http://localhost:8081`. It works only on this computer.
3. **Opens a short owner session for 15 minutes.** No password is needed: whoever can manage the server on this
   computer is the owner. At the end the script closes the session itself.
4. **Checks the site's address.** Whether it opens, whether the certificate is valid, whether the name is found in DNS.
   Without that, the service cannot bring the viewer back to the site.
5. **Leads you through numbered steps** for this very service: which page to open, what to enter in each field (the
   name, the return address, and for Twitch and YouTube a second address for the bot) and which button to press. Button
   names are given in Ukrainian and English, because services show them in your account's language. The script offers
   to open each page in the browser.
6. **Asks for the Client ID and the secret.** The secret is not shown on screen while you paste it, and it reaches
   neither the logs nor the computer's process list.
7. **Saves the keys encrypted** and asks the service at once whether they fit. For Twitch and YouTube it restarts the
   bot's connection with the new keys.
8. **Says what is next:** a link to check sign-in in a private browser window, and where to connect the bot.

Codeberg, Forgejo, Gitea and your own GitLab server have a **quick way**: paste a personal token, and the server creates
the application itself. The site does not keep the token; you can delete it afterwards.

## What the messages mean

| Message | What to do |
|---|---|
| «Не знайдено запущеного SyrnykCast» (no running SyrnykCast found) | Start the server. If the container has another name: `SYRNYKCAST_CONTAINER=name scripts/login/twitch.sh` |
| «Немає доступу до Docker» (no access to Docker) | Run the script as the user who manages the containers, or with `sudo` |
| «Локальна адреса власника не відповідає» (the owner's local address does not answer) | In `docker-compose.yml` the port must be `"127.0.0.1:8081:8081"`. Another address: `SYRNYKCAST_LOCAL_URL=http://localhost:PORT` |
| «Ця версія SyrnykCast ще не вміє відкривати сеанс для скриптів» (this version cannot open a session for scripts yet) | Update the server: [updating](update.md) |
| «власника ще не створено» (the owner is not created yet) | Do the [first start](first-run.md) |
| «не знаходиться в DNS» (not found in DNS) | The domain's A record must point to your public IP address |
| «Сертифікат сайту не приймається» (the site's certificate is not accepted) | Check Caddy and ports 80 and 443 on the router: [common problems](troubleshooting.md) |
| «Сервіс не знає такого Client ID» (the service does not know this Client ID) | Copy the Client ID again, in full, from the new application's page |
| «Client ID правильний, а секрет ні» (the Client ID is right, the secret is not) | Create a new secret (New Secret / Reset) and run the script again |
| «сервіс не знає цієї адреси повернення» (the service does not know this return address) | Enter the return address on the service exactly as the script showed it |
| «Ключі правильні. Адресу повернення сервіс перевірить…» (the keys are right; the service checks the return address…) | All is well: check sign-in with the link the script gave |
| «Цей Client ID уже збережено» (this Client ID is already saved) | It is the old application. Create a new one, or answer «т» (yes) if you only change the secret |
| «Цей Client ID належить застосунку RustTheater» (this Client ID belongs to the RustTheater application) | Create a separate Twitch application for the site |

When the keys do not fit, the script ends with an error and writes what to fix. Fix it and run it again: it leaves
nothing behind.
