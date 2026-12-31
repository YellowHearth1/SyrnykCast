# Streaming without a static IP address

[Українською](no-static-ip.uk.md)

Not every provider gives a static IP address, and some don't give even a public one (CGNAT). The setup wizard
(`syrnykcast setup`) finds out your case itself: press **Check**, and a **Recommended path** line appears in the results.
Below is what to do in each case.

If the server does not have to stay at home, the simplest is to take a [rented VPS](vps.md): it already has a public
static address, and nothing on this page will be needed.

| Line in the wizard | What it means | What to do |
|---|---|---|
| Recommended path: directly | the public address does not change | [installation](install.md) as usual |
| Recommended path: dynamic DNS | the address is public, but changes | [dynamic DNS](#public-but-changing-address-dynamic-dns) |
| Recommended path: your own VPS or Cloudflare Tunnel | there is no public address | [without a public address](#no-public-address-cgnat) |
| Path not determined | the router did not answer the wizard | compare the addresses yourself, as the wizard suggests |

For the wizard to find out your case, leave **Find out my public address through ipify.org and icanhazip.com** ticked.

## Public but changing address: dynamic DNS

No go-between is needed here: the domain points straight to your computer, and the domain's record is updated when the
provider gives a new address. Viewers still connect directly, and video works fully.

SyrnykCast updates the record itself. Two DNS services are supported: Cloudflare (if the domain is already there) and the
free non-profit deSEC (names in the `dedyn.io` domain).

### Step 1. The DNS service token

**Cloudflare.** Open the Cloudflare panel → **My Profile** → **API Tokens** → **Create Token**, choose the **Edit zone
DNS** template, choose your domain in **Zone Resources** and press **Continue to summary** → **Create Token**. Copy the
token shown: Cloudflare shows it only once. The domain's A record must be in **DNS only** mode (a grey cloud). If there is
no record yet, the server creates it itself, straight away in DNS only mode.

**deSEC.** Sign up at [desec.io](https://desec.io), create a free name in the `dedyn.io` domain (or add your own domain),
open **Token Management** and create a token.

### Step 2. The wizard

1. Start the wizard (`syrnykcast setup`), choose **With your own domain, for viewers on the internet** and type the
   domain.
2. Tick **My public IP address changes**. If the wizard found a changing address itself, it ticks it after **Check**.
3. Choose the **DNS service** and paste the token into the **Token of the DNS service** field. The token is kept
   encrypted; it does not go into the settings file.
4. Press **Check**, then **Save and apply**, and start the server.

After start-up the server finds out its outside address every five minutes (from the computer itself, from the router or
from two address-checking services) and, when it changed, writes the new one into the domain's A record. The computer
and a router that answers such questions (NAT-PMP) are asked every 30 seconds, and when the connection to Twitch or
YouTube is back after the internet was away, the address is checked at once. The state shows in the admin panel:
**Домен і мережа** (Domain and network) → **Динамічний DNS** (Dynamic DNS).

At Cloudflare the server gives the record a time to live (TTL) of 1 minute instead of «Auto», which means 5 minutes: for
that long viewers may still go to the old address. If you chose another time yourself, the server leaves it.

| What the admin panel shows | What to do |
|---|---|
| «служба DNS не прийняла токен» (the DNS service did not accept the token) | make a new token (step 1) and paste it in the wizard |
| «у цьому обліковому записі Cloudflare немає домену» (this Cloudflare account has no domain) | the token was made in another account or not for this domain |
| «запис … іде через проксі (помаранчева хмарка)» (the record … goes through the proxy, an orange cloud) | in the Cloudflare panel switch the record to **DNS only**. The server does not change such a record itself: through the proxy Cloudflare would see your viewers without your consent, and the video would not get through |
| «кілька записів A» (several A records) | leave one A record for the domain |
| «Роутер отримав службову адресу провайдера (CGNAT)» (the router got the provider's internal address, CGNAT) | dynamic DNS does not help here; see [without a public address](#no-public-address-cgnat) |

Video also follows the new address without restarting the server. As soon as the server notices the change (usually within
half a minute, at most five minutes), viewers who connect get the video at the new address, even while the A record is still updating. Those who
were already watching lose the connection together with the old address; the viewer page reconnects by itself. OBS may
also need reconnecting after the address change: **Stop Streaming** → **Start Streaming**.

You can do without SyrnykCast too: the DDNS feature of the router itself also updates the record. For deSEC, choose
«Custom» or «dyndns2» on the router's DDNS page: server `update.dedyn.io`, user name the domain, password the token. Then
don't tick **My public IP address changes** in the wizard.

## No public address (CGNAT)

Your connection cannot be reached from outside, even with ports open. There are three ways.

1. **Ask the provider for a public address.** It is often a separate inexpensive service. It is the best option:
   everything works directly.
2. **Your own VPS relay.** You rent a VPS for a few euros a month, the home computer connects to it over WireGuard by
   itself, and the VPS forwards viewers home. Everything works, video included, and nobody in between decrypts the
   traffic. How to set it up is [below](#your-own-vps-step-by-step).
3. **Cloudflare Tunnel.** Free, but Cloudflare decrypts the traffic and sees your viewers. The site, the chat and OBS from
   the home network work. **Viewers outside the home network don't get video yet:** it travels separately, over UDP,
   and a Cloudflare tunnel does not carry UDP. Video needs a VPS or IPv6 from the provider.

### Your own VPS step by step

Any VPS with Linux and a public IPv4 address will do (Debian, Ubuntu, Fedora or Arch). The VPS provider sees the viewers'
addresses, like any internet provider, but not the contents: only your computer decrypts HTTPS and video. The site sees
the viewers' real addresses, so blocking by country and bot protection work as always.

1. Rent a VPS and copy its IPv4 address from the provider's panel.
2. In the domain registrar's panel put this address in the domain's A record.
3. Install WireGuard on this computer: `sudo pacman -S wireguard-tools`.
4. Start the wizard (`syrnykcast setup`), choose **With your own domain through your own VPS**, type the domain and the
   **VPS address**, press **Check**, then **Save and apply**.
5. The wizard shows a **Script for the VPS**. Connect to the VPS (the `ssh` command from the provider's email or panel),
   sign in as root, press **Copy the script**, paste it into the VPS terminal and press Enter. The script installs
   WireGuard and nftables itself if they are missing, and starts the tunnel (after a VPS reboot too). The script holds
   the VPS's secret key: don't send it to anyone.
6. On this computer run the one command the wizard showed (`sudo sh '…/install-home.sh'`). It puts the tunnel file in
   `/etc/wireguard`, installs a service for dinit, OpenRC or systemd and brings the tunnel up. After every reboot the
   tunnel comes up by itself. If you changed something in the wizard, run the command again.
7. If the VPS provider's panel has a firewall, open UDP 51820, TCP 80, TCP 443 (or your HTTPS port) and the video port,
   UDP and TCP, there. TCP on the video port is for viewers whose network blocks UDP.
8. Press **Check** in the wizard: the line **The tunnel to the VPS is up** means everything is connected. Start the
   server.

After start-up the tunnel's state shows in the owner panel, in the **Домен і мережа** (Domain and network) section: the
**Тунель до VPS** (Tunnel to the VPS) card says whether the tunnel is up and what to do when it is not.

How it works: the VPS forwards TCP 80, the HTTPS port and the video port (UDP and TCP) into the tunnel without changing the viewers'
addresses. At home, answers from the tunnel address (`10.66.66.2`) go back through the VPS, and the rest of the
computer's traffic goes as always, past the VPS. So the video listens on the tunnel address, and without the tunnel the
server does not start (it says what to do).

| What you see | Cause | What to do |
|---|---|---|
| The server says «тунель до VPS не піднято» (the tunnel to the VPS is not up) | the tunnel has not come up yet, or the command from step 6 was not run | run the command from step 6; the site's service retries starting by itself in a few seconds |
| The wizard: «The domain does not point to the VPS yet» | the domain's A record points to another address | change the A record to the VPS's address |
| The tunnel does not come up | the VPS firewall closes UDP 51820, or the script was not run | open the port in the VPS provider's panel and run the script again |
| The site opens, no video | the video UDP port is closed in the VPS firewall | open it in the VPS provider's panel |

This way has not been tried on a real VPS yet.

### What Cloudflare sees

Cloudflare decrypts the connection on its servers. It sees your viewers' IP addresses, the pages they open and the chat
messages. That is, you give up part of your viewers' privacy. So:

- before turning it on, the wizard shows this warning and asks you to tick a box;
- viewers see a calm note at the bottom of the main page, and an explanation on the privacy page;
- it does not concern other SyrnykCast sites: your site and your browser reach them directly, not through Cloudflare,
  and your site tells others (in its state, the `proxy` field) that it works through a go-between.

The country check keeps working: behind the tunnel the site takes the visitor's country from Cloudflare's header, but
only for requests that came through your own `cloudflared`.

### Cloudflare Tunnel step by step

You need your own domain (it is bought from a registrar). The button names below are from Cloudflare's documentation as of
December 2026; the Cloudflare panel is in English.

**1. Account.** Open [dash.cloudflare.com/sign-up](https://dash.cloudflare.com/sign-up), enter an email and a password,
confirm the email with Cloudflare's message.

**2. The domain in Cloudflare.** On the panel's main page press **Add a domain**, enter the domain and choose the
**Free** plan. Cloudflare shows two name server addresses (nameservers). Go to your domain registrar's panel and replace
the name servers with these two. The change takes from a few minutes to a day; when it is through, Cloudflare marks the
domain as **Active**.

**3. The cloudflared program.** Install it in a terminal:

```bash
sudo pacman -S cloudflared
```

**4. The tunnel.** In the Cloudflare panel: **Networking → Tunnels → Create a tunnel**. Give it a name, for example
`syrnykcast`, and press **Create Tunnel**. Cloudflare shows an install command with a long string starting with `eyJ`.
**Don't run it**: copy the whole command. Keep the tab open.

**5. The SyrnykCast wizard.** Run `syrnykcast setup`, choose **With your own domain through Cloudflare Tunnel**, give
the domain (for example `stream.example.ua`), read the warning and tick the box. Paste the copied command into the
**Tunnel token** field whole: the wizard takes the token from it itself and keeps it encrypted. Press **Check**, then
**Save and apply** and **Start the server**. The server starts `cloudflared` itself; the router and the firewall need no
setting up.

**6. The route.** Go back to the Cloudflare tab: the tunnel should become **Healthy**. Press **Continue** (or open the
tunnel and the **Routes** tab), then **Add route → Published application**. Fill in:

- **Subdomain** and **Domain**: your domain (for `stream.example.ua`: subdomain `stream`, domain `example.ua`);
- **Service URL**: the address the wizard shows, for example `http://localhost:8082`. No other address will do: the
  server opens only this port for Cloudflare.

Save the route.

**7. The visitor's country.** For the country check to see the country from Cloudflare's data: choose the domain, the
**Network** section, turn on **IP Geolocation**. Without it the site still checks the visitor's address against its own
database.

**8. Check.** From a phone over mobile internet open your domain: the site and the chat should open, with the note about
Cloudflare at the bottom of the main page. Then [connect OBS](obs.md) and start streaming. Viewers in your
home network get the picture; from outside, only once there is a VPS or IPv6.

### If the tunnel does not work

| What you see | Cause | What to do |
|---|---|---|
| The wizard: «cloudflared not found» | the program is not installed | `sudo pacman -S cloudflared` and **Check** again |
| The wizard: «This does not look like a tunnel token» | not everything was copied, or the wrong thing | copy Cloudflare's install command whole |
| The tunnel in Cloudflare does not become **Healthy** | the server is not running, or the token was revoked | start the server from the wizard; in Cloudflare make a new token (**Add a replica**) and paste it |
| Error 502 instead of the site | the route has the wrong **Service URL** | put in the address the wizard shows |
| The site opens, no video from outside | the tunnel does not carry UDP | see way 2 (your own VPS) |

## What not to do

- A **Quick Tunnel** (`trycloudflare.com`) without an account does not suit: the site's address changes with every
  start, and Cloudflare intends it only for tests.
- SyrnykCast does not let video through Cloudflare over HTTP: Cloudflare's terms allow it to limit an account that serves
  video through its network without paid services.

Details and sources are in [RESEARCH.md](../RESEARCH.md), the «Streaming without a static IP address» section.
