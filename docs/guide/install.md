# Installation

[Українською](install.uk.md)

SyrnykCast runs on Linux only. OBS encodes the video and the server only forwards it, so the server needs no powerful
graphics card.

## What to prepare

- A computer or VPS with Linux. The simplest is a rented VPS: [step by step from renting to the first stream](vps.md).
- A domain, if viewers will come from the internet. You don't need one to try it on your own computer.
- A public IP address. If it changes or the provider uses CGNAT, see [streaming without a static IP
  address](no-static-ip.md).
- OBS Studio. OBS 30 and newer have WHIP; several qualities need OBS 32.1 or newer.

## Way 1. Docker

This way leaves the rest of the system alone. Open a terminal in the repository folder and run one command:

```bash
deploy/container/start.sh
```

The script does everything in turn and says at each step what it found:

1. **Docker.** It checks whether Docker is installed, whether the service runs and whether your user can reach it. If
   not, it shows a ready command that fixes it, for example `sudo pacman -S --needed docker docker-compose`.
2. **Domain.** It asks only for the site's domain. You can paste a full address with `https://`: the script removes the
   extra parts itself. It also checks whether the domain already points to an address, whether that address is on the
   internet and not in a home network, and whether it is this very server (when it has its own public address, as a VPS
   does).
3. **Ports.** If another web server already took TCP 80 or 443, the script stops and suggests how to connect SyrnykCast
   to it. A taken port for video or for the owner pages it replaces with a free one itself.
4. **Build and start.** The first build takes long, up to half an hour on an ordinary computer, and needs the internet,
   about 8 GB of free disk space and enough memory. If space or memory is short, the script says so before the build
   starts and shows commands that add a swap file.
5. **First setup.** The script opens the first setup page in the browser with the code already filled in: all that is
   left is to type a name and a password.

At the end the script says which ports to forward on the router: TCP 80, TCP 443, UDP 8189 (or another UDP port if
8189 was taken) and TCP on the same number. On a VPS it reminds you about the firewall in the provider's panel instead,
and for firewalld it shows the commands that open these ports. The video TCP port is for viewers whose network blocks
UDP, such as some office and mobile networks: without it everyone else still gets the video. If you work on a VPS over SSH, the script shows an
`ssh -L …` command with which the first setup page opens in your own browser.

To update SyrnykCast, get the new version (for example, `git pull`) and run the same command again. The data stays in
the Docker volume, and the script takes the domain and the ports from the `deploy/container/.env` file, where it wrote
them the first time. The script keeps the previous version as `syrnykcast:before-update`, so that you can
[go back](update.md#rolling-back-in-docker) to it. It removes the leftovers of older SyrnykCast builds (about 4 GB each)
itself; it does not touch other Docker images.

Without the script, by hand, and also for Podman or a stack that already has Caddy, open the [detailed container
instructions](../CONTAINERS.md).

## Way 2. Plain program

On Arch or Artix install the needed packages:

```bash
sudo pacman -S --needed caddy ffmpeg rust cmake clang
```

Check whether the computer has enough memory and space for the build, where the domain points and what is going on with
the firewall. The script changes nothing and shows a ready command for each problem:

```bash
scripts/check-host.sh --domain stream.example.ua
```

Build the program in the repository folder:

```bash
cargo build --release -p syrnykcast
```

Start the wizard:

```bash
target/release/syrnykcast setup
```

A page on your computer opens in the browser. The wizard goes through four steps:

1. **Where the site will run.** Choose your own domain or the «Only on this computer, to try it out» mode. For a domain,
   it is enough to paste the site's address, even a full one with `https://`: the wizard removes the extra parts itself.
   The wizard has already chosen free ports; they, like the «Old domain» for moving, are hidden in the «More: moving and
   ports» section and are rarely needed.
2. **The check result.** The wizard checks the domain, the ports and the address, and explains what to fix. If a port
   is in the way, the «More» section opens by itself.
3. **Applying.** It saves the settings. For Caddy and the firewall the system asks for the administrator password.
4. **Start.** A button starts the server, and the «Create the owner's account» button opens the first setup page with
   the code already filled in.

The wizard does not set up the router. Forward TCP 80, TCP 443 and the chosen video port, UDP and TCP, by hand. How to do that is
written on the `/help` page.

## The dinit service

To have the server start with the system, use the ready file `deploy/dinit/syrnykcast`. The Arch package puts it in
`/etc/dinit.d`, and expects the settings in `/etc/syrnykcast/config.toml`. An example is in
`deploy/syrnykcast.example.toml`.

When the settings file is ready, enable the service:

```bash
sudo dinitctl enable syrnykcast
```

## The data folder on a separate disk

The data folder (`data_dir` in `config.toml`) can live on another disk of this computer: a second internal or external
disk or a USB stick. A **network disk** (NFS, Samba, sshfs, rclone and so on) does not suit the data folder: the site's
database, which also holds the emoji, stickers and settings, is SQLite in WAL mode, which needs shared memory on one
computer; over a network the database may get damaged. So with the data folder on a network disk the server does not
start and says what happened. A network disk suits [backups](backup.md).

If the separate disk is not mounted, an empty folder on the system disk is left in its place. So that the site does not
start empty there and fill up the system disk, the server checks the disk before starting and, if it is missing, does
not start and says:

> Тека даних … лежить на окремому диску …, але цей диск зараз не підключено. (The data folder … is on a separate disk
> …, but that disk is not mounted now.)

The server checks the disks listed in `/etc/fstab` and the USB sticks the desktop mounts in `/run/media/<user>/` and
`/media/`. Mount the disk and start the server again:

```bash
sudo mount /mnt/stream
```

```bash
sudo dinitctl start syrnykcast
```

To have the disk mounted by itself after the computer is switched on, add it to `/etc/fstab` with the `nofail` option:
then the computer boots without the disk too, and the server does not start while the disk is missing. In Docker the
data folder is the container's volume, so this check changes nothing there.

The owner panel → **Сайт і безпека → Перенесення сайту → «Диск з даними сайту»** (Site and security → Moving the site →
The site's data disk) shows where the data folder is and how much is free there, and the **«Перевірити швидкість
запису»** (Check the write speed) button writes a 32 MB test file and deletes it. Less than 20 MB/s is slow (that happens
with a USB 2 stick or a network disk): emoji, stickers, clips and the database will lag.

The same without the panel, in a terminal: the command checks the settings file, whether the disk is mounted, how much
is free there and how fast it writes. It does not create the data folder.

```bash
syrnykcast check --config /etc/syrnykcast/config.toml
```

## Free the computer for a stream

If other services run in Docker on the same computer and the game and OBS need all its power, run this before the
stream:

```bash
deploy/container/stream-mode.sh
```

The script stops every container except SyrnykCast and waits. After the stream press Enter (or Ctrl+C), and it starts
exactly the containers it stopped. Say what else stays running like this: `--keep "caddy db"` (container names
separated by spaces). Check without changes with `--dry-run`. If SyrnykCast is installed as a plain program, not in
Docker, `--whole-docker` stops Docker itself too (it asks for the `sudo` password). If the computer shut down in the
middle of a stream, `deploy/container/stream-mode.sh --restore` starts what was stopped.

## What next

Open [the first run](first-run.md).
