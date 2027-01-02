# Backups

[Українською](backup.uk.md)

> **The server makes backups by itself**: once a day, without stopping the site, and one more before an update that changes
> the database. The owner panel → «Сайт і безпека» (Site and security) → «Резервні копії» (Backups) shows them, downloads
> them and brings the site back to any of them. The three newest stay.

## Backups the server makes

A copy is the same archive as in [moving the site](moving.md): the database, the keys, the RTMPS certificate, the Piper
voices and the clips shown on the site. The server compares every file with the original after writing. Recordings of
streams go along only if you tick them, since they take the most room.

- **How often and how many:** 1 to 30 days between copies, 1 to 30 copies kept. An older copy is deleted only when the
  new one is ready. During a stream the copy waits until the stream ends, a day at most.
- **Before an update:** when a new version changes the database, the server first makes a copy marked «перед оновленням»
  (before the update). The two newest of these stay.
- **If a copy fails** (not enough room, the disk is not connected), the reason is shown here and on the home page of the
  panel, the webhook «Нагадування безпеки» (Security reminder) tells it, and the server tries again in 6 hours.
- **If the database is damaged:** the server checks all of it before every copy. When it is damaged, there is no new copy,
  but the earlier, good ones stay. This happens when the power goes out suddenly or a disk is dying: check the disk and
  restore the newest copy. If the server does not even start because of it, its log explains that and has the command that
  brings the newest copy back.
- **To restore:** press «Відновити» (Restore) at the copy and restart the server. The database, the keys, the certificate
  and the clips on the site go back to the state of the copy, and the ones from before the restore go to the
  `before-import-…` folder next to it, so nothing is lost. Recordings of streams, the other copies and the Piper program
  stay in their places; recordings made after the copy stay on the list too, but without the «Зберегти назавжди» (Keep forever) mark.

By default the copies lie in `backups` inside the data folder, on the same disk as the site. That helps after a mistake or
a bad update, but not after the disk breaks. So put them on another disk: in the server's settings file (`config.toml`)
add `backup_dir = "/srv/backup-disk/syrnykcast"` with your own folder and restart the server. For a systemd service allow
the folder too, as for [clips on another disk](recordings.md): `ReadWritePaths=` and `RequiresMountsFor=`. In Docker
uncomment the two lines about `/backups` in `compose.yaml`; the folder must belong to user 10001:
`sudo chown 10001 /srv/backup-disk/syrnykcast`. Or download a copy to your own computer from time to time.

A copy holds the key that opens every saved password of the services: whoever has the file has the whole site. A person
who deleted their account stays in the older copies until those are deleted.

## By hand

The moving archive does the same by hand: the owner panel → «Перенесення сайту» (Moving the site) → «Завантажити архів»
(Download the archive), or the `syrnykcast export` command (add `--recordings` for the recordings of streams). See
[moving.md](moving.md). You can also copy the files themselves.

Everything important lives in one data folder:

| File | What is in it |
|---|---|
| `syrnykcast.db` | people, chat, settings, emoji, rewards, encrypted keys |
| `secret.key` | the key the secrets in the database are encrypted with |
| `clips/kept` | clips shown on the site (unless you chose another disk for them) |
| `recordings` | recordings of streams |
| `rtmps`, `piper` | the RTMPS certificate and the Piper voices |
| `syrnykcast.db-wal`, `syrnykcast.db-shm` | the database's service files, may appear while it runs |

**Keep `syrnykcast.db` and `secret.key` together.** Without `secret.key` the program cannot read the saved tokens and
service keys. A backup gives full access to the site, so keep it where nobody else has access.

When making a backup, stop the server: then the database does not change in the middle of copying. It takes a few
seconds.

## Docker

Run the commands in the folder with your compose file. Remember the container:

```bash
id=$(docker compose ps -aq syrnykcast)
```

Stop the server:

```bash
docker compose stop syrnykcast
```

Save the data folder into one file:

```bash
docker cp "$id:/data" - > "syrnykcast-$(date +%F).tar"
```

Start the server again:

```bash
docker compose start syrnykcast
```

### Restoring in Docker

First make a fresh backup of the current state, as described above. The next steps **delete the server's current
data**.

Find out the volume's name:

```bash
volume=$(docker inspect "$id" --format '{{range .Mounts}}{{if eq .Destination "/data"}}{{.Name}}{{end}}{{end}}')
```

Remove the container and the volume:

```bash
docker compose rm -sf syrnykcast
```

```bash
docker volume rm "$volume"
```

Create an empty container without starting it:

```bash
docker compose up --no-start syrnykcast
```

Point the variable at the new container:

```bash
id=$(docker compose ps -aq syrnykcast)
```

Put the data back, giving your own backup file:

```bash
docker cp - "$id:/" < syrnykcast-2026-11-19.tar
```

Start the server:

```bash
docker compose start syrnykcast
```

## Plain program with a dinit service

The data lives in `/var/lib/syrnykcast`.

```bash
sudo dinitctl stop syrnykcast
```

```bash
sudo tar -C /var/lib -czpf "$HOME/syrnykcast-$(date +%F).tar.gz" syrnykcast
```

```bash
sudo dinitctl start syrnykcast
```

### Restoring

Stop the service:

```bash
sudo dinitctl stop syrnykcast
```

Set the current data aside without deleting it:

```bash
sudo mv /var/lib/syrnykcast "/var/lib/syrnykcast.old-$(date +%s)"
```

Unpack the backup, giving your own file:

```bash
sudo tar -C /var/lib -xzpf "$HOME/syrnykcast-2026-11-19.tar.gz"
```

```bash
sudo dinitctl start syrnykcast
```

## How often

Make a backup before every update and from time to time after changing settings. Keep at least one backup off this
computer. Try restoring now and then: a backup that was never restored guarantees nothing yet.
