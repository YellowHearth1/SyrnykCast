# A monobank jar

[Українською](monobank.uk.md)

Top-ups of your monobank jar show in the chat as a «Підтримка» (Support) line, just like
[Donatello](donatello.md) donations. A wallet code `SC-…` in the comment tops up the viewer's wallet, and every top-up
in hryvnias counts towards the [fundraising goal](paid-stickers.md).

## How to connect

1. Open [api.monobank.ua](https://api.monobank.ua/) and sign in with the monobank app.
2. Copy the personal token. It only reads accounts and statements: nothing can be transferred with it.
3. Creator's panel → **Підключення → monobank** (Connections → monobank). Paste the token and press **«Показати мої
   банки»** (Show my jars).
4. Press **«Вибрати»** (Choose) next to the jar you want. Top-ups made before this do not show in the chat.

The server keeps the token encrypted and shows it nowhere again. The token sees all your accounts and statements, so do
not show it on stream or send it to anyone. If it leaked, make a new one at api.monobank.ua and connect the jar again:
the old one stops working.

## Without a token on the server: a file with donations

Whoever has a monobank token sees the statements of all your cards, not only the jar's. If the site should not have such a
key at all, another program on the server's computer can read the statement. It puts only the donations into a file, and
that file is all the site sees. In this mode the site asks for no token, deletes the one saved before and does not contact
monobank. Only one of the two works at a time: the token or the file.

Such a program is not part of SyrnykCast: you write it, or someone you trust with your token does. The file format is
described below.

1. Make a **separate folder** for the file with nothing else in it, for example `/var/lib/jar-reader/public`. The server
   gets the right to read the whole folder, so keep the token and the program's settings somewhere else.
2. Let the server read the file but not change it. If the program writes the file with mode `0640`, add the server's
   user to the file's group. Here `jar-reader` is the group and `syrnykcast` is the server's user:

   ```bash
   sudo usermod -aG jar-reader syrnykcast
   ```

3. Add a line with your own path to the server's settings file (`config.toml`). It must stand above the first section in
   square brackets, such as `[media]`:

   ```toml
   monobank_file = "/var/lib/jar-reader/public/donations.json"
   ```

4. Restart the server and open the creator's panel → **Підключення → monobank** (Connections → monobank). It shows
   whether the file can be read, when the server last checked it and when the program last wrote it. The **«Пробне
   сповіщення»** (Test alert) button shows a made-up donation on the page for OBS.

The path changes only in the settings file, not in the browser. It must be a full path, and the file cannot lie right in a
home or system folder. The systemd service from our example does not see `/home`, so choose a folder outside it.

**Docker.** In `compose.yaml` remove the `#` from the line about `/jar`, put your folder there and add the line
`SYRNYKCAST_MONOBANK_FILE: /jar/donations.json` to `environment`. Mount the folder, not the file: the program replaces
the file with a new one each time, and a file mounted by itself would stay the old one. The server in the container runs
as user 10001, so that user must be able to read the folder and the file.

### What counts

- Donations that were in the file at the first connection do not count and do not show.
- A new donation shows in the chat a few seconds after the file is written. The server checks the file every 5 seconds
  and parses it only when it has changed.
- Donations missed while the server was off count towards the fundraising goal. The chat line and the alert appear only
  for donations made less than 10 minutes ago.
- No donation counts twice, even after a restart. A donation may turn up in the file up to 31 days later than the newest
  one.
- If you start the server without `monobank_file` and bring the line back later, that is a first connection again.
- The server tells new donations from old ones by their time, so the clock of the computer has to be right. If it
  shows a past year after a start, the server waits until the time is synchronised and says so in the panel.

There is no jar bar in this mode: the file does not say what the jar is called or how much it holds. A card with the
button «Top up the jar» appears when [a viewer's choice by a code](jar-choice.md) is on.

### The file format

JSON in UTF-8, up to 16 MB. The program writes a new file next to the old one and renames it, so the server never sees
half of it.

```json
{"rows": [{"id": "5f0c1a2b3d4e", "at": 1767268800, "sum": 15050, "text": "На новий мікрофон"}]}
```

| Field | What it is |
|---|---|
| `id` | the donation's number, 12 hexadecimal digits; always the same for one donation |
| `at` | when it was made, Unix seconds |
| `sum` | the amount in kopiyky, a whole number from 1 to 100,000,000 |
| `text` | the comment, up to 160 characters, with the codes of choices `zm…` in it; may be empty |
| `wallet` | a wallet code `SC-…`, optional: tops up the viewer's wallet |

The file should hold the whole history, or at least the last month. The server ignores other fields and shows them
nowhere. It skips a row with a mistake and reads the rest; the panel shows how many rows were skipped. Comments are not
written to the server's log.

Whoever can change this file can show a fake donation on stream. So give the right to write it only to the program itself.

## What viewers see

- **A line in the chat** with the amount and the donor's comment. There is no name: monobank shows it only to you, and
  the donor did not choose to show it on a stream, so the chat says «Анонім» (Anonymous). The wallet code from the
  comment does not reach the chat.
- **An alert on screen** of the «Підтримка» (Support) kind, with your variants by amount (see [Donatello](donatello.md)).
- **Wallet and goal.** A code `SC-…` in the comment tops up the viewer's wallet at your rate, and every top-up in
  hryvnias counts towards the fundraising goal. The «Підписатися» (Subscribe) window shows a «Поповнити банку» (Top up
  the jar) button next to Donatello, and without Donatello the jar becomes the main way to top up a wallet. A jar in
  another currency shows in the chat but tops up no wallets and no goal.

## A viewer's choice by a code

The comment may carry a short code: by it a GIF appears on stream, a sound plays, a vote counts or a video the viewer
chose joins the queue. It works both with a token and with a file. How to turn it on:
[a viewer's choice in the jar's comment](jar-choice.md).

## The jar under the stream and on the stream screen

A jar card appears under the stream: the title, how much is raised, the goal with a bar and a «Поповнити банку» (Top up
the jar) button that leads to the jar's monobank page. For OBS there is `/goals-overlay?kind=jar`: the jar's bar on a
transparent page, shown when the jar has a goal. The total is refreshed every few minutes. Hide the card with the
«Показувати банку під етером» (Show the jar under the stream) tick in the monobank section.

## How fast a top-up shows

If the site is reachable from the internet at your domain (HTTPS), the server asks monobank to send every top-up at once
to a secret address of the site, and the line appears the same second. The panel then says «одразу» (at once). Without
HTTPS, for example on a site only on the home network, the server reads the jar's statement once a minute, which is as
often as monobank allows, so the line appears within a minute of the top-up. The same top-up never counts twice.

monobank turns the sending off after three failed attempts, for example while the site was off. So after every start the
server asks for it again and reads what it missed over the last month (monobank keeps 31 days) from the statement: it
tops up wallets and the goal, but writes no old lines into the chat.

## Not there yet

- Someone else's jar, such as a volunteer's collection: monobank does not let anyone read other people's top-ups. For
  such a collection, add monobank's official jar widget to OBS.
