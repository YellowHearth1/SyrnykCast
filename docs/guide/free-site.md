# A free site

[Українською](free-site.uk.md)

SyrnykCast can do subscriptions, a wallet with the channel's currency, paid stickers, request minutes and films for the
currency. All of it can be removed with one switch. Then the site has no subscriptions, no currency and no payment
buttons, and what used to be paid becomes free for everyone.

## How to turn it on

1. Open the settings: <http://localhost:8081/admin> on the server's computer.
2. In the left menu choose **«Сайт»** (Site).
3. In the **«Платні можливості»** (Paid features) card tick **«Сайт повністю безплатний»** (The site is completely free).
4. Press **«Зберегти»** (Save) in the same card.

The server stops taking payment at once. Viewers who already have the stream page open see the change as soon as they
reload it.

## What changes for viewers

| Feature | A usual site | A free site |
|---|---|---|
| The «Subscribe» button, the wallet, a personal donation code | there, when you turned subscriptions on | none |
| The subscriber badge next to the name in the chat | for subscribers | for nobody |
| Stickers in the chat | for the price in currency or with a subscription | free for everyone |
| Own sticker and emoji packs | with a subscription | for everyone |
| Name style, gradient and plate | some only with a subscription | everything for everyone |
| Video and music requests | minutes from the subscription or bought | without counting minutes |
| A film in «Кінозал» (Cinema) | the film of the month with a subscription or for currency | free |
| Points multiplier for watching | for subscribers | none |

Each of these features can still be switched off separately in its own section: «Наліпки» (Stickers), «Замовлення
відео» (Video requests), «Кінозал» (Cinema). Queue limits, such as how many requests from one person can wait, apply on
a free site too.

## What stays as it was

- **Donations on Donatello** stay ordinary donations: they show in the chat and in on-screen alerts, but do not top up
  wallets.
- **Points for watching and rewards for points** work as before: points are not money.
- **Your settings**: prices, subscription tiers, viewers' wallets and active subscriptions are kept. Untick the box and
  press «Зберегти» (Save), and everything comes back as it was.

**Open pages change by themselves.** Viewers do not need to reload the page: as soon as you press «Save», the
«Subscribe» button and the subscriber list disappear, and with the switch off they come back. On a free site the texts
about sticker packs, name style and plate say «viewers» rather than «subscribers». If someone manages to press an old
button, the site calmly explains that the site is now free: no subscription is needed and everything is open to
everyone.

While the site is free, the **«Підписки»** (Subscriptions) section in the settings shows a warning about it. You can
prepare tiers there in advance: viewers see them as soon as you turn the switch off.

## What this switch does not do

- It does not delete tiers, prices, wallets or subscriptions.
- It does not give viewers their currency back or cancel what has already been paid.
- It does not turn off donations on the Donatello page: that page is outside your site.
