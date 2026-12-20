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

Ko-fi pays in dollars, euros and other currencies, never in hryvnias. So a Ko-fi donation does not top up a viewer's
wallet and does not count towards a fundraising goal: both count hryvnias. A site subscription for a Ko-fi payment is
not given yet either.

## Safeguards

- Ko-fi signs nothing; it puts your token into every request. The site accepts a request only with that same token; with
  any other it answers «not allowed». Until Ko-fi is connected, the address looks as if it does not exist.
- The server keeps the token encrypted and never shows it again.
- Do not show the token on stream: whoever knows it can send fake donations to the site. If that happens, create a new
  token on Ko-fi and paste it into the panel.
- Ko-fi repeats a request if the site did not answer. One donation never appears twice: the site recognises it by the
  number of Ko-fi's message (`message_id`).
- **«Відключити»** (Disconnect) forgets the token; Ko-fi's requests stop being accepted at once.
