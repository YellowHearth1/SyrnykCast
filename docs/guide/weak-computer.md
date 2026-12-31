# The server on an old computer

[Українська](weak-computer.uk.md)

SyrnykCast is meant to run on an old home computer too. This page says how much it takes and what helps when there
is little to spare.

## What the server takes

Measured on 24–25 December 2026 with a release build in a cloud container with four cores:

| When | Processor | Memory |
|---|---|---|
| Between streams | wakes the processor twice a second | about 24 MB |
| A 720p 30 fps stream over RTMP, 50 viewers in the chat, a message every second | 8 % of one core, with FFmpeg for the sound and for «Останні хвилини в пам'яті» (Last minutes in memory) | 24 MB plus the size of the last minutes in memory |
| 720p video for 200 viewers | about 45 % of one core | — |
| 300 viewers open the page at the same moment (29 December) | about 3 s of one core altogether, the page is there for all in under 2 s | about 110 MB more for that time |

Memory grows only by the size of the last minutes in memory and then stays flat: nothing leaks.

Everything the server does besides the stream itself and the chat gives way to OBS, the game and the stream when the
processor is short: uploaded pictures and sounds, the check of stickers, the picture for the link card, clips, speech.
There is nothing to turn on. On a busy computer such work takes longer, on a free one it takes the usual time.

## Measure your own computer

One command, run in the source folder, measures the chat, the opening of the page and the video relay with test viewers on this computer and
prints the numbers. It changes nothing and sends nothing anywhere:

```sh
scripts/load-test.sh
```

By default it tries the chat with 500 and 2000 viewers, the page opened by 100 and 300 viewers at the same moment, and
the video with 50 and 200. Other steps: `scripts/load-test.sh --chat 1000,5000 --page 50,500 --video 100,400`. The test viewers run on the same computer as the server, so the
numbers are an upper bound. During each video step 10 more viewers come one by one, like people opening the page in the
middle of a stream: the `late viewers` line says how many milliseconds passed from asking to the first picture (the
connection and the start from the pictures the server keeps since the last keyframe; not the page's loading or the
player's buffer). The end of its output says how to read them; the lines hold no addresses or names, so they
can be pasted into a message to compare computers.

## What helps

1. **OBS makes the qualities, not the server.** In the owner panel open **Трансляція → «Хто робить якості для
   глядачів»** (Broadcast → Who makes the qualities for viewers) and keep **«Комп'ютер з OBS»** (The computer with OBS). The server then only hands the video out. Qualities that the
   server makes it encodes itself, which is heavy without a graphics card ([more](obs.md)). When the computer cannot keep up, the server
   leaves the heaviest quality out by itself, so the rest stays steady, and says so on the same card.
2. **Fewer last minutes in memory.** The **«Записи етерів»** (Stream recordings) card on the **«Етер»** (Stream) tab,
   the **«Останні хвилини в пам'яті»** field: 1.5 minutes of a
   2.5 Mbit/s stream take about 30 MB, 5 minutes of 6 Mbit/s about 225 MB. It can be turned off; clips and rewinding
   then come from recordings only ([more](recordings.md#last-minutes-in-memory)).
3. **A lower recording quality.** A 360p recording is lighter to encode and takes less disk
   ([recording quality](recordings.md#recording-quality)).
4. **Two memory arenas.** The systemd, dinit and OpenRC services and the container start the server with
   `MALLOC_ARENA_MAX=2`: after a few streams the server held 83 MB instead of 113 MB. If you start the program
   yourself from a terminal, put the variable before the command:

   ```bash
   MALLOC_ARENA_MAX=2 syrnykcast serve --config /etc/syrnykcast/config.toml
   ```

5. **Other services during the stream.** If other services run in Docker on the same computer,
   `deploy/container/stream-mode.sh` stops them for the stream ([more](install.md#free-the-computer-for-a-stream)).
6. **Viewers on weak phones.** Look → Page → Economy mode: the page loads no avatars and link pictures, has no
   animations, and the video quality stays at the lightest by itself ([more](troubleshooting.md#a-viewer-has-slow-internet)).
