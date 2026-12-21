# Router security

[Українською](router-security.uk.md)

A SyrnykCast site at home works only when the router lets a few ports through to the computer. This section says which
ones, which ones never to open, and what to check in the router itself (В-375). It does not replace your router's manual:
menu names differ between models.

## Ports SyrnykCast listens on

| Port | Protocol | What for | Forward on the router? |
| --- | --- | --- | --- |
| 80 | TCP | Caddy: the first request and getting the certificate | yes |
| 443 | TCP | Caddy: the site over HTTPS | yes |
| 8189 | UDP | video for viewers (WebRTC) | yes |
| 8189 | TCP | the same video for networks without UDP | yes, recommended |
| 8080 | TCP | the site itself for Caddy, on this computer only (`bind`) | **no** |
| 8081 | TCP | the owner's pages and first setup, on this computer only (`local_bind`) | **no** |
| 8082 | TCP | the door for a Cloudflare tunnel, on this computer only, when the tunnel is on | **no** |

If the installer chose another video port because 8189 was taken, forward that one: it is in `media.udp_bind` of the
settings file and at the end of the installer's output. Ports 8080–8082 move together with `bind`.

A site behind a tunnel (Cloudflare) or a VPS needs no forwarding on the home router at all: see
[streaming without a static IP address](no-static-ip.md).

## How to compare with what is open

1. On the computer with the site run `ss -tulpn` (with `sudo` to see program names). Ports 8080–8082 must listen on
   `127.0.0.1`, not on `0.0.0.0`. In Docker port 8080 is not published at all (only Caddy talks to it, inside the
   containers' network), and 8081 only on the host's `127.0.0.1`.
2. In the router open port forwarding (Port Forwarding, Virtual Server, NAT). Only the lines from the table above should
   be there, each to the address of the computer with the site. Remove an extra line you don't remember.
3. From a phone with Wi-Fi off open `https://your-domain/check`: the page checks the site and the video from outside.

## What never to forward

- Ports 8080, 8081 and 8082: the owner's pages open only from this computer precisely so that the password and the first
  setup are not reachable from the internet.
- SSH (22) and remote desktop, unless they are needed from outside. When SSH is needed, allow sign-in with a key only.
- The router's own panel.

## What to check in the router

- **The admin password** is changed from the factory one to a long one of your own.
- **Remote management** (management from the WAN) is off: the router's panel opens only from the home network.
- **The router's own Telnet, FTP and SSH** are off on the internet side. Some routers turn them on for the provider; if
  they cannot be turned off, ask the provider why they are there.
- **UPnP** is off, or you know which programs open ports through it. SyrnykCast does not need UPnP.
- **WPS** is off: its PIN is easy to guess.
- **The firmware** is up to date. If the model has had no updates for a long time, consider a new router.
- **A guest network** for guests and smart devices, so they don't see the computer with the site.

## If something goes wrong

- The site does not open from outside: check the 80 and 443 lines and [troubleshooting](troubleshooting.md).
- The site opens but the video does not: check UDP 8189 (and TCP 8189) and the same number in the settings.
- After changing the router the computer's address changed: reserve it for the computer (DHCP reservation) and update the
  forwarding lines.
