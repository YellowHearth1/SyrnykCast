# Stickers in the chat

[Українською](stickers.uk.md)

Stickers are large pictures from your set, still or animated (GIFs too). A viewer sends a sticker with the button next to
the emoji, and it appears in the site's chat and in the chat on the stream screen in OBS. A sticker costs a little of the
channel's currency, or nothing if you decide so or the viewer's subscription tier includes them.

## Turning them on

1. The owner panel → **Спільнота → Емоджі** (Community → Emoji), the **«Наліпки»** (Stickers) card.
2. Add stickers: a name (2–32 letters, digits or `_`) and a PNG, GIF, WebP or JPEG file, processing **«Стиснути
   автоматично»** (Compress automatically).
3. Tick **«Глядачі можуть надсилати наліпки в чат»** (Viewers can send stickers to the chat) and set the **price** in the
   channel's currency (2 by default). A price of 0 makes stickers free for everyone.
4. **«Зберегти»** (Save).

A set can hold up to 200 stickers. A removed sticker stays in the messages where it was already sent.

## How the site compresses pictures

Stickers and emoji are drawings, so the site keeps every detail:

- A still picture is first compressed **losslessly**: every pixel stays as it is in the file.
- If the file is still too big that way, the site compresses it at high quality and only then shrinks it a little. The
  quality never drops so far that graininess appears.
- An animation first loses extra frames (from 25 a second to 20, 15, 12), and only then details.
- A sticker is shrunk to 512×512 pixels keeping its shape, but **never enlarged**: a small drawing stays sharp.
- Size limits: a still sticker up to 512 KiB, an animated one up to 2 MiB.

If your file is already prepared for these limits, choose **«Мій файл уже оптимізовано»** (My file is already optimized),
and the site keeps it as it is.

## Nudity filter

So that porn does not get onto the site by accident (under Ukrainian law that is a risk for the site's owner), the server
checks every new emoji, sticker, GIF and notification picture. The check runs **on your server**; pictures are sent
nowhere.

1. The owner panel → **Спільнота → Емоджі** (Community → Emoji), the **«Фільтр оголеного тіла»** (Nudity filter) card.
2. The [NudeNet](https://github.com/notAI-tech/NudeNet) model (12 MB) comes with SyrnykCast as a separate file under its
   own AGPL-3.0 licence (`third_party/nudenet/`), and the server installs it itself at start-up after checking its
   checksum. The card says «Модель встановлено» (The model is installed). Only if the file is missing for some reason
   (for example, the program was built without it), press **«Завантажити модель NudeNet (12 МБ)»** (Download the NudeNet
   model, 12 MB): the server downloads it from the official release.
   While the model does not work, you review the stickers and emoji in viewers' packs first, and the chat shows pictures
   from links only from safe sites (GIPHY, Tenor, YouTube, Twitch, Imgur, GitHub).
3. By default the filter stops **exposed genitals and anus**. The **«Також не пускати відкриті жіночі груди й сідниці»**
   (Also stop exposed female breasts and buttocks) box makes it stricter.
4. **The confidence threshold** (40 % by default): from what model confidence a body part counts as found. A lower
   threshold is stricter but more often wrong on ordinary pictures.

What is checked: in a still picture, the whole picture and three squares from it (so the model also notices a small
figure on a wide picture); in an animation, two frames a second, up to half a minute.

**If the filter is wrong.** It says in plain words what it found, for example «відкриті жіночі груди (певність 22 %)»
(exposed female breasts, confidence 22 %). As the channel's owner you can add such a picture after a warning. Moderators
and viewers cannot.

**What can go wrong.**

- *«GitHub не віддав файл моделі»* (GitHub did not give the model file): no internet, or GitHub is temporarily
  unavailable. Try again in a few minutes.
- *«Завантажений файл не збігається з перевіреною моделлю»* (The downloaded file does not match the checked model): the
  file was damaged on the way or replaced. The server does not install it; try again later.
- *«Модель ще не завантажено»* (The model is not downloaded yet): while there is no model, pictures are added without a
  check. Download it with the button above.
- No filter is free of mistakes: it may let something through or be wrong about a painting or a photo. Keep an eye on
  the chat.

## Who pays how much

- **Price 0**: free for everyone who can write in the chat.
- **A subscription tier marked «Наліпки й GIF»** (Stickers and GIFs) (the «Підписки» (Subscriptions) section): free for
  its subscribers.
- **Everyone else** pays the price from the channel currency wallet. If a sticker did not reach the chat, the currency
  comes back.
- **You yourself** send your stickers for free.

The channel's stickers and emoji can be made **subscribers only**, and a fundraising goal opens them to everyone when
viewers raise the set amount: see [Subscriber-only stickers and emoji, fundraising goal](paid-stickers.md).

Stickers follow the same rules as messages: a person with a ban or a timeout, without the accepted chat rules or sending
too often cannot send them, and nothing is charged for such a try. Moderators delete a sticker the same way as a message.

## What other platforms see

If the bot forwards the site's chat to Twitch and YouTube, a sticker goes there as a line with its name, for example «🖼
kotyk»: these platforms do not accept pictures from a bot.

## Subscribers' own packs

Subscribers of a tier marked **«Наліпки й GIF»** (Stickers and GIFs) (the «Підписки» (Subscriptions) section) can make
their own packs of stickers and emoji and share them with other subscribers.

**How to turn it on (streamer).** On a new site packs are already on. To check or change:

1. The owner panel → **Спільнота → Емоджі** (Community → Emoji), the **«Пакунки передплатників»** (Subscriber packs)
   card.
2. The **«Передплатники можуть створювати власні пакунки наліпок і емоджі»** (Subscribers can make their own sticker and
   emoji packs) box (ticked by default). Untick it to turn packs off.
3. If you like, tick **«Показувати мені кожну нову картинку, перш ніж її побачать інші»** (Show me each new picture
   before others see it). By default pictures appear at once.
4. **«Зберегти»** (Save). We also suggest downloading the model in the **«Фільтр оголеного тіла»** (Nudity filter) card:
   then each subscriber picture is checked.

**You set the limits per person** in the same card, in the «Обмеження на одного передплатника» (Limits per subscriber)
section: how many stickers (up to 512×512, animated too), how many emoji (up to 112×112), how much space for all the
pictures, how many other people's packs in the menu and stickers in «Favourites». By default 50 stickers, 150 emoji,
25 MB, 20 other packs and 200 favourites. On a home computer set less, on a VPS or a server with a big disk more. The
card at once counts how much space all subscribers could take and warns if the site's disk does not have it.

The number of packs is not limited separately: you can put stickers one per pack if you like. Only pictures and space
count. Compression is the same as for the channel's stickers (see above): lossless first, without graininess.

**How to use them (subscriber):**

1. In the chat press the sticker button next to the emoji → **«My packs»**.
2. Type a name, choose **«Stickers»** or **«Emoji»** → **«Create»**.
3. **«Add pictures»**: you can choose several files at once. A picture's name comes from the file name.
4. The stickers appear in the sticker menu as a separate section. Emoji go into a message by their name between colons,
   for example `:kotyk:`; everyone sees them in the site's chat and in the chat on the OBS screen.
5. **«Share with other subscribers»**: the pack appears in the «Packs of other subscribers» list, and someone else can
   **«Add to mine»**. Untick it, and the pack is yours alone again.
6. A shared pack has **«Copy link»**. Send that link to the chat, and a card of the pack with its pictures and an **«Add
   to mine»** button appears under the message. Opened in a browser, it shows the same pack with the same button. Only
   links to your site get a card; a pack that is no longer shared has none.

**Picture review.** A picture in which the nudity filter suspected something is shown to nobody: it waits for the
streamer's decision in the «Пакунки передплатників» (Subscriber packs) card (**«Показати»** (Show) or **«Прибрати»**
(Remove)). Next to it you see what exactly the filter found.

**What can go wrong.**

- *«Власні пакунки — для передплатників рівня з наліпками»* (Own packs are for subscribers of a tier with stickers):
  there is no subscription, or its tier has no stickers.
- *«У ваших пакунках уже 50 наліпок»* (Your packs already have 50 stickers), or another number of emoji or megabytes:
  the channel's limit is reached; remove pictures you don't need or ask the streamer to raise the limit.
- *«Назва картинки: 2–32 літери, цифри або _»* (Picture name: 2–32 letters, digits or _): rename the file, for example
  `kotyk.png`.
- When the subscription ends, the packs are kept, but appear in the menu again only with a new subscription. A pack goes
  by itself (В-469) when its author had no subscription for a year, did not change it for a year and nobody sent a
  picture from it for a year. Messages with its stickers stay.

**A sticker from the chat into favourites.** Saw a nice sticker or GIF in the chat? Press the message and choose **«Add
to favourites»**. It appears in the sticker menu in the **«Favourites»** section, and you can send it again. Favourites
hold up to 200 stickers; remove them in the «My packs» window, the «Favourites» section. A saved sticker takes no space:
the site only remembers that it is yours. Only a sticker the chat really showed can be saved, so a picture waiting for
review goes nowhere.

**Hiding a pack for yourself.** Don't want to see some subscriber's pack? Press a message with one of its stickers and
choose **«Приховати цей набір для мене»** (Hide this pack for me). Its stickers turn into a short note with the
**«Показати набір»** (Show the pack) button, which brings them back. Only you stop seeing the pack: the list stays in your
browser, nobody else learns about it, and on another device the pack shows again.

## Download protection and marks

By default every sticker and emoji is protected from downloading: the page has no «Save image» item, and the picture
cannot be dragged out of the chat. A screenshot does not stop this, and the site tracks nobody and sends nothing
anywhere. A new set does not accept a file that matches someone else's protected picture byte for byte.

The set's author sets two marks:

- **«Вільне до завантаження»** (Free to download): viewers see a **«Download»** button (in the emoji menu under the
  picture and in the actions of a message with a sticker) and may use the file freely. Only such pictures go into a
  pack's archive.
- **«Зроблено за допомогою ШІ»** (Made with AI): viewers see it next to the pack and in each picture's tooltip. The site
  does not guess it.

The streamer sets them for the channel's emoji and stickers in the **«Позначки ваших наборів»** (Marks of your sets) card
(Community → Emoji), a subscriber for their own pack in the **«My packs»** window.

## Links in the chat and «Media»

**Link previews.** If a message on the site has a link with `https://`, a small card appears under it in a moment: a
picture, the title and a short description of the page, and for a link straight to a picture or GIF, the picture itself
(a GIF moves). Your server reads the page, not the viewers' browsers, so the other site does not see their addresses. The
picture is kept on your site as a small copy (up to 480×320) and first passes the nudity filter: the site does not show a
doubtful picture, only the title remains. A word that only looks like an address (`example.org` without `https://`)
gets no preview.

**«Media».** The sticker button in the chat opens the «Stickers» and «Media» tabs. In «Media» any viewer, even without a
subscription, keeps their links to GIFs, pictures, articles and posts to send them with one press. It is free: nothing
is uploaded to the site, only the link is kept. You add one by pasting the link into the field, or by pressing a message
with a link in the chat → **«Add to media»**. Up to 500 links per person.

**What can go wrong.** There is no preview if the linked site does not answer, answers with an error or has no
description; the server tries again a day later. Some sites (for example, Wikimedia) accept only certain picture sizes in
the link; then open the picture in the browser and copy its real address.

## GIFs from the internet

For now viewers don't paste arbitrary GIFs from other sites: that way nothing forbidden gets into the chat, and the
viewers' browsers don't contact outside servers. A GIF from GIPHY or Tenor can be downloaded and added to a pack or as a
channel sticker (right button → «Save image»), if the author allows such use.

## What the site does with an uploaded picture

The site accepts PNG, GIF, WebP and JPEG and tells the type by the file's contents, not by its name. It saves every
picture anew, only from the parts it is made of: anything written after the end of the picture, text blocks, EXIF, XMP
and colour profiles are dropped. SVG is not accepted, because such a file may contain code. An animation may have at
most 1000 frames. If a file is refused, the site explains why: «this is not a picture», «the file is damaged or cut
off», «SVG is not accepted» or «the picture is too big to process».
