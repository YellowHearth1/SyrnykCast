# Installing with Docker or Podman

[Українською](CONTAINERS.uk.md)

SyrnykCast needs no graphics card: OBS encodes the video on your computer. So by default the container runs without NVIDIA
drivers and does not depend on their updates.

## A new server

The simplest is one command from the repository folder: the script checks Docker, the ports and the domain, starts
everything and opens the first setup page with the code already filled in (details in the
[guide](guide/install.md#way-1-docker)).

```bash
deploy/container/start.sh
```

By hand:

```bash
cd deploy/container
```

```bash
cp .env.example .env
```

Put the domain in `.env`, then:

```bash
docker compose up -d --build
```

For Podman:

```bash
podman build -f deploy/container/Containerfile -t syrnykcast:local .
```

```bash
podman compose -f deploy/container/compose.yaml up -d
```

On the router forward TCP 80, TCP 443, UDP 8189 and TCP 8189 to this computer.

## An existing stack with Caddy

1. Build the `syrnykcast:local` image.
2. Add the service from `deploy/container/existing-stack.compose.yaml` to your compose file.
3. Add the site to the Caddyfile:

```caddyfile
stream.example.ua {
	reverse_proxy syrnykcast:8080 {
		flush_interval -1
	}
	handle_errors {
		respond "Server temporarily unavailable" {err.status_code}
	}
}
```

The `handle_errors` block is required: without it Caddy writes failed requests, together with viewers' IP addresses, to
its log. Don't add a `log` directive to the site block.

The `runtime: runc` line matters if `nvidia` is Docker's default: then a driver update does not stop SyrnykCast.

## A graphics card in the container

The `gpu.compose.yaml` file gives the container access to NVIDIA for checking encoders. It needs
`nvidia-container-toolkit`. The server itself does not open the graphics card: only an isolated helper uses it.

Checked on NVIDIA driver 580: the container sees the graphics card, and `h264_nvenc` and `hevc_nvenc` encode
successfully. The FFmpeg in the image is built for an older NVENC API, so outdated drivers don't get in its way.

## Two-factor sign-in

On a site with HTTPS the admin panel opens only after setting up codes in the «Безпека» (Security) section. If the phone
and the recovery codes are lost:

```bash
docker exec syrnykcast syrnykcast reset-2fa --env
```

## First setup only on this computer

The owner cannot be created over the internet. The service opens a separate local port 8081, and Compose publishes it
only on `127.0.0.1`. Caddy does not lead to this port.

The `start.sh` script opens the first setup page itself. Otherwise the command shows the link with the code already in it
(for Podman, `podman exec`):

```bash
docker exec syrnykcast syrnykcast setup-link
```

Open it on the server computer. Once the owner has been created, the command shows the admin panel's address. The code
itself is in the `/data/setup-code` file and has 32 letters and digits. The `%` sign that zsh shows after it is not part of
the code, but the site rejects it anyway. The admin panel works at the same place: <http://localhost:8081/admin>. If port
8081 was taken, the script chose another one and wrote it to `SYRNYKCAST_LOCAL_PORT` in the `.env` file. Owner sign-in
through the public address is closed until you allow it in the «Безпека» (Security) section, and that needs two-factor
sign-in.

## Emoji from a folder

The command takes all PNG, GIF, WebP and JPEG files from a folder, compresses them the same way as the admin panel and
adds them to the chat. The names come from the file names: `BONKTHESTREAMER-4x.gif` becomes `:BONKTHESTREAMER_4x:`.
Existing emoji are not replaced, so the command can be repeated.

Without a container:

```bash
syrnykcast import-emoji --config /etc/syrnykcast/syrnykcast.toml ~/emoji
```

In Docker the folder has to be shown to the container. The simplest is a one-off container with the same data volume:

```bash
docker run --rm -e SYRNYKCAST_BASE_URL=https://stream.example.ua -v FOLDER_syrnykcast_data:/data -v ~/emoji:/import:ro syrnykcast:local import-emoji --env /import
```

Checked on 18 November 2026 on a copy: 498 files (72 MB) became 498 emoji of 9.5 MB in 45 seconds; a second run adds
nothing.
