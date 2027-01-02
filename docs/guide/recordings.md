# Stream recordings

[Українською](recordings.uk.md)

The server records every stream, and viewers watch the recordings later on the «Stream recordings» page (`/recordings`)
and rewind them to any point (В-708). The recordings live on the disk of the computer where SyrnykCast runs. You decide
how long to keep them; the site removes old ones itself. You also choose the recording quality: for example, 360p with
320 kbit/s sound to save space (В-711).

Every recording has a cover: a frame of its own, which the server takes when somebody first opens the list. The «Share»
button under the player gives a link to this recording and to the place where you stopped (`/recordings?id=12&t=95`). In
a messenger it shows the recording's title and cover.

The **stream chat** can run beside a recording: messages appear at the moment of the recording when they were written, and
moving in the recording moves the chat too. Turn it on in the recordings card: «Show the stream chat beside the
recording». It is off by default, because on the site a new viewer sees only the last messages, and here the whole chat of
the stream. Deleted and hidden messages are not there. The chat stays beside the recording for as long as the site keeps
it («Налаштування» (Settings) → «Скільки зберігати чат» (How long to keep the chat)).

**Chapters** stand under the player: press one and the recording goes on from there. A new game begins a chapter by
itself, and you mark an interesting moment while it is on: with the button **«Позначити момент»** (Mark the moment) in
the Studio or with the command `/marker first win` in the site's chat (the name is optional). The mark is put ten seconds
earlier, because the moment is over by the time you mark it. The Studio offers to take back a mark just made. Everyone
who sees the recording sees the names of its chapters. Those allowed to manage the stream can mark moments. **«Copy the
list»** gives the chapters as lines «time name»: paste them into a video's description on YouTube, and it has the
chapters too. A recording of one game with nothing marked has no chapters.

Recordings are off by default.

## What you need

- **FFmpeg** on the computer with SyrnykCast. The container already has it. If there is no FFmpeg, the recordings card
  says so and shows the install command:

  ```sh
  sudo pacman -S ffmpeg     # Arch, Artix, Manjaro
  sudo apt install ffmpeg   # Debian, Ubuntu, Linux Mint
  ```

- **H.264 video from OBS.** That is how OBS is set up by default (the x264 or NVENC H.264 encoder). Recording accepts no
  other codecs, even when it re-encodes.
- **Free disk space.** An hour of a 1080p60 stream at 6 Mbit/s takes about 2.8 GB, five hours about 14 GB. A 360p
  recording at 800 kbit/s with 320 kbit/s sound takes about 0.5 GB an hour.

## How to turn it on

1. Open the owner panel: **«Етер» → «Трансляція»** (Stream → Broadcast), the **«Записи етерів»** (Stream recordings)
   card (under the «Етер на Twitch, YouTube й інші сервіси» card).
2. Look at the **«Година запису ≈ … ГБ»** (An hour of recording ≈ … GB) line: the space one hour takes at the chosen
   quality. Next to it you see how much is free on the disk and how many hours of recording the space is enough for.
3. Tick **«Записувати кожен етер»** (Record every stream).
4. Keep the ready values or change them:
   - **«Зберігати днів»** (Keep for days): 30. The site deletes recordings older than that. 0 means keep while there is
     space.
   - **«Усі записи разом, не більше ГБ»** (All recordings together, at most GB): 100. When recordings take more, the
     oldest are deleted, in the middle of a long stream too, so that recording does not stop. The newest recording is
     never deleted for its size, even when it alone is over the limit.
   - **«Лишати вільними на диску, ГБ»** (Keep free on the disk, GB): 50. Recording stops before free space drops below
     this, and the stream goes on.
5. Press **«Зберегти»** (Save). Recording starts with the next stream.

The **«Stream recordings»** link appears on the main page under the stream title as soon as the site has at least one
recording.

## Recording quality

By default a recording keeps the stream **as it is, without re-encoding**: the best quality, no processor load. To make
recordings take less space, choose an encoder in the **«Відео»** (Video) field. The list shows only the encoders the
installed FFmpeg can use:

| Codec | What it gives | Where it is encoded |
|---|---|---|
| H.264 | plays everywhere | processor, NVIDIA, Intel Quick Sync, VA-API (AMD, Intel) |
| H.265 | smaller files; Firefox does not play it on every computer | the same |
| AV1 | the smallest files, modern browsers; slow to encode on a processor | processor, new graphics cards |

Then choose **«Роздільна здатність»** (Resolution; for example, 360p), **«Кадрів за секунду»** (Frames per second) and
**«Бітрейт відео»** (Video bitrate). When you change the resolution, the site fills in a bitrate at which the picture
looks good; you can change it. The picture does not get bigger than the stream: if the stream is 720p, choosing 1080p
keeps 720p.

Sound can likewise stay **as in the stream (Opus)** or be re-encoded to Opus or AAC at up to 320 kbit/s. The sound does
not get better than what OBS sends: 320 kbit/s makes sense only if OBS sends sound of the same quality.

Re-encoding on the processor takes up to two cores. If the computer can't keep up, the recording has gaps, while the
stream does not suffer: the card shows how many gaps there were. Then choose a lower resolution, a graphics card encoder
or «Як в етері» (As in the stream).

## How to keep a recording forever and how to delete one

At the bottom of the card there is a list of recordings. **«Зберегти назавжди»** (Keep forever) protects a recording:
the site deletes it neither by age nor when space runs short. **«Видалити»** (Delete) removes a recording at once, after
confirmation; it cannot be brought back.

## A recording as one file: for editing and YouTube

The site keeps a recording in parts, with the sound as browsers send it (Opus), which not every video editor opens. Next
to a recording in the **«Записи етерів»** (Stream recordings) card press **«Одним файлом»** (As one file): FFmpeg joins the
parts without touching the video and turns the sound into AAC. It hardly loads the processor and takes as long as the disk
needs to copy the file.

- The ready file, **«Завантажити»** (Download), waits for a day, then the site removes it; the recording itself stays.
- The copy takes as much space again as the recording. If less than **«Лишати вільними на диску»** (Keep free on the disk)
  would remain, the site does not start it.
- The browser goes on with a broken download from the same place.
- Files are made one at a time, and only the owner can ask for them.

## Rewinding the stream

While recordings are on, viewers can go back to any moment of a live stream (В-733). A stream timeline appears under the
picture, and among the buttons, **«Back 10 s»** and pause. Drag the timeline back or press «Back»: the player plays the
recording, and the **«Live»** button returns to the live stream at once, with no extra delay. Pausing a live stream also
switches the player to the recording: after the pause the stream continues from the same point.

Rewound video plays at the recording's quality, not the stream's. If the stream goes in layers of 1080p, 720p, 480p and
lower, and you chose 480p for the recording to save space, rewound video is 480p, and the player says so:
**«Recording: 480p»**. That is why the resolution list in the recordings card has the same steps as the stream's layers.

The newest minutes play at the full stream quality if «Останні хвилини в пам'яті» (Last minutes in memory, the section
below) is on: the label then shows the stream's height, for example **«Recording: 1080p»**, and older minutes the
recording's height.

If recordings are off but «Last minutes in memory» is on, viewers rewind within those minutes. If both are off, the
«Back» button only explains that rewinding appears when the site's owner turns on «Stream recordings» or «Last minutes
in memory».

### Keys for the player

On the stream page and in recordings the keys work as on other video sites, with any keyboard layout:

- **K** or the space bar: pause and play (on the stream page, when it can go back);
- **J** or the left arrow: 10 seconds back; in recordings also **L** or the right arrow: 10 seconds forward;
- **M**: sound; **F**: full screen and back.

While you write in the chat or choose in a list, the keys do what they always do.

## Last minutes in memory

The server keeps the last minutes of the stream in RAM (В-119, В-122): at the full stream quality, without re-encoding
and without writing to the disk. From them viewers make clips and rewind the stream even without recordings, and with
recordings on these minutes play at full quality, even when the recording is smaller (for example, 480p).

- The setting is in the **«Записи етерів»** (Stream recordings) card (admin panel → the **«Етер»** (Stream) tab), the
  **«Останні хвилини в пам'яті»** (Last minutes in memory) field: **«Вимкнено»** (Off), **1.5 min** (the starting
  value), **2**, **3** or **5 min**. Press **«Зберегти»** (Save).
- Under the field the card says how much RAM it takes: during a stream, by its real bitrate; without a stream, for a
  typical 6 Mbit/s stream (1.5 min ≈ 68 MB, 5 min ≈ 225 MB). During a stream it also shows how many seconds and megabytes
  of memory are taken now.
- The processor is hardly loaded: FFmpeg only repackages what OBS sends, and no graphics card is needed.
- When the stream ends, the memory is freed: clips are made during the stream.
- If the buffer does not work (for example, the server has no FFmpeg), the card shows a red line with the reason.

## A clip from a stream or a recording

A signed-in viewer makes a clip of up to a minute (or up to five, if the owner allows it) and saves it as an MP4 file on their device (В-733):

1. Rewind the stream to the right moment (or open a recording on the **«Stream recordings»** page) and pause where the
   clip should end.
2. Press the **«Clip»** button (on a stream, the video camera icon among the player buttons).
3. Choose the **«Length»**, from 15 seconds to the longest the owner allows, ending at that moment, and the
   **«Quality»**. Only a clip of up to a minute can be made taller.
4. Press **«Save clip»**. When the clip is ready, the browser downloads the file itself; the **«Download again»** button
   stays for 15 minutes, then the server deletes the file.

The server makes one clip at a time and no more than one per person, so clips don't get in the way of the stream. Guests
don't make clips: a clip belongs to a signed-in person.

### `!кліп` in the chat

A signed-in viewer can also type `!кліп` (or `!clip`) in the site's chat to get the last 30 seconds of the stream, or
`!кліп 45` for another length from 5 to 60 seconds (В-126). The command is not posted: only the person who typed it sees
the line «Готуємо кліп…», which turns into a download link and the «Назва кліпу» (Clip title) field below. It works
while the stream is on and the last minutes are kept in memory or the stream is being recorded.

### The «Clips» section

All clips viewers kept on the site are gathered on the `/clips` page (В-540), newest first. The **«Кліпи»** (Clips) link
appears under the stream title as soon as there is at least one clip. A card shows a frame from the middle of the clip,
and pressing it plays the clip in place. «Share» gives a link to that clip: it stands first on the page, and a messenger
shows the frame and the title under the link. A clip whose chat card a moderator deleted, and the clips of a banned person, are
not shown there.

### A clip in the site's chat

A finished clip can stay on the site and be shown in the chat (В-119, В-121):

1. When the clip is ready, a **«Clip title»** field (it already says «Stream clip») and a **«Show in chat»** button
   appear under the «The clip is ready» message.
2. Change the title if needed and press **«Show in chat»**.
3. A card from you appears in the site's chat: a frame from the middle of the clip, the title and the length. The video
   loads only when someone presses the card, so a chat with clips does not use up viewers' internet.

The title goes through the same checks as a chat message: the word filter, language rules, ban and timeout. Each clip can
be shown in the chat once. To Twitch and YouTube the bot forwards only the title: the video does not go there.

Kept clips are in the server's data folder, `clips/kept`.

**Deleting a clip.** The author presses their message with the card in the chat and chooses **«Delete clip»**. A
moderator presses the message and chooses **«Delete»**: the clip disappears together with the message. A deleted clip
cannot be brought back.

**Limits** (the owner changes them in the owner panel: **«Етер» → «Трансляція»** (Stream → Broadcast), the **«Записи
етерів»** (Stream recordings) card, the **«Кліпи в чаті»** (Clips in the chat) section):

| Setting | Default | What it does |
|---|---|---|
| «Усі кліпи в чаті разом, не більше ГБ» (All chat clips together, at most GB) | 20 | When clips take more, the oldest are deleted. Their messages stay, and the card says «This clip is no longer kept on the site» when pressed. |
| «Кліпів у чаті від однієї людини за добу» (Chat clips per person per day) | 5 | How many clips one person can show in 24 hours; 0 means no limit. Moderators and the owner are not limited. |
| «Найдовший кліп» (Longest clip) | 1 min | How long a clip viewers may make, from 1 to 5 minutes (В-119). A clip longer than a minute is copied as it is and not made taller, so it doesn't keep the processor busy. `!кліп` in the chat stays up to a minute. |
| «Лишати вільними на диску, ГБ» (Keep free on the disk, GB) | 50 | A limit shared with recordings: when free space is lower, new clips are neither made nor kept, and the viewer sees an explanation. The stream does not stop. |

Above the fields the panel shows how many clips are in the chat now and how much space they take. Changing the clip
fields neither interrupts recording nor clears the last minutes in memory, so they can be changed in the middle of a
stream.

Chat clips can live on another disk (В-143). In the server's settings file (`config.toml`) add the line
`clips_dir = "/srv/stream-disk/syrnykcast-clips"` with your own folder and restart the server. New clips go there, older
ones stay in the data folder and show as before. The free-space limit is then checked on both disks. If the disk with the
clips is not mounted, clips are not kept in the chat (the viewer sees an explanation), and downloading a clip still works.
The folder is set only in the file on the server's computer, not from the panel. Mount the disk before the server starts:
the server's isolation lets it into the folder it finds at the start, so after mounting a disk later restart the server.

If the server is installed as a systemd service, let the service write there too: `sudo systemctl edit syrnykcast`, add
these lines with your own folder and restart the service.

```ini
[Unit]
RequiresMountsFor=/srv/stream-disk

[Service]
ReadWritePaths=/srv/stream-disk/syrnykcast-clips
```

What to do if a viewer writes that clips are unavailable:

- **«На сервері замало вільного місця»** (Not enough free space on the server): free some disk space (delete old
  recordings in the same panel) or lower «Keep free on the disk».
- **«Ліміт кліпів у чаті на добу … вичерпано»** (The daily chat clip limit … is used up): the person already showed the
  allowed number; the limit comes back after a day, or raise it in the panel.

**A clip on the stream screen.** A chat clip can also show as an alert in OBS: the owner panel → **«Сповіщення»**
(Alerts) → the **«Кліп у чаті»** (Clip in the chat) kind → turn it on (off by default, because clips are visible in the
chat anyway). The default text is «{name} показує кліп!» ({name} is showing a clip!), with the clip's title under it;
the look, sound and threshold are set as for other alerts. In RustTheater, the **«Події»** (Events) tab has a **«Кліп у
чаті сайту»** (Clip in the site's chat) rule: it plays the video you chose when a viewer shows a clip. This needs
SyrnykCast and RustTheater with this feature; older RustTheater versions simply skip such events.

A clip from the newest minutes held by «Last minutes in memory» is saved at the full stream quality, even when the
recording is smaller. Without recordings a clip can be made only from these minutes.

### A clip in a higher quality

If the recording is smaller than 1440p, the «Quality» list has **«Make it 720p / 1080p / 1440p»**. FFmpeg then enlarges
the frame with the Lanczos filter and sharpens it a little. Such a clip looks clearer than ordinary enlargement in a
player, but **no real details appear in it**: the recording doesn't have them. It takes longer to make, up to a minute,
and FFmpeg then works on two cores at the lowest priority so as not to disturb the stream.

## Sharper enlargement in the player

When a recording is smaller than the viewer's screen (for example, a 480p recording on a 1080p screen), the player
enlarges it on the viewer's own graphics card, instead of the browser's ordinary stretching (В-734). The method follows
[AMD FidelityFX Super Resolution 1](https://github.com/GPUOpen-Effects/FidelityFX-FSR) (MIT licence): enlargement that
takes edge direction into account, and careful sharpening. A button with a star icon (sharper enlargement) turns it on
and off; the choice is remembered in the browser.

- The server does nothing for this and uses no disk space: it all happens in the viewer's browser.
- Enlargement adds no real details; it only makes the edges cleaner.
- On a weak device (two cores, little memory or data saving on) it is off by default; without WebGL 2 there is no
  button, and the player enlarges the picture as usual.
- The button appears only when the recording really is enlarged. A phone that shows a 720p recording smaller than its
  size has no button: there is nothing to enlarge.

## How recording works

Recording never slows the stream: it runs separately, and if the disk can't keep up, it skips frames until the next
keyframe. The stream is recorded in 5-minute parts: ordinary MP4 files that a browser opens and rewinds at once. The
recordings page plays the parts one after another on one timeline. If the power goes out or the computer switches off in
the middle of a stream, only its last seconds are lost: after the next start the server puts the unfinished part together
from the live window below, and the recording appears in the list by itself. Recordings are in the site's data folder,
in `recordings/`.

The part still being recorded is no good to a browser: the MP4 index appears only at the end of a part. So while the
stream goes on, FFmpeg also writes a «live window» next to it: the last 7 minutes in 2-second pieces (fragmented MP4 and
an HLS playlist, the `live/` folder in the recording's folder). The player plays the freshest minutes from it. FFmpeg
deletes old pieces itself, and the whole window disappears as soon as the stream ends, so it takes no more than a few
hundred megabytes, and there is never a full second copy of the recording.

## If something is wrong

| What the card shows | What to do |
|---|---|
| «Для записів потрібен FFmpeg…» (Recordings need FFmpeg…) | Install FFmpeg with the command from the card and refresh the page. |
| «Запис зупинено: вільного місця на диску менше, ніж ви вказали» (Recording stopped: there is less free disk space than you set) | Delete recordings you don't need or lower «Keep free on the disk». |
| «Запис зупинено: записи зайняли все місце, яке ви їм дали» (Recording stopped: recordings took all the space you gave them) | Raise «All recordings together» or remove «Keep forever» from old recordings. |
| «Запис зупинено: OBS надсилає відео не в H.264» (Recording stopped: OBS does not send H.264 video) | Recording accepts only H.264 from OBS, even when it re-encodes. In OBS choose an H.264 encoder (x264, NVENC H.264 or another H.264). |
| «FFmpeg зупинився під час запису» (FFmpeg stopped while recording) | Most often the chosen graphics card encoder does not work on this computer: choose the processor or «As in the stream». |
| «Комп'ютер не встигав записувати» (The computer could not keep up with recording) | Choose a lower resolution, a graphics card encoder or «As in the stream». |
