# Chat on the stream screen

[Українською](chat-overlay.uk.md)

Messages from your site, Twitch and YouTube in one column on top of the stream. Each name has the platform's logo and the
person's badges from it, so viewers see at once who writes from where.

## Adding it to OBS

1. Open the creator's panel (in Ukrainian for now), section **Етер → Чат на екрані** (Stream → Chat on screen), and press
   «Копіювати» (Copy) next to the address.
2. In OBS: **Sources → + → Browser**. Paste the address. Width 440, height 1080, or whatever suits your scene.
3. Press **«Показати зразок в OBS»** (Show a sample in OBS): example messages from all three platforms appear in the
   source.

One source can show just one platform. For that, add `?platforms=twitch`, `?platforms=youtube` or
`?platforms=syrnykcast` to the address.

The chat can also come together with the alerts, the goals and the poll at one address: [the scene for OBS](scene.md).

## What you can set up

- **What to show:** which platforms, how many messages on screen, after how many seconds a message disappears. You turn
  on separately the badges, the avatars of site people, the plates under names ([name colour and
  gradient](names.md); visible when names have people's own colours), the time, the «replying to» line,
  subscriptions and raids, and rewards for points. You can hide the bot, commands starting with «!» and anyone by name,
  for example the channel's other bots.
- **Placement:** new messages at the bottom or at the top, by the left or the right edge, the name on one line with the
  text or above it, how a new message appears.
- **Platforms:** a logo, a logo on a circle or a stripe in the platform's colour. Each platform has its own font,
  colour, colour of names, text and backing.
- **Badges:** owner, moderator, VIP, subscriber, channel member, verified account, bot and your site's achievements.
  Colours: the usual ones of each platform, the platform's colour from the settings, or the text colour.
- **Names:** each person's own colour, the platform's colour or one colour for everyone. A separate colour for the bot,
  weight, capital letters.
- **Text:** a font of the computer with OBS or your own font file, size, weight, line height, letter spacing, colour,
  outline and shadow for readability over any game.
- **Under each message and behind the whole chat:** a colour, a gradient, your own picture or GIF, transparency,
  rounding, a border, padding, a shadow.
- **Ready themes:** eight options in one click. A theme changes only the look, and the «Скасувати» (Cancel) button puts
  everything back.

The preview is to the right of the settings. The same code that OBS uses draws it. You can change the preview's
background to see the text over a game, dark, light or a checkerboard. After «Зберегти чат на екрані» (Save the chat on
screen), OBS updates by itself.

## The badge editor

The platform logo and each role badge (owner, moderator, VIP, subscriber, channel member, follower, verified account,
bot) can be moved to the pixel, resized and rotated. While nothing is changed, the badges stand level with the capital
letters of the name.

1. Open **creator's panel → Чат на екрані**, card **«Конструктор значків»** (Badge editor) → **«Відкрити
   конструктор»** (Open the editor). It fills the whole window: a scene with sample messages on the left, hints on the
   right (on a phone, under the scene).
2. Press a badge on the scene or choose it in the **«Елемент»** (Element) list. A frame appears around it.
3. Drag the badge with the mouse or a finger. Near the edges and the centre of the scene, other badges and its level
   place, pink guides appear, and the badge snaps to them.
4. Size is the corner handle of the frame (50–200 %), rotation the round handle above the frame (with Shift in 15°
   steps). An offset of up to one capital-letter height in each direction is possible, so the badge stays by its name.
5. The buttons and fields under the scene do the same: arrows by 1 px, ±5 %, ±15°, exact numbers in the fields
   **«Вправо»** (Right), **«Вниз»** (Down), **«Розмір»** (Size), **«Кут»** (Angle). **«Скинути цей елемент»** (Reset this
   element) puts one badge back in its level place.
6. Press **«Зберегти»** (Save) and the chat in OBS updates by itself. **«Скинути»** (Reset) puts all badges back in their
   level places (until saved, this can be undone with ↶).

The offset is kept in fractions of the capital-letter height, so after the text size changes the badges stay in the
same places relative to the name. The chat on the site itself has places of its own: **«Вигляд» → «Значки в чаті сайту»**
([more](admin.md#вигляд-look)).

| Shortcut | What it does |
|---|---|
| ← ↑ → ↓ | move by 1 px |
| Shift + arrow | move by 10 px (a series of moves is one step of history) |
| Ctrl+Z, Ctrl+Shift+Z (Ctrl+Y) | undo, redo |
| Ctrl+= and Ctrl+- | zoom in and out |
| Ctrl+0, Ctrl+1 | fit the scene, zoom 100 % |
| Space (hold) | hand: drag the scene |
| Ctrl+; | show or hide the guides |
| Ctrl+Shift+; | turn snapping on or off |
| Ctrl+' | pixel grid (visible from 500 % zoom) |
| Ctrl+T | frame of the first badge |
| Delete | reset the selected badge |
| Enter, Esc | done; cancel dragging |

On macOS use ⌘ in place of Ctrl.

## The bot under one name

The channel's bot is called everywhere the way you named it in the **«Сайт»** (Site) section: in the site's chat, in the
studio and on the stream screen. What its accounts are called on Twitch or YouTube does not matter. A robot badge
stands next to the bot's name.

If your own account serves as the bot, its messages stay yours and are signed with your name.

## Good to know

- Messages hidden by the filter do not reach the screen. A message deleted by a moderator disappears from the screen
  too.
- When the connection between OBS and the site breaks, the page comes back by itself, also when it broke without a word
  (the router reconnected, the computer slept), and shows the messages it missed in the last 10 minutes. The source
  needs no reload.
- Twitch and YouTube badges are drawn with the site's own icons. On plates («Кольори значків» → «Свої кольори ролей»,
  Badge colours → Own role colours) each role has its own colour, the same for all platforms: owner amber, moderator
  turquoise, VIP orange, subscriber blue, verified and bot grey. The platform logo before the name shows where the
  message comes from. The real badge pictures and avatars of those platforms live on their servers, and the site's
  protection does not let the page load them.
- The settings are open: OBS reads them without signing in. Do not write anything secret into them.
- The panel highlights a font without the letters Ґ, Є, І, Ї with a warning.
