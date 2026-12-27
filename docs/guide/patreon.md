# New patrons from Patreon

[Українською](patreon.uk.md)

Patreon itself sends each new pledge to your page to your site, and it shows in the chat as a «Підтримка» (Support)
line the same second: the patron's name and the amount. On Twitch and YouTube it goes the same way as Donatello
donations, and programs such as RustTheater get a `support` event with the amount and the currency.

The site must be reachable from the internet at your domain (HTTPS): Patreon cannot reach a site that is only in your
home network.

## Connecting

1. The creator's panel → **Patreon**. It shows an address like `https://stream.example.ua/api/v1/patreon/webhook`.
2. Sign in to patreon.com as a creator and open the webhooks page in Patreon's developer portal.
3. Add a webhook: paste the address from the SyrnykCast panel and switch on the `members:pledge:create` and
   `members:update` events. The second comes each month with the charge: without it a tier of the site is given only for
   the first charge.
4. Copy the webhook's secret, paste it into the SyrnykCast panel, name your Patreon page's currency next to it (USD, EUR
   or another) and press **«Зберегти»** (Save).
5. Send a test event from Patreon: a test support line should appear in the chat, and the panel shows the time of the
   last patron.

## What shows

- A new pledge: the patron's name (unless they hid it) and the amount in your page's currency. The name goes through the
  site's word filter.
- Changes and cancellations are taken, so Patreon does not send them again, but they are not shown in the chat.
- A Patreon pledge carries no message, so a viewer cannot pass their subscription code (`SC-…`): such a pledge tops up no
  wallet. It gives a tier of the site another way, below.

## A tier of the site for a charge

1. Switch on sign-in through Patreon on the **«Вхід»** (Sign-in) tab ([how to create the keys](platforms/patreon.md)).
2. In the **Patreon** section, card **«Що дає платіж на сайті»** (What a payment gives on the site), match Patreon's
   tiers to the site's: the tier's title as on Patreon (case does not matter), or its number. Once the first charge
   came, the card shows the titles and numbers of the tiers Patreon sent: if Patreon sends no titles, match by number.
3. The patron signs in to the site through Patreon with the same account they pay with.

Each paid charge (`last_charge_status` «Paid») gives a month of the matched tier (12 months for a
yearly membership) once, however often Patreon repeats the event. A patron with several tiers gets the highest tier of the site. A declined charge gives nothing. A patron who
paid but has not signed in yet gets it at their first sign-in, within 45 days for each paid
month. A month of another tier doesn't change what was paid before: the lower tier follows the higher one. On a fully free site charges stay
chat lines.

What Patreon puts in the event is taken from its documentation (December 2026); the path has not been tried on the
live Patreon yet.

## Safeguards

- Patreon signs each request with the webhook's secret (the `X-Patreon-Signature` header, HMAC-MD5 of the whole body:
  Patreon offers no other signature). The site takes only a request with the right signature and answers «not allowed»
  otherwise.
- While Patreon is not connected, the address looks as if it is not there, and the server computes nothing.
- The server keeps the secret encrypted and never shows it again. Do not show it on stream; if it became known, create
  the webhook on Patreon again and paste the new secret.
- Patreon repeats a request when the site did not answer. One pledge never shows twice.
- **«Відключити»** (Disconnect) forgets the secret; requests stop being taken at once.
