# Wallet and subscriptions on a SyrnykCast channel

[Українською](SUBSCRIPTIONS.uk.md)

**State as of 20.11.2026.** Following a request of 20.11.2026, a subscription is bought from a **wallet** in the
channel's currency. Money, as before, goes only through Donatello.

- **Channel currency.** The streamer names it (on the owner's channel, «сирник», «сирники», «сирників»), sets the English
  names, the rate (how many units one hryvnia of donation gives, 1 by default) and an icon. Tier prices and the wallet are
  shown only in this currency; the site shows no hryvnia prices. The default name is «монета» (coin): the name «Syrnyk» is
  not fixed in the code (a project rule).
- **Topping up.** A viewer has a permanent personal code, `SC-` and six characters. A donation on Donatello with this code
  in the message, of any amount, tops up the wallet at the rate. It works even when there is no stream: the server checks
  Donatello every ten seconds while it is on itself. After a long pause (a page of twenty new donations) it reads the
  older pages, up to two hundred donations, and credits the codes from them without chat messages. Each donation is
  credited once: a unique reference in `wallet_entries`.
- **Buying.** In the «Subscribe» window a viewer chooses a tier and 1, 2, 3, 6 or 12 months. The server names the price in
  advance (`/api/v1/me/subscription/quote`), and the «Buy» button takes it from the wallet in one transaction with
  granting the subscription. At most 36 months can be held in advance.
- **Upgrading.** While a lower tier runs, a higher one costs the price difference for the rest of the time already paid,
  rounded up, plus the chosen months (an «Upgrade only» choice exists). The end of the subscription stays the same.
  Minutes already used this month stay used (`allowance_after_change`). A lower tier cannot be bought over a higher one:
  the site says so.
- **Monthly limits (В-426).** Request minutes and the film are given for each 30 days separately (`refresh_allowance`, the
  `run_started_at` and `quota_block` columns).
- **Streamer tools.** The «Підписки» (Subscriptions) section in the panel: the «Валюта каналу» (Channel currency) card; the
  «Глядач: гаманець і підписка» (Viewer: wallet and subscription) card with a search by name, where you can give a
  subscription for free, change the tier (0 months), take a subscription away (the currency is not returned) and credit
  or take away currency with a note. There too, a trial subscription until a chosen day (`grant_trial`, the `trial`
  column, adds no months) and «Донат не дійшов до гаманця» (A donation did not reach the wallet:
  `credit_missed_donation`, hryvnias at the rate, the reason in the history and the log). A «Керувати» (Manage) button
  next to each subscriber opens their card. Everything is written to the action log.

- **Gifts (В-433, В-434).** The profile of a person from the chat (a click on the name) has «Gift a subscription»: the
  chosen tier for a month, from the giver's wallet, only while a stream is on, only to another person. A person with
  another active tier does not get the gift (otherwise a gift would become a cheap upgrade); the same tier is extended.
  Gifts cannot be bought «in stock». The chat shows a line «X gifts a subscription (Tier 1): Y» (the `recipient` field in
  `ChatNotice`).

- **Points multiplier.** Shown as «×1.2», «×1.4», «×2»: the values that third-party guides give for Twitch tiers 1–3
  (Twitch's official page gives no numbers). In the panel the multiplier is entered as a number (1.2) and stored in
  percent. The points menu tells a subscriber how many points an hour their own subscription gives, and everyone else
  «up to ×2».

Not done: video and music requests (together with trimming a fragment, В-430), films. No on-screen alert is shown about a
subscription purchase, only a chat message.

How it is built in the code: the rules are `crates/syrnyk-core/src/wallet.rs` (code, names, rate) and
`crates/syrnyk-core/src/subscriptions.rs` (`quote`, `allowance_after_change`, `badge_step`, `boosted`); the server is
`crates/syrnykcast/src/wallet.rs`, `crates/syrnykcast/src/subscriptions.rs` and `src/http/subscriptions.rs`; the tables are
migration `0012_subscriptions.sql`; crediting is `donatello::credit` and `donatello::catch_up` (the code is removed from
the shown text); points are `rewards::accrue_interval`; the browser side is `subscribe-dialog.js`, `money` in `i18n.js`,
`subscriptionBadge` in `chat.js`, `subscriptionsPanel` in `admin.js`. Test:
`donations_with_the_code_fill_the_wallet_and_it_buys_subscriptions`.

Below is the initial plan of 19.11.2026, kept for history.

The idea: the subscription lives on the SyrnykCast side, and money goes through services people already pay with:

- **20 UAH** as a donation to the streamer (Donatello or the streamer's jar): a subscription for 30 days;
- **50 UAH** to the current charity fundraiser (a Monobank jar or a PrivatBank envelope): the same 30-day subscription;
- **250 UAH** to a charity fundraiser: 4 gift subscriptions that the person gives to anyone from the chat, and one for
  themselves if they don't have one yet.

## How a donation finds a person on the site

The project's main rule: a person is identified by a permanent identifier, never by a name. So the donor's name in
Donatello or in a jar won't do: anyone can type it. We propose a **personal code**:

1. A viewer signs in to the site and presses «Subscription». The site shows their code, for example `SC-7F3K`, and the
   buttons «Donate 20 UAH» (the Donatello page) and «Charity donation 50 UAH» (the current jar).
2. The viewer puts the code into the donation message (Donatello) or the transfer comment (Monobank).
3. The server sees a donation with the code and the amount, grants the subscription, writes «Thank you! Olya subscribed»
   in the chat and shows an alert. A code works only for its owner; it cannot be forged, because it is random and tied
   to the account.

## How the server learns about a donation

| Where the donation goes | How to check | What exists |
| --- | --- | --- |
| The streamer's Donatello | `GET /donates`: the `message`, `amount`, `currency` fields | Polling every 10 s already works (session 7) |
| The **owner's** Monobank jar (their own or a charity one they opened) | A personal Monobank token: `GET /personal/client-info` (the list of `jars`) and `GET /personal/statement/{jar}/{from}/{to}` with the `comment` field, the sender's comment. No more often than once every 60 s | None |
| A jar of **another person or a fund** | Outsiders see no single transfers, only the total. Cannot be checked automatically | — |
| A PrivatBank envelope | There is no open API for envelopes | — |

A Monobank token gives reading of **all** the owner's accounts (it cannot transfer money). The server would keep it
encrypted and read only the statements of the chosen jars. That is the owner's decision.

For other people's jars and PrivatBank envelopes, a manual confirmation is possible: the viewer sends a receipt (a
check.gov.ua link or a screenshot), it goes into a queue, and the streamer presses «Confirm». Or don't count them for
subscriptions at all.

## What a subscription gives (from earlier requests; the final list is the owner's)

- a «Subscriber» badge next to the name with the number of months;
- points accrue faster (В-247), for example ×1.5;
- subscriber-only emoji and stickers (В-182…В-186);
- a charity subscription gets its own «Benefactor» badge with levels by the total given to fundraisers.

## Ideas to make people donate more willingly (the owner's choice)

- «Benefactor» badge levels by the sum given to fundraisers: 250, 1,000, 5,000 UAH;
- achievements «First charity donation», «Gifted a subscription»;
- a bar of the current fundraiser under the stream with the percent and the sum (data from the owner's list of
  fundraisers, see В-259);
- a «rain of subscriptions» in the chat when someone gifts 4 subscriptions: the bot says who got them;
- a board of the month's benefactors next to «Supported the channel», with the same «Hide».

## Questions for the owner

1. A personal code in the donation message: does it suit?
2. Connect a personal Monobank token so that the server sees transfers to your jars itself?
3. Other people's jars and PrivatBank envelopes: manual confirmation by receipt, or not counted for subscriptions?
4. How many months does a donation bigger than 20 UAH give: 40 UAH for two months, or just one?
