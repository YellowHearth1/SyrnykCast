# Checked facts

[Українською](RESEARCH.uk.md)

Everything below was checked on 18 November 2026 in primary sources or on this computer. Before relying on a fact a few
months later, check it again: platform APIs change.

## Test hardware

- Linux, an older NVIDIA graphics card, driver 580.
- `ffmpeg-legacy-580xx` (FFmpeg 9.0.2) is installed. `h264_nvenc` and `hevc_nvenc` encode successfully, three parallel
  H.264 sessions passed too. `av1_nvenc` on this card fails with `Invalid argument`: this graphics card has no hardware
  AV1.
- OBS Studio 33.0.1, Caddy 2.11.9, Chromium. Firefox is not installed.
- The system's `ffnvcodec-headers` are already version 13.1, so a build against them without a patch is not compatible
  with driver 580.

## Latency and OBS

- [OBS WHIP](https://obsproject.com/kb/whip-streaming-guide): a WebRTC output, target latency under a second.
- Simulcast (several qualities without re-encoding on the server) is in OBS 32.1.0 and newer: 1–4 layers, 3 layers =
  100/66/33 %. OBS itself encodes, so the server needs no NVENC.
- The Bearer Token in WHIP equals the stream key.
- FFmpeg 9 has a `whip` muxer, usable for automated tests.

## Twitch ([chat](https://dev.twitch.tv/docs/chat/), [Chat API](https://dev.twitch.tv/docs/api/reference/chat), [moderation](https://dev.twitch.tv/docs/api/reference/moderation), [EventSub WebSocket](https://dev.twitch.tv/docs/eventsub/handling-websocket-events/))

- The recommended way: EventSub and the Twitch API; IRC is considered historical.
- Per-user limit: 20 messages in 30 s; 100 in 30 s for the streamer, a moderator or a VIP; 1 message a second in a channel
  if the bot is neither a moderator nor a VIP.
- `POST /helix/chat/messages`: up to 500 characters, `reply_parent_message_id`, the answer has `is_sent` and
  `drop_reason`. User token: `user:write:chat`.
- `POST /helix/moderation/bans`: `moderator:manage:banned_users`, timeout 1–1,209,600 s, reason up to 500 characters.
- `DELETE /helix/moderation/bans` lifts a ban or timeout. `DELETE /helix/moderation/chat` deletes a message younger than 6
  hours.
- EventSub: `wss://eventsub.wss.twitch.tv/ws`, 10 s to subscribe after `session_welcome`, reconnecting by
  `reconnect_url`, events missed during a disconnect are not repeated.
- Authorization code tokens need a `client_secret`. A token lives about 4 hours.

## YouTube ([quotas](https://developers.google.com/youtube/v3/determine_quota_cost), [chat stream](https://developers.google.com/youtube/v3/live/streaming-live-chat), [insert](https://developers.google.com/youtube/v3/live/docs/liveChatMessages/insert))

- 10,000 quota units a day by default.
- `liveChatMessages.list` 5, `streamList` 5 per call, `insert` 20, `delete` 20.
- `liveChatBans.insert` and `delete` cost 200 units each.
- `streamList` works over gRPC: `youtube.googleapis.com:443`, the service `youtube.api.v3.V3DataLiveChatMessageService`,
  the method `StreamList`, continued through `next_page_token`.
- In a quiet chat the stream may stay silent for long (whether YouTube sends anything else then is not checked), so a
  connection that died without a word cannot be told from it. Asking «are you still there» over HTTP/2 more often than every 5 minutes is not possible: a gRPC server by
  default closes such a connection after two questions too many
  ([gRPC](https://github.com/grpc/grpc/blob/master/doc/keepalive.md), checked 2026-12-29). So the system asks often (TCP
  keepalive: after 30 s of silence, three times every 10 s), and HTTP/2 every 310 s.
- So a day is enough for at most 500 YouTube messages or 50 bans, if nothing else is done.
- The `insert` documentation names no maximum length. The code has a careful 200 characters; **this is an assumption**.

## Fluxer ([OAuth2](https://docs.fluxer.com/http-api/oauth2/), [webhooks](https://docs.fluxer.com/http-api/webhooks/))

- The API address has to be taken from `/.well-known/fluxer` on the instance's domain, API version `/v1`.
- OAuth: `GET /v1/oauth2/authorize`, `POST /v1/oauth2/token`, a form, PKCE S256, scope `identify`.
- The user: `GET /v1/users/@me`.
- Webhook: `POST /v1/webhooks/{id}/{token}`, the fields `content`, `username`, `avatar_url`, `embeds`, 60 requests a
  minute. Mentions without `allowed_mentions` notify nobody.
- `https://fluxer.app/.well-known/fluxer` did not return JSON during the check; the API address has to be confirmed on a
  real instance.

## Other sign-in providers

- Codeberg (Forgejo): `/login/oauth/authorize`, `/login/oauth/access_token`, `/login/oauth/userinfo`, PKCE S256.
- Bluesky: `public.api.bsky.app/xrpc/app.bsky.actor.getProfile` returns a permanent `did`, `handle`, `description`.
- Steam: OpenID 2.0, `https://steamcommunity.com/openid/login`.

## Typical flaws of Fediverse sign-in (17.11.2026)

These are conclusions from reading code; no live attack was made.

1. The identity key in the database is the entered account string, not the actor's permanent IRI. `@a@b` and `a@b`
   become different identities, although it is the same account.
2. A short confirmation code whose attempts are counted per anonymous session, not per target account: a new session is
   free, so another account's code can be guessed again and again, and a success binds the session to an existing person.
3. Name availability is checked by exact match, so similar names are not caught.

Our answer: identity is the provider's permanent identifier (the actor's IRI, a DID, a numeric id), the proof of ownership
is a random 128-bit code in the profile, read from the home server, and the chat name is protected against similar
spellings.

## Donatello

The official page `donatello.to/panel/doc-api` is available only after signing in, so the data below comes from the open
client [donatello-py](https://github.com/hampta/donatello-py) (MIT). Before implementing, check it against the owner's
panel.

- API: `https://donatello.to/api/v1/`, the `X-Token` header, the requests `me`, `donates`, `clients`.
- Real-time notifications: polling `https://donatello.to/widget/{widget_id}/token/{token}/info`.
- Donation fields: `clientName`, `message`, `amount`, `currency`, `source`, `image`, `sound`, `video`, `interactionMedia`,
  `interactionMediaStartTime`, `goalWidgetName`, `manuallyApproved`, `ban`, `isPublished`.
- In real answers (December 2026): `page` in `/me` is either the page's name or its whole address; `pubId` may be empty;
  a fundraiser's name comes with its templates in braces; `message` may be longer than 300 characters; `/clients` names
  only the ten who gave most.
- The callback adds `isSubscription`, `isPaidFee` and `show`. `interactionMedia` is empty when there is no video;
  `interactionMediaStartTime` is the second to start from, be it as text. How many seconds were paid for is not said.
- No open client reads `/subscribers` (28.12.2026: donatello-py and one more library know only `me`, `donates` and
  `clients`), so there is nothing yet to check the names of its fields against, except `twitchName`.

## Donations and fundraisers (checked 5 December 2026)

**Donatello.** The API documentation is available only after signing in. A key is issued in the panel of one account,
and `/me` returns its page: a key sees only that account's donations; there is no OAuth for connecting many streamers with
one app (a conclusion from [donatello-py](https://github.com/hampta/donatello-py)). `/api/v1/subscribers` without a key
answers 401, `/goals` and `/webhooks` 404: there is no request for fundraisers. A donation has a `goal` field, the
fundraiser's name ([sogeBot](https://github.com/sogebot/sogeBot/blob/HEAD/src/integrations/donatello.ts)). A limit of
about 15 requests a minute per key, by an outside client, not checked.

**monobank** ([documentation](https://api.monobank.ua/docs/)):
- `/personal/client-info` → `jars[]`: `id`, `sendId`, `title`, `description`, `currencyCode`, `balance`, `goal` (in
  kopecks). `statement/{account}` accepts a jar id; the `comment` field is the donor's comment. Both requests once every
  60 s, a statement period of up to 2,682,000 s (31 days).
- `/personal/webhook` sends a `StatementItem` on every balance change of accounts and jars; retries after 60 and 600 s,
  and after the third failure the webhook is turned off. The personal API has only reading and setting the webhook.
- A self-hosted site can work on a personal token: the corporate API is needed when clients' data goes to the developer's
  servers.
- Someone else's jar: only the undocumented `GET https://api.monobank.ua/bank/jar/{longJarId}` (`amount`, `goal`,
  `currency`, `title`, `ownerName`); a `sendId` turns into a `longJarId` with a request to `send.monobank.ua/api/handler`
  ([go-monobank-sdk](https://github.com/OlexiyOdarchuk/go-monobank-sdk/blob/HEAD/jar/jar.go), MIT). May change without
  warning.
- The official [jar widget](https://monobank.ua/knowledge-base/videos/instruktsiya-z-vykorystannya-vidzhetu-dlya-banky)
  for streams: progress, top-ups, a QR code.
- A regular payment can be set up only to a fund («Заплановані платежі» → «Благодійність», Scheduled payments → Charity,
  [blago-banka](https://monobank.ua/blago-banka)), not to an arbitrary jar.

**PrivatBank.** [Envelopes](https://privatbank.ua/envelopes-p24): up to 15 per person, top-ups by a link or a QR code, a
goal and progress, OBS widgets; no API, webhook or donor comments are described. For sole proprietors,
[Autoclient](https://privatbank.ua/business/intehratsiya): `GET acp.privatbank.ua/api/statements/transactions`, incoming
`TRANTYPE=C`, the purpose `OSND`, the token's rights narrowed; no more than a request a second; no webhooks. The open API
has no personal statements for individuals.

## Fluxer: invites and roles (checked 5 December 2026)

- A bot creates an invite with `POST /v1/channels/{id}/invites` with `max_uses` (0–100), `max_age` (up to 604,800 s),
  `unique`; it needs the `CREATE_INSTANT_INVITE` and `VIEW_CHANNEL` permissions
  ([invites](https://docs.fluxer.com/http-api/invites/)).
- A role: `PUT`/`DELETE /v1/guilds/{g}/members/{u}/roles/{r}`, the `MANAGE_ROLES` permission, the bot's role higher than
  the one given; a member is seen through `GET /v1/guilds/{g}/members/{u}`
  ([guild-members](https://docs.fluxer.com/http-api/guild-members/)).
- OAuth scopes are only `identify`, `email`, `guilds`, `connections`, `bot`; there is no `guilds.join` equivalent
  ([oauth2](https://docs.fluxer.com/http-api/oauth2/)).
- Federation is planned, a draft for early 2027 ([roadmap-2026](https://fluxer.com/blog/roadmap-2026)); self-hosting is
  already free. `fluxer.app` redirects to `fluxer.com`.

## Text-to-speech without outside services (checked 5 December 2026)

- Piper (GPL-3.0, developed in [OHF-Voice/piper1-gpl](https://github.com/OHF-Voice/piper1-gpl)); Ukrainian voices
  ([piper-voices/uk_UA](https://huggingface.co/rhasspy/piper-voices/tree/main/uk/uk_UA)): `lada`, `mykyta`, `oleksa`,
  `tetiana` under Apache-2.0, `ukrainian_tts` (3 voices) under CC0. Rust packages: `piper-rs` 0.2.0 (MIT), `sherpa-onnx`
  2.0.3 (Apache-2.0).
- RHVoice: Anatol and Natalia under LGPL 2.1, Marianna and Volodymyr under CC BY-ND 4.0. espeak-ng has Ukrainian.
- `speechSynthesis` in the browser: Firefox on Linux through speech-dispatcher; Chromium on Linux has no voices without
  `--enable-speech-dispatcher`; Google voices in desktop Chrome are network ones (`localService: false`); Chrome on Android
  takes the system voices. Piper's speed on the processor and how the voices sound were not checked.

## WebRTC mirrors (checked 5 December 2026)

- MediaMTX (MIT) pulls a stream from another WebRTC server with a `whep://` / `wheps://` source
  ([mediamtx.yml](https://github.com/bluenviron/mediamtx/blob/main/mediamtx.yml)). mediasoup connects routers on different
  machines through PipeTransport ([API](https://mediasoup.org/documentation/v3/mediasoup/api/)); Janus VideoRoom has
  `rtp_forward` and cascaded rooms ([videoroom](https://janus.conf.meetecho.com/docs/videoroom.html)).
- Self-hosted LiveKit keeps a room on one node, and GeoDNS picks the nearest server; a mesh between regions is only in
  LiveKit Cloud ([distributed](https://docs.livekit.io/home/self-hosting/distributed/)). Broadcast Box has no cascade.
- Frankfurt to Tokyo and back: 218–255 ms, usually 220–225 ms
  ([WonderNetwork](https://wondernetwork.com/pings/Frankfurt/Tokyo)).

## Streaming without a static IP address: Cloudflare, dynamic DNS, own VPS (В-738, В-739, checked 12 December 2026)

The question: how to stream when the provider gives no static address or no public one at all (CGNAT), and what it costs
in privacy. Checked against the documentation; the project has no real Cloudflare account or VPS, so a live tunnel, TURN
and the relay were **not checked**.

**Cloudflare Tunnel (`cloudflared`).**
- A tunnel's public hostname passes HTTP and HTTPS to a local service (`service: http://localhost:8000`); TCP, SSH, RDP and
  SMB go only through WebSocket and need `cloudflared` on the visitor's side, and there is no UDP for a public hostname
  ([protocols](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/routing-to-tunnel/protocols/)).
  Cloudflare passes WebSocket without settings ([WebSockets](https://developers.cloudflare.com/network/websockets/)). So
  the site, the chat, WHIP and WHEP (ordinary HTTP requests with SDP) pass through the tunnel, while WebRTC video itself
  (UDP) does not.
- `cloudflared` itself opens outgoing connections to Cloudflare on port 7844 (TCP for `http2`, UDP for `quic`); no
  incoming ports are needed on the router
  ([firewall](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/configure-tunnels/tunnel-with-firewall/)).
- A tunnel created in the Cloudflare panel runs with one token: `cloudflared tunnel run --token …` or the `TUNNEL_TOKEN`
  variable (also `TUNNEL_TOKEN_FILE`); whoever has the token runs the tunnel
  ([parameters](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/configure-tunnels/run-parameters/)).
  Steps in the panel: **Networking → Tunnels → Create a tunnel**, then **Routes → Add route → Published application**,
  with the local address in **Service URL**. For this the domain has to be added to Cloudflare
  ([creating a tunnel](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/get-started/create-remote-tunnel/)).
- Without an account and a domain there is Quick Tunnel (`trycloudflare.com`): a new address on every start, no guarantee
  of working, up to 200 simultaneous requests (then `429`), no Server-Sent Events, only for tests and development
  ([Quick Tunnels](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/)). Unsuitable for streaming: the
  site's address, Twitch and YouTube sign-ins and links break with every restart.
- The `cloudflared` 2026.12.0-1 package is in Arch's `extra` repository (Apache-2.0, `pacman -Si cloudflared` on
  12.12.2026). The ArchWiki notes that the package has no service file
  ([Cloudflared](https://wiki.archlinux.org/title/Cloudflared)).
- **Video through Cloudflare over HTTP is forbidden by the terms.** The Service-Specific Terms let Cloudflare turn off or
  limit the CDN if it serves video or disproportionately many large files without paid services (Stream, Images and so
  on) ([terms](https://www.cloudflare.com/service-specific-terms-application-services/),
  [the 2023 explanation](https://blog.cloudflare.com/updated-tos/)). So SyrnykCast does not offer a fallback HLS stream
  through the tunnel.

**What Cloudflare sees.** TLS ends on Cloudflare's servers: it sees the pages, the chat and the requests decrypted, and the
viewers' IP addresses. To the server it adds `CF-Connecting-IP` (the visitor's address, one) and, when **IP Geolocation**
is on (available on the free plan), `CF-IPCountry` (two letters; `XX` means no country found, `T1` means Tor). Cloudflare
itself advises first making sure the request really came from it, and only then trusting these headers
([headers](https://developers.cloudflare.com/fundamentals/reference/http-headers/),
[geolocation](https://developers.cloudflare.com/network/ip-geolocation/)). With a tunnel this is ensured by a separate
local port that only our own `cloudflared` connects to.

**Cloudflare Realtime TURN.** `turn.cloudflare.com`: UDP 3478 (fallback 443), TCP 3478 (fallback 80), TLS 5349 (fallback
443); STUN at `stun.cloudflare.com:3478` is free. Limits per allocation: more than 5 new addresses a second, 5–10 thousand
packets and 50–100 Mbit/s ([TURN](https://developers.cloudflare.com/realtime/turn/)). The price is $0.05 per GB of outgoing
traffic, the first 1000 GB a month free, shared with the SFU
([pricing](https://developers.cloudflare.com/realtime/sfu/platform/pricing/)). Credentials: the server holds a TURN key,
asks `rtc.live.cloudflare.com/v1/turn/keys/<id>/credentials/generate-ice-servers` for a short-lived login and password with
a given `ttl`, and gives the browser a ready `iceServers`; they can be revoked
([credentials](https://developers.cloudflare.com/realtime/turn/generate-credentials/)). **SyrnykCast's limitation:** the
video relay (str0m 0.26) works in ICE-lite mode and starts no checks itself, and has no TURN client. Behind CGNAT, TURN in
the viewer's browser gives nothing: the server still cannot be reached. A TURN client in the server itself is needed (an
allocation on TURN, permissions for viewers' addresses, forwarding), separate work, not done. A cost guide: 100 viewers ×
3 Mbit/s × 2 h ≈ 270 GB, so the free part covers a few such streams a month.

**Dynamic DNS (a public but changing address).** No go-between is needed here: the domain's A record points straight to
the home address, and it has to be updated when the address changes.
- The Cloudflare DNS API: `PATCH /zones/{zone_id}/dns_records/{dns_record_id}` with the token permission `DNS Write`; with
  `"proxied": false` the record stays «DNS only» and traffic does not go through Cloudflare
  ([API](https://developers.cloudflare.com/api/resources/dns/subresources/records/methods/edit/),
  [dynamic addresses](https://developers.cloudflare.com/dns/manage-dns-records/how-to/managing-dynamic-ip-addresses/)).
  The TTL «Auto» of a «DNS only» record is 300 s, the shortest for every plan except Enterprise is 60 s
  ([TTL](https://developers.cloudflare.com/dns/manage-dns-records/reference/ttl/), checked on 30 December 2026).
- deSEC (a non-profit service, free `dedyn.io` domains): `GET https://update.dedyn.io/?hostname=…&myipv4=…` with the
  header `Authorization: Token …`, the answer `good` by the dyndns2 protocol; updates are rate-limited
  ([deSEC dynDNS](https://desec.readthedocs.io/en/latest/dyndns/update-api.html)).
- `ddclient` 4.0.0 (GPL-2.0) is in `extra` and supports many services, but it is one more program with its own settings
  file.
- The server learns its outside address without outside services from the router (NAT-PMP, already in the wizard) or
  from `api.ipify.org` / `icanhazip.com`, as the wizard does now.
- **SyrnykCast's limitation:** the server determines the video address (`media.announce`) once at start-up, so after the
  home address changes viewers need a server restart, until the relay can change it on the fly.

**Own VPS relay (without Cloudflare).** The home computer keeps an outgoing WireGuard connection to the VPS, and the VPS
forwards TCP 80 and 443 and the video UDP port into the tunnel (DNAT and masquerading in nftables). Everything works,
video and Caddy's certificate issuance at home included; the VPS provider sees only encrypted traffic and viewers'
addresses, like any provider. `wireguard-tools` is in `extra` (`pacman -Si`, 12.12.2026). A VPS typically costs a few
euros a month. Not checked: the project has no real VPS.

**IPv6.** Many providers with CGNAT for IPv4 give a public IPv6 address. Then viewers with IPv6 can reach the server
directly. The server currently announces only IPv4 for video (`announce_address`), so this way needs more work. Not
checked.

**Plan (В-738, В-739).**

| What the wizard found | What it offers | What the person does |
|---|---|---|
| The public address did not change, the reverse name does not look dynamic | directly, as before (Caddy, ports) | forwards ports on the router |
| A public but changing address (address history, a name with `dyn`, `pool`, `dhcp`…) | dynamic DNS through the Cloudflare API (a «DNS only» record) or deSEC; the program updates the record itself | creates a token in the service's panel and pastes it |
| The router has an internal address (CGNAT), or the router's address does not match the public one | own VPS relay (everything works, no decryption) or Cloudflare Tunnel (site and chat; video only once there is a TURN client or IPv6) | rents a VPS or creates a Cloudflare account, adds the domain, creates a tunnel and pastes the token |
| Nothing could be determined | shows all ways with an explanation of how to check yourself | compares the router's address with the public one |

The wizard determines the case itself: a local address from a private range, the router's outside address by NAT-PMP, the
public address from a checking service, the history of public addresses (`ip-history.json`) and the reverse DNS name. The
conclusion is a pure function with tests (`wizard::classify_network`).

Cloudflare Tunnel is off by default. Before turning it on, the streamer sees a warning (Cloudflare decrypts the traffic,
sees viewers' addresses and the pages' contents). On a site behind a tunnel viewers see a calm note. The server listens on
a separate local port for `cloudflared` and only there takes the address from `CF-Connecting-IP` and the country from
`CF-IPCountry`; a request to the ordinary port or to the owner's local door with such headers gets nothing special, and the
local door rejects it. The server starts `cloudflared` itself with a token that is kept encrypted, and passes it through an
environment variable, not on the command line.

В-739: a site behind a go-between announces it itself in the site description (`/api/v1/site`, the `proxy` field). It
goes to other sites directly (the server's outgoing requests don't go through the tunnel), and the streamer's browser
visiting someone else's stream goes to that site directly. Other sites send such a site nothing through the go-between that
would give away their people: the rule for future shared chats and messaging is in `docs/MESSENGER-PROTOCOL.md`, section 4.

## Recognising music by sound (checked 5 December 2026)

- No fully open recogniser of arbitrary commercial songs with a public database that recognises an excerpt from the
  middle of a track was found.
- [SongRec](https://github.com/marin-m/SongRec): Rust, GPL-3.0; only a sound fingerprint goes to Shazam's servers; the
  Shazam API is unofficial.
- AcoustID: «designed for identifying full audio files», does not recognise excerpts ([FAQ](https://acoustid.org/faq));
  free only non-commercially, an application key is needed, and from 01.01.2027 a user key too
  ([webservice](https://acoustid.org/webservice)).
- An own database of references, excerpts from the middle of a track: [audfprint](https://github.com/dpwe/audfprint)
  (Python, MIT), [Dejavu](https://github.com/worldveil/dejavu) (Python, MIT), [Olaf](https://github.com/JorenSix/Olaf) (C,
  AGPL-3.0; warns about patents US7627477 and US6990453), [Panako](https://github.com/JorenSix/Panako) (Java, AGPL-3.0). The
  public Echoprint database no longer answers.

## Fediverse block lists (checked 5 December 2026)

Open lists that are still maintained; no sign-in is needed anywhere; the lists themselves have no licences (except
Seirdy's):

| List | Address | Format | Domains | Updated | Rules |
|---|---|---|---|---|---|
| IFTAS DNI | [about.iftas.org](https://about.iftas.org/library/iftas-dni-list/), the file `iftas-dni-latest.csv` | Mastodon CSV, reasons in `#public_comment` | 98 | file 23.11.2026 | manual review by IFTAS; IFTAS itself offers it for automation |
| IFTAS CARIAD 51/66/80 % and Omnibus | [update of 08.09.2026](https://about.iftas.org/2026/09/08/updates-to-iftas-denylists-and-access-options/), Google sheets | Mastodon CSV | 224 / 125 / 54; Omnibus 291 | reviewed at least quarterly | a consensus of blocks; the old `iftas-cariad-latest.csv` was removed on 30.09.2026 |
| The Bad Space | `tweaking.thebad.space/exports/mastodon/{90…20}` | Mastodon CSV (a different column order) | 38 (90 %) … 377 (80 %) … 2441 (20 %) | generated on the fly | an entry exists when at least 2 of 8 source servers moderated it ([about](https://tweaking.thebad.space/about)) |
| Garden Fence | [github.com/gardenfence/blocklist](https://github.com/gardenfence/blocklist) | Mastodon CSV or text | 140 | weekly, 29.11.2026 | blocked by sunny.garden and most reference servers; the README allows automatic import |
| Seirdy FediNuke and Tier-0 | [seirdy.one/pb/](https://seirdy.one/posts/2023/05/02/fediverse-blocklists/) `FediNuke.txt`, `tier0.csv` | text; CSV without `#` in the header | 163; 374 | 01.07.2025, not updated | Tier-0: a domain blocked by ≥15 of 27 source lists; licence CC-BY-SA, but the author asks to be contacted before taking the lists into another blocking project |
| Public server blocks | `https://<server>/api/v1/instance/domain_blocks` | JSON: `domain`, `digest`, `severity`, `comment` | mastodon.social 416, mas.to 582, mastodon.art 1497 | live | some domains are masked with asterisks: match them by the SHA-256 in `digest`; a limit of 300 requests per 5 min |
| Fediseer | [fediseer.com](https://fediseer.com/api/swagger.json) `censures_given` with `reasons_csv` | JSON | by choice | live | censures from servers, reasons as free text (there are «neonazi», «fascism», «tankies», «russian bot farm») |

- Closed: Oliphant (last updated 16.04.2026), RapidBlock (the domain is parked, the repository is gone). Seirdy has no
  «Pardonable» list. On git.sr.ht only the log view is closed without sign-in; there is no newer version of the lists there.
- Coverage: Nazism is a Garden Fence category and the IFTAS labels `hate-speech` and `tvec`; harassment and trolls are
  IFTAS `online-harassment`, `troll`, `brigading` and a Garden Fence category. Tankie servers (lemmygrad.ml, hexbear.net)
  are almost absent from the consolidated lists; they are censured in Fediseer (lemmygrad.ml by 11 servers, 4 with the
  reason «tankies»).
- There is no ready list of muscovite servers. IFTAS has only `disinformation` and `cib` without a country; some servers
  write «Russian propaganda» in comments. Directories: FediDB returns `location.country` (often empty, no filter by
  country); the instances.social API now requires a token; the-federation.info returned 502. The most reliable source is
  the server itself: `/api/v2/instance` returns `languages`.
- Formats: read Mastodon CSV by column names, `#` in the header is optional, fields in quotes per RFC 4180; `severity` is
  `suspend` (fully) or `silence` (hide). Skip the `*.invalid` canaries and Seirdy's trap line («000delete.this.line…»).
  FIRES ([fires.1sland.social](https://fires.1sland.social/datasets), JSON-LD) already mirrors IFTAS, Garden Fence, The Bad
  Space and Seirdy.
- The #FediBlock tag: the feed `GET /api/v1/timelines/tag/fediblock?limit=40` on mastodon.social and mas.to answers
  without sign-in (40 posts for 22.11–05.12.2026 from 33 servers, mostly in English; 26 of them name something like a
  domain, but links among them too); infosec.exchange requires sign-in (422). The posts are free text, without columns or
  a block severity; anyone can post with the tag.

## Foreign donation platforms (checked 5 December 2026)

- [Ko-fi](https://apis.io/asyncapis/ko-fi/ko-fi-asyncapi/): a webhook with `verification_token`; `Donation`,
  `Subscription` and others; the fields `message`, `is_subscription_payment`, `tier_name`; does not report a subscription's
  end.
- [Patreon](https://docs.patreon.com/): the creator's own client, `members:*` and `members:pledge:*` webhooks with the
  `X-Patreon-Signature` signature; there is no message from the patron; a viewer can sign in through OAuth
  `identity.memberships`.
- [Buy Me a Coffee](https://help.buymeacoffee.com/en/articles/15743173-how-to-setup-and-use-buy-me-a-coffee-webhooks):
  16 events (donations, memberships, recurring donations), an HMAC-SHA256 signature.
- Open Collective: GraphQL with `Personal-Token`, webhooks. GitHub Sponsors: a `sponsorship` webhook; it cannot receive
  from Ukraine. StreamElements: a websocket. Streamlabs: before approval, only 10 people can authorise an app.
- Stripe: Ukraine is not among its countries ([global](https://stripe.com/global)); Payment Links pass
  `client_reference_id` in `checkout.session.completed`. PayPal for Ukrainian personal accounts until 31.12.2026.
  Liberapay has only the public `patrons/public.json`. Tipeee and Throne have no open API.
- monobank for a volunteer: a personal token cannot be narrowed to one jar; the corporate API (the `j` right with
  `sendIds`) is only for sole proprietors or companies under a contract, access for 90 days
  ([corporate](https://api.monobank.ua/docs/corporate.html)). [check.gov.ua](https://check.gov.ua/) shows only «Квитанція
  оплачена» (Receipt paid), without the amount or a comment.

## The RewardsTheater plugin

[RewardsTheater](https://github.com/gottagofaster236/RewardsTheater): C++, GPL-3.0. The fork has to stay a separate
repository under GPL-3.0 and talk to the server through the public API.

## The catalogue site and itch.io (checked 19.11.2026)

- Neocities serves `Access-Control-Allow-Origin: *`, sets no `X-Frame-Options`, and its CSP has no `frame-ancestors`, so
  the pages can be embedded in a frame.
- Uploading to Neocities goes in batches of 25 files with a pause, so the catalogue for other sites is split into 1024
  files, not a file for each of the 14 thousand games.
- `https://author.itch.io/game/data.json` without a key gives the title, authors, tags, price and a cover from
  `img.itch.zone`. The description comes from the page's `og:description`.
- The DmC: Devil May Cry page on KULI says: «Українізатор з російської від b-y» (Ukrainian translation from the muscovite
  one by b-y), «Переклад з російської» (Translated from muscovite).

## Testing peculiarities

- Headless Chromium on this computer gets no ICE candidates, so `web-tests/e2e.mjs` marks video as untested. Video was
  checked in the app's built-in browser.
- `iptables` and `nftables` were not changed in this session. Applying the rules was checked only on a system imitation.
- On the test computer `/etc/caddy/Caddyfile` already held another site. The wizard does not overwrite this file, and for
  an existing domain it stops.
- Firefox shows H.264 over WebRTC through the graphics card or through the OpenH264 module, which Mozilla downloads in an
  idle moment after the first start and not when it is needed
  ([bug 1766638](https://bugzilla.mozilla.org/show_bug.cgi?id=1766638)). Playwright's Firefox on a computer without a
  graphics card (GitHub, 29 December 2026) connects and plays the sound with no picture; ordinary H.264 videos play
  there through the system's FFmpeg.

## Twitch clips and shoutouts

- `POST /helix/clips`: `clips:edit`, `duration` from 5 to 60 s, a 202 answer with `id` and `edit_url`, the link valid for up
  to 24 hours. The streamer must be live.
- `POST /helix/chat/shoutouts`: `moderator:manage:shoutouts`, once every 2 min, once every 60 min for the same channel, the
  streamer must be live.

## Twitch watch streaks and channel points (checked 21.11.2026)

Twitch's official help opens only in a browser with scripts; it was read in the app's built-in browser.

- [Channel Points Guide for Viewers](https://help.twitch.tv/s/article/viewer-channel-point-guide) (changed 2.10.2025), the
  «Channel Points Earn Rates» table, with a note that the numbers may change: watching +10 every 5 min; active watching
  +50 every 15 min (the bonus has to be clicked); taking part in a raid +250; «Follow» +300 once; **a streak of 2 streams in
  a row +300, a streak of 3 +350, a streak of 4 +400, a streak of 5 and more +450**; the first Cheer in 30 days +350; the
  first gifted subscription in 30 days +500. The subscriber multiplier for watching: tier 1 ×1.2, tier 2 ×1.4, tier 3 ×2.
  The condition of each streak in the table: the stream lasts at least 10 min, and at least 30 min passed since the end of
  the previous stream.
- [Watch Streaks](https://help.twitch.tv/s/article/recover-watch-streaks) (changed 31.08.2026): a streak is how many of a
  channel's streams a person watched in a row; only when signed in and only on channels with points on; each channel has
  its own streak. A missed stream resets the streak. Milestones with a chat notification are 2, 3, 4 and 5+. The streamer
  can turn streaks off (then they reset). A streak of 3 streams or more can be «recovered» within 24 h after the end of the
  missed stream: watch at least 5 min of the recording, a clip or a story from that stream, or 5 min of the next live
  stream; recovery keeps the number but does not raise it.
- **What the help does not say:** how many minutes a person has to watch a stream for it to count in the streak (it only
  says 5 min for recovery), and a separate bigger reward «every 5 streams»: after the 5th stream each next one gives the
  same +450. A streamer on Twitch cannot set the reward sizes, only turn streaks off.
- An earlier entry in the handover notes («the official help gives no numbers») is already inaccurate: the viewer article
  gives all the numbers in a table.

The decision in SyrnykCast (В-501, В-502): default rewards follow Twitch's numbers (+300, +50 for each next stream, at
most +450), a stream from 10 min, a break from 30 min; counting after 5 min of watching (as for recovery on Twitch). A
«every 5th stream in a row» milestone with an extra +500 is the owner's wish; Twitch has none; 0 turns it off. Recovering
a streak by watching a recording is not done: stream recordings (В-708) came later, and watching a recording does not
count towards the streak.

## FFmpeg encoders on two computers (checked 21.11.2026)

The first computer: an older NVIDIA graphics card, driver 580, FFmpeg 9.0. The second: a newer NVIDIA graphics card
(driver 620) and integrated AMD graphics (Mesa 26.3, `renderD128`; NVIDIA is `renderD129`), FFmpeg 9.1.

- `scale_cuda` (scaling on NVIDIA): fails with driver 580 (`CUDA_ERROR_UNSUPPORTED_PTX_VERSION`, «Invalid argument» in
  FFmpeg), works with driver 620. The NVDEC → `scale_cuda` → NVENC path gives the same speed as through the processor, but
  the processor is busy at 3 % instead of 60 % (4K60 in four qualities).
- Vulkan Video: on the older graphics card with driver 580 `h264_vulkan` and `hevc_vulkan` work, `av1_vulkan` does not
  («Device does not support encoding av1!»). `h264_vulkan` with `-profile:v constrained_baseline` or `main` fails on this
  driver («Unable to get feedback for H.264 units»), and without a profile gives High. On the laptop `h264_vulkan` makes
  the server's qualities.
- Speed at 1080p60 on the older graphics card (the `testsrc2` test picture, without `-re`, 3 s): `h264_nvenc` 226 fps
  (3.8×), `hevc_nvenc` 276, `h264_vulkan` 333 (5.6×), `hevc_vulkan` 326, `libx264` veryfast 79 (1.3×), `libx265` ultrafast
  17, `libaom-av1` realtime cpu-used 8 15, `libvpx` realtime 22, `libvpx-vp9` realtime row-mt 43.
- The limit of simultaneous NVENC encodings: driver 580 is 8, driver 620 is 12 (the 13th: «incompatible client key»).
- `nvenc` writes «Width … exceeds …» and «Codec not supported» only at the `warning`/`verbose` levels; with
  `-loglevel error` only «No capable devices found» is visible, so the failure explanation also relies on the encoder's
  name.
- VA-API through `libva-nvidia-driver` only decodes; for encoding VA-API takes a non-NVIDIA node.

## Clips and streams on other platforms (checked 22.11.2026, В-541, В-542)

What the primary sources say:

| Platform | Uploading video from a program | Streaming from OBS or our forwarder | Chat |
|---|---|---|---|
| YouTube | `videos.insert`, resumable upload; «1 unit in the Video Uploads quota bucket», 100 uploads a day by default; up to 256 GB; «Videos uploaded from unverified API projects are not restricted to private viewing mode» ([videos.insert](https://developers.google.com/youtube/v3/docs/videos/insert), [quotas](https://developers.google.com/youtube/v3/determine_quota_cost)) | already there (В-483) | already there |
| PeerTube | OAuth: `GET /api/v1/oauth-clients/local`, then `POST /api/v1/users/token` with `grant_type=password`, then `Authorization: Bearer` ([REST, getting started](https://docs.joinpeertube.org/api/rest-getting-started)); upload with `POST /api/v1/videos/upload` or the resumable `/api/v1/videos/upload-resumable` (described in the [REST reference](https://docs.joinpeertube.org/api-rest-reference.html), not reread fully) | RTMP from OBS, «Permanent/recurring live: … replays will be separate videos» ([documentation](https://docs.joinpeertube.org/use/create-upload-video)); the page does not mention RTMPS | only with the [peertube-plugin-livechat](https://johnxlivingston.github.io/peertube-plugin-livechat/intro) plugin (XMPP, Prosody), installed by the PeerTube server's administrator |
| Odysee | no official upload API was found; the LBRY help describes only the app and the site; automation is through the `lbrynet` daemon with its own wallet (only community discussions, without an answer) | Odysee itself shows the RTMP server and key after creating a stream ([help](https://help.odysee.tv/category-livestreaming/streamingdestination/)); the help has no requirement about credits, a 2023 third-party guide mentions 50 LBC (not confirmed); «there's no option to automatically publish livestream replays» | there is one on the Odysee site |
| Twitch | Helix has no video upload: the Videos section has only «Get Videos» and «Delete Videos» | already there (В-483) | already there |

Twitch instead makes clips itself: `POST /helix/clips` «Creates a clip from the broadcaster's stream», only while the
channel is live, the `clips:edit` permission, length 5–60 s (30 by default); `POST /helix/videos/clips` makes a clip from a
recording (VOD) by `vod_id` and `vod_offset`, with the `editor:manage:clips` or `channel:manage:clips` permission
([Clips reference](https://dev.twitch.tv/docs/api/reference/clips)).

Conclusions for SyrnykCast:

1. **PeerTube is the best place both for clips and for stream recordings.** An open API, your own server or friends'
   server, no quotas. A permanent live keeps each recording as a separate video. The SyrnykCast forwarder already speaks
   RTMP, so PeerTube becomes one more forwarding destination. PeerTube's chat works only with the livechat plugin; a bridge
   to it (XMPP) is separate work.
2. **YouTube: clips can be uploaded.** 100 a day is plenty; videos from an unverified app are no longer forced private.
   The `youtube.upload` permission is needed (the channel's, not the bot's) and the Google app in the «In production»
   state, otherwise access disappears after 7 days (the same as for the bot, [guide](guide/platforms/youtube.md)).
3. **Twitch: uploading is not possible**, but when the stream also goes to Twitch, the site can ask Twitch to make its own
   clip of the same moment (`clips:edit`, up to 60 s). The clip then lives on Twitch, not on our disk.
4. **Odysee: streaming is possible** (plain RTMP: the server and key from its page), **uploading clips is not yet**:
   without an official API what remains is the `lbrynet` daemon with an LBC wallet on the server; that is hard and risky.
   Come back to it when Odysee publishes an API.
5. **Saving disk space.** A clip stays on the server until all chosen platforms confirm the upload; then the owner chooses
   whether to keep their own copy. A foreign player cannot be shown on the site without weakening the CSP (`frame-src`), so
   a clip card without its own copy leads to the platform with a link. That is the owner's decision.
6. The clips themselves are needed first ([CLIPS.md](CLIPS.md)): a ring buffer in the relay, cutting without re-encoding.

## Application sound, the VOD track and blur in OBS (checked 23.11.2026, В-552, В-553, В-555)

Read in the source code and checked in a real OBS 33.0.3 (OBS-Legacy) on Xvfb with temporary settings
(`scripts/obs-studio-check.sh` in the RustTheater repository):

1. **Tracks.** Every source with sound has a mask of six tracks (`obs_source_set_audio_mixers`, as in «Advanced Audio
   Properties»). The stream takes one track, the VOD recording another.
2. **«Twitch VOD Track»** is in the OBS profile: in advanced mode `[AdvOut] VodTrackEnabled`, `VodTrackIndex` (2 by
   default), in simple mode `[SimpleOutput] VodTrackEnabled` and always track 2. OBS sends it only to the «Twitch» service
   (`ServiceSupportsVodTrack`) and does not send it at all if it matches the stream track (`VodTrackMixerIdx`,
   `frontend/utility/AdvancedOutput.cpp`). A change takes effect from the next stream start. Writing to the profile
   through `obs_frontend_get_profile_config` + `config_save_safe` was checked.
3. **Sound of separate applications**: the obs-pipewire-audio-capture 1.2.2 plugin, the
   `pipewire_audio_application_capture` source: `CaptureMode` 1 (several applications), `ExceptApp` («all except the
   chosen»), an `apps` array with `value`, names from `application.process.binary` (`spotify`). The list of applications
   currently playing sound comes from the source instance's `AppToAdd` property. Desktop audio (`pulse_output_capture`)
   contains all applications, so RustTheater removes it from the clean tracks and puts its own source «all except the
   chosen ones and OBS» on them (output channel 10–63). OBS deletes a source outside a scene and channel at once; the
   module keeps a reference to it.
4. **YouTube without music** requires a separate track: the SyrnykCast stream and its forwarding (В-483) have one track.
   In obs-multi-rtmp 0.8.0.0 each target has its own mixer track (`mixerId`, from 0), its own VOD track (`audioTracks`
   with `output_track` 1) and a scene instead of the program (`scene` in the video settings); the file
   `obs-multi-rtmp.json` in the profile folder, with a BOM.
5. **Blur only for Twitch and YouTube.** The main OBS output always shows the program. So the blur is a Composite Blur
   filter (`obs_composite_blur`, key `radius`) on a separate scene «RustTheater · Twitch і YouTube», into which RustTheater
   nests the current program after every scene change. That scene is shown by the obs-multi-rtmp targets; for Twitch to be
   blurred and SyrnykCast not, Twitch has to go through an obs-multi-rtmp target and the main output to SyrnykCast.
6. **«Cinema».** `GET /api/v1/cinema` is open, `now.title` is the film that is playing; RustTheater asks once every 15 s.
7. **Loading a new build without installing.** OBS 33 first looks for modules in `$OBS_PLUGINS_PATH/<module>/<module>.so`,
   and then in the system folder (`plugin-manager/PluginModuleLoader_Linux.cpp`); a module with the same name is not
   loaded a second time.
8. «Number of memory leaks: 1» when closing such an OBS appears without the new code too (the installed version, no
   actions).

Not checked: a real stream to Twitch and YouTube, VOD recording, Spotify sound on the clean track by ear.

## GIF services (checked 25.11.2026, В-591)

Why free software developers are moving to KLIPY and advise against Tenor:

1. **Tenor no longer has an API.** Google stopped issuing new keys on 13.01.2026 and closed the Tenor API on 30.06.2026:
   requests return an error. The Tenor site and old `media.tenor.com` links work, so Tenor GIFs already sent to chat
   remain, but search through Tenor is not possible
   ([PC Gamer](https://pcgamer.com/hardware/google-kills-yet-another-api-shutting-out-all-non-google-platforms-from-favoured-gif-database/)).
2. **KLIPY** ([documentation](https://klipy.com/docs)): the API is free; first a test key (per the documentation, 100
   requests a minute), a production key on application at partner.klipy.com. KLIPY makes money from ads that it inserts
   between search and trending results; the «Recent» request takes `customer_id`, the person's identifier in your system.
   The API terms and the privacy policy could not be read.
3. **GIPHY** (owned by Shutterstock): a new key is beta, 100 requests an hour; a production key through the developer
   dashboard, where paid terms may be offered; a «Powered by GIPHY» mark next to results is required
   ([documentation](https://developers.giphy.com/docs/api)). The production key's limits are not officially published.

Conclusion for SyrnykCast:

- The site owner chooses the service: KLIPY by default, GIPHY as an option, Tenor only for old links (the safe sites
  registry В-523 keeps `media.tenor.com`).
- Viewers' privacy: search goes through the SyrnykCast server (`GuardedClient`) so the service does not see viewers'
  addresses; instead of a person's identifier the service gets a random number, the same only within one site; GIF
  pictures go through the server cache, like link thumbnails (В-461).
- KLIPY ads: find out whether they can be turned off, and if not, remove ad items from results or show them with a label;
  the owner decides when the code is written.

## «About» panels on Twitch (from the owner's screenshots, 25.11.2026, В-571, В-572)

Twitch's help page on Markdown (`help.twitch.tv/s/article/markdown-basics`) could not be read without JavaScript: the
server returns only a placeholder. From the owner's screenshots of the Twitch panel editor:

- A panel: «Panel Title», «Add Image», «Image Links To», «Image Accessibility Description», «Description».
- The description «Supports Markdown (no HTML)»; images are scaled to 320 pixels wide.
- Buttons «Add a Text or Image Panel» and «Extensions Panel»; panels stand in a grid of three per row.
- Channel goals in the header: the goal name, «N left», a number with the target («937/1000 Followers»), a progress bar.

Our editor must be able to do all this and more (В-572, В-575).

## Game catalogue site cards for embedding (checked 25.11.2026, В-577)

The game catalogue site (a separate project) already opens its data to other sites:

- Every card in «Recommendations» and the «Fundraiser album» has a page `card/<card>.html` and a separate card for
  embedding `embed/card/<card>.html` (the card alone on a transparent background). Ready embed code is in the pages'
  comments.
- Open JSON from the site's service: `…/updates.json?t=drives` (new fundraisers for the army), `…/games.json` (games from
  streams); the same topics in RSS and Atom feeds.
- Fundraiser amounts are only inside the progress SVG (`…/jar/<id>.svg`); there is no separate JSON with amounts (stage
  5ж).

The path without weakening the CSP: the SyrnykCast server reads this data through `GuardedClient` and draws the cards
itself; for fundraiser amounts it is better to add JSON on the catalogue site than to parse SVG. The model for an editor
with buttons above the selected text and LanguageTool (В-572) is that same site's editor; credit the source next to the
code.

## Stream recording format (В-708, checked 6–7 December 2026)

FFmpeg makes the recording without re-encoding from the transport stream that the server assembles from WebRTC frames.
Two formats were checked on a time-compressed five-hour recording (a 160×90 picture, 780 MB) through a server with HTTP
range support, in Chromium 158 and Firefox 159 from Playwright:

- **One fragmented MP4** (`-movflags +frag_keyframe+empty_moov+default_base_moof`, the fragment index at the end):
  survives a crash, but Chromium read the whole file (788 MB) before showing it, and Firefox showed a duration of 234 s
  instead of 18,000 and would not seek further. Not suitable.
- **Parts of a few minutes** (`-f segment -segment_format mp4 -segment_format_options movflags=+faststart`, a list
  `parts.csv` with the start and end of each part): each part is an ordinary MP4 with the index at the start, which
  FFmpeg rewrites in place, without a second copy. A crash loses only the part being written. The recordings page plays
  the parts one after another on one timeline. This format was chosen; a part is 5 minutes (`PART_SECONDS`).
  The check on 7 December: the server added a time-compressed five-hour recording in parts (60 parts of 5 min, 787 MB,
  17,999.97 s) to the list by itself after start, and the recordings page jumped to 4:59:00 in Chromium in 114 ms and in
  Firefox in 127 ms; the timeline showed «4:59:00 / 5:00:00». The largest server answer was one part (13.1 MB, the
  `Content-Length` header); the browsers never asked for the whole recording.

Size: GB per hour ≈ kbit/s × 0.00045 (6000 + 160 kbit/s gives 2.8 GB/h). FFmpeg copies Opus from the transport stream
into MP4 without re-encoding, and both browsers play it.


## Rewinding a live stream: the live window (В-733, checked 12 December 2026)

The question: can the part of the recording still being written be played, and how should the player move between the
live stream and the recording. Checked with FFmpeg n9.1 on the test computer.

- **An unclosed MP4 part does not play.** A part with `movflags=+faststart` consists during recording only of the
  `ftyp`, `free` and `mdat` boxes (the `mdat` size is still zero); FFmpeg writes the `moov` index when it closes the part.
  FFmpeg itself does not open such a part («moov atom not found»), let alone browsers.
- **The live window is a second output of the same FFmpeg.** The `tee` muxer gives the same packets (copied or encoded
  once, В-711) to two outputs: the recording parts (`f=segment`, as before: a closed part has the boxes
  `ftyp, moov, free, mdat`) and an HLS playlist of fragmented MP4 pieces of 2 s (`f=hls`, `hls_segment_type=fmp4`,
  `hls_flags=delete_segments`). A piece has the boxes `styp, sidx, moof, mdat`, which the browser's `MediaSource` accepts.
  Both outputs share one timeline: piece No. 12 starts at 24.07 s, part No. 2 at 20.07 s, as it should with a 2 s step and
  10 s parts. The window holds the part being written and 2 min before it (`window_pieces`: 210 pieces for 5 min parts);
  FFmpeg deletes old pieces itself, and the server deletes the `live/` folder when the recording ends. A failure in the
  window does not stop the recording (`onfail=ignore`).
- **Piece times**: the server takes them from the first piece's `tfdt` box (the track clock from the `mdhd` box of
  `init.mp4`) and the `#EXTINF` durations; codecs for `MediaSource` from `avcC` (H.264 profile and level) and the audio
  entry (`Opus`, `mp4a`). The parsing is `syrnyk-media/src/live_window.rs`; piece names are checked against FFmpeg's
  pattern.
- **Moving between the stream and the recording.** During rewinding the WebRTC connection stays, but the server sends the
  viewer only sound (the same path as for a background tab, В-583), and the stream picture is paused and muted. The live
  connection does not accumulate what was missed, so «Live» returns the stream at once and without extra delay. The
  recording plays in a separate `<video>` over the stream: closed parts as ordinary MP4 files, the last minutes through
  `MediaSource` (`ManagedMediaSource` on iPhone).
- **The in-memory clip buffer (В-119, В-122) does not exist in the project yet** ([CLIPS.md](CLIPS.md) is only a plan),
  so rewinding relies only on the recording, and a clip is cut from the recording.

## Sharper upscaling: AMD FSR 1 (В-734, checked 12 December 2026)

- The repository [GPUOpen-Effects/FidelityFX-FSR](https://github.com/GPUOpen-Effects/FidelityFX-FSR), branch `master`:
  the MIT licence in `license.txt`, the line «Copyright (c) 2021 Advanced Micro Devices, Inc. All rights reserved.»; the
  text is standard, with the condition to keep the copyright notice and the permission «in all copies or substantial
  portions».
- The shader code is `ffx-fsr/ffx_fsr1.h` (header «v1.20210629»), with the same MIT notice at the top. The pass names come
  from there: «[EASU] Edge Adaptive Spatial Upsampling» and «[RCAS] Robust Contrast Adaptive Sharpening».
- EASU takes 12 surrounding points, finds the direction and strength of an edge by brightness, weights the points with a
  Lanczos 2 approximation stretched along the edge, and clamps the result to the four nearest points so there are no
  halos. RCAS sharpens using a five-point cross and limits it so values do not go out of range. The sharpening strength is
  in «stops»: 0 is the strongest, each stop is half as strong.
- SyrnykCast copies no AMD files: `web/assets/fsr.js` is written anew in GLSL ES 3.0 for WebGL 2 with the same formulas and
  constants, so the MIT notice sits next to the code and in `THIRD-PARTY-NOTICES.md`.
- Without WebGL 2 (an old device, hardware acceleration turned off) the player keeps the browser's ordinary upscaling.

## Android app: Kotlin and Material 3 (В-775…В-779, checked 17 December 2026)

The owner's question: does a Kotlin app really use fewer phone resources than a Tauri one, especially on an old phone
with 4 GiB of memory.

- **Where Tauri's weight on Android comes from.** Tauri shows the whole interface in Android System WebView. Per Google's
  documentation, WebView is a full Chromium engine with a separate renderer process; in their example after several
  allocations the app process took about 18.9 MB (PSS) and the renderer about 55 MB
  ([WebView memory](https://developer.android.com/topic/performance/memory/guide/webview-memory)). A Compose app draws the
  list itself and starts no second process. How much less that is for SyrnykCast specifically only a measurement will show
  (В-776): neither build has been measured yet.
- **What «fast start» means.** Android vitals considers a start excessive if a cold start takes 5 s or more, a warm one
  2 s, a hot one 1.5 s; they measure the time to first frame (TTID)
  ([Android vitals](https://developer.android.com/google/play/vitals/launch-time),
  [Launch time](https://developer.android.com/topic/performance/launch-time)).
- **Google's advice for weak phones** ([Android Go: startup](https://developer.android.com/guide/topics/androidgo/optimize-startup)):
  Baseline Profiles give about 30 % faster code from the first run; nothing heavy in `Application` during start; work off
  the main thread; StrictMode to find blocking; avoid synchronous binder calls. Operations longer than 20 ms in a start
  trace are worth examining
  ([start analysis](https://developer.android.com/topic/performance/appstartup/analysis-optimization)). Measuring is with
  Macrobenchmark ([codelab](https://developer.android.com/codelabs/android-macrobenchmark-inspect)).
- **Material 3 in Compose** ([Material Design 3 in Compose](https://developer.android.com/develop/ui/compose/designsystems/material3)):
  `MaterialTheme` of three parts (`colorScheme`, `typography`, `shapes`); dynamic colours from the wallpaper on Android 12
  and newer, older versions need their own light and dark schemes; ready components already take the right colour roles.
  Architecture follows [Google's recommendations](https://developer.android.com/topic/architecture/recommendations):
  screen state in a `ViewModel`, unidirectional data flow.
- **Video without a browser engine.** The SyrnykCast stream reaches the viewer through WebRTC (WHEP, `/whep`); there is no
  live HLS. Without WebView this needs a native WebRTC library (libwebrtc, C++ from Google; Chrome uses it too). A ready
  build for Android is [GetStream webrtc-android](https://github.com/GetStream/webrtc-android)
  (`io.getstream:stream-webrtc-android`, Apache-2.0; WebRTC itself is BSD). The first step without an own player: native
  list, overview and notifications, and the channel page in the system engine, as now.
- **Why no Rust core.** There is little client logic (addresses, `/api/v1/status` requests, JSON parsing), and in Kotlin it
  is simpler than a UniFFI/NDK bridge: less code, fewer `.so` libraries per processor, faster builds. Rust makes sense only
  for one measured bottleneck (В-775) and maybe for Lystuvalka cryptography (В-779, a question for the owner).
- **What is not checked here.** The agent environment has no Android SDK, and it can be installed only by accepting
  Google's licence (the owner's decision); Google Maven (`dl.google.com`) is not reachable from here. So only the pure
  Kotlin JVM module is built and tested here; the owner builds the Android module.

## A viewer's bad network (В-22, checked 29 December 2026)

Measured with `web-tests/bad-network.mjs`: a server, a test stream of 720p (2.5 Mbit/s) with the server's 480p and 240p,
and a Chromium viewer whose packets go through a spoilt network. Every row is 35–55 s; «guessed» is the sound the browser
made up in place of what was lost (heard as crackling).

| Network | Before | After |
|---|---|---|
| loses 5 %, delay 60–80 ms | 240p, 3 stops (0.8 s), 2.0 s guessed | 720p, 1 stop (0.2 s), 0.9 s guessed |
| loses 10 %, delay 25 ms | 240p, 14 stops (3.9 s), 4.8 s guessed | 720p, 2–4 stops (0.5–1.2 s), 2.2–2.8 s guessed |
| lets 1.8 Mbit/s through | stands still for 4 s, then 240p | stands still for 4 s, then 480p |
| lets 0.7 Mbit/s through | 240p, a stop of 4 s every half a minute | 240p, tries after 1, 2, 4 and 8 minutes |

- With random losses a lighter quality does not help: at 10 % lost 240p stopped as often as 720p. What helps is 200 ms in
  hand (`jitterBufferTarget`): at the same 10 % no stops were left at 720p.
- Chromium does not ask for lost sound again. It does offer RED (RFC 2198), and the str0m library can switch it on for
  each viewer separately, with no new negotiation. The server does so after two reports with 1 % lost or more (a report
  on sound comes every 5 s) and switches it off after a calm minute, so the first 10–15 s of sound are still guessed.
- Firefox, Safari and mobile networks were not checked. A browser that does not offer RED gets the sound as before.
- **On the way from OBS to the server.** OBS does not offer RTX (a separate stream for packets sent again): when asked,
  it sends [the same packet once more](https://github.com/obsproject/obs-studio/discussions/10568). Without RTX the str0m
  library asks for nothing, so every lost packet cost viewers a frame, and the frames up to the next keyframe showed a
  broken picture. Now the server asks: with 10 % lost, all 300 frames of 300 arrive instead of 210, and all of the sound
  (the test `crates/syrnyk-media/tests/lost_from_obs.rs`, where a test program repeats packets as OBS does). The order is
  mended as well: a frame that came the second time, and so late, no longer goes to viewers after the next one.
- **A start from afar (31 December 2026).** Chromium checks the path to the server with requests about 50 ms apart, and
  after three of them is silent for about a second. When the way to the server and back takes more than 100 ms, all three
  leave before the first answer, so the browser names the path it picked only in the fourth, though it has begun the
  encryption handshake by then. In ICE-lite mode the str0m library sends nothing before that. The server now answers at
  once by the path the handshake came: with 150 ms to the server and back, 0.3 s pass from the first answered check to a
  ready connection instead of 1.4. Firefox, Safari and mobile networks were not measured.
- **When the browser has no keyframe (1 January 2027).** Chromium asks for one 0.2 s after it was left without, and goes
  on asking; OBS does not answer. A packet lost before the first one that came is never asked for again. Worse, the
  size and the other parameters of the video (SPS and PPS) travel in one small packet before the picture, and when the
  picture arrives first, Chromium throws it away («No PPS with id 0 received» in its log) and never asks for it again.
  With 10 % lost and a keyframe every 8 s, 6 viewers of 56 waited more than 3 s for the first picture, and three of them
  were given the backup way after 8 s, as if their browser had no decoder. Now the relay answers itself with the frames
  since the last keyframe and sends the parameters twice: the longest wait of 56 is 1.9 s. After 4 s without the network
  the picture returns in 0.15–0.2 s instead of 2–8. Chromium takes frames with an earlier time than the last it showed,
  shows them quickly one after another and is live again 1–2 s later. Firefox and Safari were not measured.
- Whether OBS answers a request to repeat the sound was not checked with a real OBS. A program that cannot repeat leaves
  the request unanswered, and all goes on as before.
