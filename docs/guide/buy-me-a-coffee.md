# Donations from Buy Me a Coffee

[Українською](buy-me-a-coffee.uk.md)

Buy Me a Coffee itself sends every donation, new membership and new monthly donation to your site, and they appear in
the chat as a «Підтримка» (Support) line the same second. They go to Twitch and YouTube the same way as Donatello
donations, and programs such as RustTheater get a `support` event with the amount and currency.

The site has to be reachable from the internet at your domain (HTTPS): Buy Me a Coffee cannot reach a site that is only
on the home network.

## Connecting

1. Creator's panel → **Buy Me a Coffee**. It shows an address like
   `https://stream.example.ua/api/v1/buy-me-a-coffee/webhook`.
2. Sign in at buymeacoffee.com and open the webhooks page in the settings.
3. Create a webhook: paste the address from the SyrnykCast panel and choose the events `donation.created`,
   `membership.started` and `recurring_donation.started`.
4. On the page of the new webhook copy the signing key («Secret»), paste it into the SyrnykCast panel and press
   **«Зберегти»** (Save).
5. Send a test event from Buy Me a Coffee: a trial donation should appear in the chat, and the panel shows the time of
   the last donation.

## What is shown

- A donation, a new membership and a new monthly donation: the name, the amount and the donor's note (`support_note`).
- If the donor hid the note, the chat shows only the name and the amount.
- The name and the note pass the site's word filter. A wallet code (`SC-…`) is removed from the note.
- The site accepts refunds, renewals, cancellations, shop purchases, commissions and wishlist items so that Buy Me a
  Coffee does not send them again, but does not show them in the chat.

## What a payment gives on the site

Buy Me a Coffee pays in dollars and other currencies, never in hryvnias, so you decide what a payment gives, in the «Що дає
платіж на сайті» (What a payment gives on the site) card of the «Buy Me a Coffee» section of the panel.

- **Rate:** how many hryvnias for a dollar, a euro or another currency. It is shared by Ko-fi and Buy Me a Coffee. A
  payment in a currency without a rate tops up no wallet.
- **Membership levels:** the level's name on Buy Me a Coffee and the site's subscription tier it gives. Case does not matter.
- The viewer writes their subscription code (`SC-…`) from the «Підписка» (Subscription) page into the payment's message.
  A membership payment of a matched level gives that tier for a month, a yearly one for 12 months; any other payment tops up the wallet at the rate
  and counts towards a fundraising goal, like a Donatello donation. Without a code the payment only shows in the chat.
- The code is needed only in the first membership payment: the site recognises the next ones by the payer's e-mail. The
  e-mail itself is not kept, only its hash made with the server's secret.
- A month of another tier doesn't change what was paid before: the higher tier runs first and the lower one follows it.
  The viewer sees this in the subscription window.
- The same payment sent again by the service gives nothing twice. On a completely free site payments stay plain
  donations.

## Safeguards

- Buy Me a Coffee signs every request with the webhook's key (the `X-Signature-Sha256` header, HMAC-SHA256 of the whole
  body). The site accepts only a request with a correct signature; otherwise it answers «not allowed». Until the service
  is connected, the address looks as if it does not exist.
- The server keeps the key encrypted and never shows it again.
- Do not show the key on stream. If it became known, create a new one on Buy Me a Coffee: the old one stops working at
  once. Paste the new one into the panel.
- The service repeats a request if the site did not answer. One donation never appears twice: the site recognises it by
  its number.
- **«Відключити»** (Disconnect) forgets the key; requests stop being accepted at once.
