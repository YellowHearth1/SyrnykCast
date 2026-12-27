# Chat read aloud

[Українською](tts.uk.md)

The site can read chat messages aloud with your computer's voice. Only you hear them: viewers on the site hear
nothing, and the voice stays out of the stream if you set OBS up as below.

## Turning it on

1. Owner's panel: the «Сповіщення» (Alerts) section, the «Озвучення чату» (Chat read aloud) card at the bottom.
2. Tick «Читати повідомлення чату вголос» (Read chat messages aloud).
3. «Що читати» (What to read): only messages that start with a sign (`%` by default), or every message. The sign is
   not read.
4. «Найдовший текст» (Longest text): 20 to 500 characters; a longer message is cut at a word.
5. «Читати й слова донатів» (Read donations' words too): a donation's words are read without the sign, the amount
   first. On by default.
6. «Нагорода за бали, чий текст читається» (Reward whose text is read): the text a viewer writes with the chosen
   reward is read without the sign. None by default.
7. «Зберегти» (Save).

## Where to listen

Copy the reading page's address (`/tts-overlay`) from the card and open it:

- **In a browser on your computer.** Pick a voice and press «Почати читати» (Start reading): a browser does not let
  a page speak before a press.
- **In OBS.** Sources → + → Browser, paste the address. Then Advanced Audio Properties → «Monitor Only» for this
  source. You hear the voice in your headphones and it does not go to the stream. Sound that got into the stream's
  video can no longer be turned off by a viewer.

## What is read

- The same text the chat shows after the word filter. Messages the filter hid are not read.
- The author's name, then the text.
- Links are read as «посилання» (link); the channel's emoji (`:name:`) are skipped.
- A message a moderator deletes leaves the queue. The queue holds at most 20 messages; the oldest drop out.
- A moderator stops what is being read with «Stop reading aloud» in the menu of that message.

## Voices

The page uses only voices that work without the network (a browser marks them as local): network voices send the
text to other services. With no Ukrainian voice, the page says so and reads with the chosen one. On Linux, voices
come from speech-dispatcher; Chromium has none without the `--enable-speech-dispatcher` flag.

## The server's voices (Piper)

The server can read with voices of its own: the same in any browser and in OBS, even when the system has no Ukrainian
voice. This needs the Piper program and voices for it; none of it sends the text to the internet.

1. Download Piper for your system (github.com/rhasspy/piper, the releases page, for example
   `piper_linux_x86_64.tar.gz`) and unpack the archive into a `piper` folder inside the site's data folder (next to
   the database): that gives `piper/piper/piper`. Or install the program so that it is on `PATH`.
2. Download the voices: **«Сповіщення» (Alerts) → «Голоси сервера (Piper)» (Server voices) → «Показати голоси Piper»
   (Show Piper voices)** and the **«Завантажити»** (Download) button next to a voice. The server takes the files from
   Piper's official voice collection on huggingface.co and keeps them only when the size and the MD5 checksum match the
   collection's own list (`voices.json`); next to them it puts the voice's card with its licence
   (`name.MODEL_CARD.txt`). Piper's Ukrainian voices are `uk_UA-lada-x_low` and `uk_UA-ukrainian_tts-medium` (three
   voices in one: lada, mykyta, tetiana). By hand works too: for each voice a `name.onnx` file and a `name.onnx.json`
   in the same `piper` folder. The button has not been tried on the real collection yet: if it refuses, say what the
   panel showed.
3. Reload the `/tts-overlay` page: the server's voices come first in the list, marked «голос сервера» (server voice).

The server reads only the messages it has just sent to the reading page, one at a time, and keeps the last 30 readings
so as not to read twice. On a weak processor the `medium` quality may read more slowly than `x_low`.

## For viewers

In the «Озвучення чату» card, «Читати й глядачам на сторінці етеру» (read to viewers on the stream page too) has three
choices:

- **No, only your page** is the default. A viewer's stream page reads nothing and loads nothing for it.
- **Yes, if the viewer turns it on in the player:** with the first message to read, a «Read the chat aloud» button
  appears in the player, off.
- **Yes, on from the start:** the same button, but on; a viewer turns it off with one press.

Each viewer hears what you hear, in a voice of their own device that works without the network, with its own volume
next to the button. The viewer's browser remembers their choice. Browsers start speaking only after the first touch on
the page, so the first message may be read once the viewer presses something.

With the server's voices installed (below), «Голос для глядачів» (Voice for viewers) in the same card can give every viewer one of them instead of their device's voice. Each message read then goes to each listening viewer as a sound file, about 350 kbit/s while it plays, so on a slow upload keep the device's voice.
