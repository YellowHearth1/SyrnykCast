# Video and music requests from YouTube

[Українською](requests.uk.md)

Viewers request a piece of a YouTube video or song, and it plays on stream through a player in OBS. They can choose a
fragment from the right moment to the right moment, so a long intro does not eat up the minutes.

## Turning it on

1. Creator's panel (in Ukrainian for now) → **Етер → Замовлення відео** (Stream → Video requests).
2. Tick **«Приймати замовлення відео й музики з YouTube»** (Accept video and music requests from YouTube). By default
   requests are accepted only during a stream.
3. Set the price of minutes: how many minutes are in one block and what it costs in the channel's currency (10 minutes
   for 20 by default).
4. Press **«Зберегти»** (Save).

## Adding the player to OBS

1. In the same section copy **«Адреса програвача для OBS»** (Player address for OBS) with the «Копіювати» (Copy)
   button.
2. OBS → **Sources → + → Browser**. Paste the address, width 1920, height 1080 (or as your scene).
3. Tick **«Control audio via OBS»** to set the volume in the mixer.

While nothing plays, the source is transparent. The caption under the video (the title and who requested it) can be
removed: add `&caption=0` to the address.

**The address holds a secret key.** With it the player tells the server what has finished playing. Do not show the
address on stream or send it to anyone. If it fell into the wrong hands, press **«Нова адреса»** (New address) and
replace it in OBS.

## Where the minutes come from

- **A subscription** gives minutes for every paid month (the **Підписки** (Subscriptions) section: 10, 30 or 60 minutes
  by tier).
- **Bought minutes** a viewer buys for the channel's currency in the video request window. They do not expire with the
  month.
- Subscription minutes are spent first, then bought ones.
- **What did not play comes back:** if the video ended earlier, or you pressed «Пропустити» (Skip) or «Прибрати»
  (Remove), the unused seconds return to the viewer (bought ones first).
- **A video of a donation** on Donatello spends no minutes: it was paid for there. It joins the same queue if you turned
  that on ([Donatello](donatello.md#videos-of-donations)). A video chosen
  [with a code in the jar's comment](jar-choice.md) works the same way.

## How a viewer makes a request

1. On the channel page, the video request button (visible when requests are on).
2. Paste a YouTube link → check it: the site asks YouTube whether the video exists and may be shown on other sites. A
   link with a time (`?t=95`) fills in the start by itself.
3. Choose «from» and «to» (for example `1:35` and `4:35`) and send the request.

## Instant playback for points

A viewer pays with the channel's points, and a YouTube video or sound plays on stream **at once, without a queue**. An
ordinary request that was playing at that moment is paused and, after the instant playback, carries on from the same
place.

### Turning it on

1. Creator's panel → **Етер → Замовлення відео**, the **«Миттєве відтворення за бали»** (Instant playback for points)
   card.
2. **«Ціна хвилини, балів»** (Price per minute, points): what a minute costs. The price is counted by the second and
   rounded up: 30 seconds at a price of 100 cost 50, and 5 seconds cost 9. While the price is 0, instant playback is off
   and viewers do not see it.
3. **«Найдовше відтворення, секунд»** (Longest playback, seconds): from 5 to 600, 60 by default.
4. **«Зберегти»** (Save).

Points must be on (**Спільнота → Нагороди → Бали**, Community → Rewards → Points) and the player must be in OBS (the
section above). The request queue («Accept video and music requests from YouTube») does not need to be turned on
separately. The «only during a stream» tick applies here too.

### How a viewer orders it

1. Under the chat, the points button → the instant playback card (it is first in the list of rewards).
2. Paste a YouTube link, check it if you like, choose «from» and «to». The price shows under the fields.
3. Press the button to play it for the shown price. The points are taken, and the video plays at once in the OBS player.

### Safeguards

- **The player in OBS does not answer** (OBS is closed, the source is not added): the site refuses with an explanation
  and **takes no points**. The card in the panel shows whether the player is in touch.
- If the player did not start playback within 30 seconds after payment (OBS was closed right then), the points come
  back by themselves.
- If the server was switched off while a playback was waiting, the points come back at the next start: instant playback
  is not carried over to another stream.
- Only one instant playback plays at a time. While it plays, other viewers see when to try again.
- **What did not play comes back:** the video ended earlier, you pressed «Пропустити» (Skip) or «Прибрати» (Remove), or
  YouTube did not allow playback — the viewer gets back a share of the points for the seconds not played.
- A viewer with a ban or a timeout cannot order; the link is checked on YouTube the same way as for the queue.

## Managing the queue

The **Замовлення відео** (Video requests) section shows the queue: **«Пропустити»** (Skip) for what is playing,
**«Прибрати»** (Remove) for what is waiting. Instant playback is marked with the word «миттєво» (instant). Moderators
with the right to delete messages can do this too.

## How it works

- The video plays in YouTube's embedded player without cookies (`youtube-nocookie.com`). Nothing is downloaded to your
  server: YouTube's terms forbid it. The exception in the site's protection (CSP) applies only to the player page.
- The server takes the video's title and channel from YouTube's open oEmbed address, without keys or registration.
- If the player in OBS went silent (OBS was closed), the request ends by itself a minute after its end.

## Important: copyright

Music and video from YouTube on Twitch and YouTube may break copyright, and the platforms may mute the recording or
punish the channel. That is your responsibility. Muting sound separately for each platform is planned in RustTheater.
