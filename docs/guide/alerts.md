# Alerts on the stream

[Українською](alerts.uk.md)

New followers, subscriptions, gifts, raids, donations and channel point rewards appear on the stream as a card with a
sound, one at a time. They are drawn by a page of your site that OBS shows.

## Add them to OBS

1. Creator's panel → **Сповіщення** (Alerts) → copy the **Адреса для OBS** (Address for OBS).
2. OBS → **Sources** → **+** → **Browser**: paste the address, width 1920, height 1080 (or the size of your scene).
3. Tick **Control audio via OBS** to hear the sounds and set their volume in the mixer.
4. In the panel, open the kind you need and press **Перевірити в OBS** (Test in OBS).

OBS picks up changes by itself as soon as you press **Зберегти сповіщення** (Save alerts).

Would you rather not add several sources? [The scene for OBS](scene.md) shows the alerts, the chat, the goals and the
poll at one address.

## Where an alert stands

The **Місце на екрані** (Place on the screen) card has two ways.

**A simple place:** at the top, in the middle or at the bottom, with one size for every kind. Often this is enough.

**The constructor:** an exact place on a scene of 1920×1080.

1. Press **Відкрити конструктор** (Open the constructor). The scene holds the alerts and the film card
   **«Зараз дивимось»** (Watching now) of the [cinema](cinema.md).
2. Drag a card with the mouse or a finger. A corner handle of the frame changes the size (30–300 %), the round handle
   above it turns the card. **Швидке місце** (Quick place) puts the alert in one of nine corners and sides, 32 px from
   the edge.
3. To let one kind stand apart, pick it in **Вид сповіщення** (Kind of alert) and tick **Своє місце для цього виду** (Its
   own place). The other kinds stay at the shared place.
4. **Що позаду** (What is behind) shows a made-up game with a camera and a chat, a light video, or a picture of your own
   scene. The picture stays in your browser and is not sent to the server.
5. Tick **Довге ім'я й повідомлення** (A long name and message) and see whether the alert covers something important.
6. Press **Зберегти** (Save).

Good to know:

- **A long text** grows from the edge of the screen the card is nearer to. An alert in the lower right corner grows left
  and up, and the corner stays put. The line under the scene says which way the card grows.
- **The edge of the screen** is never crossed: a card that is too big becomes smaller, one that is too far comes back.
- **Another size of the source.** Places are counted for 1920×1080. In a source of 2560×1440 or 1280×720 everything
  stands at the same place, only larger or smaller.
- **A stripe across the whole width** always goes from edge to edge: the constructor sets its height on the screen and
  the size of its letters.
- **Скинути все** (Reset everything) in the constructor and **Повернути прості місця** (Return the simple places) in the
  card bring the simple way back.

By hand: under the scene there are fields for the distance from the left and the top, the size and the angle, and
buttons that move the card by 1 px. The shortcuts are the same as in the [badge editor](chat-overlay.md#the-badge-editor).
The place of every kind is written in words in the **Місце на екрані** card.

## Several sources in OBS

Parameters added to the address work for one source and win over the settings of the panel.

| Parameter | What it does |
|---|---|
| `kinds=follow,raid` | shows only these kinds: `follow`, `subscription`, `resub`, `gift`, `raid`, `support`, `membership`, `milestone`, `redemption`, `clip` |
| `position=top` | the simple place `top`, `center` or `bottom`, even if the constructor says otherwise |
| `scale=1.5` | the size, from 0.5 to 3 |
| `duration=6` | seconds on the screen, from 2 to 60 |
| `sound=0` | no sound |
| `film=0` | no «Watching now» card |
| `demo=1` | shows every kind with samples |

Example: `https://stream.example.ua/alerts?kinds=raid&position=center&sound=0`.

## If something is wrong

| What you see | What to do |
|---|---|
| No alert appears | Look under the address for OBS: it says whether the page is open and what to check ([more](troubleshooting.md#alerts-the-chat-or-the-scene-do-not-show-in-obs)). Then press **Перевірити в OBS** |
| It stands elsewhere than in the constructor | Remove `position` and `scale` from the address of the source; the source has to be as large as the scene |
| It is cut at the edge | The source is smaller than the scene: set 1920 and 1080 |
| The internet was gone during the stream | Nothing: the page comes back by itself within a minute and a half and shows the alerts of the last 10 minutes. Channel point rewards of that time stay in the panel's queue |
| No Donatello donations | Donatello's own widget shows them by default; our alerts are turned on in the **Загальне** (General) card ([more](donatello.md)) |
