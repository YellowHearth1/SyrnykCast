# Moving the site to another computer

[Українською](moving.uk.md)

This is how you move from a home computer to a VPS, from a VPS to a home server, from Docker to a plain program and back.
What moves: people, chat, settings and look, emoji, stickers and packs, rewards and points, wallets and subscriptions,
votes, the stream key, the encrypted service keys (Twitch, YouTube, Donatello and so on), the tokens of the tunnel,
dynamic DNS and the VPS relay, clips shown on the site, the RTMPS certificate and the Piper voices. **Recordings of
streams** take a lot of space, so they go along only when you ask for it.

The archive is an ordinary tar file. Its first file, `MANIFEST.json`, lists everything inside, with the size and the
SHA-256 checksum of each file. So both when making it and when moving, the program checks **every byte**: if a file was
damaged on the way (a download broke off, a USB stick went bad), the move does not start, and the current data stays as
it is.

> **The archive is like a password.** It holds the encryption key and all the site's data. Don't send it to anyone and
> don't leave it in open folders. When the move is over and everything works, delete the archive.

## The simplest way: through the owner panel

Suits any installation method, Docker included, when both sites already run.

1. On the **old** site: the owner panel → **Сайт і безпека → Перенесення сайту** (Site and security → Moving the site) →
   **«Завантажити архів»** (Download the archive). The browser saves the file `syrnykcast-move-YYYY-MM-DD.tar`. The old
   site can keep running. If you need the recordings too, first tick **«Разом із записами етерів»** (With the recordings
   of streams): the server's disk must have as much free space again.
2. Install SyrnykCast on the **new** computer and go through the first setup ([install.md](install.md);
   [first-run.md](first-run.md)). Any password and name will do here: the data from the archive replaces them.
3. On the **new** site: the same section → **«Перенести сюди з іншого комп'ютера»** (Move here from another computer) →
   choose the archive → **«Завантажити й перевірити»** (Upload and check). The site checks every file and says «Архів
   цілий» (The archive is intact).
4. Restart the new server:

   ```bash
   docker compose restart syrnykcast
   ```

   or, if it is a plain program with a dinit service:

   ```bash
   sudo dinitctl restart syrnykcast
   ```

5. Sign in to the new site with the **old** owner password: now it is the same site.

At start-up the data from the archive takes the place of the current data, and the new site's current data **does not
disappear**: it moves to a `before-import-…` folder inside the data folder. Once you are sure everything works, delete
that folder; the panel reminds you.

## With commands on the server computer

The archive can be made while the site runs: the program takes a consistent snapshot of the database.

```bash
syrnykcast export --config /etc/syrnykcast/config.toml --out syrnykcast-move.tar
```

With the recordings of streams, straight onto another disk, so they do not take the space twice:

```bash
syrnykcast export --config /etc/syrnykcast/config.toml --recordings --out /mnt/backup/syrnykcast-move.tar
```

Check the archive without changing anything (for example, after copying it to the new computer):

```bash
syrnykcast check-archive syrnykcast-move.tar
```

The data can be moved in only while the server is **stopped**, otherwise the program refuses:

```bash
sudo dinitctl stop syrnykcast
```

```bash
sudo -u syrnykcast syrnykcast import --config /etc/syrnykcast/config.toml syrnykcast-move.tar
```

```bash
sudo dinitctl start syrnykcast
```

## Docker → plain program

Make the archive in the container and take it out of there:

```bash
docker exec syrnykcast syrnykcast export --env --out /data/syrnykcast-move.tar
```

```bash
docker cp syrnykcast:/data/syrnykcast-move.tar .
```

```bash
docker exec syrnykcast rm /data/syrnykcast-move.tar
```

Then continue as in «With commands on the server computer» on the new computer.

## Plain program → Docker

The simplest way is through the new site's panel (see above). Or put the archive into the container under a special name,
and it is applied at the next start:

```bash
docker cp syrnykcast-move.tar syrnykcast:/data/import-pending.tar
```

```bash
docker compose restart syrnykcast
```

## A new site address

If the new site opens at another address (another domain or IP), take a few more steps; after the move the program
reminds you itself if the address changed. The same goes for a site that stays where it is and only gets another domain.

After the first start at the new address the panel's home page shows the card **«Сайт переїхав: де замінити адресу»**
(the site has moved: where to replace the address). It lists only what your site uses: sign-in services, donations, OBS,
programs with a token, pages with your player. Beside each is the new address with a copy button. Tick a line once you
replaced it. The monobank jar is updated by the site itself.

The button **«Перевірити обидві адреси»** (check both addresses) in the same card asks who answers at the new address and
at the old one, and says in words what is wrong: the domain leads nowhere yet, or to another site or a home network, or
there is no certificate. When the site is at home, some routers do not let a computer behind them come in by its own
outside address, so check «did not answer» on a phone without Wi-Fi too.

The same in words:

1. **Sign-in through services.** In the Twitch, Google, GitHub and other apps that viewers sign in through, replace the
   return address (callback) with the new one, for example `https://new-domain/auth/callback/twitch`. Guides for each
   service are in [platforms](platforms/).
2. **OBS.** The stream key moves with the data, but the server address in OBS (the «Server» field) has to change to the
   new one ([obs.md](obs.md)).
3. **Browser notifications about a stream.** Browsers are subscribed to the old address. Viewers who want notifications
   open the new site once and press the bell next to «Follow» again.
4. **Donations** through the callbacks of Donatello, Ko-fi, Buy Me a Coffee and Patreon: paste the new address from the
   service's section of the panel there. While the old one stays, those donations do not show in chat at once.
5. **The domain and HTTPS** are set up on the new computer the same way as during installation
   ([install.md](install.md)).
6. **The old domain** is worth keeping while people still use it. The wizard, `syrnykcast setup`, offers it by itself under
   «Додатково» («Advanced») when you type another domain, and leads visitors to the new one.

## From a home computer to a VPS and back

- **Ports.** On the VPS open the same ports as at home: TCP 80 and 443 for the site and the video port, both UDP
  and TCP (8189 by default). The «Домен і мережа» (Domain and network) section checks them itself.
- **Graphics card.** The new computer may have another graphics card or none at all. Open **Етер → Трансляція** (Stream
  → Broadcast) and press the encoder check: the site picks what works on this hardware.
- **Disk space.** Before moving, the program checks whether there is enough space. If not, it changes nothing and says
  how much to free.
- **Recordings on their own disk.** If the `recordings` folder is a mounted disk or volume, it stays in place: the new
  recordings go into it, and the previous ones into a `before-import-…` folder on the same disk.

## What does not move

- **Recordings of streams**, if you did not tick them. They can also be copied on their own: the `recordings` folder in
  the data folder.
- **The Piper program**: each kind of processor has its own. The voices move; put the program on the new computer the
  same way as on the old one ([tts.md](tts.md)).
- **The settings file** (`config.toml` or the Docker variables): it holds the site address, the ports and the data
  folder. These belong to a particular computer, so the new one has its own.
- **The first setup code** and temporary files: only one computer needs them.
- **The nudity filter model** moves if it was downloaded. If it is not in the archive, download it on the new site with
  the button in «Емоджі» (Emoji).

## Going back

Moving deletes nothing. To bring back the data the new computer had before the move, stop the server and move the
contents of the `before-import-…` folder back into the data folder (in place of the new files), then start the server.

## What can go wrong

- *«Архів пошкоджено: файл … не збігається з описом»* (The archive is damaged: file … does not match its description):
  the file got damaged on the way. Copy or download the archive again. Nothing was changed.
- *«Це не архів перенесення SyrnykCast»* (This is not a SyrnykCast moving archive): another file was chosen.
- *«Архів зроблено новішою версією SyrnykCast»* (The archive was made by a newer version of SyrnykCast): update the
  program on the new computer ([update.md](update.md)) and try again.
- *«На диску замало місця»* (Not enough disk space): free some space; the program says how much is needed.
- *«Сервер SyrnykCast на цьому комп'ютері ще працює»* (The SyrnykCast server on this computer is still running): stop it
  before the `import` command, or use the panel: then the data moves in at the next start.
- *«Не вдалося поставити нові дані на місце поточних»* (The new data could not take the place of the current data):
  the program put everything back as it was. Check the disk space and the permissions of the data folder.
- *After the restart the data is old.* Look at the server log: if the archive could not be applied, it explains why,
  and the `import-pending.tar` archive stays in the data folder for another try.
