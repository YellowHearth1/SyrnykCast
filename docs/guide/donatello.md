# Donations from Donatello

[Українською](donatello.uk.md)

[Donatello](https://donatello.to) is a Ukrainian donation service. SyrnykCast shows every new donation in the chat as a
«Підтримка» (Support) line and on the stream screen as an alert, with your design, sound and thresholds.

## Connecting

You need an API key from your Donatello account. **Do not send it to anyone, not even in a chat with an assistant:**
whoever has the key reads your donations.

1. Sign in at donatello.to and open <https://donatello.to/panel/doc-api>. Copy the token.
2. Paste it on the site:
   - in the creator's panel (in Ukrainian for now): **Підключення → Donatello → Ключ API → «Зберегти й перевірити»**
     (Connections → Donatello → API key → Save and check);
   - or in a terminal on the server's computer (the key is not shown while you paste it):

     ```bash
     cd ~/SyrnykCast && scripts/donatello.sh
     ```

The server asks Donatello at once whose key it is and shows your nickname. The key is kept encrypted and never shown
again. Donations made before connecting do not appear: only new ones.

To disconnect: the **«Відключити»** (Disconnect) button in the same section, or `scripts/donatello.sh --off`.

## What is set up where

| What | Where |
|---|---|
| The look, sound, thresholds and variants of the alert | creator's panel → **Сповіщення** (Alerts) → the «Підтримка» (Support) kind |
| Whether Donatello donations show as our alerts | **Сповіщення → Загальне** (Alerts → General) → the tick that shows Donatello donations as our alerts |
| Forwarding the donation line to the Twitch and YouTube chats | the same as other channel notices: the **Сайт** (Site) section, forwarding |
| The donation page, its widgets and goals | on donatello.to |

The Donatello API reads data and sends donations by callback; Donatello's own settings cannot be changed from here.

**If Donatello's own widget stays in OBS**, untick the box that shows Donatello donations as our alerts: the donation
does not appear on screen twice, and the line in the chat stays.

**A different alert by amount.** In the «Підтримка» (Support) kind add a variant and fill in «Від суми» (From the
amount), for example 500: a donation of 500 or more gets its own text, picture, sound or animation. What counts is the
whole number of the amount in the donation's currency, without conversion, so 500 is 500 hryvnias for a donation in
hryvnias and 500 dollars for a donation in dollars. Of several variants that fit, the one with the biggest number is
taken. The same works for Super Chat and bits.

## Instant donations (callbacks)

Without callbacks a donation appears through a check every 10 seconds. With callbacks Donatello itself sends it to the
site the same second. The site has to be reachable from the internet at your domain (HTTPS): Donatello cannot reach a
site that is only on the home network.

1. Creator's panel → **Donatello** → card **«Миттєві донати (колбеки)»** (Instant donations, callbacks) →
   **«Увімкнути миттєві донати»** (Turn on instant donations). An address and a key appear.
2. On donatello.to open **panel → API** (<https://donatello.to/panel/doc-api>), the callbacks tab.
3. Turn the switch on and keep the **POST** method.
4. Copy the key from the SyrnykCast panel (the **«Копіювати»** (Copy) button) into the **«API Key»** field, and the
   address into the address field (it looks like `https://stream.example.ua/api/v1/donatello/callback`).
5. Press the test message button: a trial donation should appear in the chat, and the card shows the time of the last
   callback.

Safeguards:

- The site accepts a donation only with the right key in the `X-Key` header; without it or with another key it answers
  «not allowed». Callbacks that are off look like an address that does not exist.
- One donation never appears twice: the callback and the ordinary check recognise it by Donatello's number (`pubId`).
  When the API key is saved, a donation without a number is shown only by the ordinary check, so it appears a few seconds
  later. So the check every 10 seconds stays as a fallback and picks up donations that arrived while the site was off (if the
  API key is saved).
- Do not show the key on stream: whoever knows it can send fake donations to the site. If that happens, press
  **«Створити новий ключ»** (Create a new key) and paste the new one into Donatello; the old one stops working at once.
- A donation that may not be shown in Donatello (`show: false`) goes to the chat as «Анонім» (Anonymous) with the amount.

## Monthly support

When Donatello says that a payment is the next month of a subscription (`isSubscription`), the chat line starts with
**"Monthly support"** instead of "Support". The on-screen alert, the wallet and the fundraising goal work as for an
ordinary donation. There is nothing to turn on, but [instant donations](#instant-donations-callbacks) are needed:
Donatello describes this mark there.

## Videos of donations

A viewer can add a YouTube video to a donation. The site can play it through the [video requests](requests.md): in your
player in OBS, in line with the others.

1. Turn on [instant donations](#instant-donations-callbacks): the video comes with them.
2. Creator's panel → **Етер → Замовлення відео** (Stream → Video requests) → tick the box that accepts requests from
   YouTube, and add the player to OBS if it is not there yet.
3. Creator's panel → **Donatello** → the **«Відео з донатів»** (Videos of donations) card → tick **«Ставити відео з
   донатів у чергу замовлень»** (Put videos of donations in the queue of requests).
4. Set **«Найдовше відео, секунд»** (Longest video, seconds): from 5 to 600, 60 by default. Donatello does not tell how
   many seconds the viewer paid for, so the limit is the same for everybody.
5. On donatello.to, turn off showing the video in the widget, or it will play twice.

What to expect:

- The video passes the same checks as a request from the site: whether YouTube has it, whether it may be shown on other
  sites, whether the queue has room, whether the stream is live (if you chose that). Subscription minutes are not spent.
- If the message holds an `SC-…` code, that person's limits apply too: a blocked viewer cannot request a video.
- A refusal never takes away the donation itself: it is counted and shown. The card gives the reason in the line about
  the last video.
- One donation orders one video, even when Donatello sends it several times. A donation that may not be shown orders
  none.
- The link from the donation is shown nowhere: not in the chat, the panel or the log.
- Only Donatello can return the money: the site cannot.
- The site erases the donor's name from the request as soon as the video has played or was skipped. It stays longer only
  when the donation held an `SC-…` code: such a request belongs to that person and goes away with their account.

## Donatello subscribers

The **«Підписники Donatello»** (Donatello subscribers) card shows the names and levels of the people subscribed to your
donatello.to page, and their names on Twitch and Discord if they typed them. The list is read when you press
**«Показати підписників»** (Show subscribers) and is not kept on the site.

Such a subscriber does not get a tier on the site by that alone: anybody can type any name, and the site knows a person
only by the permanent number of an account. A tier comes from an `SC-…` code in a donation or from the wallet.

If Donatello answers in a form the site does not know, the card names the fields of its answer without the data itself
and offers to copy a description for an AI.

## How it works

- Every 10 seconds the server reads the last 20 donations (`/api/v1/donates`) and shows the new ones, oldest first.
  Each donation appears once, even after the server restarts.
- The donation's name and text pass the site's word filter. If the name does not pass, the chat shows «Анонім»
  (Anonymous).
- The chat shows a donation's text whole, up to 1000 characters. An alert in OBS holds up to 500 characters: a longer
  text ends at a whole word with «…». Twitch and YouTube have limits of their own, so the line may be shorter there.
- A donation marked in Donatello as unpublished is shown without the name and text: «Анонім» and the amount.
- If Donatello is unavailable or refuses the key, the **Donatello** section shows an explanation, and the server tries
  again less and less often (up to five minutes between tries).

## A QR code on the stream screen

A viewer points the phone's camera at the code and opens your donation page or the site itself. In the **Donatello**
section, the card with QR codes for the stream screen shows the codes and the addresses for OBS:

- `/qr` — the code of your site;
- `/qr?for=donatello` — the code of the donatello.to page; it appears when Donatello is connected;
- `/qr?for=envelope` — the code of the ПриватБанк envelope; it appears once you add the envelope ([ПриватБанк](privatbank.md)).

In OBS: **Sources → + → Browser**, paste the address, for example width 300 and height 340. The code fills the source's
height and stays square, so the size is set by the source itself. The background is transparent, the code is on a white
card with the address under it.

## A donation did not reach the wallet

Sometimes a viewer paid, but the wallet was not topped up: a mistyped code in the message, a donation without a code or
another currency. Open the settings → **Підписки** (Subscriptions) → the viewer's wallet and subscription, find the
person and, in the block for a donation that did not reach the wallet, enter the amount in hryvnias and the reason. The
currency comes at your rate, and the reason stays in the wallet's history and in the action log.

## What is not checked yet

The API fields were checked on 22.11.2026 against Donatello's official description (donations, donors, subscribers,
callbacks), which opens only after signing in. The code was tested against an imitation of Donatello; on a real account,
not yet. In particular, it is unknown in what form the subscription mark and the video of a donation arrive, and how the
fields of the subscribers' list are named. If Donatello changes its fields, the **Donatello** section shows in which
request the mismatch happened.
