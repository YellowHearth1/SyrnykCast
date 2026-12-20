# Name colour, gradient and plate in the chat

[Українською](names.uk.md)

A viewer who signed in to the site chooses the colour their name shows in the chat. Paying subscribers of the channel
can take a **gradient** instead of one colour — the name flows through 2 to 4 colours — and lay their own **texture**
(a picture) over it. Nothing needs setting up: a colour is available to everyone who signed in, and a gradient as soon
as the person has an active paid subscription to the channel. A **plate** can go under the name — a coloured
background, square or rounded: anyone signed in can have a one-colour plate, and subscribers a plate of several colours
and a rainbow one.

## Where the viewer chooses it

1. The button with your name and avatar on the right of the top bar → the **My account** window → the **How I look in
   chat** section.
2. **My own name colour**: a square of saturation and brightness, a hue strip and a field with the colour code
   (`#e8c24a`). It works with the mouse, touch and the keyboard arrows. Next to it you see the name as the chat will show
   it.
3. **Gradient name** (further down in the same window):
   - **How many colours** — from 2 to 4;
   - colour squares: press a square and choose its colour with the same colour picker;
   - **Texture** — a PNG, GIF, WebP or JPEG picture; **No texture** removes it;
   - **Save** — and the gradient appears in the chat from the next message; **Remove the gradient** brings back the
     usual colour.
4. **Name plate** (in the same place, further down):
   - the **Light colours**, **Dark colours** and **Multicolour** tabs — ready sets of a name and a plate that match
     exactly; those marked **For subscribers** have several colours. A ready set changes the name colour too; the
     rainbow in **Multicolour** gives a rainbow name on a rainbow plate with an outline;
   - the **My own** tab: 1 to 4 plate colours with the same colour picker (2 or more for subscribers);
   - **Shape**: **Square** or **Rounded**;
   - the preview shows the name at once on a light and a dark background, and under it whether it reads well;
   - **Save**; **Remove the plate** brings back the usual name.

## A name belongs to one person only

- At the first sign-in, a taken name, or one that looks very similar (a Latin «O» instead of a Cyrillic one and so
  on), gets a number without a hyphen: «Olena», then «Olena2», «Olena8», «Olena9», «Olena28». The site adds only the
  digits 2, 8 and 9: the rest look like letters (0 like «o», 3 like the Cyrillic «з»), and such a nickname would look
  like another name. If a person connects Twitch, YouTube or another sign-in with the same nickname to their account,
  the name on the site does not change and gets no number: it is the same person.
- To change the name: the **My account** window → the new name field → **Save**. The site does not allow someone
  else's name or one very similar to it, but offers three free variants with a digit at once: press one and it goes
  into the field. A hyphen, an underscore or a look-alike letter do not make a name different; a digit 2, 8 or 9 does
  (В-702).
- Everyone in the chat learns about the change at once: a line saying that the old name changes to the new one shows
  both on the site and in the chat widget for OBS. It does not go to Twitch and YouTube: they do not know the site's
  names.
- A person's profile shows up to 10 earlier names with the date until which each was used.
- A name can be changed no more than three times a day, so the chat is not cluttered with such lines.

## How the site keeps the name on a plate readable

The site compares each name colour with each plate colour by the WCAG contrast formula (the same as for the themes):

| Contrast | What the site does |
|---|---|
| The name merges with the plate everywhere (below 1.5 — white on white) | Does not let you save: «Save» is disabled, and the preview shows how the name disappears. The server refuses too. |
| Weak (from 1.5 to 4.5) | Saves, and the letters get a thin outline: black or white, whichever shows better on the name colours. |
| Good (from 4.5) | No outline is needed. |

If the person chose no name colour, the name on the plate is black or white, whichever reads better. The site does not
let you save a name colour that would disappear on an already saved plate. If that happened another way (for example,
the subscription ended and the name gradient disappeared), the chat draws the name black or white itself. The viewer's
theme does not change the name colours on a plate: readability is counted against the plate, not the chat. A thin frame
around the plate keeps it from merging with a chat of the same colour. A viewer who turned off coloured names in the
chat's look settings does not see plates.

## Safeguards

- **Only for subscribers.** The server saves a gradient and accepts a texture only from someone with an active paid
  subscription. Others get the explanation that the gradient and texture are for the channel's subscribers. When the
  subscription ends, the chat shows the usual name itself, and the saved gradient comes back with a new subscription.
- **Readability.** If a colour reads badly on a particular viewer's theme (a dark colour on a dark theme), the site
  shifts it a little towards the text colour. The same with each gradient colour. A texture only shades the colours, so
  even a black picture does not hide the letters.
- **Nudity filter.** A texture passes the same filter as emoji ([stickers in the chat](stickers.md#nudity-filter)). If the filter is off or the model is not installed, the texture is not checked, but it shows only
  through letter shapes the size of a chat line.
- **Identical names.** A colour or gradient does not make a name different: two people still cannot have the same name
  in the chat.
- **Removing.** An empty choice (**Remove the gradient**) erases the gradient and the texture from the profile.

## What other platforms see

The gradient and the plate show in the chat on the site. The chat widget for OBS shows the plate (with the name gradient
on it) when its settings give names people's own colours and plates under names are on; otherwise the name is one colour,
as set in the widget. On Twitch and YouTube the message goes as plain text. The site shows the names of people from
Twitch in their Twitch colour.

## Checked

Plates (22.11.2026): Rust tests (white on white refused, weak contrast gets an outline of the right colour, each of the
23 ready sets reads without an outline except the rainbow), a test of the browser twin of the rule with the same
examples, an end-to-end server test (a one-colour plate without a subscription, refusal of white on white both for the
plate and for a new name colour, an outline in the message, a gradient only with a subscription, the rainbow set, the
profile, «Remove»), screenshots in Chromium: each set on a light and a dark background, the editor, the refusal, the OBS
widget. Not checked: Firefox and a live site.

Gradient: an automated server test checks that a person without a subscription cannot save a gradient and a subscriber
can; the profile returns the saved style; the chat shows the gradient and, after «Remove», the usual name. The look of
the editor and of a chat line with and without a texture was checked with screenshots in Chromium. Not checked: Firefox
and a real uploaded texture on a live site.
