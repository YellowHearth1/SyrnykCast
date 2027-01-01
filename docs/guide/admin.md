# Settings sections

[Українською](admin.uk.md)

The settings open at the `/admin` address. Each tab is described below in the order they come. The settings themselves
are in Ukrainian for now, so each label is given in Ukrainian with an English gloss.

## «Що зробити спершу» (What to do first)

A list of steps with ticks that the server sets itself. In detail: [the first run](first-run.md).

## «Безпека» (Security)

- **Two-factor sign-in:** a password plus a code from the phone. Recovery codes are shown once.
- **The owner password:** changes only on the server computer. After a change all other browsers are signed out.
- **Owner sign-in over the internet:** closed by default. It can be allowed only from the server computer and only with
  two-factor sign-in.
- **«Дозволені адреси для входу власника» (Allowed addresses for the owner's sign-in):** optional. List the addresses or
  networks you sign in from, one per line, such as `203.0.113.7` or `203.0.113.0/24`, and the panel will not open over
  the internet from any other address, even with the right password and code. An empty list allows any address. The
  list changes only on the server computer and does not apply there, so a changed address at your provider is fixed on
  that computer.
- **«Сеанси й входи власника» (Owner sessions and sign-ins):** every browser where you are signed in as the owner, with
  a «Завершити» (End) button next to each one except the current, and the last 20 password sign-ins with the time and
  whether they came from the server computer or over the internet. Ending works from any address, so a stolen session can
  be closed at once; then change the password on the server computer. IP addresses are not stored.
  A page left open in the closed browser loses the chat and the staff's news at once too.
- **«Перегляд паролів і ключів» (Password and key review):** when the owner password, the OBS stream key and the
  relaying keys for Twitch and YouTube last changed. The password is due after a year, the stream key after half a
  year, the relaying keys after a year; then a reminder appears at the top of the panel with where to change each one.
  The dates come from the change log; the secrets themselves are never shown.
- **«Щоденна робота без прав власника» (Day-to-day work without the owner's powers):** for streams and the chat you do
  not need to sign in as the owner. Sign in with another account, for example through Twitch or Google, and give it the
  «Редактор» (Editor) or «Модератор» (Moderator) role in «Люди й ролі» (People and roles). A stolen account of that kind
  cannot change the password, the site settings, the keys or the rights of the roles.
- **GitHub token reminder:** the program checks the token once and remembers only the account and the expiry date. The
  token itself is not kept.

## «Канал» (Channel)

- **Name and short description.** They show on the site and in the browser tab.
- **Channel goals:** one for followers and one for subscribers, each optional. Viewers see the name, a progress bar and
  how much is left in the channel description. Those who follow now and those with a paid subscription now are counted; a
  trial subscription does not count. Goal names pass the site's word filter. A goal in money is the
  [fundraising goal](paid-stickers.md#fundraising-goal) in the «Емоджі» (Emoji) section. To show the goals on the stream
  screen, add `/goals-overlay` to OBS as a browser source (`/goals-overlay?kind=followers` or `?kind=subscribers` for one
  goal, `?kind=fund` for the fundraising goal alone, which otherwise follows them, `?kind=jar` for the
  [monobank jar](monobank.md) alone): the background is transparent, the bar
  fills the source's width and moves as soon as a count changes. The «Показувати цілі й ціль збору тонкою смужкою вгорі
  чату» (Show the goals and the fundraising goal as a thin strip above the chat) box shows them above the site's chat
  messages too (В-539).
- **Avatar:** cropped to a 256×256 square.
- **Banner:** 1600×400, shown when there is no stream and above the channel description.
- **Panels under the stream:** a heading, text and a link. The buttons over the text make the selected words bold or a link, and the line with the cursor larger or smaller; «Емоджі» (Emoji) puts in the channel's emoji, as in the chat. «Вище» and «Нижче» (Up, Down) change the panels' order, and «На всю ширину» (Full width) stretches a panel across the whole row. A panel can have a picture with a description for screen readers; pressing the picture opens the panel's link.
- **«Порядок карток під етером» (Order of the cards under the stream):** where the site's own cards (the cinema, support, goals, subscribers, your site, the site's QR code) stand around your panels, top to bottom. A card shows only when it is on in its own section; «Підтримайте оборону України» keeps its own first-or-last choice under «Сайт».
  The **«Відкрити конструктор»** (Open the constructor) button shows all the cards and your panels on a grid of twelve
  columns. Drag a card with the mouse or a finger to any column; its right edge changes the width (from three columns to
  the whole row) and its top edge the empty room above it, up to 600 pixels. Fields, buttons and keys do the same: the
  arrows move a card, and with Shift they change its width and the room above. On a narrow page two cards stand in a row,
  on a phone one, in the same order. While no card has a size or a place of its own, the cards fill the row by
  themselves. «Скинути все» (Reset all) brings that look back.

The «Стиснути автоматично» (Compress automatically) mode shrinks the file with FFmpeg itself. «Мій файл уже
оптимізовано» (My file is already optimized) keeps the file as it is if it fits the limits.

## «Трансляція» (Broadcast)

The WHIP address and the key for OBS, making a new key, choosing settings for your graphics card and measuring the load.
In detail: [OBS](obs.md).

![The «Трансляція» (Broadcast) section](../img/guide/stream.webp)

## «Вхід» (Sign-in)

A card for each service with step-by-step instructions: what to press on its site, which values to copy, where to paste
the keys. The **«Зберегти й перевірити»** (Save and check) button asks the service at once whether the keys are right.

Codeberg, Forgejo, Gitea and a self-hosted GitLab server have a **quick way**: paste a personal token, and the site makes
the app itself. The token is used for one request and is not kept.

![The sign-in helper](../img/guide/login-guide.webp)

## «Студія» (Studio)

The `/studio` page is for the stream. It has the shared chat, the stream title and the game with an update on Twitch and
YouTube, announcements to all platforms, chat modes, clearing the chat and the list of punishments. Press a person's name
in the chat, and their card opens: what is known about them and what exactly can be done with them on each platform.
Whoever manages the rewards also sees the person's points there and can give or take some by hand, for example to make up
for a reward that did not work.
A ban hides the person's messages from the last hour; the box «Під час бану видалити всі повідомлення людини, а не
лише за останню годину» (With a ban, delete all of their messages, not only the last hour) under the reason hides all of
them from the site's chat and its history.

Moderators can also type commands in the chat, as on Twitch: `/ban name [reason]`, `/timeout name [seconds or 10m, 1h,
1d] [reason]` (ten minutes without a length), `/unban name` (also lifts a timeout), and, for the owner, `/mod`, `/unmod`,
`/vip` and `/unvip` with a name. Without a name: `/clear` clears the site's chat, `/slow [seconds]` turns on its slow
mode (30 seconds without a length) and `/slowoff` turns it off; Twitch and YouTube keep their own, which the Studio
changes. `/marker [name]` marks a moment of the stream, which becomes a [chapter of the recording](recordings.md); it
takes the right to manage the stream. While a message starts with «/», a line under the box lists the commands you may use. The name is looked up among those who wrote in the chat during the last week; when it
fits nobody or several people, nothing happens and the card is the way. Commands never reach the chat, and the owner and
other moderators cannot be punished this way. Roles go only to people with an account on the site.

The **«Пробний етер»** (Rehearsal) card in the Studio checks the picture and the sound from OBS without viewers or
notifications, and then opens the same stream to everyone ([in detail](obs.md#a-rehearsal-check-without-viewers)). The
owner and the editors see it.

The owner also sees the **«Увімкнути режим фільму»** (Turn on film mode) button in the Studio: the film goes only to your
site, and Twitch and YouTube get a blurred picture through RustTheater ([details](cinema.md#film-mode)).

The **«Увімкнути захист від навали»** (Turn on raid protection) button (for the owner and roles allowed to manage the
bot) lets into the site's chat only those who have been on the site for at least a day (the threshold changes in «Сайт»
→ «Захист від навали»; Site → Raid protection), and turns stickers and links off for everyone. The bot says so in the
chat, so that viewers understand why they cannot send a message. The protection does not stop moderators or you. The
same press brings back the usual chat.

A sticker that cannot stay in the chat (the flag of muscovy, war propaganda, hate) a moderator bans straight from the
chat: press the message with it and choose **«Заборонити наліпку»** (Ban the sticker) or, if it is from a subscriber's
set, **«Заборонити набір»** (Ban the set). A reason can be written for the log or left empty. While the ban stands,
these pictures are not sent, not added to sets and disappear from shared sets, and the chat history shows a note in their
place. The same files under another name are banned too. The **«Заборонені набори»** (Banned sets) list in the Studio
shows all bans, with a «Скасувати заборону» (Lift the ban) button there. Set and sticker names pass the site's word
filter. The server does not recognize what is in a picture: people decide.

A signed-in viewer can press a message or a sticker and choose **«Поскаржитися»** (Report). The report goes straight into the
**«Видалено фільтром»** (Removed by the filter) queue marked «Скарга» (Report) with the names of those who reported. The
message stays in the chat until you or a moderator decide: a ban, a timeout or «Пропустити» (Skip). If you delete the
message by hand, the report closes itself. One person reports a message once and no more than 10 times an hour.

A viewer can also choose **«Заблокувати для себе»** (Block for me): that person's messages disappear from their own chat
only. The list stays in the viewer's browser, the blocked person is not told, and the viewer unblocks people in «Мій
акаунт» (My account), the «Заблоковані мною» (Blocked by me) section. Messages from you and the moderators cannot be
blocked this way.

The `/chat` page shows only the shared chat. It is handy to open on a second monitor or to add to OBS as a custom dock.

## «Бот і платформи» (Bot and platforms)

Connecting Twitch and YouTube accounts, the connection state and an explanation of how the bot protects the account.
First save the keys in the «Вхід» (Sign-in) section. If you work on the server computer, open the page exactly as
`http://localhost:8081`: services return only to the address written in the app.

## «Донати й збори» (Donations and fundraisers)

Every way viewers can support the channel, in one list: Donatello, a monobank jar, a ПриватБанк sole-trader account
and envelope, Ko-fi, Buy Me a Coffee. Each shows whether it is connected, and its button opens its own section, where
the keys are entered and checked.

## «Емоджі» (Emoji)

Uploading pictures, animations and GIFs, categories and their order, search, moving found emoji to another category. The
`import-emoji` command adds a whole folder: see [containers](../CONTAINERS.md#emoji-from-a-folder).

The **«Наліпки»** (Stickers) card: large pictures and GIFs that viewers send to the chat with the button next to the
emoji, and the price of one sticker in the channel's currency ([details](stickers.md)).

## «Вигляд» (Look)

The theme, own colours, font, sizes, the chat's position, sharing themes, own CSS and HTML. The page warns if colours are
hard to read. A viewer can always choose another look for themselves.

A new site starts in the «Сирник з чорницею» (Syrnyk with blueberries) theme, in the colours of the badges and the logo
by the artist BuffyHunter21. Its light pair «Сметана» (Sour cream) is shown to viewers who chose «as on the device» on a
device with a light theme. To change the theme, choose another one in the gallery and press «Зберегти» (Save): program
updates do not change the theme you chose. The role badges in the chat (owner, moderator, subscriber, follower, bot) are
also the artist's drawings; VIP and «verified channel» have simple badges for now.

**«Дизайни для глядачів» (Designs for viewers):** ready designs viewers apply with one press in their «Aa» window. Set up
a look on the channel page, press «Скопіювати посилання» (Copy link) in the «Aa» window and paste the link here with a
name. Up to 24 designs; a design with its own CSS is marked for viewers. Signed-in viewers can offer their own designs
with «Запропонувати стримеру» (Offer to the streamer) in the «Aa» window; the offers wait under «Пропозиції глядачів»
(Viewers' offers) on this card, where «Подивитися» (Look) opens one, «Додати» (Add) puts it into the gallery and
«Відхилити» (Turn down) removes it. Nothing reaches other viewers before your choice; each viewer can have three offers
waiting.

**«Значки в чаті сайту» (Badges in the site's chat):** the platform logo and each role badge before a name can be moved to
the pixel, resized and rotated. The card → **«Відкрити конструктор»** (Open the editor); it works like the
[badge editor of the chat for OBS](chat-overlay.md#the-badge-editor), but each chat has places of its own. After
**«Зберегти»** (Save) viewers see the new places once they reload the page; **«Скинути»** (Reset) puts the badges back on
their level places. A viewer who switched off “Streamer's font, sizes, chat position and badge places” in the «Appearance»
window sees the badges level.

## «Сайт» (Site)

- **The shared SyrnykCast feed:** the apps show all SyrnykCast streamers and, separately, newcomers. The site itself
  sends a signed record about the channel to open Nostr relays. A new site stays out of it until you tick the box; the record is public, and other Nostr apps for live streams can show it too. Only a site with a public
  `https://` address gets there. The **«Мова етерів»** (Stream language) and **«Теми каналу»** (Channel topics, up to 5
  words separated by commas) fields go into the record: viewers filter the feed and search by them in the app (В-353).
- **Stream notifications:** viewers who follow the channel turn on browser notifications about a stream starting with
  the bell. Here you can turn them off, see how many browsers will get the next notification and send a test to yourself
  ([details](notifications.md)).
- **Paid features:** the «Сайт повністю безплатний» (The site is completely free) switch removes subscriptions, the
  currency and payment buttons, and makes what was paid free for everyone ([details](free-site.md)).
- **The site's main language:** Ukrainian or English. During installation the wizard takes it from your browser's
  language; if the site was installed without the wizard, from the language of the system the server runs on (a
  Ukrainian system means Ukrainian, any other means English). Defaults depend on it, for example the minute of silence
  below. Each viewer sees the pages in their own browser's language. Under the list you can see where the language came
  from.
- **«Підтримайте оборону України»** (Support Ukraine's defence): a card with fund banners under the stream. A new card has
  two banners: the Sternenko Community fundraisers («Русоріз», FPV drones for the army; «Шахедоріз», drones that intercept
  Shaheds) and Stand for Ukraine. A viewer with an English interface sees English names and the English version of the
  fund's site.
  - To remove a banner, press «Прибрати» (Remove); to move it, «Вище» (Up) or «Нижче» (Down). Changes are saved at once.
  - «Додати зі списку» (Add from the list): «Повернись живим» (Come Back Alive), UNITED24, the Serhiy Prytula
    Foundation with one press; «+ Свій фонд» (+ Own fund) takes any `https://` link. The card holds at most 6 funds.
  - «Де стоїть картка» (Where the card stands): first under the stream or after the channel cards. A box at the top hides
    the card completely.
  - An empty heading and text mean built-in words in the viewer's language. Viewers see your own words as they are.
  - If you already changed the card before, it stays as you saved it.
- **Latest video and post:** a card under the stream with the newest video of a YouTube or PeerTube channel and the
  newest post on Bluesky or the Fediverse (Mastodon and compatible). Paste the channel and profile addresses and press
  «Зберегти й перевірити» (save and check): the server reads their open feeds at once, without keys, shows what
  viewers will see, and then looks every half hour. The server keeps the video's picture itself. A post behind a content
  warning shows only the warning. If YouTube does not name the channel behind an `@` address, paste one like
  `youtube.com/channel/UC…`. A Spotify playlist, album, artist or podcast link goes here too: viewers get a «Turn on the
  Spotify player» button, and Spotify's player loads only after the press, as Spotify then sees the visit.
- **Minute of silence:** at 9:00 Kyiv time during a stream the bot reminds the chat about the nationwide minute of
  silence. By default it is on only on sites with Ukrainian as the main language. Your choice with the box is kept and
  does not change, even if you change the site's language.
- **Announcement and social links:** the time of the next stream and links for the offline page. Here you can also
  download a page for static hosting. A viewer adds the stream with the «To calendar» link beside the announcement. Who
  subscribes to the `/schedule.ics` address in the phone's calendar also sees the next announcements and a changed time.
- **Games catalogue:** the address of the site the game pages come from. The catalogue itself is not downloaded to your
  server.
- **Chat:** the bot's name, slow mode, the longest message, bans from platforms, forwarding messages between platforms.
  The longest message is from 200 to 2000 characters, 1000 recommended and by default: above 1000 the card warns that
  such a message takes up the whole chat on a phone. When a viewer nears the limit, «Characters left: N» appears under
  the input field, and the chat does not send longer text. Each message shows in the chat in full and at once, together
  with all emoji. The site itself removes from each message, those from Twitch and YouTube included, only what breaks the
  page: more than two diacritical marks per letter («Zalgo»), more than 20 lines (further lines merge into one) and the
  text direction control characters that flip neighbouring text. The site withstands a flood of messages: the page draws
  new messages in batches and keeps only the last 300, and the server closes a connection that floods it with messages.
- **«Захист від навали»** (Raid protection): switches against a troll raid in the site's chat, all off by default.
  «Наліпок від однієї людини за хвилину» (Stickers per person per minute; 0 means no limit); «Лише текст і емоджі» (Text
  and emoji only) turns stickers off; «Поріг новачка» (Newcomer threshold): for that many minutes after the first sign-in
  a person can write but not send stickers or links; «Захист від навали» (Raid protection): only those who have been on
  the site longer than the set time (a day by default) can write, and stickers and links are off for everyone. The
  switches do not stop moderators or the owner. Twitch and YouTube have their own chat modes: the «Режими чату» (Chat
  modes) button in the Studio changes them.
- **«Картка посилання на сайт»** (The card of a link to the site): when somebody sends a link to your site in Fluxer,
  Discord or Telegram, a card with the channel's name, short description and banner appears under it. During a stream it
  shows the stream's title, the game and a frame of the stream no older than a minute (the `/frame.jpg` address). Apps
  show the same frame in the shared SyrnykCast list. You can switch the frame off; there is none either when the stream is
  only for people who signed in or when «Режим фільму» (Film mode) is on.
- **«Програвач на інших сайтах»** (The player on other sites): show the stream on your own site or blog. Enter the
  addresses of those sites (`https://example.ua`, one per line; `*` allows every site) and paste the code from this card
  into the page's HTML. The frame holds only the player (the `/embed` address): the picture, the sound and a link to your
  site. On sites that are not listed the browser shows no frame, and the chat, sign-in and panel open in no frame
  anywhere. An empty list turns the page off. A stream only for people who signed in does not play in the frame.
  When the stream has several qualities, the frame takes the lightest one that is enough for its size, so a small frame
  hardly loads your internet.
- **«Версія»** (Version): which version of SyrnykCast runs on the server. Once a day the server asks GitHub whether a
  newer one is out and tells you on the panel's home page and by a webhook with the «Нагадування безпеки» (Security
  reminder) event. It updates nothing by itself: see [updating](update.md). The same card switches the look off.

## «Заборонені слова» (Banned words)

What to do with messages separately for Twitch, YouTube and this site: allow, replace with asterisks, hide, delete, give a
timeout or a ban. The reaction to a message's language and exceptions for particular people are set here too.

The site notices suspicious links itself, and the owner keeps the «Allowed» and «Blocked» domains in the «Removed by the
filter» queue: [Suspicious links in the chat](links.md).

## «Допуск у чат» (Chat admission)

How a viewer gets into the site's chat: rules with an «I agree» button, each rule separately, a form or a test. Here too
are the chat rules, the form and test questions, the «Попросити всіх пройти знову» (Ask everyone to go through it again)
button and the queue of requests ([details](chat-admission.md)).

## «Підписки» (Subscriptions)

Subscription tiers, the channel's currency and the **«Глядач: гаманець і підписка»** (Viewer: wallet and subscription)
card. Find a person by name and press «Відкрити» (Open). In the card you can:

- **give a subscription** for 1–12 months for free, or change the tier of an active one (0 months);
- **give a trial subscription**: choose a tier and the last day (from tomorrow to 31 days ahead) and press «Дати пробну»
  (Give a trial). It ends by itself at the end of that day and adds no subscription months. If the viewer later buys a
  subscription, it starts after the trial. The viewer sees «trial subscription until …»;
- **credit a donation that did not reach the wallet**: the viewer paid on Donatello, but the wallet was not topped up,
  for example because of a mistake in the code. Enter the amount in hryvnias as Donatello shows it, and the reason. The
  card shows at once how much currency comes at your rate. After «Зарахувати донат» (Credit the donation) the record
  appears in the wallet history marked «зараховано вручну» (credited by hand) and in the action log;
- **credit or take away** currency for another reason: a gift, a refund, fixing a mistake;
- **take away a subscription**: it ends now, the currency is not returned.

Viewers can also top up their wallet by a transfer to a card or IBAN. Write the details in the currency card, in the
**«Переказ на картку чи IBAN»** (Transfer to a card or IBAN) field: one line, up to 200 characters, such as the card
number and the recipient. The «Підписатися» (Subscribe) window shows them with the viewer's personal code, which the
viewer writes in the payment purpose. The bank tells the site nothing, so when the transfer arrives, type the code from
the payment purpose into the search of the «Глядач: гаманець і підписка» card. It finds the viewer, and you credit the
amount with «Зарахувати донат» (Credit the donation), giving «transfer» as the reason. An empty field shows nothing.

## «Люди й ролі» (People and roles)

Searching for people, roles and permission to bypass the word filter. Only an owner can change a person with the
«Власник» (Owner) role.

Below, the owner decides what each role allows: press «Змінити» (Change) next to a role, tick the rights and save. The
change takes effect at once for everyone who has the role. «Типові права» (Default rights) returns a built-in role to the
set it started with. Built-in roles cannot be deleted, and the rights you gave them stay after the server restarts or
updates.

In the «Нова роль» (New role) card, make a role of your own: a name and the rights it needs. A role with no rights is
only a mark. When you delete your own role, everyone who had it loses it.

A helper sees only the sections of the panel that their role opens: emoji, rewards, forbidden words and others. The link
to the panel is in the account window and in the studio. Keys, payments, site settings and the roles themselves stay with
the owner. «Роздавати ролі» (Give roles) is a strong right: a person with it can give themselves any role except owner.

If someone's account was stolen, a moderator's for example, find the person and press **«Завершити всі входи»** (End all
sign-ins). Every browser they were signed in from is signed out at once, and open pages lose the chat under their name.
The role, points and messages stay, so take the role away as well until the person has their Twitch or Google account
back: whoever holds that account can sign in again.

## «Журнал дій» (Action log)

Who did what on the site and when: bans and timeouts with their reason, deleted messages, roles given, the owner's
sign-ins, new keys, changes of wallets and settings, and what connected programs did. The newest comes first, and the list
can be narrowed to one group.

A moderator whose role allows banning sees only the chat and moderation here, without sign-ins, keys, money and settings.
The log holds no keys, passwords or texts of deleted messages for anybody.

## «Нагороди» (Rewards)

Rewards for points, the queue to fulfil, the points rules, the [watch streak](streaks.md) (points for streams in a row and
milestones) and tokens for programs, for example RustTheater in OBS. A token is shown once and gives access only to
rewards, the queue and channel events (donations, subscriptions, raids, Super Chat), so that the program can play videos
on them in OBS.

## «Статистика» (Statistics)

Streams, chat, rewards and new people for a week, 30 days or all the time. The **«завантажити»** (download) link above the
cards gives the same streams as a CSV file (В-57): start and end in UTC, minutes, title, game, the most viewers at once and
chat messages. The file has no viewer's names, so it can go on your own site or into a spreadsheet. More in
[Statistics and ratings](stats.md).

## «Вебхуки» (Webhooks)

Notifications to Fluxer and compatible services about a stream starting and ending, messages, moderation. There is a test
button and a delivery log. The «Вхід власника через інтернет» (Owner sign-in over the internet) event reports every owner
sign-in through the public address and every time that sign-in is allowed or closed, so you learn at once about a
sign-in that was not yours.

## «Домен і мережа» (Domain and network)

Changing the domain, the ports and HTTPS is done by the `syrnykcast setup` wizard on the server computer. So the wizard
works even when the site is unreachable.

## Own notification sound

In the notification settings you can upload your own sound or a whole song (OGG, MP3, WAV or FLAC up to 20 MiB) and
choose a piece of up to a minute that will play. The server does not keep the file as it is: it reads only the first
audio track and writes it anew in the Opus format (96 kbit/s). Cover art, title, artist, other tracks and anything written
after the end of the file are dropped, and sound longer than 20 minutes is cut. A damaged file, or a file that only looks
like sound, is not accepted, and the panel explains why.

## Own font and chat background

The **«Вигляд»** (Look) section has the «Свій шрифт і фон чату» (Own font and chat background) card. Upload a font file
(WOFF2, WOFF, TTF or OTF up to 4 MiB): it lives on your server, so every viewer sees exactly it at once. The site checks
that the file is a whole font: it does not accept a damaged file, a font collection (TTC) or a file with extra data at the
end, and explains why. For the chat you can choose a separate font from the list or another file. Under the messages you
can put a colour, a gradient, a picture or a GIF, and choose how visible the background is. The text stays opaque. The
panel highlights a font without the letters Ґ, Є, І, Ї with a warning.

Viewers can turn off your fonts and chat background in the «Appearance» window (the palette button at the top of the
page). The first option there is a comfortable look: the viewer's device colours and font, ordinary sizes, without your
design. Your design comes back from the same place.
