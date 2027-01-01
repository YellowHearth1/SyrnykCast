# A plan for clips and shoutouts

[Українською](CLIPS.uk.md)

Status: not implemented yet. The numbers below were measured on 18 November 2026 on the test computer (an old desktop
computer, FFmpeg 9).

## The main idea

A clip is not re-encoded. The server already gets ready H.264 from OBS, so a clip is only cut out of memory and packed into
MP4. The graphics card takes no part in this, so it gets no extra load.

| Operation | Measured result |
|---|---|
| Cut 30 s out of a 1080p60, 6 Mbit/s stream without re-encoding | 0.19 s, about 0.2 s of processor time, 0 GPU load |
| Make a frame for the card | 0.13 s on a test image |
| 30 s of clip | 23.1 MB |

| Quality | 1 min | 5 min |
|---|---|---|
| 6 Mbit/s | 46 MB | 230 MB |
| 3 Mbit/s | 23 MB | 117 MB |
| 2 Mbit/s | 16 MB | 79 MB |

A five-minute buffer at 6 Mbit/s takes about 230 MB of RAM. Constantly writing such a buffer to an SSD would come to about
11 GB in 4 hours, so the buffer is kept in memory, and only saved clips are written to the disk.

## What really limits it

The internet upload. Each clip viewer downloads it from the streamer's computer.

`simultaneous viewers ≈ (upload speed − OBS outputs to Twitch and YouTube − 20 % headroom) / clip bitrate`

An example for 100 Mbit/s, with Twitch and YouTube at 6 Mbit/s each: `(100 − 12 − 20) / 6 ≈ 11`, and for a 2 Mbit/s
version `≈ 34`. So during a stream clips are served at a lower quality, and the number of simultaneous downloads is
limited.

## How it works

1. The server keeps a ring buffer of the last 90 s in memory. The owner can enlarge it to 5 min.
2. A viewer or `!кліп` creates a draft. When stream recordings are on (В-708), a clip can be cut from any moment of the
   stream by rewinding it (В-733); without recordings, only from the buffer of the last minutes.
3. The editor works in the browser: the video, two handles for the start and the end, a title. It encodes nothing.
4. The server cuts exactly the chosen piece without re-encoding: the frames from the keyframe before it stay in the file
   for the decoder, marked as not to be shown.
5. The clip is kept on the server, or handed out as MP4 to the user's computer, and then the server does not keep it.
6. A link in the chat shows as a card: a frame, the title, the author, the length. The video loads only after a press.

## Limits and protection

- Up to 60 s by default, settable up to 300 s. A space quota, for example 20 GB; old clips are deleted by the owner's
  rules.
- A limit per person and per role. Guests don't create clips. A moderator can delete a clip.
- The title passes the word filter. A link in the chat is not forwarded to other platforms as arbitrary text.
- An isolated helper creates the MP4. The file is served with the right type, Range support and no executable content.
- Before turning it on, the admin panel shows the buffer's memory, the free space, the upload and how many clip viewers
  the server can take.

## Disk protection

Free space is checked before every clip, not only when saving. If 50 GiB or less is left on the chosen storage, new clips
are forbidden, and the viewer sees a clear explanation. The owner changes the limit in the admin panel.

- Separately there are limits per person, per stream and a total clip quota. Five 5-minute clips at 6 Mbit/s take about
  1.15 GB.
- If space runs out while writing a file, the clip is cancelled and the temporary file deleted.
- Making clips never stops the stream: it just becomes unavailable.

## Where to keep them

| Storage | How it works | Limit |
|---|---|---|
| The main disk | The SyrnykCast data folder | The 50 GiB safeguard |
| A backup disk | A separate folder the owner picks in the admin panel | Its own safeguard and quota |
| Nextcloud and other WebDAV | The clip is uploaded at once, the local copy deleted | Free space by the server's answer |
| Google Drive | The owner's OAuth sign-in, upload through the Drive API | Free space in the account |
| S3-compatible storage | The owner's access key | The service's quota |

Cloud keys are kept encrypted. If the cloud is unavailable or full, a clip is not lost silently: the author gets a
message, and the temporary file is deleted by the owner's rule.

## The `!кліп` command

- SyrnykCast: creates a draft from the ring buffer and answers the author with a link.
- Twitch: `POST /helix/clips`, scope `clips:edit`, length 5–60 s, the clip is created asynchronously, the streamer must
  be live. Twitch returns an `edit_url` valid for up to 24 hours. A channel can limit clips to subscribers or followers.
- YouTube: whether clips can be created through the API still has to be checked.
- Shared rules: a delay per person and per channel; bot messages go through the same flood protection.

# Shoutout

A «Друзі каналу» (Friends of the channel) list in the admin panel. An entry holds the type (a streamer or an open project
author), a name, a description, links to the channel and projects, and **verified identifiers** of the accounts. Matching
by name is forbidden, otherwise anyone could get someone else's card.

- A person's first message in a stream shows a noticeable card only on SyrnykCast. It is not forwarded to another
  platform.
- For a project author the card leads to the repository or site. The owner can turn off a single entry or add their own
  text.
- Twitch: `POST /helix/chat/shoutouts`, scope `moderator:manage:shoutouts`, the streamer live. An overall limit of once
  every 2 min, once every 60 min for the same channel. Requests are queued; a 429 error is not retried at once.
- No more than one card per person per stream, even after reconnecting.
