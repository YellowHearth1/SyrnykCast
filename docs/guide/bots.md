# Twitch and YouTube bots

[Українською](bots.uk.md)

SyrnykCast is made for streaming to three platforms at once: Twitch, YouTube and your site. Any of them can stay
unconnected: the site works without them.

## What the bot does

| Feature | Twitch | YouTube | Site |
|---|---|---|---|
| Reads the chat and shows it in the shared one | yes | yes, during a stream | yes |
| Forwards messages from other platforms | yes | yes, sparingly because of the quota | yes |
| A real reply in a thread | yes | YouTube has none, the bot writes `→ @name` | yes |
| Subscriptions, raids, gifts, support | reads and shows | Super Chat, stickers, members, anniversaries | shows everything |
| Announcements | a real Twitch announcement | an ordinary message with a mark | a highlighted line |
| Channel recommendation | yes | as text | as text |
| Timeout and ban | yes | yes, during a stream | yes |
| Warning | yes | YouTube has none | none |
| Moderators | yes, through your account | yes, if the bot is the channel owner | site roles |
| VIP | yes, through your account | YouTube has none | a site role |
| Chat modes | yes | not in the YouTube API | slow mode |
| Stream title and category | yes | title only | yes |

The person card shows the same for each particular viewer. Press a name in the studio chat. If an action is unavailable,
it says why next to it.

### Search the chat

The **«Пошук у чаті»** (Search the chat) card in the studio looks through all the chat the site still keeps, from all three
platforms: by a word, by a name or by both together (`olena crypto`). Capital and small letters are the same. The newest
comes first; press a name to open the person's card, or delete a message right in the list. When the chat is long, the
site says how far back it has looked, and «Шукати давніше» (Look further back) goes on. At the bottom of a person's card
there is **«Повідомлення цієї людини»** (Messages of this person): everything that account wrote.

The owner can search, and so can those whose role allows deleting messages. Deleted messages are not shown, and those
hidden by the filter are marked. The owner decides in the settings how many days the chat is kept.

## What the shared chat looks like

- On the site you see the platform, the name, the badges and a line saying whom they are replying to.
- Whoever writes `@name` at the start is replying to that person: the site shows it as a reply, even on YouTube, which
  has no replies.
- When someone replies to you, the line is highlighted and says «Reply to you».
- On Twitch a reply from the site comes into the thread under the person's message, so Twitch notifies them:
  `[SC] Olena: thanks`.
- On YouTube the same text looks like this: `[SC] Olena → @taras: thanks`.

The `[SC]`, `[TW]` or `[YT]` mark at the start is needed: it keeps the bot from reading its own message and keeps
viewers from passing their text off as a command. Links are replaced with `[посилання]` ([link]), banned words are
masked.

A message from the site longer than the platform's limit (200 characters on YouTube, 500 on Twitch) the bot cuts at a
word boundary and adds your site's address: `… більше на stream.example.ua` (… more at stream.example.ua). That way
viewers know where to read all of it. While the site opens only on your computer or in your home network, a plain `…`
stands at the end.

## Thanks for a follow

When someone follows the channel on Twitch or on this site, the bot thanks them in the Twitch and YouTube chats where chat
forwarding is on: `[TW] Дякую за фолов, Olena!` (Thanks for the follow, Olena!). On the site the follow shows in the chat
as a separate line.

If the site was off, after starting it reads the Twitch follower list and shows those who followed after the last
follow the site saw (up to 100 people), with the thanks and in the statistics. The channel's earliest followers, from
before the site, do not appear this way.

Settings: **Налаштування → Сайт → Подяка за фолов** (Settings → Site → Thanks for a follow).

- **«Дякувати за фолов на Twitch і YouTube»** (Thank for follows on Twitch and YouTube) turns the thanks on and off. This
  switch does not depend on «Розповідати іншим платформам про підписки, рейди й підтримку» (Tell other platforms about
  subscriptions, raids and support).
- **Thanks with the nickname**: the bot replaces `{нік}` (or `{name}`) with the follower's nickname.
- **Thanks without the nickname**: the bot writes it when the nickname did not pass the check.
- **Thanks to several followers at once**: `{ніки}` (or `{names}`) are their nicknames separated by commas.
- **End of the list in place of hidden nicknames**: `{кількість}` (or `{count}`) is how many nicknames did not make it
  into the list.
- **«Скинути до типових»** (Reset to defaults) brings back the default texts.

### Why the nickname is sometimes left out

Before thanking, the bot checks the nickname for slurs: a built-in list (racist, anti-Ukrainian and homophobic slurs,
slurs about disability, calls to suicide, Nazi words and numbers like 1488) and your word filter rules. The check finds a
slur even when it is merged with other words into one nickname. The built-in list cannot be turned off: for such a
nickname in the chat the platform may ban the bot's account. If a nickname did not pass the check, the bot writes the
thanks without it, and the site shows this person in the chat as «viewer».

The streamer and moderators see why a nickname was hidden in the **stream Studio**, in the «Приховані ніки» (Hidden
nicknames) card: the platform, the time and the reason. The nickname itself is not there.

### Several followers at once

After a follow the bot waits 5 seconds. If someone else followed in that time, the bot thanks everyone in one message:
`[TW] Дякую за фолов: Olena, Taras, Oksana!`. While follows keep coming one after another, the bot keeps waiting, but at
most 20 seconds, so the thanks are not late. Nicknames that did not pass the check are not in the list: in their place
the end says «і ще 2» (and 2 more).

A list longer than the platform's limit (500 characters on Twitch, 200 on YouTube) the bot splits into several messages
between nicknames, so no nickname is cut or lost. A wave of more than 60 nicknames is almost certainly bots: the bot
names the first 60 and counts the rest in «і ще N» (and N more), so as not to flood the chat or use up the daily YouTube
quota. The bot sends messages no more often than the platform allows and does not repeat an identical message within 30
seconds (Twitch would not accept it anyway).

YouTube does not report new subscribers in the stream chat, so the bot thanks only for follows from Twitch and this site.

## Chat delay, to avoid spoilers

The site's viewers see the stream almost at once, while on Twitch it arrives 2–4 s later, and on YouTube 2–15 s later
depending on the latency mode. Without a delay, a «he's about to fall!» message from the site would appear in the Twitch
chat before Twitch viewers see it.

So the chat from other platforms waits before being sent: 3 s for Twitch and 5 s for YouTube by default. It changes in
the owner panel: **Сайт і безпека → Сайт** (Site and security → Site), the «Чат» (Chat) card, the «Затримка чату для
Twitch» (Chat delay for Twitch) and «Затримка чату для YouTube» (Chat delay for YouTube) fields (0–30 s, 0 means no
delay). The bot's replies to commands (`!гра`) on the same platform don't wait. After saving, the bot reconnects to the
platforms, which takes a few seconds.

To pick the number, see how many seconds the stream on Twitch or YouTube lags behind the site (for example, with the
`/latency` page), and set a little more.

## The simplest way: with a script

The script leads you through each step, opens the needed pages itself and checks what came out: that the bot is a
separate account and not your main one, that the channel is connected, that the chat works. Nothing has to be copied into
the panel.

1. First save the service's sign-in keys (once): [login scripts](login-scripts.md).

   ```bash
   cd ~/SyrnykCast && scripts/login/twitch.sh
   ```

2. Then connect the bot:

   ```bash
   cd ~/SyrnykCast && scripts/bot/twitch.sh
   ```

   For YouTube it is the same: `scripts/login/youtube.sh`, then `scripts/bot/youtube.sh`.

The script works on the computer where the server runs (in Docker or as a program), and takes an owner session (up to an
hour) only through this computer's local address. Sign-in to Twitch or Google happens on their own pages in the browser:
the script sees neither the password nor the token. If something is missing (keys, the server, the local address), the
script says what to do.

### Twitch without your own keys: with a code

If your version of SyrnykCast has a shared Twitch app, the bot and the channel can be connected without the site's app:

```bash
cd ~/SyrnykCast && scripts/bot/twitch.sh --code
```

The script (or the **«Кодом»** (With a code) button in «Бот і платформи») asks Twitch for a code. You sign in on the
Twitch page with the right account, open `twitch.tv/activate`, check the code and press «Activate», then «Authorize».
Twitch gives the tokens straight to your server. Without keys the script picks this way itself.

What to know:

- The bot and the channel connect **the same way**: both with a code or both through the site's app. Otherwise Twitch
  does not accept the requests, and «Стан зв'язку» (Connection state) shows it.
- **Viewers'** sign-in through Twitch still needs the site's own app (`scripts/login/twitch.sh`): Twitch returns people
  only to the address written in the app.
- The shared app is used by all sites that chose this way. If Twitch blocks it, the bots of those sites have to move to
  their own app. Your own app is the main and most reliable way.
- If the server is off for more than 30 days, Twitch forgets the sign-in and the bot has to be connected again.

Below is the same by hand, through the owner panel.

## Twitch

You need **two** accounts:

1. **A separate bot account.** Register it on Twitch and name it the way you want to see it in the chat.
2. **Your main channel.**

Steps:

1. Make a [Twitch app](platforms/twitch.md) and save the keys on the **«Вхід»** (Sign-in) tab.
2. Sign in to Twitch in the browser with the **bot account**. On the **«Бот і платформи»** (Bot and platforms) tab press
   **«Підключити»** (Connect) next to «Twitch: акаунт бота» (Twitch: bot account) and confirm the permissions.
3. Sign out on Twitch and sign in with **your own account**, press «Підключити» (Connect) next to «Twitch: ваш канал»
   (Twitch: your channel).
4. In your channel's chat write:

   ```text
   /mod bot_name
   ```

5. Check on the «Бот і платформи» (Bot and platforms) tab: «Стан зв'язку» (Connection state) should say «чат
   підключено» (chat connected).

Connected the bot before? Press **«Замінити»** (Replace) next to both accounts: new features need new permissions. The
person card tells you if one is missing.

## YouTube

You need **one** account. If it is your main channel, the bot can appoint moderators and change the stream title, but it
writes in your name. A separate bot channel looks more natural; then give it moderator rights in your chat.

1. Make a [Google app](platforms/youtube.md) and save the keys on the **«Вхід»** (Sign-in) tab.
2. On the **«Бот і платформи»** (Bot and platforms) tab press **«Підключити»** (Connect) next to «YouTube: акаунт бота»
   (YouTube: bot account) and choose the right channel.
3. Start a stream on YouTube. The bot finds the broadcast itself: it checks once every two minutes.

The YouTube quota is 10,000 units a day. One bot message costs 20 units, so forwarding is spread over the day, and part
of the quota is kept for bans. If the chat is very active, some lines do not reach YouTube: this protects the account.

## Chat commands

Someone writes, for example, `!гра` in the chat, and the bot answers in the same chat: on the site, on Twitch or on
YouTube. The command itself and the answer are not forwarded to the other chats.

The command list is in the owner panel, the **Спільнота → Команди бота** (Community → Bot commands) section. At first it
has `!гра` (game), `!етер` (stream), `!сайт` (site), `!команди` (commands), `!цитата` (quote) and, for you and
moderators, `!додати_цитату` (add quote). For each command you can set:

- other names, for example `!game` for `!гра`;
- an answer with variables: `{user}` (who wrote), `{game}`, `{title}`, `{uptime}` (how long the stream has run), `{site}`,
  `{count}` (how many times the command was called; after saving the command a «Лічильник {count}» (Counter) appears
  under it, where the number can be changed, for example reset for a new playthrough), `{args}` (the text after the
  command), `{commands}` (the list of commands for viewers), `{quote}` (a quote) and `{addquote}` (saves the text after
  the command as a quote and puts in its number). Under the field you see exactly what the bot will answer;
- who can call it: everyone, or only the streamer and moderators;
- a pause between answers in one chat, and the platforms where the command works.

The answer passes the platform's word filter, and links and mentions are removed from the viewer's text. Across all chats
together the bot answers at most 20 times a minute, so that the platforms don't limit its account. If there is no stream,
a command with `{uptime}` answers «Етер зараз не йде.» (The stream is not on now.).

`!кліп` (or `!clip`, optionally with a length of 5–60 s, such as `!кліп 45`) is built in and is not in the list. On the
site the site itself makes a clip of the last seconds and shows the link only to the person who asked
([stream recordings](recordings.md)). On Twitch, during a stream, the bot asks Twitch to make a clip and answers with its
link; one clip per 30 seconds for the whole channel. The bot needs the permission for clips for that: if the bot was
connected earlier, press **«Замінити»** (Replace) next to «Twitch: акаунт бота» (Twitch: bot account). YouTube has no
such command.

`!код` ties a Twitch or YouTube chat account to a profile on the site. The viewer opens **«Мій акаунт»** (My account),
presses **«Прив'язати чат»** (Link a chat) and writes `!код SC-…` with the code shown in the platform's chat during a
stream. The code works for 10 minutes and only once. From then on their messages from that account carry the site
profile: badges and name colour, and the site's bans and timeouts apply there too. The code is not passed to the other
chats. Unlinking is in the same place, «My account».

### Commands with a press on the site

The site's viewers don't need to remember commands: the chat has a points button (a star with a number next to «Send»).
It opens a menu with two tabs: **rewards for points** and **bot commands**. The second shows all enabled commands that
work on the site, with a short hint of what the bot will answer. A press sends the command to the chat in the viewer's
name, as if they had written it themselves; the bot answers as always. If a command expects text after it (its answer
has `{args}`), a press only puts it into the message field, and the viewer adds the rest. «For moderators» commands are
seen only by moderators and you.

The button appears as soon as there is at least one reward or command. Nothing needs turning on.

## Quotes

The channel's quotes are in the **Спільнота → Цитати** (Community → Quotes) section. You save them there, or you and
moderators save them with the `!додати_цитату text` command in any chat. The bot answers
«Цитату #4 збережено.» (Quote #4 saved.) The game that was on at the time is remembered with the quote.

Viewers write `!цитата` to see a random one, or `!цитата 12` to see the twelfth: «#12: «I didn't fall, it's tactics»
(Hitman)». A number stays with its quote forever: if a quote is removed, its number goes to no one else. The bot does not
save a quote that the site's word filter does not let through.

## Auto-replies

The bot can answer ordinary messages without «!». In the **Спільнота → Авто-відповіді** (Community → Auto-replies)
section set phrases, for example «when stream, schedule», and an answer, for example «{user}, streams every evening at
19:00.». A phrase is matched by whole words, ignoring case: «stream» does not fire on «streamer». The answer appears under
the message in the same chat. There is a pause for each chat, and together with commands the bot answers at most 20
times a minute.

## Timers

While a stream is on, the bot can write reminders to the chat by itself, for example «The channel's site: {site}». The
list is in the owner panel, the **Спільнота → Таймери бота** (Community → Bot timers) section. For each timer set:

- the text with the variables `{game}`, `{title}`, `{uptime}`, `{site}` and `{commands}`. There is no viewer name here,
  because a timer answers no one. The text cannot start with «!», so that the bot does not call its own command;
- every how many minutes to write: from 5 to 240;
- how many viewer messages must appear since last time. A quiet chat does not get filled by the bot;
- where to write: the site, Twitch, YouTube.

The countdown starts with the stream, and when the stream ends, the timers stop. At most one timer goes out per minute,
the one that waited longest. The text passes each chat's word filter; a text that the site's filter does not let through
is not saved. The **«Надіслати зараз»** (Send now) button writes a saved timer at once, even without a stream, to check how
it looks. On Twitch and YouTube a timer writes only when a bot account is connected there.

## Friends of the channel

Streamers you know and authors of open projects can get a noticeable card with links when they first write in the chat
during a stream.

1. In the chat press the person's message and choose **«До друзів»** (Add to friends). Those who manage the bot see the
   button.
2. Open the settings, the **«Друзі каналу»** (Friends of the channel) section in the «Спільнота» (Community) group.
3. Choose who they are (a streamer or an open project author), write a few words and up to three links, each on a new
   line and with `https://`.
4. Press **«Зберегти друзів»** (Save friends).

The card appears under the person's first message of the stream, only on this site, once per stream. It is tied to the
account itself, so a person with the same name does not get it. Untick «Показувати картку» (Show the card) to turn it off
for a while.

If a friend writes from Twitch, the bot gives them a shoutout on Twitch during the stream. Twitch allows one shoutout
every two minutes and one per channel an hour, so several friends in a row wait in a queue. When the stream ends, the
queue is cleared. Untick «Shoutout на Twitch» (Shoutout on Twitch) to keep the card but not the shoutout.

## Stream title on all platforms

In the studio, under the game field, tick Twitch and YouTube. The **«Оновити»** (Update) button changes the title
everywhere, and on Twitch the category too, if it exists there. The result for each platform shows right under the form.

**«Нещодавні етери»** (Recent streams) under the title puts back the title and the game of one of the last eight
streams. It only fills in the fields: change what you need and press «Оновити».

## What this guide does not guarantee yet

Work with Twitch and YouTube was checked against imitations of their APIs and the official documentation. Real accounts
have not been connected yet.
