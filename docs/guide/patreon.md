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
3. Add a webhook: paste the address from the SyrnykCast panel and switch on the `members:pledge:create` event.
4. Copy the webhook's secret, paste it into the SyrnykCast panel, name your Patreon page's currency next to it (USD, EUR
   or another) and press **«Зберегти»** (Save).
5. Send a test event from Patreon: a test support line should appear in the chat, and the panel shows the time of the
   last patron.

## What shows

- A new pledge: the patron's name (unless they hid it) and the amount in your page's currency. The name goes through the
  site's word filter.
- Changes and cancellations are taken, so Patreon does not send them again, but they are not shown in the chat.
- A Patreon pledge carries no message, so a viewer cannot pass their subscription code (`SC-…`): such a pledge tops up no
  wallet and gives no tier of the site. A tier can be given by hand in «Підписки» (Subscriptions).

## Safeguards

- Patreon signs each request with the webhook's secret (the `X-Patreon-Signature` header, HMAC-MD5 of the whole body:
  Patreon offers no other signature). The site takes only a request with the right signature and answers «not allowed»
  otherwise.
- While Patreon is not connected, the address looks as if it is not there, and the server computes nothing.
- The server keeps the secret encrypted and never shows it again. Do not show it on stream; if it became known, create
  the webhook on Patreon again and paste the new secret.
- Patreon repeats a request when the site did not answer. One pledge never shows twice.
- **«Відключити»** (Disconnect) forgets the secret; requests stop being taken at once.
