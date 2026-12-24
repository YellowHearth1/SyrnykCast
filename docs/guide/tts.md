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

The server's own voices (Piper, the same in every browser) are the next step; they need a new dependency.
