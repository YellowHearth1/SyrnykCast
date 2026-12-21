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

## What viewers see

- **A line in the chat** with the amount and the donor's comment. There is no name: monobank shows it only to you, and
  the donor did not choose to show it on a stream, so the chat says «Анонім» (Anonymous). The wallet code from the
  comment does not reach the chat.
- **An alert on screen** of the «Підтримка» (Support) kind, with your variants by amount (see [Donatello](donatello.md)).
- **Wallet and goal.** A code `SC-…` in the comment tops up the viewer's wallet at your rate, and every top-up in
  hryvnias counts towards the fundraising goal. The «Підписатися» (Subscribe) window shows a «Поповнити банку» (Top up
  the jar) button next to Donatello, and without Donatello the jar becomes the main way to top up a wallet. A jar in
  another currency shows in the chat but tops up no wallets and no goal.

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
