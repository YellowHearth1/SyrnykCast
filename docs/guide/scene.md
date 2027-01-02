# The scene for OBS: one source instead of several

[Українською](scene.uk.md)

The chat, the goals, the poll, the alerts and the wall of emoji can be one page. You add one address to OBS and choose in
the site's panel what it shows and where everything stands. OBS picks up the changes by itself.

## Adding it to OBS

1. Creator's panel → **Сцена для OBS** (Scene for OBS) → copy the **Адреса для OBS** (Address for OBS).
2. OBS → **Sources** → **+** → **Browser**: paste the address, width 1920, height 1080 (or the size of your canvas in
   OBS).
3. Tick **Control audio via OBS** to hear the sounds of the alerts and set their volume in the mixer.
4. Put the source above the game and the camera. There is no need to move or stretch it in OBS.
5. In the panel press **Показати зразок в OBS** (Show a sample in OBS): sample messages and one alert appear.

If separate pages are already in your scene (`/alerts`, `/chat-overlay`, `/goals-overlay`, `/votes-overlay`, `/emotes`),
remove them or switch the same parts off here. Otherwise every alert sounds twice.

## What to show

In the **Що показувати** (What to show) card each part has a switch. It works at once.

| Part | What it is | Where its look is set |
|---|---|---|
| Чат (Chat) | messages of the site, Twitch and YouTube | [Chat on screen](chat-overlay.md) |
| Цілі й збори (Goals and fundraisers) | channel goals, the fundraising goal, the monobank jar, the PrivatBank envelope | the **Канал** (Channel) section, [monobank](monobank.md), [PrivatBank](privatbank.md) |
| Голосування й ставки (Polls and bets) | the question, the answers and the time while a poll runs | [Polls](votes.md) |
| Сповіщення (Alerts) | followers, subscriptions, raids, donations | [Alerts](alerts.md) |
| Стіна емоджі (Wall of emoji) | emoji from the chat fly over the whole screen; off at first | the **Трансляція** (Broadcast) section |

A part that is off loads nothing and does no work in the background.

## Where everything stands

1. In the **Місця на сцені** (Places on the scene) card press **Відкрити конструктор** (Open the constructor). You see a
   scene of 1920×1080 with samples.
2. Drag a part with the mouse or a finger. The corner handle of the frame changes its size (30–300 %), the round handle
   above it turns it.
3. **Швидке місце** (Ready place) puts the chosen part into one of nine corners and edges, 32 px from the edge.
4. **Ширина** (Width) and **Висота** (Height, only the chat has it) change the column itself: the text wraps anew while the
   letters keep their size.
5. **Що позаду** (What is behind) shows a made-up game with a camera, a light video or a picture of your own scene. The
   picture stays in your browser and does not go to the server.
6. Press **Зберегти** (Save).

Alerts are shown on the scene where the **Сповіщення** (Alerts) section puts them, so you see whether they cover anything.
They are moved in [their own constructor](alerts.md#where-an-alert-stands).

Good to know:

- **Goals and polls** are as tall as what they show. Near the lower edge they grow up, near the upper one they grow down.
- **Nothing leaves the scene:** what is too large becomes smaller, what is too far comes back.
- **Another size of the source.** In a source of 2560×1440 or 1280×720 everything stands at the same place, only larger or
  smaller.
- **Changes during a stream.** A new place applies without a reload, and the messages stay on the screen. When you switch a
  part off, the page opens anew and the chat starts empty.

By hand: below the scene there are the fields **Зліва** (From the left), **Згори** (From the top), **Розмір** (Size),
**Кут** (Angle) and buttons that move by 1 px. The shortcuts are the same as in the
[badge editor](chat-overlay.md#the-badge-editor). The places are written in words in the **Місця на сцені** card, and the
**Вручну** (Manually) button shows the addresses of the separate pages for those who want to arrange everything in OBS
itself.

## Parameters of the address

| Parameter | What it does |
|---|---|
| `demo=1` | shows sample messages and alerts |
| `sound=0` | alerts without sound |
| `film=0` | without the card about a new film |

## If something is wrong

| What you see | What to do |
|---|---|
| Nothing in OBS | Look under the address for OBS: it says whether the page is open and what to check ([more](troubleshooting.md#alerts-the-chat-or-the-scene-do-not-show-in-obs)). Then press **Показати зразок в OBS** |
| No goals | None are set yet: the panel says so under the switches |
| Alerts sound twice | The `/alerts` page is still in the OBS scene too: remove one of the two |
| Everything is tiny or cut | The source is not 1920×1080: correct its width and height in the source's properties |
