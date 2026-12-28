# A viewer's choice in the jar's comment

[Українською](jar-choice.uk.md)

A viewer tops up your [monobank jar](monobank.md) and chooses what happens on stream: a GIF, a sound, a vote in the poll
or a piece of a YouTube video. The bank passes on only a comment of up to 160 characters, so the site gives the viewer a
short code such as `zmgwkwyq`. The code goes into the comment, and the server finds the choice by it when the donation
comes.

This is off by default.

## How to turn it on

1. Connect the jar: with a token or with a file of donations. The guide [The monobank jar](monobank.md) describes both.
2. Creator's panel → **Підключення → monobank** (Connections → monobank), the card **«Вибір глядача за кодом»** (A viewer's
   choice by a code). Tick **«Глядач може вибрати, що станеться на етері за його донат»** (A viewer may choose what
   happens on stream for their donation).
3. Leave the kinds you want and set the least sum for each. A smaller donation counts as an ordinary one.
4. If the donations come from a file, paste **the jar's address** («Посилання на банку»). With a token the site knows it.
5. Press **«Зберегти»** (Save). Above the button you see what is missing: the list of sounds is empty, say, or requests
   for videos are off.

From then on the button **Top up the jar** under the stream opens the window of choices.

## What can be chosen

| Choice | Where from | How long the code works |
|---|---|---|
| A GIF or a picture | the channel's stickers from the section «Емоджі» (Emoji) | always, one for everybody |
| A sound | your list in the card «Звуки для вибору» (Sounds to choose from) | always, one for everybody |
| A vote | the poll that is running | while it runs |
| A video | a piece of a YouTube video the viewer chose on the site | once, for a day |

- **GIF.** In the card «GIF для вибору» (GIFs to choose from) press a sticker to hide it from viewers or bring it back. The
  GIF takes the place of the picture in the «Підтримка» (Support) alert.
- **Sound.** «Додати звук» (Add a sound) takes one from the library of alerts or your own file: give it a name viewers
  will see. A viewer cannot add files.
- **Vote.** One donation is one vote whatever its sum. Votes by donations are shown apart: "3 votes · 1 by donations".
- **Video.** Only people who signed in can choose one, because the queue counts requests and blocks by person. It joins the
  same queue as [viewers' requests](requests.md), so that has to be on. The site checks the video twice: when the viewer
  chooses it and when the donation comes. It costs no minutes.

## What a viewer sees

A window with the choices, a field for a few words, a counter of characters and the comment ready to use. Then two
buttons: **Copy the comment** and **Open the jar**. Below, the window says from what sum the choice works and that the site
cannot return money from the jar.

The chat and the screen show only the viewer's own words: the code is seen nowhere.

## A list of codes without the site

The codes of GIFs and sounds never change. The card **«Список кодів»** (The list of codes) gives a text you can put, for
example, under the stream on Twitch. A viewer then types the code into the comment and need not open the site.

A GIF's code belongs to the sticker's name: replace the picture under the same name and the code stays. A sound's code goes
away with the sound.

## Rules

- One donation starts one GIF, one sound, one vote and one video.
- A video plays with its own sound, so a sound chosen beside it does not play.
- A code with a typo, an expired one or one from another site starts nothing. The donation still counts as an ordinary one.
- The wallet code `SC-…` may stand beside it and tops up the wallet as before.

## How a code is made

A code has 8 characters: `zm`, five characters of a number and one check character. It uses only small Latin letters and
digits without `i`, `l`, `o`, `0` and `1`, which are easy to mix up. Capital letters and the Ukrainian ones that look the
same (а, е, к, м, р, с, т, у, х) are read as well. The check character catches any one wrong character and any two changed
over.

A code has to be a word of its own: inside a link it does not count.

## Checking without money

In the card **«Перевірити коментар»** (Check a comment) type a comment and a sum. The panel says what would work, what
would not and why. Nothing is really started.

The card **«Останні коди з донатів»** (The last codes from donations) shows what became of the last twenty codes.

## When it does not work

| What the panel says | What it means |
|---|---|
| «код із помилкою» (a code with a typo) | the viewer made a mistake typing the code by hand |
| «такого коду сайт не видавав, або його вже прибрано» (the site gave out no such code, or it is gone) | a code from another site, or a sound you removed |
| «сума менша за … ₴» (the sum is below …) | the donation is below the least sum of that kind |
| «це голосування вже завершено» (this poll is over) | the donation came after the poll ended |
| «цей код уже спрацював» (this code has been used) | a video's code works once |
| «минула доба, відколи код видано» (a day has passed) | a video's code works for a day |
| «замовлення відео вимкнено» (requests are off) | turn them on in the section «Замовлення відео» (Requests) |
| «донат прийшов із запізненням» (the donation came late) | the server was off, so this donation got no alert |

Whether the comment always comes in small letters, and whether it can be passed in the jar's link itself, has not been
checked on a real jar yet. The code works with both capital and small letters.
