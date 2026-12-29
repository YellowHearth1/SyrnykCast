# Updating and rolling back

[Українською](update.uk.md)

Before an update that changes the database the server makes a [backup](backup.md) by itself; still, keep one of your own
on another disk. A new version may add tables to the database, and an old one will know
nothing about them.

The panel's home page says when a new version is out. [CHANGELOG.md](../../CHANGELOG.md) tells what changed.

## Docker

If the server was started with the `deploy/container/start.sh` script, get the new version (for example, `git pull`)
and run the same script in the root of the repository:

```bash
deploy/container/start.sh
```

Before building, the script itself tags the current image as `syrnykcast:before-update`, so rolling back is the same as
below, in the `deploy/container` folder. The script takes the domain and the ports from `deploy/container/.env` and asks
nothing.

Without the script, run the build commands in the root of the repository. Tag the current image so there is something to
go back to:

```bash
docker tag syrnykcast:local syrnykcast:before-update
```

Build the new image:

```bash
docker build -f deploy/container/Containerfile -t syrnykcast:local .
```

In the folder with the compose file, restart only this service:

```bash
docker compose up -d --no-deps syrnykcast
```

Check the state. After a few seconds the service's line should say `healthy`:

```bash
docker compose ps syrnykcast
```

### Rolling back in Docker

Bring back the old image:

```bash
docker tag syrnykcast:before-update syrnykcast:local
```

```bash
docker compose up -d --no-deps syrnykcast
```

If the new version changed the database, the old one does not start: it knows nothing of the new tables and would write
into them wrongly. The service's log (`docker compose logs syrnykcast`) says so and shows a ready command with the backup
made before the update, for example:

```bash
docker compose stop syrnykcast && docker compose run --rm syrnykcast import /data/backups/before-update-1767000000000.tar && docker compose up -d syrnykcast
```

The site goes back to its state before the update. The database with everything that happened after it (messages,
donations, purchases) goes to the `before-import-…` folder; recordings of streams and the other copies stay in place. To
keep those events, it is better to install the newer version again.

## Plain program

Build the new version in the root of the repository:

```bash
cargo build --release -p syrnykcast
```

Keep the old program:

```bash
sudo cp /usr/bin/syrnykcast /usr/bin/syrnykcast.old
```

Stop the service, replace the file and start it:

```bash
sudo dinitctl stop syrnykcast
```

```bash
sudo install -m755 target/release/syrnykcast /usr/bin/syrnykcast
```

```bash
sudo dinitctl start syrnykcast
```

### Rolling back

```bash
sudo dinitctl stop syrnykcast
```

```bash
sudo mv /usr/bin/syrnykcast.old /usr/bin/syrnykcast
```

```bash
sudo dinitctl start syrnykcast
```

If the new version changed the database, the old one does not start and shows in the log the command that brings back the
backup made before the update. Run it as the service's user while the server is stopped, for example:

```bash
sudo -u syrnykcast syrnykcast import --config /etc/syrnykcast/config.toml /var/lib/syrnykcast/backups/before-update-1767000000000.tar
```

What goes back and what stays is described above, under rolling back in Docker.

### An old version on a newer database

When you must go back at once and cannot lose the latest events, the old version can also run on the newer database: with
the environment variable `SYRNYKCAST_NEWER_DATABASE=1` (for systemd, the line `Environment=SYRNYKCAST_NEWER_DATABASE=1` in
the service; in Docker, the line `SYRNYKCAST_NEWER_DATABASE: "1"` in the `environment` section of `compose.yaml`). Some
sections may not work. Remove the variable as soon as you install the newer version again.

## After the update

Open the site, the settings and the `/check` page from a phone over mobile internet. A viewer's browser picks up the new
version of the pages by itself.
