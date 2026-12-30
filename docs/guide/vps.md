# A site on a rented VPS

[Українською](vps.uk.md)

A rented VPS (a virtual server in a data centre) is the simplest way to a streaming site. A VPS already has a public
static IP address, and there is no router, no port forwarding and no address shared by the provider (CGNAT). The tunnels
from [streaming without a static IP address](no-static-ip.md) are needed only by those who keep the
server at home.

The way from renting to the first stream is seven steps. Each step has an easy way and, next to it, a manual one: with
it you can do the same yourself, or see what has already been done when something stopped working.

> This way has not been tried on a real VPS yet. The scripts' checks passed on an ordinary computer with Linux.

## 1. Which VPS to choose

| What | How much | Why |
|---|---|---|
| Memory | 4 GB, or 2 GB and a swap file | The program is built on the VPS itself. The biggest build step took 2.7 GB of memory, and the linker and the system need room too, so the script asks for 4 GB in total. If there is less RAM, it shows commands that add swap. |
| Processor | 2 vCPU | The server only forwards video and hardly loads the processor. The cores decide how long the program takes to build: on two cores of an ordinary computer the first build took 15 minutes; it was not measured on a VPS, and its cores are usually slower. |
| Disk | from 25 GB | A Docker build needs about 8 GB of free space; the rest is the system, swap and stream recordings. |
| Traffic | by the number of viewers | Each viewer gets their own copy of the video. A 6 Mbit/s stream for 20 viewers is 120 Mbit/s and about 54 GB an hour. The connection must be no slower, and the monthly traffic limit should have room to spare. Viewers on a lower quality use less. |
| IP address | a public IPv4 | IPv6-only plans are cheaper, but viewers without IPv6 cannot open such a site. |
| Country | closer to the viewers | The closer the server, the smaller the delay. For viewers in Ukraine, data centres in Ukraine or neighbouring EU countries suit. Don't take a VPS in muscovy or from muscovite providers. |
| System | Debian 13 or Ubuntu 24.04 | Nearly all providers offer them. Another Linux with Docker will do too. |
| Graphics card | not needed | OBS encodes the video on your computer. |

**Easy.** Take a plan by the table. The installation script checks the rest itself at step 4.

**By hand.** You can see that you got exactly such a VPS after signing in over SSH (step 3):

```bash
free -h
```

```bash
nproc
```

```bash
df -h /
```

The first command shows memory and swap, the second the number of cores, the third the free disk space. Or one command
from the SyrnykCast folder that compares everything with what is needed and suggests what to fix:

```bash
scripts/check-host.sh
```

## 2. The domain

**Easy.** In the domain registrar's panel create an **A** record: the name is a subdomain for the site (for example,
`stream`) or `@` for the domain itself, the value is the VPS's IPv4 address from the provider's email. Leave the other
fields as they are. A new record takes effect in a few minutes, rarely in a few hours. The installation script itself
checks that the domain points to this very VPS.

**By hand.** On the VPS or any computer with Linux:

```bash
getent ahostsv4 stream.example.ua
```

The answer must contain the VPS's address. If the domain also has an **AAAA** record with an old address, delete it or put
the VPS's IPv6 address there: otherwise some viewers will reach the old address.

## 3. Signing in over SSH

**Easy.** The provider sends the VPS's address, a user name (often `root`) and a password. On your computer open a
terminal (on Windows, PowerShell) and run:

```bash
ssh root@203.0.113.7
```

Put your VPS's address in place of `203.0.113.7`. The first time SSH asks whether to trust the server: type `yes`. Then
enter the password (the characters are not shown while typing).

**By hand, more reliable.** Sign in with a key instead of a password. On your computer make a key and pass it to the VPS:

```bash
ssh-keygen -t ed25519
```

```bash
ssh-copy-id root@203.0.113.7
```

After that `ssh root@203.0.113.7` lets you in without a password. Many providers let you paste a key already when
renting.

## 4. One installation command

**Easy.** On the VPS install Docker following [Docker's instructions for Debian](https://docs.docker.com/engine/install/debian/)
or [for Ubuntu](https://docs.docker.com/engine/install/ubuntu/), and `git`. Put the SyrnykCast folder on the VPS
(`git clone` from the repository's address) and in it run one command with your domain:

```bash
deploy/container/start.sh --domain stream.example.ua
```

The script checks the VPS itself and for each problem says what happened and which command to run:

| The script says | What it means | What to do |
|---|---|---|
| «Пам'яті замало для збирання» (Not enough memory for the build) | RAM and swap together are less than the build needs | run the five commands the script showed (they add a swap file) and start the script again |
| «На диску … вільно лише …» (Only … free on the disk …) | the build lacks space | free some space or take a bigger disk |
| «Домен … вказує на …, а в цього сервера адреса …» (The domain … points to …, but this server's address is …) | the A record does not lead to this VPS | change the A record (step 2) |
| «Домен … ще не вказує на жодну адресу» (The domain … does not point to any address yet) | there is no A record, or it does not work yet | create it (step 2); the first setup works without it too |
| «Порт TCP 80 уже зайнятий» (Port TCP 80 is already taken) | another web server already runs on the VPS | connect SyrnykCast to it: [instructions for containers](../CONTAINERS.md) |
| «Працює брандмауер firewalld» (The firewalld firewall is running) | the VPS's firewall may not let viewers through | run the two `firewall-cmd` commands shown |
| «Брандмауер ufw увімкнено…» (The ufw firewall is on…) | all is well: ufw does not close the ports Docker opens | nothing |
| «Відеокарти на цьому сервері немає» (This server has no graphics card) | OBS makes the lighter video qualities, not the server | step 7 |

If the script stopped on an error and SyrnykCast has been built at least once, it prints a **description for AI** between
two lines under the error: copy it into a chat assistant, and it explains what to do. It contains no tokens, keys,
passwords or IP addresses ([more](manual-and-ai.md#in-the-terminal)).

The first build takes long; later runs of the same command update the site and go faster.

**By hand.** Without Docker: first check the VPS, then build and set up the plain program as in the [installation
guide](install.md#way-2-plain-program):

```bash
scripts/check-host.sh --domain stream.example.ua
```

Docker without the script, Podman, or a stack that already has Caddy: see the [detailed container
instructions](../CONTAINERS.md).

## 5. First setup in your own browser

The owner pages open only on the server itself, so you need a secure SSH tunnel to the VPS.

**Easy.** At the end the script shows two things: an `ssh -L …` command and a link `http://localhost:8081/setup#code=…`.
On your computer, in a new terminal window, run that command (leave the window open), then open the link in your browser.
The code is already in the link: all that is left is to type the owner's name and password.

**By hand.** The command looks like this (8081 is the owner pages' port that the script named):

```bash
ssh -L 8081:localhost:8081 root@stream.example.ua
```

The script can show the link with the code again; on the VPS, in the `deploy/container` folder:

```bash
docker compose exec syrnykcast syrnykcast setup-link
```

## 6. The firewall in the provider's panel and a check from outside

Many providers have their own firewall in the panel (Firewall, Security group). It cannot be seen from the VPS itself, so
the script only reminds you about it.

**Easy.** If there is such a firewall, open **TCP 80**, **TCP 443**, **UDP 8189** and **TCP 8189** in it (or another
video port the script named; TCP is for viewers whose network blocks UDP). Then turn off Wi-Fi on a phone and open `https://stream.example.ua/check`: the page shows whether HTTPS
and the video port are reachable from outside.

**By hand.** What the VPS listens on and what is open in its own firewall:

```bash
sudo ss -lntup
```

```bash
sudo ufw status
```

```bash
sudo nft list ruleset
```

## 7. The first stream

Connect OBS following the [«Connecting OBS» guide](obs.md). On a VPS without a graphics card, the
computer with OBS makes the lighter qualities for viewers with slow internet: that is the default choice in the owner
panel («Трансляція» → «Хто робить якості для глядачів»; Broadcast → Who makes the qualities for viewers). In OBS 32.1 or
newer choose 3 simulcast layers, as described in the [«Several qualities»](obs.md#several-qualities-who-makes-them) section.

## If something is wrong

| What you see | What to check |
|---|---|
| The site does not open from outside, but works on the VPS | the firewall in the provider's panel (step 6) and the A record (step 2) |
| The HTTPS certificate was not issued | the domain points to the VPS, TCP 80 and 443 are open; Caddy retries by itself |
| The site opens, but the video does not play | the video UDP port in the provider's firewall (step 6) |
| The build broke off for no clear reason | memory: `free -h`, and swap as the script suggests |
| The `localhost:8081` page does not open | whether the window with `ssh -L …` is open (step 5) |
