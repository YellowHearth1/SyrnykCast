# Donations from Ko-fi

[Українською](kofi.uk.md)

Ko-fi itself sends every donation and every membership payment to your site, and it appears in the chat as a
«Підтримка» (Support) line the same second. It goes to Twitch and YouTube the same way as Donatello donations, and
programs such as RustTheater get it as a `support` event with the amount and currency.

The site has to be reachable from the internet at your domain (HTTPS): Ko-fi cannot reach a site that is only on the
home network.

## Connecting

1. Creator's panel → **Ko-fi**. It shows an address like `https://stream.example.ua/api/v1/kofi/webhook`.
2. Sign in at ko-fi.com and open the **Webhooks** page (<https://ko-fi.com/manage/webhooks>).
3. Copy the address from the SyrnykCast panel (the **«Копіювати»** (Copy) button) into the **«Webhook URL»** field and
   save.
4. Expand **«Advanced»**, copy the **«Verification Token»**, paste it into the SyrnykCast panel and press
   **«Зберегти»** (Save).
5. Press the test button on Ko-fi: a trial donation should appear in the chat, and the panel shows the time of the last
   donation.

## What is shown

- A donation and a membership payment (`Donation`, `Subscription`): the name, the amount and the donor's words.
- If the donor chose a private donation on Ko-fi, the chat shows «Анонім» (Anonymous) with the amount, without words.
- The name and the words pass the site's word filter, like Donatello donations. A wallet code (`SC-…`) is removed from
  the words.
- The site accepts shop orders and commissions so that Ko-fi does not send them again, but does not show them in the
  chat.

## What a payment gives on the site

Ko-fi pays in dollars and other currencies, never in hryvnias, so you decide what a payment gives, in the «Що дає
платіж на сайті» (What a payment gives on the site) card of the «Ko-fi» section of the panel.

- **Rate:** how many hryvnias for a dollar, a euro or another currency. It is shared by Ko-fi and Buy Me a Coffee. A
  payment in a currency without a rate tops up no wallet.
- **Membership levels:** the level's name on Ko-fi and the site's subscription tier it gives. Case does not matter.
- The viewer writes their subscription code (`SC-…`) from the «Підписка» (Subscription) page into the payment's message.
  A membership payment of a matched level gives that tier for a month; any other payment tops up the wallet at the rate
  and counts towards a fundraising goal, like a Donatello donation. Without a code the payment only shows in the chat.
- The code is needed only in the first membership payment: the site recognises the next ones by the payer's e-mail. The
  e-mail itself is not kept, only its hash made with the server's secret.
- A month of another tier doesn't change what was paid before: the higher tier runs first and the lower one follows it.
  The viewer sees this in the subscription window.
- The same payment sent again by the service gives nothing twice. On a completely free site payments stay plain
  donations.

## Safeguards

- Ko-fi signs nothing; it puts your token into every request. The site accepts a request only with that same token; with
  any other it answers «not allowed». Until Ko-fi is connected, the address looks as if it does not exist.
- The server keeps the token encrypted and never shows it again.
- Do not show the token on stream: whoever knows it can send fake donations to the site. If that happens, create a new
  token on Ko-fi and paste it into the panel.
- Ko-fi repeats a request if the site did not answer. One donation never appears twice: the site recognises it by the
  number of Ko-fi's message (`message_id`).
- **«Відключити»** (Disconnect) forgets the token; Ko-fi's requests stop being accepted at once.
