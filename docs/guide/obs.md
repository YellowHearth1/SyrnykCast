# Connecting OBS

[Українською](obs.uk.md)

## The simplest way: RustTheater sets up OBS itself

[RustTheater](#rewards-in-obs) is an OBS plugin for this site's rewards. Once connected to the site by its address, it
fills in the **WHIP** service, the server and the stream key in OBS itself. Nothing has to be copied.

1. On the site: **«Нагороди» → «Програми» → «Чекати на підключення»** (Rewards → Programs → Wait for a connection).
2. In OBS: **Tools → RustTheater**, the **«Акаунти»** (Accounts) page; in the **SyrnykCast** card type the site's address
   and press **«Підключити»** (Connect). RustTheater shows an eight-character code.
3. On the site, type this code into the **«Код, який показує RustTheater»** (The code RustTheater shows) field and press
   **«Підключити»** (Connect). The request says that the program will also set up the broadcast: that is how the site asks
   your permission to give it the key.
4. In a few seconds RustTheater says that the broadcast in OBS is set up. Press **Start Streaming** in OBS.

What can happen:

- **OBS already has Twitch, YouTube or another server set up.** RustTheater changes nothing by itself and asks whether to
  replace it. Answering «keep» leaves everything as it was; the **«Налаштувати трансляцію в OBS»** (Set up the broadcast
  in OBS) button in the same card asks again.
- **«Restart OBS once».** WHIP carries sound with the Opus codec, and OBS turns on a new audio codec only after a
  restart. Close OBS and open it again.
- **A stream is already running.** During a broadcast RustTheater does not change the settings: end the stream and press
  the button again.
- **A new key.** After the «Створити новий ключ» (Make a new key) button on the site, RustTheater takes the new key itself
  the next time OBS starts, or at once after the **«Set up the broadcast in OBS»** button.
- **«This program is not allowed to set up the broadcast».** RustTheater was connected with a token by hand or by an
  older version. Disconnect the site in RustTheater and connect it by address again.

## The address and the key by hand

Without RustTheater, the settings are moved into OBS by hand:

1. Open the site's settings, the **«Трансляція»** (Broadcast) tab.
2. In OBS open **Settings → Stream**.
3. In the **Service** field choose **WHIP**.
4. Copy the **WHIP server** and the **Bearer Token** from the site into the OBS fields of the same names.
5. Press **Apply**, then **Start Streaming**.

The key gives the right to stream to your site, so don't show it on screen. The «Make a new key» button turns the old one
off at once, and a broadcast that came with it stops. So if a stranger got the key and streams to your channel, press
that button: their broadcast ends and they cannot begin another. Then put the new key into your own OBS.

## The old way: RTMP

OBS 30 and later can send WHIP. If your OBS is older, you use another streaming program, or OBS is already set up for RTMP and you would rather not touch it, the site can take the broadcast over RTMP too. It is off by default, because it opens one more port.

1. On the **«Трансляція»** (Broadcast) tab, in the **«Старий спосіб: RTMP»** (The old way: RTMP) card, tick **«Приймати етер по RTMP»** (Take the broadcast over RTMP) and press **«Зберегти»** (Save). The port is **1935** by default.
2. Open this TCP port in the server's firewall, for example `sudo ufw allow 1935/tcp`, and forward it on the router just like the site's port. If the server runs in a container, publish the port too: in `compose.yaml` (or `syrnykcast.container`) remove the `#` before the line with `1935` and start the container again.
3. In OBS open **Settings → Stream**, **Service: Custom**. The **Server** is the address from the card, for example `rtmp://stream.example.ua:1935/live`. The **Stream Key** is the same as for WHIP.
4. In **Settings → Output** choose the **H.264** encoder and **AAC** sound, and **B-frames: 0**.
   OBS usually makes them by itself, and browsers show such a stream live in jerks, about a picture a second. The site
   notices: viewers get the qualities the server makes, or without those go over to the backup way in a few seconds, which
   is smooth but a few seconds later. The card and the Studio say when a stream has B-frames.

The server turns the broadcast into what viewers get: it passes the H.264 picture on as it is and turns the AAC sound into Opus with FFmpeg. Recordings, clips and forwarding to Twitch and YouTube work just as with WHIP. One program at a time sends: a new connection with the right key replaces the earlier one, so OBS goes on at once after the network drops. The site refuses a wrong key before it takes a single frame, keeps out frequent tries from one address, as for WHIP, and closes a connection that shows no key within 15 seconds, so nobody can keep the door busy.

RTMP does not encrypt the connection, so the stream key travels the network as plain text. If OBS and the server are on the same home network, that is fine. Over the internet WHIP is safer.

### RTMPS: the same, encrypted

RTMP does not encrypt the connection; RTMPS does, as on Twitch and YouTube. Both can be open together, or just one.

- **What it gives:** nobody on the way can read the stream key.
- **What it costs:** the connection takes one more exchange to set up, once at the start of a broadcast. On the same computer that is 1.6 ms instead of 0.2 ms; over the internet usually 30–80 ms more. After that each frame is delayed by a few microseconds, and the server's processor in a 720p 2.5 Mbit/s measurement is the same: 7.9 % of a core against 7.8 % for RTMP (25 December 2026).
- **What it needs:** your domain's certificate. OBS checks it, so a self-signed one will not do.

1. Put the certificate and key into the `rtmps` folder inside the server's data folder: `fullchain.pem` and `privkey.pem`, as Let's Encrypt names them. Only the server's account should be able to read them. The server picks up a renewed certificate by itself on the next connection, so after a renewal copying the files again is enough.
2. In the **«Старий спосіб: RTMP і RTMPS»** card tick **«Приймати етер по RTMPS»** and press **«Зберегти»**. The port is **1936** by default: 443 belongs to the site, and the server, without administrator rights, does not open ports below 1024. Open this port in the firewall and on the router.
3. In OBS the **Server** is the address from the card, for example `rtmps://stream.example.ua:1936/live`; the key is the same.

## If the connection with OBS breaks

OBS connects again by itself. The site waits for it for 2 minutes: it is the same stream, so Discord gets no second
notice, the statistics count one stream, and reward limits «per stream» do not start over. Viewers see that the
connection broke and that the stream goes on by itself. When your computer loses the internet and OBS falls silent
without a word, they see it within 3 seconds, and the studio says «ЧЕКАЄМО НА OBS» (Waiting for OBS) instead of
«НАЖИВО» (Live). How long to wait (0 to 15 minutes) is chosen in the panel: «Сайт» (Site), card **«Коли зв'язок з OBS
обривається»** (When the connection with OBS breaks).

When you press «Stop Streaming» in OBS, the stream ends at once. A recording after a break starts as a new file.

## Encoding

Open **Settings → Output** and choose the **Advanced** mode:

- keyframe interval: **1 s**;
- B-frames: **0**;
- profile: **baseline** or **main** (Firefox plays only baseline in WebRTC; with the main profile it gets only the
  qualities the server makes in «Server» mode, and without them the stream the backup way, a few seconds later).

The **«Перевірити комп'ютер»** (Check the computer) button on the «Трансляція» (Broadcast) tab finds the graphics card,
tries the encoders and suggests a quality for each chosen platform. **«Виміряти навантаження»** (Measure the load) checks
whether the encoder keeps up.

## Check

Go back to the «Що зробити спершу» (What to do first) tab and press **«Перевірити»** (Check) next to the OBS step. If the
server is getting video, the tick appears by itself.

During the stream the **«Що отримують глядачі»** (What viewers get) card in the studio shows each quality (size, frames
a second, bitrate, codec) and the sound. It warns when no sound arrives, when there are fewer than 20 frames a second, when
not every browser plays the codec, when a full frame (a keyframe) comes less often than every 3 seconds, and when
a broadcast has B-frames.

### A rehearsal: check without viewers

In the studio press **«Увімкнути пробний етер»** (Turn on a rehearsal), then start streaming in OBS. Only you and the
editors see it:

- the «What viewers get» card shows the qualities, frames, bitrate and sound, and **«Показати картинку»** (Show the
  picture) plays the stream itself;
- the site tells viewers that there is no stream; no notifications go out, the statistics count no stream, nothing is
  recorded and nothing goes to Twitch, YouTube or other platforms.

When all is well, press **«Почати для всіх»** (Start for everyone); OBS keeps running. Only then does an ordinary stream
begin, with notifications, recording and forwarding, and its length counts from that moment. To finish without viewers,
stop streaming in OBS and press **«Вимкнути»** (Turn off).

A rehearsal stays on after OBS stops, so you can try settings as many times as you like. A forgotten one does not hide a
real stream: when OBS has not come for 12 hours, it turns itself off. While viewers already watch a stream, a rehearsal
cannot be turned on.

## Several qualities: who makes them

A viewer chooses the quality in the menu under the video: **«Auto»**, each height separately (for example 1080p, 720p,
480p, 360p, 144p) or **«Audio only»**. «Auto» takes the lowest quality that is enough for the player's size on this
screen: on a phone that is usually 360p, in a laptop window 720p, full screen 1080p. That way the site does not load a
weak device with a frame bigger than its screen. If data saving is on in the browser, «Auto» starts with the lightest
quality.

When a viewer's internet gets worse, «Auto» looks at what exactly happened:

- **The connection is narrow:** the quality goes down to the one that comes through. «Auto» tries a higher one again in
  half a minute, and after every failure it waits longer, up to 8 minutes, because every try costs a few seconds of a
  picture that stands still.
- **The network loses a part of the data** (a mobile network, weak Wi-Fi): a lighter quality does not help with that, so
  the quality stays, and the picture and the sound come 0.2–0.4 s later: in that time what was lost comes again. After
  two minutes without losses the delay goes away.
- **The sound:** a viewer who loses packets gets every piece of the sound twice, so that the voice does not crackle. This
  doubles the traffic of the sound (not of the video) for that viewer only, and only while the network loses packets.

These qualities are made either by the computer with OBS or by the SyrnykCast server. The choice is in the owner panel:
**Трансляція → «Хто робить якості для глядачів»** (Broadcast → Who makes the qualities for viewers).

| | The computer with OBS (default) | The SyrnykCast server |
|---|---|---|
| What OBS does | sends up to 3 qualities at once (simulcast) | sends 1 H.264 quality |
| What the server does | only hands them out, almost without load | makes up to 4 lighter qualities that you tick |
| How many qualities the viewer gets | up to 3 and «Audio only» | up to 5 (the original and 4 lighter) and «Audio only» |
| When to choose | a server without a graphics card and with a weak processor (for example, an inexpensive VPS) | the computer with OBS can't encode several qualities, or more than three qualities are needed; the server has a graphics card or a strong processor |
| Delay of the lighter qualities | as the original | 0.1–0.15 s more |

**The computer with OBS.** In OBS 32.1 or newer choose 3 simulcast layers on the «Stream» page.

### The set «1080p, 720p, 480p, 360p, 144p and audio only»

1. In OBS open **Settings → Video** and set **Output (Scaled) Resolution** to 1920×1080.
2. **Settings → Output**: an H.264 encoder (for example «NVIDIA NVENC H.264»), a bitrate to your taste, for example 10000
   kbit/s.
3. In OBS on the «Stream» page choose 1 layer (no simulcast).
4. In the owner panel open **Трансляція → «Хто робить якості для глядачів»** (Broadcast → Who makes the qualities for
   viewers) and in the «Хто робить якості» (Who makes the qualities) field choose **«Сервер SyrnykCast»** (The SyrnykCast
   server).
5. In the **«Які якості робить сервер»** (Which qualities the server makes) frame tick **720p, 480p, 360p and 144p**. The
   bitrate field can stay empty: then the server takes the number shown in grey (720p 2500, 480p 1200, 360p 700, 144p 180
   kbit/s).
6. Press **«Зберегти»** (Save) and start streaming. The card says, for example: «Сервер робить 720p (2500 кбіт/с), 480p
   (1200 кбіт/с), 360p (700 кбіт/с), 144p (180 кбіт/с) з оригіналу 1920×1080, кодувальник NVIDIA NVENC» (The server
   makes 720p … from a 1920×1080 original, NVIDIA NVENC encoder).

The server makes at most four qualities: a fifth tick is unavailable until you untick one of the four. Heights not lower
than the original the server skips: from a 720p original the 1080p tick gives nothing. If nothing is ticked, the server
itself makes two lighter qualities by the original's size (from 1080p, 720p and 360p; from 720p, 480p and 240p).

### The encoder on the server and possible failures

The encoder is chosen by itself by default: first the graphics card (NVENC, Quick Sync, VA-API, Vulkan Video), and
without one the processor (libx264). Vulkan Video is an open way to encode with an AMD (RADV driver), NVIDIA or Intel
graphics card; on NVIDIA driver 580 it encodes only the High profile, so a browser that plays only Baseline gets just the
original from it. The other encoders make the lighter qualities in H.264 Baseline, so even a browser that does not play
the original's profile sees them (Firefox accepts only Baseline in WebRTC).

**Everything on an NVIDIA graphics card.** If the encoder is NVENC and the hardware check showed that the graphics card
also scales the frame (`scale_cuda`), the server decodes, scales and encodes on the graphics card: the speed is the
same, and the processor is busy at 3 % instead of 60 % (4K60 in four qualities, a newer NVIDIA graphics card, driver 620).
With driver 580 `scale_cuda` does not work (`CUDA_ERROR_UNSUPPORTED_PTX_VERSION`); then the processor scales, as
before. If the graphics card path breaks during a stream, the next try 20 seconds later goes through the processor.
Nothing needs turning on: the server chooses itself.

If FFmpeg stopped, the card says in plain words what happened, shows FFmpeg's own words and tries again in 20 seconds.

**When the computer cannot keep up.** Encoding on the processor gets less of it than OBS, the game and the stream itself
on the same computer: they go first. If the qualities still fall behind twice in a row (by more than 3 seconds at once, or
by more than 0.7 seconds for 8 seconds without a break), the server leaves out the heaviest one and makes the rest: a steady
360p is better than a 720p that keeps stopping. A viewer who chose the quality left out gets the nearest lighter one, and
the chosen one again when it returns. After 10 minutes the server tries to make it again; if it still falls behind, it waits
20 minutes, then 40, up to 80. When even the lightest one is too much, viewers get the original. The card says which quality
is missing now and why. There is nothing to set; a new stream after a break of 10 minutes and the «Зберегти» (Save)
button start with every quality.

| What the card says | What to do |
|---|---|
| «Відеокарта не дозволяє стільки кодувань одночасно» (The graphics card does not allow that many encodings at once) | Each server quality is a separate encoding. GeForce drivers limit the number of simultaneous NVENC encodings per computer: driver 580 to 8, driver 620 to 12, older ones to 3 or 5. If the site runs on the same computer as OBS, the OBS encoding and each obs-multi-rtmp output with its own encoder count too. The server makes as many qualities as the graphics card allows, the lightest first. To have them all, untick one or two, or update the NVIDIA driver. |
| «Зараз без 720p: комп'ютер не встигав робити всі якості» (Without 720p for now: the computer could not make every quality in time) | Untick the qualities you can do without, choose a graphics card encoder or close heavy programs on this computer. |
| «Цей комп'ютер не встигає робити навіть найлегшу якість» (This computer cannot make even the lightest quality in time) | The same, or go back to «Комп'ютер з OBS» (The computer with OBS), or give the encoding to [another computer](encoder-computer.md). |
| «Драйвер відеокарти застарий для цього FFmpeg» (The graphics card driver is too old for this FFmpeg) | Update the NVIDIA driver or choose the «Процесор (libx264)» (Processor) encoder. |
| «Сервер не бачить відеокарти для цього кодувальника» (The server does not see a graphics card for this encoder) | Choose «Самостійно (спершу відеокарта)» (By itself, graphics card first) or «Процесор (libx264)» (Processor), or check that the graphics card driver is installed. |

Checked live on 20–21.11.2026 on an older NVIDIA graphics card (driver 580): a 1920×1080 test stream at 10 Mbit/s, the
server with NVENC made 720p, 480p, 360p and 144p without gaps. A viewer in Firefox got each: 1920×1080 (delay ≈ 70–90
ms), 1280×720, 854×480, 640×360 and 256×144 (≈ 200–220 ms); on «Audio only» no video arrived at all. «Auto» in a window
1280 points wide took 720p, in a 400-point window 360p, both at once, without 1080p at the start. Driver 580 allowed
exactly 8 NVENC encodings (driver 620, 12); when 6 were taken, the card explained there were too many encodings, and as
soon as they were freed, the server brought the qualities back itself.

## Bitrates and viewers' weak internet

Next to each quality the viewer sees numbers: «1080p · 10 Mbit/s», «144p · 180 kbit/s», «Audio only · 104 kbit/s». The
numbers are real: the site measures them every second.

**The sound is the same on all qualities.** OBS sends it, the server does not re-encode it, so on the lowest quality the
sound is as clean as on the highest. The audio bitrate is set in OBS: **Settings → Output**, the «Audio Bitrate» field;
96–128 kbit/s is enough for Opus. A viewer with very weak internet can choose **«Audio only»**: then no video is sent at
all.

**Who sets the bitrate.** A viewer chooses from the qualities there are, but a separate bitrate for each viewer is
impossible: it would mean a separate video encoding for each, and no home computer can take that. The streamer sets the
bitrates:

- **The computer with OBS:** the bitrate of each simulcast layer is in the OBS settings.
- **The SyrnykCast server:** the field next to each height in the «Which qualities the server makes» frame. An empty field
  means the server chooses by height: 1080p 4500, 720p 2500, 540p 1600, 480p 1200, 360p 700, 240p 350, 144p 180 kbit/s.

**Will the graphics card cope.** The bitrate hardly affects the encoder's load: the graphics card processes every frame
anyway, and the bitrate only says how much to compress the result. The load depends on the frame size and the frames per
second. So 720p at 1500 instead of 3000 kbit/s does not load the graphics card more. Four lighter qualities from 1080p
are a manageable job for NVENC on an older graphics card (checked 20.11.2026: 720p, 480p, 360p and 144p without gaps).

## 4K, 8K and high frame rates

The site itself does not limit resolution, frames per second or bitrate: the original from OBS reaches the viewer without
re-encoding. Next to a quality in the viewer's menu you see the frames per second when there are more than 30:
«2160p60 · 40 Mbit/s», «1080p144 · 19 Mbit/s».

### What you need

1. **The server's upload speed.** Each viewer gets a separate stream. Ten 4K viewers at 40 Mbit/s is 400 Mbit/s of
   upload. For most viewers to take lighter qualities, turn on «Server» mode and tick, for example, 1440p, 1080p, 720p and
   360p: «Auto» gives each only the height their screen needs.
2. **The system's network buffer.** The «Хто робить якості для глядачів» (Who makes the qualities for viewers) card shows
   up to what bitrate it is enough, for example «Мережевий буфер системи: 4 МБ, вистачить для етерів до 134 Мбіт/с» (The
   system's network buffer: 4 MB, enough for streams up to 134 Mbit/s). If it is too small, the card says so in red and
   gives two commands. The same commands:

   ```bash
   printf 'net.core.rmem_max=16777216\nnet.core.wmem_max=16777216\n' | sudo tee /etc/sysctl.d/90-syrnykcast.conf
   ```

   ```bash
   sudo sysctl --system
   ```

   Then restart SyrnykCast. For Docker the commands are run on the computer itself, not in the container; the same card
   shows whether the value reached the container (not checked for Docker).
3. **Encoder and codec.** In OBS: **Settings → Output**, an H.264 encoder (for example, «NVIDIA NVENC H.264»). All
   browsers play H.264. NVENC encodes H.264 only up to 4096×4096, so 8K needs HEVC or AV1; not all browsers play them,
   and the server does not make lighter qualities from them yet (in progress).
4. **Keyframes.** A keyframe interval of 1 s. The site keeps up to 8 MB of frames since the last keyframe so that a new
   viewer sees the picture at once; it sends the frames twice as fast as the stream, not in one burst. When a second of
   video is bigger than 8 MB (a bitrate above 64 Mbit/s), a new viewer waits for the next keyframe: the site asks OBS for
   it itself.
5. **The viewer's device.** Not every device can decode 4K. «Auto» does not give a phone more than its screen.

### Which encoders the site checks

The «Check the computer» button tries each encoder FFmpeg has and says whether it works:

| Way | H.264 | HEVC | AV1 | VP8, VP9 |
|---|---|---|---|---|
| NVIDIA graphics card (NVENC) | `h264_nvenc` | `hevc_nvenc` | `av1_nvenc` (RTX 40xx and newer only) | — |
| AMD or Intel graphics card (VA-API) | `h264_vaapi` | `hevc_vaapi` | `av1_vaapi` (RX 7000, Arc) | — |
| Intel Quick Sync | `h264_qsv` | `hevc_qsv` | `av1_qsv` | — |
| Vulkan Video | `h264_vulkan` | `hevc_vulkan` | `av1_vulkan` | — |
| AMD AMF (closed, only with the AMD Pro package) | `h264_amf` | `hevc_amf` | `av1_amf` | — |
| Processor | `libx264` | `libx265` | `libsvtav1`, `libaom-av1` | `libvpx`, `libvpx-vp9` |

Processor encoders are tried with streaming settings (a fast preset, real-time mode), not the defaults for files. After
the check, the **«Виміряти швидкість кожного кодувальника»** (Measure the speed of each encoder) button encodes a test
picture with each in turn at the recommended quality without a speed limit, and shows each one's frames per second and
headroom: «2×» means 2 seconds of video are encoded in a second. «Keeps up» means headroom of at least 1.2×. At the bottom
the site says which H.264 way is best here: first a graphics card (NVENC, Quick Sync, VA-API, then Vulkan Video), and
the processor only when no graphics card keeps up. The measurement takes up to a minute. For example, on an older NVIDIA
graphics card (driver 580) at 1080p60 the result was: NVENC H.264 226 fps (3.8×), Vulkan H.264 333 (5.6×), libx264 79
(1.3×), VP9 43 (0.7×, does not keep up).

On a computer with two graphics cards VA-API takes the one that can encode: VA-API for NVIDIA only decodes. The server
makes the viewers' qualities in H.264: `h264_nvenc`, `h264_qsv`, `h264_vaapi`, `h264_vulkan` or `libx264`. That is why
the advice after the measurements names only them: AMF, even a fast one, is not chosen for server qualities.

### Qualities the server makes from a 4K original

The server scales the frame in a cascade: each quality comes from the previous one (4K → 1440p → 1080p → 720p → 360p),
not from 4K each time. That way FFmpeg manages 104 frames a second instead of 56. The processor decodes and scales, the
chosen encoder encodes; with NVENC and a working `scale_cuda` the graphics card does all of it (see above).

### What was checked

Checked on 21.11.2026 on an older NVIDIA graphics card (driver 580). The stream was a pre-encoded clip passed to the site
without re-encoding, as from OBS.

| What | Result |
|---|---|
| 4K (3840×2160), 60 fps, 40 Mbit/s, original only | Firefox shows 3840×2160 at ≈ 60 fps, not one dropped frame or freeze |
| The same stream, the server makes 1440p, 1080p, 720p, 360p with NVENC | all four at 60 fps with no lag; a 1080p60 viewer without losses |
| 1080p, 144 fps, 20 Mbit/s | the menu shows «1080p144 · 19.4 Mbit/s», Firefox decodes 144 fps |
| Encoding 4K60 on an older graphics card (with graphics card decoding) | H.264: 83 fps (preset p4), 190 (p1); HEVC: 109 (p4), 138 (p1) |

At the start of 4K the browser loses a few dozen packets and recovers them; the picture does not freeze. 8K was not
checked live: this graphics card does not encode H.264 in 8K. An 8K check on another computer is planned (В-504).

## Twitch and YouTube at the same time

Two ways to choose from:

- **The server forwards it itself**: OBS sends the stream only here, no plugin is needed, «Stop Streaming» ends the
  stream everywhere. Step by step: [Streaming to Twitch and YouTube through the server](restream.md).
- **A plugin in OBS**: each platform gets a separate OBS output, as described below.

The [obs-multi-rtmp](https://github.com/sorayuki/obs-multi-rtmp) plugin adds separate outputs:

1. Keep this site's WHIP as the main OBS output.
2. On the **Multiple output** panel press **Add new target**.
3. For Twitch give `rtmps://live.twitch.tv/app` and the key from the Twitch creator dashboard.
4. For YouTube give `rtmps://a.rtmps.youtube.com/live2` and the key from YouTube Studio.
5. If the bitrates are the same, choose the first platform's encoder as shared for the second one.

## Old NVIDIA graphics cards

Drivers 580xx need an OBS build with NVENC 13.0 support, for example [OBS-Legacy](https://github.com/YellowHearth1/OBS-Legacy).

## Rewards in OBS

RustTheater shows reward videos and sounds right in OBS. The **«Нагороди» → «Програми»** (Rewards → Programs) section
makes the site's address and a token for it. The token is shown once.

RustTheater is the recommended way to show SyrnykCast and Twitch rewards in OBS together: one reward on both platforms
plays the same OBS source. The reward itself (title, description, price) can be changed both here, in the **«Нагороди»**
(Rewards) section, and in the RustTheater window (OBS → **Tools** → **RustTheater**); what OBS shows is set in the
RustTheater window or in its panel in the browser.
