# Glossary

[Українською](glossary.uk.md)

Explanations of words found in the settings and the guide. On the site these words are marked: point at a word with the
mouse, move to it with the Tab key or tap it, and the same explanation appears.

The file is built by `scripts/glossary.mjs` from the site's dictionary `web/assets/glossary.js`; change the dictionary
there.

**AAC** — a common audio compression format. Twitch and YouTube take it, and browsers play it inside MP4 files. 128–160 kbit/s is enough for voice and music; 320 kbit/s is the most that makes sense.

**AI (artificial intelligence)** — here, a chat assistant you describe a problem to in plain words, and it explains what happened and what to do. SyrnykCast never contacts one itself: you copy the description and paste it wherever you like.

**AMF** — the closed encoder of AMD graphics cards. On Linux it works only with the AMD Pro package, so an AMD card is usually used through VA-API or Vulkan Video.

**Bitrate** — how much data video or audio takes per second, in kilobits (kbit/s) or megabits (Mbit/s). A higher bitrate gives a sharper picture but needs faster internet on the viewer's side.

**Browser marker** — a random number the site puts in a browser cookie the first time someone signs in there. It is not the browser version or a device «fingerprint». The site keeps only an irreversible hash of it next to the accounts that signed in from that browser, and only so that a banned person cannot return through another account. Clearing cookies removes the marker.

**Caddy** — the web server in front of SyrnykCast: it accepts HTTPS connections, obtains the certificate by itself and passes requests to the site.

**Certificate (TLS)** — the file by which a site proves to the browser that it is genuine. Caddy obtains and renews it for free from Let's Encrypt when the domain points to the server and ports 80 and 443 are open.

**CGNAT** — the provider shares one public address among many customers. A server behind CGNAT cannot be reached from the internet even with open ports: it needs a public address from the provider or a VPS.

**Cloudflare Tunnel** — the cloudflared program connects to Cloudflare's servers itself, and visitors reach the site through them. No open ports or public address are needed. Cloudflare decrypts the traffic and sees visitors' IP addresses and the content of pages.

**Cookie** — a small note a site keeps in the visitor's browser. Another browser, or clearing cookies, means a new note.

**DB-IP** — a free database that tells which country an IP address is in. The site downloads its own copy once a month and looks countries up locally, sending visitors' addresses nowhere.

**Diacritic** — a mark above or below a letter: an accent (á), a diaeresis (ü), a caron (č). The computer stores it as a separate character and draws it over the letter before it. Ordinary writing needs one or two per letter; “Zalgo” is text with dozens of marks on every letter that covers the neighbouring lines. The site keeps at most two marks per letter.

**DNS** — the service that turns a domain into the server's IP address. DNS records are changed in the domain registrar's panel; a change takes effect within minutes, sometimes hours.

**Docker** — a program that runs an application in an isolated container together with everything it needs. SyrnykCast runs both in Docker and as a regular program.

**Domain** — the site name typed in a browser, such as stream.example.ua. It is bought from a domain registrar; its DNS records point to the server's IP address.

**Dynamic DNS** — a domain record that updates itself when the provider hands out a new IP address, so the domain always points at your computer even without a static address. It needs a public address, even a changing one.

**Encoder** — a program or a part of the graphics card that compresses video into H.264 or another format. Graphics card encoders (NVENC, Quick Sync, VA-API) barely load the processor; libx264 runs on the processor.

**Environment variable** — a name with a value that a program receives when it starts, such as TUNNEL_TOKEN. This keeps a secret out of the list of running programs.

**FFmpeg** — a program for processing video and audio. SyrnykCast runs it to make lighter qualities and to check images.

**Firewall** — the program that lets network connections through or blocks them. On Linux it is ufw, firewalld or nftables. The site's ports must be open in it.

**Frames per second (fps)** — how many pictures the video shows each second: 30 is usual, 60 is smooth for games. More frames mean more encoder load and a higher bitrate.

**Fundraising goal** — a sum in the site's currency that the streamer wants to raise with donations. Viewers see how much is raised; once the sum is reached, the streamer's stickers and emoji become free for everyone.

**H.264 (AVC)** — the most common video compression format. Every browser and device plays it.

**HEVC (H.265) and AV1** — newer video compression formats: the same quality at a lower bitrate, which suits 4K and 8K. Not every browser and graphics card supports them.

**HTTPS** — an encrypted connection between the browser and the site, shown by a lock next to the address. It needs a certificate; Caddy obtains one by itself.

**Ingest server** — the platform's server that receives the broadcast from OBS or from SyrnykCast. Twitch has them in many cities; a nearer one breaks less often.

**IP address** — the number of a device on the network, such as 203.0.113.7. Viewers' browsers find the server by it.

**Keyframe** — a complete picture that video decoding starts from; between keyframes only changes are sent. A new viewer sees the picture from the next keyframe, so the interval is set to 1–2 s.

**Lanczos** — a way to enlarge or shrink a picture that looks at several neighbouring points and keeps edges crisp. It adds no new detail.

**Landlock** — a Linux kernel feature that keeps a program away from files outside the allowed folders. SyrnykCast turns it on by itself, so the server cannot read your home folder.

**libx264** — an H.264 encoder that runs on the processor. It works on any computer but loads the processor heavily.

**Link shortener** — a service that replaces a long address with a short one, such as bit.ly. The real address cannot be seen from the short one.

**List of blocked sites** — sites running the same program that bothered many people, for example with a bot that floods chats with links. The project keeps it, and it changes only with a new version of the program. Links to these sites do not open, and the list cannot be switched off.

**Milestone** — the stream at which a watch streak reaches the set step, every 5th stream in a row by default. At milestones the viewer gets extra points.

**NVENC** — the encoder in NVIDIA graphics cards. It compresses video with almost no load on the processor. GeForce drivers limit how many encodings run at once per computer: 8 with driver 580, 12 with driver 620, 3 or 5 with older ones.

**OAuth** — signing in through another service (Twitch, Google and so on): the site receives permission for certain actions and never sees your password for that service.

**Opus** — the audio compression format browsers use in WebRTC. 96–128 kbit/s is enough for a stream.

**Phishing** — a fake copy of a well-known site made so that people type their password or card details into it. Its address differs from the real one by a letter or two.

**Port** — a number from 1 to 65535 that tells the computer which program gets a network connection: 443 is HTTPS, 8189 is SyrnykCast video. The port must be open in the computer's firewall and, at home, forwarded in the router.

**Port forwarding** — a router rule: connections arriving from the internet on a given port are passed to the server computer in the home network. The router page calls the section «Port Forwarding», «Virtual Server» or «NAT».

**Punycode** — a way to write a site name with non-English letters as code that starts with xn--. It can hide letters of other alphabets that look Latin.

**Quick Sync** — the encoder in Intel processors with built-in graphics.

**Re-encoding** — unpacking video or sound and compressing it again with another resolution, codec or bitrate. The file gets smaller, but it loads the processor or the graphics card, and the quality never gets better than the original. Without re-encoding a recording keeps the stream as it is.

**Resolution** — the frame size in pixels, such as 1920×1080 (1080p). A higher resolution gives a sharper picture but needs a higher bitrate and loads the encoder more.

**Router** — the device that connects a home network to the internet. For viewers to reach a server at home, the router needs port forwarding.

**RTMP** — an older way to send video to Twitch, YouTube and other platforms. Viewers see it several seconds late. RTMPS is the same with encryption.

**scale_cuda** — scaling a picture on an NVIDIA graphics card in FFmpeg, so the picture does not go back to the processor between decoding and encoding.

**Second factor (2FA)** — an extra check when signing in: besides the password, a one-time code from a phone app or a security key.

**Simulcast** — OBS encodes one video in several qualities at once (such as 1080p, 720p and 360p) and sends them together. The server only passes each viewer the one they need.

**Site currency** — the site's own money with a name the streamer chooses (such as «coins»). A viewer gets it for a donation with their code at the streamer's rate and pays with it for a subscription and stickers.

**Smart guide** — a thin magenta line in the constructors of badges and alerts. It appears when a dragged element comes near an edge or the centre of the stage or of another element; the element snaps to it and lines up without fiddling.

**SSD** — a fast disk without moving parts. It writes several times faster than a hard disk and tens of times faster than a USB 2 stick.

**SSH** — a secure connection to the command line of another computer, such as a VPS: the command «ssh user@address».

**Static IP address** — an address that never changes. A dynamic one may be changed by the provider at any time, and the domain then points to someone else's address. A static address is ordered from the provider; a VPS has one from the start.

**Sticker pack** — a named set of stickers or emoji. A subscriber makes their own, shares them and adds other people's.

**Stream key** — a secret string by which a platform (Twitch, YouTube) knows which channel a broadcast goes to. Whoever has the key can broadcast on your channel, so it is shown to nobody. A new key on the platform makes the old one invalid.

**TCP** — a way to send data over the network with confirmed delivery. Site pages, HTTPS and chat use TCP.

**Token** — a secret string that replaces a password for programs. Whoever has the token can act on your behalf, so it is never shown to anyone.

**Trusted domain** — a domain whose links open at once, without the big warning. A person marks it with the box «Trust…» on the warning; the list is kept in their browser only and is sent nowhere.

**TURN** — a relay server for WebRTC that forwards video when the browser and the stream server cannot connect directly. The traffic stays encrypted, but the relay sees the addresses of both sides.

**UDP** — a way to send data over the network without confirming each packet. It is fast, so WebRTC video uses it. A UDP port is opened separately from TCP.

**VA-API** — the way to encode video with an AMD or Intel graphics card on Linux.

**VPS (virtual private server)** — a computer rented from a hosting company. It runs around the clock in a data centre, has a permanent IP address and is managed over the internet through SSH. It usually has no graphics card.

**Vulkan Video** — an open way to encode video with an AMD, NVIDIA or Intel graphics card through Vulkan, without the maker's closed libraries.

**Watch streak** — how many of the channel's streams a viewer watched in a row. Each next stream in a row brings channel points; a missed stream resets the streak. Twitch calls it Watch Streaks.

**WebGL** — the way a page draws with the device's graphics card. Modern browsers have it; an old device or disabled hardware acceleration may lack it.

**Webhook** — an address on your site where another service (such as Donatello) sends a message about an event by itself: a donation, a subscription and so on.

**WebRTC** — the real-time video and audio technology built into browsers. The delay is under a second; video travels over UDP.

**WHEP** — the way a viewer's browser receives video from the server over WebRTC.

**WHIP** — the way OBS sends video to the server over WebRTC. In OBS it is the «WHIP» service on the «Stream» page: the server address and the stream key (Bearer Token).

**WireGuard** — a program for an encrypted tunnel between two computers. The home computer connects to a VPS itself, and the VPS forwards viewers to it even without a public address at home.
