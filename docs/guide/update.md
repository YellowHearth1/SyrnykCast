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

If the old version does not work with the updated database, restore the backup made before the update.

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

## After the update

Open the site, the settings and the `/check` page from a phone over mobile internet. A viewer's browser picks up the new
version of the pages by itself.
