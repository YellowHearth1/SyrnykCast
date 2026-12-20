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

Buy Me a Coffee pays in dollars and other currencies, never in hryvnias. So a donation from there does not top up a
viewer's wallet and does not count towards a fundraising goal: both count hryvnias. A site subscription for a
membership is not given yet either.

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
