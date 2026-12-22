# ПриватБанк: an envelope and a sole-trader account

[Українська](privatbank.uk.md)

ПриватБанк gives no API for a person's ordinary cards, so the site cannot see transfers to a card. A **sole-trader (ФОП)**
account has «Автоклієнт»: a token that reads balances and statements. The server reads the statement once a minute, and
every new donation transfer shows in the chat as a «Підтримка» line, tops up the viewer's wallet by the `SC-…` code and
counts towards the [fundraising goal](paid-stickers.md) (В-628).

## An envelope: for any card

Anyone with a ПриватБанк card can open an envelope («Конверт») in Приват24. The bank gives no API for envelopes, so the
site cannot see top-ups: donations to an envelope don't show in the chat and don't top up wallets. Viewers do see a card
under the stream with a **«Top up the envelope»** button and a QR code for a phone.

1. In the Приват24 app, open **«Конверти»** (Envelopes), choose the envelope and press **«Поділитися» → «Посилання для
   поповнення»** (Share → Top-up link).
2. Owner panel → **«Підключення» → «ПриватБанк» → «Конверт ПриватБанку»**. Paste the link and, if you like, a title.
   Only links to privat24.ua or privatbank.ua are taken, so a typo or a fake never sends viewers elsewhere.
3. To show progress, enter how much is raised and the goal in hryvnias, and update the sum by hand.
4. For the stream screen, add to OBS as a «Browser» source the site's bar `/goals-overlay?kind=envelope` (once the sum
   and the goal are entered) or the widget from Envelopes itself, which updates by itself. The envelope's code for OBS
   is `/qr?for=envelope`.

## A sole-trader account: how to connect

1. Open [Приват24 for business](https://acp.privatbank.ua/) → **«Облік та звіти» → «Інтеграція (Автоклієнт)»**
   (Accounting and reports → Integration) → **«Підключити додаток» → API** (Connect an app → API), fill in the fields,
   save and press **«Встановити»** (Install): the bank shows the token.
2. If the bank offers to choose the token's rights, keep only balances and statements. The site needs no payments.
3. Owner panel → **«Підключення» → «ПриватБанк»** (Connections → ПриватБанк). Paste the token and the sole-trader account's
   IBAN and press **«Підключити»** (Connect). A card number won't do: «Автоклієнт» sees only sole-trader accounts.
4. So viewers know where to send money, enter the IBAN under **«Підписки» → «Валюта каналу» → «Переказ на картку чи
   IBAN»** (Subscriptions → Channel currency → Transfer to a card or IBAN). The «Subscribe» window shows it with the
   viewer's personal code for the payment's purpose. From then on viewers can buy subscriptions from their wallet even
   without Donatello or a monobank jar: the server credits such transfers itself.

The server keeps the token encrypted and shows it nowhere else. If the token leaked, delete it in Приват24 for business,
create a new one and paste it here.

## What counts as a donation

A sole-trader account also gets clients' payments, so by default only an incoming transfer in hryvnias whose purpose
carries a wallet code `SC-…` or the word «донат» counts as a donation. The server skips other incoming money. If the
account is for donations only, tick **«Кожне надходження на рахунок — донат»** (Every incoming transfer is a donation).

The payer's name stays out of the chat: the line says «Анонім». The payment's purpose is hidden by default too, because
the payer's bank often adds a full name or a contract number to it. To show the donor's words, tick **«Показувати
призначення платежу в чаті»** (Show the payment's purpose in the chat): the wallet code is removed from it.

## After a break

The statement the server reads covers the previous and the current banking day. The first read after connecting or after
the site starts counts transfers into wallets and the goal but writes no old lines into the chat. If the site was off
for more than a day, the server won't see the transfers of those days: credit them by hand in the person's section.

When the bank closes its banking day, it asks for no requests. The server then waits and tries again by itself.
