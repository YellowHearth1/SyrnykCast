# Browser notifications about the stream

[Українською](notifications.uk.md)

When you start a stream, the browsers of viewers who follow the channel show a notification with the stream title and
the game. It arrives even if the site is closed: on a computer in the corner of the screen, on a phone in the
notification shade.

## What you do

Nothing. Notifications are on by default, and the site creates its keys itself on the first request. You can turn them
off in the creator's panel (in Ukrainian for now): **Сайт → Сповіщення про етер** (Site → Stream notifications), untick
the box.

### Checking that notifications arrive

1. Open your stream page in the browser and press **Follow**.
2. A bell, «Notify me», appears next to it. Press it and allow notifications when the browser asks.
3. Go back to **Сайт → Сповіщення про етер** and press **«Надіслати перевірку собі»** (Send a test to myself).
4. Within a few seconds a test notification showing what a stream notification looks like should appear.

The card shows how many browsers will get the next notification and how the last delivery went: how many were
delivered, how many failed and how many unsubscribed browsers the site forgot.

## What the viewer sees

- The bell appears only for those who signed in and pressed **Follow**.
- «Notify me» → the browser asks for permission → the bell rings. Another press turns notifications off.
- Whoever stops following stops getting notifications too: the site forgets all their browsers.
- The notification comes in the language the viewer chose on the site: Ukrainian or English.
- Pressing the notification opens the stream page.

## Notifications to apps through UnifiedPush

[UnifiedPush](https://unifiedpush.org) is an open way to deliver notifications to a phone without Google's services. A
person installs a distributor app (for example, [ntfy](https://ntfy.sh) or NextPush for Nextcloud), and apps get
notifications through it. The site sends the same encrypted notification there as to browsers.

- An app subscribes without signing in to the site: the channels a person follows in the app are kept on their phone.
- So that nobody can make the site send requests to other people's addresses, a new address first gets only a code.
  The app returns the code to the site, and only then does the address get stream notifications. The code is valid for
  a day.
- One network address can subscribe up to 10 addresses an hour; a site can have up to 20,000 app subscriptions.
- You can turn it off in **Сайт → Сповіщення про етер**, the tick that lets SyrnykCast apps get notifications through
  UnifiedPush too. The card shows how many apps are subscribed.
- The ntfy.sh distributor accepts messages only when its app on the phone is really subscribed to the address.
  Otherwise the site gets a refusal (code 507), and the app sees an explanation.

For app developers: `POST /api/v1/push/app` with `{"endpoint", "keys": {"p256dh", "auth"}, "lang"}` (as
`PushSubscription.toJSON()`), then `{"kind": "confirm", "code", "site"}` arrives at the address, and the app sends
`POST /api/v1/push/app/confirm` with `{"endpoint", "code"}`. Unsubscribing is `DELETE /api/v1/push/app` with
`{"endpoint"}`. The public VAPID key for registering with the distributor is `GET /api/v1/push` (`key`). A stream
notification: `{"title", "body", "tag": "live", "url", "icon", "site"}`.

## When a notification is not sent

- The stream started again within **half an hour** of the previous notification (for example, after a dropped
  connection). This way viewers do not get two notifications about the same stream.
- A notification that waited at the browser's service for **more than two hours** (the phone was off) is no longer
  shown.
- A browser that refused a notification **10 times in a row** is forgotten by the site.

## How it works, and privacy

- The browser gives the site an address at **its own** notification service: Chrome and other Chromium browsers —
  Google, Firefox — Mozilla, Safari — Apple, Edge — Microsoft. The site sends notifications only to these services and
  to no other addresses.
- The notification text is **encrypted for the viewer's browser** (the RFC 8291 standard). The browser's service passes
  it on but cannot read it. The site signs every notification with its key (RFC 8292), so the browser accepts only
  yours.
- Browsers' addresses and keys are kept in the site's database encrypted, like other secrets.
- The site sends nothing this way except the notification that the stream started and your test.

## If something is wrong

| What you see | What to do |
|---|---|
| There is no bell | The viewer did not sign in or does not follow the channel. Browsers give no notifications in a private window. |
| The browser blocks notifications for this site | The icon next to the site address → «Notifications» → «Allow», then the bell again. |
| Notifications could not be turned on | A private window, or the browser cannot reach its notification service. Try a normal window or another browser. |
| The card says the notification service did not accept the site's signature | The site's key changed (for example, the database was restored from a copy without `secret.key`). Viewers need to press the bell again. |
| The card says the notification service did not answer | The server cannot reach the internet. Check the network of the server's computer. |
| No bell on an iPhone or iPad | Safari gives notifications only to a site added to the home screen: «Share → Add to Home Screen», then open the site from there. |

The list of notification service addresses comes from the open list
[pushpad/known-push-services](https://github.com/pushpad/known-push-services).
