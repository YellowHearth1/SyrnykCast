# «Кінозал» (Cinema): films and anime on request

[Українською](cinema.uk.md)

Viewers find a film or a feature-length anime and request it for the stream. You plan the viewing, press «Зараз
дивимось» (Now watching), and a card with the poster appears under the stream while the bot writes about it in the chat.

## Turning it on

1. Creator's panel → **Етер → Кінозал** (Stream → Cinema).
2. Tick **«Глядачі можуть замовляти фільми»** (Viewers can request films) and, if you like, **«І повнометражне аніме»**
   (And feature-length anime).
3. Set the **film price** in the channel's currency (300 by default) and how many films one person can have waiting
   (1 by default).
4. **«Зберегти»** (Save).

## Where the films come from

- **Films** come from [Wikidata](https://www.wikidata.org), **anime** from [Kitsu](https://kitsu.app). Both databases are
  open: no keys or registration needed.
- Titles are in Ukrainian if Wikidata has a Ukrainian translation, otherwise in English.
- The server downloads **posters** once and serves them from its own site: pages do not pull pictures from other sites.
  Kitsu has posters for almost every anime; in Wikidata only some films have free posters, the others are shown as a
  plain card with the first letter of the title.

## How a film is paid for

- **The third subscription tier** gives one film for every paid month.
- Without it, a film costs the **film price** in the channel's currency (from the viewer's wallet).
- If you **remove** a request, the viewer gets back what they paid with.

## What the streamer does

The **Кінозал** (Cinema) section shows the requests:

- **«Зараз дивимось»** (Now watching) — the film appears under the stream with its poster, and the bot writes «Now
  watching: …» in the chat. On the stream screen (the alerts page `/alerts` in OBS) a card with the poster, title and
  year appears for 9 seconds. Its place and size are chosen in the [constructor of alerts](alerts.md). If you do not
  want it, add `?film=0` to the alerts address in OBS.
- **«Переглянуто»** (Watched) — the film goes to «Recently watched».
- **«Запланувати»** (Schedule) — a date and time (an empty field means «at the next stream»). Viewers see the list of
  what is planned.
- **«Прибрати»** (Remove) — with the payment returned.

## Copyright

Show a film in full only on your own site: Twitch and YouTube punish films quickly.

## Film mode

RustTheater blurs the picture for Twitch and YouTube, while your site shows the film sharp. The blur turns on by itself:

- while a film from «Кінозал» has the «Зараз дивимось» (Now watching) mark;
- while **«Режим фільму»** (Film mode) is on in the Studio (`/studio`). The button is needed when the film was not
  requested through «Кінозал». Press it again when the film ends.

What to set up once in RustTheater, on the «Звук і картинка» (Sound and picture) tab:

1. Press «Створити сцену для Twitch і YouTube» (Create a scene for Twitch and YouTube) and set the obs-multi-rtmp
   targets for Twitch and YouTube to show this scene. How exactly is in the RustTheater guide.
2. Tick the box that turns the blur on by itself while a film is playing in «Кінозал» on SyrnykCast or film mode is on,
   and off afterwards.

What film mode does not do: it does not remove the film's sound. If you add the program that plays the film to
RustTheater's list of applications not heard in VODs and on YouTube, its sound does not reach YouTube or the Twitch
recording, but it can be heard in the live Twitch stream. Older RustTheater versions see only films from «Кінозал» and
do not notice the button in the Studio.
