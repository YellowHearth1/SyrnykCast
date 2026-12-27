# Backups

[Українською](backup.uk.md)

> The simplest backup is the moving archive: the owner panel → «Перенесення сайту» (Moving the site) → «Завантажити
> архів» (Download the archive), or the `syrnykcast export` command. It can be made without stopping the site, and it is
> checked byte for byte. Recordings of streams go along if you tick them in the panel or add `--recordings` to the
> command. See [moving.md](moving.md).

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
