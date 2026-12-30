# Streaming to Twitch and YouTube through the server

[Українською](restream.uk.md)

OBS sends the stream only to your SyrnykCast site, and the server itself forwards it to Twitch and YouTube. The
obs-multi-rtmp plugin is not needed, and when you press «Stop Streaming» in OBS, the stream ends on all platforms at once.

There is another way: the obs-multi-rtmp plugin in OBS ([Connecting OBS](obs.md)). Choose one of the two
for each platform: if both send to Twitch, Twitch gets two streams and accepts only one.

## What you need

- SyrnykCast with OBS already connected ([Connecting OBS](obs.md)). The video in OBS is **H.264**: that is what Twitch
  and YouTube accept over RTMP.
- A keyframe interval in OBS of **1 or 2 s** (Settings → Output → Output Mode «Advanced» → «Keyframe Interval»). Twitch
  and YouTube recommend 2 s and do not accept more than 4 s.
- **Upload** speed on the computer with SyrnykCast: each platform gets a separate stream. An original of 6 Mbit/s to
  Twitch and YouTube is another 12 Mbit/s on top of the site's viewers.
- FFmpeg on the computer with SyrnykCast (the container already has it). It only turns the Opus sound from OBS into
  AAC, which the platforms accept. The server does not re-encode the picture.

## Step 1. The stream key

A stream key is a secret string by which the platform knows which channel the stream goes to. The site keeps it
encrypted and shows only its last four characters.

**The simplest way is to take the key from the connected account.**

1. Open the owner panel: «Етер» → «Трансляція» (Stream → Broadcast), the «Етер на Twitch, YouTube й інші сервіси» (Stream to Twitch
   and YouTube) card.
2. Press «Взяти ключ з Twitch» (Take the key from Twitch) or «Взяти ключ з YouTube» (Take the key from YouTube).

For Twitch a connected channel is needed (Підключення → Бот і платформи → «Канал»; Connections → Bot and platforms →
Channel). If the channel was connected before 22 November 2026, Twitch has not yet given the site permission to read
the key: disconnect the channel and connect it again, and on the Twitch page agree to let the site read the stream key.

For YouTube the key comes from the connected YouTube account. If that account is a separate bot and the stream goes to
another channel, paste the key by hand.

**By hand.** Expand «Вставити ключ вручну» (Paste the key by hand) and paste the key:

- Twitch: dashboard.twitch.tv → «Settings» → «Stream» → «Primary Stream key» → «Copy».
- YouTube: YouTube Studio → «Create» → «Go live» → the «Stream» tab → «Stream key» → «Copy». If YouTube asks you to
  verify the channel, do it: YouTube allows the first stream on a new channel only 24 hours after verification.

**A check without a stream.** Once the Twitch key is saved, tick «Перевірка з'єднання без етеру» (Connection check
without a stream) and start streaming in OBS: Twitch accepts the stream but shows nothing on the channel, and the card
says «Перевірка з'єднання: потік доходить до Twitch» (Connection check: the stream reaches Twitch). After the check,
untick it, otherwise the real stream does not go to the channel. (The site adds `?bandwidthtest=true` to the key; that is
how Twitch recognizes a check.)

## Step 2. Settings

In the card, for each platform:

1. Tick «Пересилати етер на Twitch» (Forward the stream to Twitch), or YouTube.
2. «Сервер прийому» (Ingest server): for Twitch, «Найближчий (вибирає Twitch)» (Nearest, Twitch chooses); another
   server from the list only when the connection to the nearest one is bad. YouTube has one server.
3. «Якість для платформи» (Quality for the platform):
   - «Оригінал з OBS» (Original from OBS): what OBS sends;
   - a height (1080p, 720p…): a lighter quality made by OBS (simulcast) or by the server («Хто робить якості для
     глядачів» (Who makes the qualities for viewers) in the same section). Twitch recommends up to 6 Mbit/s: if the
     original is bigger, send 1080p or 720p to Twitch.
4. «Звук для платформи» (Sound for the platform): 160 kbit/s suits both platforms.
5. Press «Зберегти» (Save).

## Step 3. The stream

Start streaming in OBS as usual. In a second or two the card shows «Етер іде на Twitch з …» (The stream goes to Twitch
with …) with the picture size and the bitrate. To end the stream everywhere, press «Stop Streaming» in OBS: the server
tells the platforms at once that the stream has ended.

Settings changes take effect at once. If the stream is already running, the platform starts receiving it anew from the
next keyframe, so there is a short break.

## Other services: Kick, your own server and more

Any service that gives an RTMP or RTMPS address and a stream key is added in the same card: «Інші сервіси» (Other
services) → «Додати інший сервіс» (Add another service). You can have up to five at once.

1. **«Назва» (Name)** — whatever suits you.
2. **«Адреса сервера» (Server address)** — the service shows it next to the key, usually as "Stream URL" or "Server", for
   example `rtmps://ingest.example.ua/app`. Kick shows it in the channel settings, "Stream URL and Key".
3. **«Ключ етеру» (Stream key)** — from the same place. The site keeps it encrypted and shows only its end.
4. Quality and sound are chosen as for Twitch.

The server connects only to addresses on the internet. If the service runs in your local network, tick «Сервіс у моїй
локальній мережі» (The service is in my local network). The chat of such services doesn't come to the site: only the
broadcast is forwarded.

An `rtmp://` address without the letter s sends the key as plain text. When a service gives both, take `rtmps://`.

## If something is wrong

The card says what happened in plain words. Most often:

| What the card says | What to do |
|---|---|
| «Немає ключа етеру» (No stream key) | Step 1. |
| «Платформа закрила з'єднання, щойно отримала ключ етеру» or «відхилила ключ» (The platform closed the connection as soon as it got the stream key, or rejected the key) | The key is wrong or was changed on the platform. Take the key again. |
| «Twitch не дозволив читати ключ етеру» (Twitch did not allow reading the stream key) | Disconnect and connect the Twitch channel again, agreeing to let the site read the stream key, or paste the key by hand. |
| «OBS надсилає відео не в H.264» (OBS does not send H.264 video) | In OBS: Settings → Output → Video Encoder: H.264 (x264, NVENC H.264, QuickSync H.264 or another H.264). |
| «Ключовий кадр приходить раз на … с» (A keyframe comes once every … s) | In OBS: «Keyframe Interval» 1 or 2 s. |
| «Сервер не знайшов адресу платформи» or «Сервер платформи не відповідає» (The server did not find the platform's address, or the platform's server does not answer) | The computer with SyrnykCast has no internet, DNS does not work, or the firewall does not let connections out to port 443. |
| «Не вдалося встановити захищене з'єднання» (Could not set up a secure connection) | The time on the computer with SyrnykCast is wrong, or the `ca-certificates` package is out of date. |
| «Сервер не встигав надсилати етер» (The server could not keep up sending the stream) | Upload speed is not enough. Choose a lighter quality for the platform or forward to one platform only. |

When the connection to a platform breaks, the server makes it again by itself: the first tries come after 1, 2 and 5 seconds,
the next ones every 10 seconds, and the picture goes on from the next keyframe. A break is noticed after 10 seconds even
when nobody says a word about it, as when the router reconnects.

When the cause is unclear, there is a **«Скопіювати опис для ШІ»** (Copy a description for AI) button under the message:
it prepares a description of the problem without keys and addresses, which you can paste into any chat assistant
([details](manual-and-ai.md)). The **«Вручну»** (By hand) button under each platform shows what exactly the
server does, and how to send the stream to the platform with OBS alone if forwarding through the server does not suit
you.

## How it works

The server gives the stream key to no other program: SyrnykCast itself keeps the connection to Twitch and YouTube
(the RTMPS protocol, that is RTMP with encryption). FFmpeg gets only the picture and the sound, without the key. For Twitch
and YouTube the server connects only to their own ingest servers, and for other services only to the address the owner
typed. The sound and the picture go with the same timestamps as in OBS, so they don't drift apart.
