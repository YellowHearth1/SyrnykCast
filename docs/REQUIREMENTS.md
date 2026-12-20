# SyrnykCast owner's requirements

[Українською](REQUIREMENTS.uk.md)

Written down on 18 November 2026. Nothing here may be dropped silently. The verbatim texts are in the owner's personal notes outside the repository.
The state of every item is kept in [ROADMAP.md](ROADMAP.md) (in Ukrainian), with the same `В-…` number.

## Chat and bot

- **В-01.** A bot for Twitch, SyrnykCast and YouTube that merges the chats of all platforms.
- **В-02.** Viewers on different platforms can reply to each other.
- **В-03.** An open source bot for self-hosting.
- **В-04.** The streamer reads one shared chat in one app and talks to everyone from there.
- **В-05.** Convenient bans and mutes of users on different platforms from one place.
- **В-06.** The bot is called Syrnyk (SyrnykBot). It is self-hosted.
- **В-07.** The bot can be renamed to anything.
- **В-08.** On SyrnykCast the bot comes bundled. Twitch and YouTube accounts are linked separately on the server's own page.
- **В-09.** The bot moderates and forwards notifications between platforms.
- **В-10.** The bot is set up so that it does not get banned for flooding, link spam or mass reports.
- **В-11.** The bot is a moderator on all platforms.
- **В-12.** On Twitch the bot censors words that can get you banned («хохол», «нігер», «підар» and so on).
- **В-13.** On YouTube and SyrnykCast the words «москаль», «кацап» are available. On Twitch they go out masked with asterisks so that it is clear what is meant.
- **В-14.** Goal: server owners do not get bans on the accounts linked to the bot.
- **В-15.** The bot has the full feature set of a chat bot for streams.

## The SyrnykCast platform

- **В-16.** An own live streaming platform written in Rust.
- **В-17.** Sign-in through Fluxer, GitLab, GitHub, Codeberg, Twitch, PeerTube, Steam, Bluesky, Fediverse.
- **В-18.** Without sign-in one can pose as someone else and moderation is hard: the site must have real authorisation.
- **В-19.** A person banned on Twitch must not calmly come to SyrnykCast and stir up trouble.
- **В-20.** It is impossible to impersonate another person through Fediverse.
- **В-21.** HTTPS support through [Caddy](https://github.com/caddyserver/caddy). The project ships no configurations for other web servers.
- **В-22.** Minimal latency, lower than Twitch, as far as possible.
- **В-23.** Linux only. No Windows support at all. **Changed 27.11.2026:** Linux stays the main system, Windows is supported as an even more experimental one (В-617…В-620).
- **В-24.** Support for NVIDIA graphics cards: current drivers and the legacy 580xx (NVENC 13.0, without 13.1).
- **В-25.** Support for AMD and Intel.
- **В-26.** Take into account the experience of [OBS-Legacy](https://github.com/YellowHearth1/OBS-Legacy); older NVIDIA graphics cards must work stably.
- **В-27.** Several stream qualities must work on legacy drivers too.
- **В-28.** Codec presets and their support.
- **В-29.** Quality presets. The program looks at the hardware and offers the best settings.
- **В-30.** The program accounts for the graphics card load while streaming to 3 platforms at once and advises settings for each.
- **В-31.** Integration with [obs-multi-rtmp](https://github.com/sorayuki/obs-multi-rtmp): an explanation of how to add several platforms.
- **В-32.** Settings are simple and broad at the same time.
- **В-33.** Everything connected with the name Syrnyk can be renamed.
- **В-34.** The site can be changed completely: an HTML and CSS editor and several presets.
- **В-35.** A points system and redeemable rewards, as on Twitch, with no limit on their number.
- **В-36.** Features on the level of the largest streaming platforms, all the best together.
- **В-37.** Independence: no trackers and no censorship in favour of the aggressor country.
- **В-38.** Compatibility with Twitch and YouTube rules, while on SyrnykCast the streamer's own limits apply.
- **В-39.** The streamer enters banned words.
- **В-40.** There are users allowed to bypass these bans.
- **В-41.** There are words with an instant ban and words with a timeout for a set time.
- **В-42.** A mistaken timeout can be lifted.
- **В-43.** Anyone can start a server without much effort.
- **В-44.** Simple for the viewer: open a browser or install the app.
- **В-45.** On a phone it is convenient to watch the stream and write in chat at the same time, without freezes.
- **В-46.** Support for both old and new hardware.
- **В-47.** Own webhooks to different platforms, set up from the site, and they really work.
- **В-48.** Everything working, optimised, secure, functional. Rust wherever possible.
- **В-49.** Security: a hole must not endanger the computer, files, cookies and passwords. Track vulnerabilities and close them in time.
- **В-50.** Users add sign-in keys for GitHub, GitLab, Fluxer and others themselves.
- **В-51.** Documentation understandable to a complete beginner, a lot of automation.
- **В-52.** An unlimited number of emoji, static and animated.
- **В-53.** Cross-platform moderation for the streamer.
- **В-54.** Moderators can be appointed with the corresponding role.
- **В-55.** Roles «VIP», «Artist», «Moderator», «Editor» and custom roles.
- **В-56.** Saving the games the streamer played, to keep track of what was completed.
- **В-57.** Stream statistics.
- **В-58.** The game category can be chosen from an open database or the page can be made by hand.
- **В-59.** For indie games: an algorithm takes the data from the itch.io page and similar ones.
- **В-60.** The streamer and the editor can change the game: the database or a pasted link, from which the pictures and the buy or download links are taken.
- **В-61.** The game page shows detailed information: status, where to buy, rating, whether there is a Ukrainian translation.
- **В-62.** The game category is shown as prominently as possible; a click opens ratings, stores and the description.
- **В-63.** The product is made first of all for Ukrainians.
- **В-64.** Browser notifications: into the phone's notification shade and the computer's notification centre.
- **В-65.** RSS and Atom.
- **В-66.** A webhook to Fluxer: stream notifications arrive in a channel automatically.

## Android

- **В-67.** An app on Tauri, Rust wherever possible.
- **В-68.** In the app one adds the addresses of favourite streamers and gets independent push notifications about a stream starting.
- **В-69.** Distribution through Obtainium and Discoverium, later F-Droid.
- **В-70.** The app is made after the server part is optimised and tested through and through.

## Process

- **В-71.** An internal requirement for the development process, not for the program; not given in the public version.
- **В-72.** Write down where the work stopped when the 5-hour limit runs out.
- **В-73.** The project is fit to be continued by a friend from another account on another computer.
- **В-74.** A very good step-by-step roadmap with all items.
- **В-75.** First come the server, the bot integration, the multi-platform chat and optimisation for mobile browsers.
- **В-76.** A private `SyrnykCast` repository on GitHub. Open it only after release.
- **В-77.** Add what the owner did not mention but what is really needed.

## Requirements В-78…В-96 (18 November 2026)

### First setup and network

- **В-78.** The first setup happens through localhost in a nice graphical interface.
- **В-79.** The user enters their domain, and the program sets up the Caddyfile and getting HTTPS itself.
- **В-80.** The program writes the needed port into the nftables or iptables configuration itself.
- **В-81.** The program reports if the port is closed at the router level and explains that it must be opened.
- **В-82.** The program reports a dynamic IP address and advises asking the provider for a static one.
- **В-83.** Tools and a large knowledge base guide the user: what is needed and what is not.
- **В-84.** Sign-in binding and encoding settings stay in a separate menu of the admin panel on the site itself.
- **В-85.** The app has ready prompts for Claude, Gemini, ChatGPT and any other language model, so that it explains the settings in detail.
- **В-86.** The domain can easily be changed to another one.
- **В-87.** The port can be changed, and the program offers a port that is sure to suit streaming, which can be chosen with one click.

### Sign-in and profile

- **В-88.** Decentralised sign-in: Forgejo, Gitea, Fediverse, Bluesky.
- **В-89.** Sign-in through one's own domain.
- **В-90.** Many accounts can be linked to one account, and the avatar can be chosen from them.

### Running on one's own computer

- **В-91.** The site is optimised for people without a VPS or a server who run it only during a stream on their own computer.
- **В-92.** In this scenario security is especially important: no data leaks at all.
- **В-93.** The site is cached, which speeds up loading.
- **В-94.** An offline page shows the streamer's social networks and an announcement of the next stream.

### Rewards in OBS

- **В-95.** A fork of the [RewardsTheater](https://github.com/gottagofaster236/RewardsTheater) plugin: rewards are set up right in OBS, sign-in through SyrnykCast, an own server address.
- **В-96.** The plugin imports rewards from Twitch so they are the same on both platforms.

## Requirements В-97…В-109 (18 November 2026)

### Channel look

- **В-97.** The stream page and chat are flat and simple. No excessive rounding and «bubbles», more straight shapes and humanity.
- **В-98.** The description under the stream is laid out as easily as panels on Twitch.
- **В-99.** The channel's main page has its own background, and the streamer sets their own avatar.

### Emoji

- **В-100.** Emoji and GIFs are optimised automatically through FFmpeg to a compact size; the duration can be anything.
- **В-101.** Uploading 4K files must not freeze the page for either viewers or the streamer.
- **В-102.** The streamer chooses: automatic compression or their own optimisation following the requirements the program shows.

### Donatello

- **В-103.** Study the [Donatello API](https://donatello.to/panel/doc-api) and propose a token-based integration: donations, videos, music, shown on all platforms or only on SyrnykCast.

### A separate moderation app

- **В-104.** A separate pure Rust program only for the merged chat, with many moderator features and a neat look.
- **В-105.** Next to each user there is an icon of their platform.
- **В-106.** The app replaces three open chats on the second monitor next to OBS.

### Language filter

- **В-107.** SyrnykBot can delete messages in muscovite, like BotBandera on Twitch.
- **В-108.** Writing in Belarusian and Ukrainian is comfortable; shared words must not cause penalties.
- **В-109.** There is a list of allowed people («Allowed») whom the language filter does not touch.

## Requirements В-110…В-118 (18 November 2026)

### Federation

- **В-110.** Integration with Fediverse: a separate channel account that can be followed.
- **В-111.** Comments under posts come into the chat; likes and reposts are shown as minimalist notifications.
- **В-112.** Fediverse events are visible only on SyrnykCast itself. The bot does not forward them to other platforms.
- **В-113.** No notifications about someone joining the stream.
- **В-114.** One user cannot pose as another, including through federation. Study Fediverse and ActivityPub and make federation secure.

### Channel elements

- **В-115.** Fundraisers through Donatello, a monobank jar, PrivatBank envelopes.
- **В-116.** Elements from other sites, including charity fund cards.
- **В-117.** The channel works as a business card: many elements, social networks, a Spotify playlist, the latest YouTube or PeerTube video, the latest Bluesky or Fediverse post with automatic updates.
- **В-118.** The description loads only after scrolling below the stream and chat, so as not to load weak devices.

## Requirements В-119…В-133 (18 November 2026)

### Clips

- **В-119.** Viewers can make clips, stored on the server or on the user's computer.
- **В-120.** There is an editor as on Twitch: a fragment of about a minute is trimmed to the right moment.
- **В-121.** A clip link is shown nicely in the platform's chat.
- **В-122.** A longer limit of up to 5 minutes is possible.
- **В-123.** A clip can be made only during a live stream. (Earlier no stream recordings were planned; now they exist: В-708.)
- **В-124.** The program warns what hardware and network clips need.
- **В-125.** The editor works on the user's side and does not load the server.
- **В-126.** The bot supports the `!кліп` command on Twitch and SyrnykCast.

### Shoutout

- **В-127.** Automatic shoutouts for streamers one knows on Twitch.
- **В-128.** On SyrnykCast shoutouts work both for streamers and for authors of open projects.
- **В-129.** Such a person's first message shows a nice noticeable card with links to their projects.

### Docker and process

- **В-130.** Work out whether it makes sense to turn Docker off during a stream.
- **В-131.** SyrnykCast can run both natively and next to an existing Docker stack.
- **В-132.** The option of a separate stream start script that stops Docker stays available.
- **В-133.** An internal requirement for the development process, not for the program; not given in the public version.

## Requirements В-134…В-135 (18 November 2026)

- **В-134.** SyrnykCast's latency must be lower than Twitch's or exactly the same, so that Twitch does not spoil the stream.
- **В-135.** The SyrnykCast site runs on the streamer's own domain.

## Requirements В-136…В-140 (18 November 2026)

- **В-136.** Native installation through a ready PKGBUILD for Arch systems with Caddy as a dependency.
- **В-137.** Installation through a Docker container.
- **В-138.** Installation through Podman.
- **В-139.** The owner currently prefers Docker, so the container has to work with their existing Docker stack without problems with NVIDIA drivers.
- **В-140.** Moving existing data from another platform, including emoji, to SyrnykCast.

## Requirements В-141…В-146 (18 November 2026)

- **В-141.** SyrnykCast running in Docker can see the graphics card, including on legacy drivers, and use its encoding.
- **В-142.** Clips are forbidden when 50 GiB of free disk space or less remains. The limit can be changed.
- **В-143.** A backup disk can be set for clips.
- **В-144.** Clips can be uploaded to a cloud automatically, for example Nextcloud or Google Drive, and are then limited by its free space.
- **В-145.** The site runs all the time while the computer is on, and starts together with Docker.
- **В-146.** After moving to the container, the native Caddy from the AUR can be removed.

## Requirements В-147…В-148 (18 November 2026)

- **В-147.** Administrator sign-in requires a second factor; a password alone is not enough.
- **В-148.** There is a reminder to renew the GitHub key for 2FA renewal.

## Requirements В-149…В-156 (18 November 2026)

- **В-149.** Game data is taken from the game catalogue: critics' score, where to buy, Ukrainian translation and more.
- **В-150.** If a game is muscovite, viewers see a warning and get no recommendation to buy it.
- **В-151.** A game added by hand or from itch.io is shown in the matching style.
- **В-152.** If Docker adds noticeable latency, SyrnykCast runs natively. The decision is made by measurement.
- **В-153.** For native running there is a dinit service, checked with `dinit-check`, so that it cannot break booting.
- **В-154.** The first setup is done only locally, on `localhost`. An owner cannot be created through the public address; the result goes into the database on the server.
- **В-155.** Administrator settings are not open over the internet by default. The owner can allow outside access only on the server itself and only with two-factor sign-in.
- **В-156.** Security improvements are recorded in the roadmap.

## Requirements В-157…В-164 (18 November 2026)

- **В-157.** The owner's password and 2FA are set up only through `localhost`, not through the public address.
- **В-158.** The site has many themes, not only yellow with black. The yellow and black «Сирник» stays the default: the owner likes it.
- **В-159.** The viewer adjusts the site for themselves: theme, colours, text size, font, chat density, what to show in chat, accessibility.
- **В-160.** The viewer may skip the streamer's design and use the site in the look that suits them.
- **В-161.** The streamer has broad tools to make the site look exactly as they want: an own palette, font, size, rounding, chat placement, a preview of changes before saving.
- **В-162.** The Android app adapts to the theme the streamer set on their server.
- **В-163.** The app has an option not to apply the outside design and to use one's own look settings.
- **В-164.** The viewer's look settings apply both in the app and on the site.

## Requirements В-165 (18 November 2026)

- **В-165.** Measure SyrnykCast's latency in Docker and natively on the same computer and write down what works better (a continuation of В-152).

## Requirements В-166…В-169 (18 November 2026)

- **В-166.** The layout of the site elements is familiar to live stream viewers: video, chat next to it, channel description under the video.
- **В-167.** The main layout model is Twitch, because people are most used to it.
- **В-168.** SyrnykCast has its own face and does not repeat any other platform.
- **В-169.** The interface is attractive to new people coming from another platform. Code, logos and names of other platforms are not copied.

## Requirements В-170…В-179 (18 November 2026)

- **В-170.** By default the chat is to the right of the video, as on all platforms. It never stands on the left by itself.
- **В-171.** The viewer chooses where the chat is: right, under the video, over the video, left or hidden.
- **В-172.** There are more look settings than Twitch and other platforms allow.
- **В-173.** A viewer can create their own SyrnykCast design and share it with other viewers of any SyrnykCast site: code, a file or a link.
- **В-174.** Explain and check the 6 ms difference between Docker measurement rounds.
- **В-175.** The site is as fast as possible on all platforms and does not hang.
- **В-176.** JavaScript only where it cannot be avoided.
- **В-177.** Import emoji from a folder (the `import-emoji` command).
- **В-178.** Check the work in a browser on a phone and on a computer, with special attention to Firefox.
- **В-179.** The owner will start the setup when SyrnykCast is finished and checked.

## Requirements В-180…В-186 (18 November 2026)

- **В-180.** An internal requirement for the development process, not for the program; not given in the public version.
- **В-181.** Emoji can be sorted into several categories, for example a separate category for emoji with avatars of the owner and people close to them.
- **В-182.** Stickers: the same emoji in a large 512×512 format, static and animated; they can be sent in chat.
- **В-183.** GIFs from services that allow embedding can be sent in chat.
- **В-184.** Stickers and GIFs are available by a monthly subscription through Donatello. The owner's is 20 UAH a month per person.
- **В-185.** The streamer sets the subscription price themselves, can raise or lower it, or make stickers and GIFs free.
- **В-186.** If Donatello offers subscriptions through its API, do it through the API. If not, explain to the owner what to do on the Donatello site.

## Requirements В-187…В-189 (18 November 2026)

- **В-187.** The interface has to be redone to the level of the best streaming platforms.
- **В-188.** The goal is a live streaming site that is pleasant for viewers and the streamer to use.
- **В-189.** Find and use skills for a quality interface without signs of «vibe-coded» design.

## Requirements В-190…В-198 (18 November 2026)

- **В-190.** Embed the Ukrainian font Fixel and as many free Ukrainian fonts as possible that only need a mention in the repository.
- **В-191.** Use the symbols and fonts of [Nerd Fonts](https://www.nerdfonts.com/), but the Ukrainian product comes first.
- **В-192.** No emoji instead of interface icons, including the speaker in the volume control. The look is expensive and well thought out.
- **В-193.** The streamer's own GIF library. Subscribers can upload their own GIFs for later use.
- **В-194.** Uploaded pictures are checked for NSFW (genitals) automatically, and the streamer moderates them by hand before they are shown.
- **В-195.** Uploaded GIFs and stickers are compressed to set sizes to save space.
- **В-196.** The viewer keeps lists of favourite emoji, stickers and GIFs in each category.
- **В-197.** An emoji menu with a list of favourites.
- **В-198.** Connect Klipy and other services only when that does not require writing to their authors and waiting for consent. For now, only own uploads.

## Requirements В-199…В-204 (18 November 2026)

- **В-199.** An internal requirement for the development process, not for the program; not given in the public version.
- **В-200.** An internal requirement for the development process, not for the program; not given in the public version.
- **В-201.** Scripts and step-by-step helpers that simplify connecting sign-in through all the social networks SyrnykCast supports.
- **В-202.** After the first sign-in on `localhost` the owner immediately understands what to do first: a clear order of steps instead of a heap of sections.
- **В-203.** A fork of RewardsTheater that supports rewards through self-hosted SyrnykCast.
- **В-204.** Detailed and clear documentation: much is written too briefly now.

## Requirements В-205…В-213 (18 November 2026)

At first the owner wanted to keep RustTheater inside SyrnykCast and OBS-Legacy, and changed their mind in the same message.
The decision in force is a separate private repository (В-206).

- **В-205.** Continue the work on SyrnykCast.
- **В-206.** RustTheater: an OBS plugin in Rust, rewritten from [RewardsTheater](https://github.com/gottagofaster236/RewardsTheater) (C++). A separate private `RustTheater` repository. On the test computer it replaces RewardsTheater.
- **В-207.** RustTheater plays in OBS the rewards (redeems) that viewers buy on SyrnykCast.
- **В-208.** RustTheater moves rewards from Twitch to SyrnykCast so that both platforms have the same rewards.
- **В-209.** RustTheater is for the owner only for now. After tests the owner will propose to the RewardsTheater author to add SyrnykCast support and moving rewards from Twitch. The other way is a separate open repository.
- **В-210.** A code audit of OBS-Legacy: debugging, improvements, patching the gaps found.
- **В-211.** OBS-Legacy can install RustTheater.
- **В-212.** A separate OBS-Legacy build for the owner: RustTheater is already in place and it has all the patches their system needs.
- **В-213.** After OBS-Legacy and RustTheater, a code audit of SyrnykCast and new platform features.

## Requirements В-214 (19 November 2026)

- **В-214.** Before the limit runs out, write down in the SyrnykCast folder what to do next, so that another model can continue (handover notes, outside the repository).

## Requirements В-215…В-216 (19 November 2026)

- **В-215.** Continue the work, including the unfinished integration of game data (В-149…В-151).
- **В-216.** The plan lies in the handover notes (outside the repository) and stays current: what to do next, in what order and what the owner has to do themselves.

## Requirements В-217…В-221 (19 November 2026)

- **В-217.** An internal requirement for the development process, not for the program; not given in the public version.
- **В-218.** SyrnykCast shows all the elements of the game page from the game catalogue.
- **В-219.** The game page is taken from the game catalogue. SyrnykCast may only apply its theme's styling.
- **В-220.** SyrnykCast does not download the whole catalogue of 14 thousand games: it requests only the game it needs.
- **В-221.** The owner's site makes it possible to take a game page, embed it on other sites and change its look.

## Requirements В-222…В-223 (19 November 2026)

- **В-222.** Game data stays on the game catalogue site and is not pulled into SyrnykCast either during installation or later.
- **В-223.** Solutions must save users' space and resources, and first of all the owner's: their computer does not serve game pages to viewers.

## Requirements В-224 (19 November 2026)

- **В-224.** The game catalogue is a separate project on its own site. The studio links to its list of games.

## Requirements В-225 (19 November 2026)

- **В-225.** Continue the work according to the plan from the handover notes: the next item is a clear first run, sign-in helpers, scripts and documentation (В-201, В-202, В-204).

## Requirements В-226…В-235 (19 November 2026)

- **В-226.** The program is built for streaming to three platforms at once: Twitch, SyrnykCast and YouTube, not for choosing one of them. The user may skip setting up what they do not need.
- **В-227.** Detailed and clear instructions on how to create and set up bots on Twitch and YouTube.
- **В-228.** Messages forwarded by the bot from all platforms look natural, first of all in the SyrnykCast chat.
- **В-229.** A person who was answered immediately understands who exactly answered them, including when the bot mentions them.
- **В-230.** The chats of three platforms are joined, and replies and other events look best in the SyrnykCast chat.
- **В-231.** On Twitch and YouTube the quality of messages, replies, notifications, shares and announcements is no worse.
- **В-232.** The bot has the capabilities of all platforms.
- **В-233.** The streamer has the full set of tools of all platforms and sees what exactly they can do with each individual user.
- **В-234.** Finish all the needed functionality and improve the design.
- **В-235.** Make apps for Android and the computer in Rust. After that the owner tests everything and says what to fix.

## Requirements В-236 (19 November 2026)

- **В-236.** Sign-in through Google for viewers who come from YouTube, for general convenience.

## Requirements В-237…В-240 (19 November 2026)

- **В-237.** The site does not collect viewers' IP addresses and cannot leak them by accident.
- **В-238.** If an address lingers somewhere, then only briefly, and neither the owner nor an attacker can view or use it.
- **В-239.** The database is protected.
- **В-240.** People who are afraid to show their address must be at ease during streams: the site honestly explains what happens with the address. All this is written down in the documents.

## Requirements В-241…В-260 (19 November 2026)

### Achievements, badges, name colour

- **В-241.** Achievements for time on the platform and activity: «Send 1000 messages», «Spend 5 hours on a stream» and so on.
- **В-242.** The streamer creates their own achievements and gives them to people by hand, for example «Install Linux».
- **В-243.** Achievements are shown in a person's profile; the badge of any achievement can be put next to one's name.
- **В-244.** The streamer creates their own badges with pictures and gives them as thanks.
- **В-245.** A person chooses the badges next to their name and the name colour from the full range of colours (more than on Twitch).

### Subscriptions and points

- **В-246.** A subscription can be gifted to a particular person, or a stock of subscriptions can be bought and gifted later.
- **В-247.** A subscription speeds up earning points.
- **В-248.** Hints about what price to set for rewards, and reminders of how many points people earn in a given time.
- **В-249.** The currency name and its icon can be changed, like «Нано-Сирнички» on Twitch.

### Pictures and the creator dashboard

- **В-250.** No generated pictures. Only stock images with an honest licence or minimalist icons in the Nerd Fonts style.
- **В-251.** A «creator dashboard» as on Twitch: all settings in one place, a left menu of sections, a home page with a summary.
- **В-252.** Own on-screen alerts (an OBS overlay) for events of three platforms: Twitch and YouTube subscriptions, Donatello donations, follows, raids.
- **В-253.** An emoji wall: emoji from the chat fly across the screen, different animations and settings, the site's emoji, own improvements.

### Bot and chat

- **В-254.** The bot writes in chat the names of those who followed the channel on Twitch, subscribed on YouTube, and similar events of other platforms.
- **В-255.** Offensive names of new accounts (`smertxaxlam`, `strimerpidaras` and so on) never get into the bot's messages, so that the bot account is not banned.
- **В-256.** The viewer sees nothing administrative: only sign-in, watching and enjoyment.
- **В-257.** After signing in, before writing in chat, a person agrees to the rules with an «I agree» button, as on Twitch. The rules can be opened again in two clicks; they are not in the description under the video.

### Charity

- **В-258.** The streamer can add a monobank jar or a PrivatBank envelope.
- **В-259.** Integration with the charity album of the game catalogue site: funds and jars are pulled from the site together with the progress in percent and hryvnias.
- **В-260.** Several ways to show fundraisers under the stream and in the page description.

## Requirements В-261…В-267 (19 November 2026)

- **В-261.** Study the Twitch and YouTube terms of use and community guidelines for creators and tune the word filter so that violations are deleted at once and the streamer has no trouble with the platforms.
- **В-262.** The streamer sees messages deleted by the filter in a separate list and decides: a ban, a timeout or immunity for the future.
- **В-263.** The muscovite language filter deletes messages in muscovite at once, while Belarusian speakers write freely.
- **В-264.** For the language filter, download open dictionaries and improve recognition. Everything runs on one's own server, without outside services.
- **В-265.** Propose and immediately make improvements the owner may have forgotten.
- **В-266.** A separate app for viewers on the PC and on the phone.
- **В-267.** A separate app for moderators and the owner: moderation of the chat of all platforms and the most needed settings during a stream, nice and convenient, in Rust.

## Requirements В-268…В-272 (19 November 2026)

- **В-268.** Without a stream the player must take the full width, and theatre mode must work evenly, without a black margin.
- **В-269.** In the sign-in window, next to each social network, its recognisable icon (only with an honest licence).
- **В-270.** Forgejo and Gitea are separate buttons. Both allow signing in from any server (instance), not only one.
- **В-271.** Channel page styling: own colours, logo and panels chosen by the site owner.
- **В-272.** Viewer achievements.

## Requirements В-273…В-275 (19 November 2026)

- **В-273.** On-screen alerts about follows and subscriptions: for each kind of event its own text with variables, a picture or GIF, a sound and volume, duration, entry animation, a threshold (for example, a raid of N viewers), a «Test» button for each kind.
- **В-274.** Follows on SyrnykCast itself: a «Follow» button for the viewer, the number of followers, an alert only about a person's first follow (so that «follow, unfollow» does not flood the screen).
- **В-275.** Goal: the best self-hosted live streaming platform, a «Swiss army knife» where everything needed is there and works flawlessly, to the joy of the owner and their compatriots (a continuation of В-265).

## Requirements В-276…В-279 (19 November 2026)

- **В-276.** As many alert effects as possible: entry and exit animations separately, text effects, particles (confetti, hearts, stars, snow, fireworks, own emoji), full-screen effects.
- **В-277.** The look of alerts to suit the creator's theme: ready themes with one click, font (including one's own font file on the creator's server, without outside fonts), text and backing colours, card shape and border, picture size, capitals, the platform icon, own CSS for the experienced.
- **В-278.** Different platforms differently: for each kind one can choose which platforms to show it from, and add variants (for example, a raid of 50 viewers or a follow from YouTube) with their own text, picture, sound, animation and particles.
- **В-279.** A preview of an alert right in the creator dashboard, without OBS.

## Requirements В-280…В-285 (19 November 2026)

- **В-280.** An own background under the alert text, separate from the main picture: a picture or GIF, how to fill (stretch, fit, tile), transparency.
- **В-281.** A picture laid over the letters: a texture inside the letters and a separate overlay above the text with a blend mode and transparency.
- **В-282.** The level of text smoothing: from pixelated without smoothing to soft and blurred.
- **В-283.** Effects of the text's look and overlay: fill with a colour, a gradient or a picture, outline, shadow, glow, depth, blend mode with the background, letter spacing, slant, alignment.
- **В-284.** Any font installed on the system: the name by hand, and in Chromium a list of this computer's fonts (Local Font Access API).
- **В-285.** Full freedom: each kind of alert can have its own look instead of the shared one.

## Requirements В-286…В-288 (19 November 2026)

- **В-286.** Alert text never goes beyond the picture or backing: in the «text over picture» layout it fits inside the picture and stands in the centre; the backing hugs the text with equal margins.
- **В-287.** The preview shows the alert exactly as OBS does on a 1920×1080 scene, only smaller, without clipped text.
- **В-288.** Everything in alerts and in the editor is centred and looks neat, including the theme buttons.

## Requirements В-289…В-292 (19 November 2026)

- **В-289.** Alert text is always readable: effects on the name do not cover the neighbouring characters (colon, space, exclamation mark).
- **В-290.** A library of ready music for alerts (raid, follow and so on) with a free licence without restrictions (CC0); the files lie in SyrnykCast itself, with the source and licence named.
- **В-291.** One's own song for an alert: upload and trim it right on the site in an editor (a sound wave, start and end, fade in and out, listening), without outside services.
- **В-292.** All of this looks professional and beautiful.

## Requirements В-293…В-294 (19 November 2026)

- **В-293.** Letters in alerts never run into each other or into punctuation, with any effects, outline and depth, for Cyrillic and Latin.
- **В-294.** Find or write a skill for setting Cyrillic and Latin text and use it.

## Requirements В-295 (19 November 2026)

- **В-295.** An internal requirement for the development process, not for the program; not given in the public version.

## Requirements В-296…В-300 (19 November 2026)

- **В-296.** An internal requirement for the development process, not for the program; not given in the public version.
- **В-297.** Use the skill for Cyrillic and Latin text: letters are even and do not run into each other, either in animation or still.
- **В-298.** Own self-hosted widgets that are no worse than any on-screen alert service.
- **В-299.** The word «етер» instead of «етер» everywhere the program writes text.
- **В-300.** The phone and computer app is closer to the Twitch apps: on a computer a left panel of followed channels, the stream and chat to the right; on a phone tabs and a bottom menu.

## Requirements В-301…В-309 (19 November 2026)

- **В-301.** A shared feed of all streamers who use SyrnykCast, without an own server running around the clock: servers find each other themselves and appear in the feed.
- **В-302.** The feed promotes newcomers, those who have just started using SyrnykCast.
- **В-303.** Through the feed the phone and computer apps are useful even to those who do not know channel addresses.
- **В-304.** Twitch and YouTube channels can be added in the app separately.
- **В-305.** «Picture in picture».
- **В-306.** Listen to a stream with the phone screen off.
- **В-307.** For Twitch and YouTube the app is only a wrapper: it shows their pages with ads, does not break the terms of use, and only makes chat and watching more convenient.
- **В-308.** On Twitch, points accumulate freely through the app and rewards work.
- **В-309.** One can look away from the screen and still write in chat about what the streamer said.

## Requirements В-310…В-312 (19 November 2026)

- **В-310.** Do not copy other platforms one to one.
- **В-311.** Find a skill about design and ease of interaction and work by it.
- **В-312.** Gather the best of different platforms into a self-hosted platform: own streams on own terms, own alerts and a bot with broad features.

## Requirements В-313…В-321 (19 November 2026)

- **В-313.** A chat widget for the stream that is set up right in the creator dashboard: messages from SyrnykCast, Twitch and YouTube together on the stream screen.
- **В-314.** Next to each person, their badges from their platform (SyrnykCast, Twitch, YouTube), so it is visible who is from where.
- **В-315.** The bot in the SyrnykCast chat and in the widget always has one name from the settings, whatever its accounts on the platforms are called.
- **В-316.** People's font can be changed separately for each platform.
- **В-317.** An own widget background and many other settings, so that as many people as possible approve of the program.
- **В-318.** For Android, do not ask the owner whether the tools are installed, but give ready commands for what is missing right away.
- **В-319.** Answer whether uBlock Origin can be built into the computer and phone app.
- **В-320.** Answer whether unwanted-twitch can be built in: hiding unwanted streamers, categories and tags.
- **В-321.** Build the capabilities of UserAgent-Switcher into the computer and phone app: choosing how the app presents itself to sites.

## Requirements В-322…В-325 (19 November 2026)

- **В-322.** The streamer fully sets up the font and look of the chat on their site, so that viewers immediately see an unusual font that Twitch does not have.
- **В-323.** The streamer sets all the default presets the viewer sees on entering the site.
- **В-324.** The viewer can change everything they see on the page, just like the streamer.
- **В-325.** With one click the viewer turns on a simple and maximally convenient default look, without the streamer's fonts and backgrounds, and can later set everything up themselves.

## Requirements В-326 (19 November 2026)

- **В-326.** An internal requirement for the development process, not for the program; not given in the public version.

## Repeat of requirement В-326 (19 November 2026)

- The same as **В-326**.

## Requirements В-327…В-329 (19 November 2026)

- **В-327.** The RewardsTheater author allowed a Rust fork inspired by their code: RustTheater stays a separate private repository; the thanks to the author and the consent are written down.
- **В-328.** Add RustTheater to OBS-Legacy; make sure OBS-Legacy has passed its checks and fixes.
- **В-329.** RustTheater is part of the SyrnykCast project: its creation and integration go on in this project's chat.

## Requirements В-330…В-335 (19 November 2026)

- **В-330.** RustTheater is an independent plugin: the user sets up their own Twitch app key for Twitch rewards, and for SyrnykCast an app token.
- **В-331.** RustTheater replaces RewardsTheater and moves its settings if the person used it, so that the move is as smooth as possible.
- **В-332.** Using the project's programs with a muscovite interface (Linux, Windows, Android) must be inconvenient, as in RewardsTheater: a question about the territorial integrity of Ukraine, and without acknowledging it the program does not work. Without harm to devices and data, without tracking.
- **В-333.** Explain why an IP address filter in the Caddy log is needed (the owner sees no need; do not add it without their decision).
- **В-334.** SyrnykCast is fully self-hosted: own bot, widgets, the user sets up everything. For everything there is documentation that even a child understands and that leads by the hand through the whole path.
- **В-335.** Safeguards that notice problems on the user's side (closed ports on the router or computer, no static IP address and so on) and offer how to solve them.

## Requirements В-336…В-337 (19 November 2026)

- **В-336.** One script that installs everything itself and, when something fails, produces an error report that makes it easy to ask for help.
- **В-337.** RustTheater cannot be installed next to RewardsTheater: it is one plugin that replaces the other and offers to move its settings. In OBS-Legacy both cannot be ticked.

## Requirements В-338 (19 November 2026)

- **В-338.** An internal requirement for the development process, not for the program; not given in the public version.

## Requirements В-339 (19 November 2026)

- **В-339.** Restore the standard owners and permissions where they are broken (for example after `sudo chmod 777 /`), so that the app and builds work correctly.

## Requirements В-340…В-350 (19 November 2026)

- **В-340.** RustTheater's settings are a separate window above OBS, as in RewardsTheater, not a page in a browser: an interface in Rust + iced with the same settings and parameters as in RewardsTheater (its code is GPL-3.0, like RustTheater).
- **В-341.** Recreate the owner's Twitch rewards on behalf of their RustTheater app (some are now created by the RewardsTheater app), so that points can be refunded and there is full control.
- **В-342.** When choosing an OBS source, label the kind of source: «Оплески» (Applause) is a VLC playlist, not an ordinary video; foresee such cases in future.
- **В-343.** Order of work: (1) finish RustTheater, nicer and more functional; (2) scripts for setting up sign-in from different platforms on SyrnykCast; (3) then the rest.
- **В-344.** Consider a paid Cloudflare plan ($5) and, if it helps, add an integration.
- **В-345.** For each sign-in service, its own script that guides through creating a new app. New, separate apps are created for SyrnykCast.
- **В-346.** After setting up all sign-ins and the creator dashboard, a test stream on SyrnykCast only, to check stability.
- **В-347.** The viewer chooses the video quality from 140p to 1080p.
- **В-348.** The viewer chooses the audio bitrate.
- **В-349.** An «audio only» mode: no video, just listening.
- **В-350.** Finish the «About» section on the site, sending emoji by viewers, and the app.

## Requirements В-351…В-352 (19 November 2026)

- **В-351.** Cloudflare only by choice: for those without a static IP address (or behind CGNAT), Cloudflare Tunnel as an option with an honest explanation that Cloudflare sees the traffic and viewers' addresses. Off by default.
- **В-352.** Keep improving RustTheater following the request of 19.11.2026: a separate settings window on iced, recreating rewards under one's own Twitch app.

## Requirements В-353…В-359 (19 November 2026)

- **В-353.** App: a channel states its language and tags; in the shared SyrnykCast list they can be filtered and searched (in case of 50+ channels).
- **В-354.** The app shows not only SyrnykCast but also Twitch and YouTube; on YouTube only live streams (a filter).
- **В-355.** In the app, sign-in to Twitch and YouTube, a convenient chat, and on Twitch collecting points and rewards without any cuts, as in a desktop browser (a desktop browser User-Agent string).
- **В-356.** Android: Twitch and YouTube in app form (own HTML and CSS over their pages), more stable, open source, the full functionality of the desktop version; later full optimisation.
- **В-357.** 7TV and BetterTTV on Twitch at the user's choice (check whether they support YouTube), without losing points and rewards.
- **В-358.** An internal requirement for the development process, not for the program; not given in the public version.
- **В-359.** The RustTheater settings window is smaller and neater, as in RewardsTheater: it does not cover OBS, all reward cards are the same size, symmetrical and nice.

## Requirements В-360 (19 November 2026)

- **В-360.** Choosing a reward colour in the RustTheater window graphically from the whole RGB range: a large square (saturation and brightness) where one moves a circle, a hue strip, the HEX code visible at once and editable, all in one place.

## Requirements В-361…В-362 (19 November 2026)

- **В-361.** The RustTheater window in a nice font with the full Ukrainian alphabet (a Ukrainian font), text never spills out, fit for a wide range of people.
- **В-362.** Nerd Fonts icons in the RustTheater window, including the «this reward has no picture yet» icon.

## Requirements В-363…В-365 (19 November 2026)

- **В-363.** RustTheater connects to its SyrnykCast site by the address alone (a domain or localhost): the plugin asks to connect, the owner confirms it in their site's creator dashboard, the token is passed on its own, without copying.
- **В-364.** The SyrnykCast creator dashboard has requests to connect programs (RustTheater) with a code to compare, and «Connect» and «Reject» buttons.
- **В-365.** From the RustTheater reward editor (the window and the web panel) one can go straight to connecting the site when it is not connected yet; then moving rewards from Twitch to the site, or own rewards on the site only.

## Requirements В-366…В-369 (19 November 2026)

- **В-366.** Only the site owner can connect a program to the site: the site accepts connection requests only when the owner opened this in the creator dashboard themselves (for 10 minutes), and the owner types the code from RustTheater by hand, so a stranger's request cannot be confirmed by an accidental click.
- **В-367.** Nobody from another computer, including from the local network, can control RustTheater: the panel and window are only on this computer, with a secret.
- **В-368.** RustTheater talks only to the site it was connected to: the address is pinned, no redirects to other addresses, encryption with certificate checks, plain http only to this computer.
- **В-369.** Without the program token nothing can be done with the site's rewards; the token gives only rewards and the queue, it is visible in the creator dashboard and can be revoked; attempts with a wrong token are limited.

## Requirements В-370…В-373 (19 November 2026)

- **В-370.** On the site: viewers send emoji, the chat rules can be viewed again at any time, and the rest of what a Twitch alternative must have.
- **В-371.** An app for the creator in Rust + iced: all settings and the site connection, moderation, the shared chat of streams from all platforms: everything the creator dashboard can do.
- **В-372.** A separate app for viewers on Linux (Rust + iced), with the same as the mobile one: the site is not the only way to watch.
- **В-373.** An internal requirement for the development process, not for the program; not given in the public version.

## Requirements В-374…В-376 (19 November 2026)

- **В-374.** Outside the SyrnykCast code; does not concern this repository.
- **В-375.** The self-hosting guide: a «Router security» section in plain words, with general advice for any router. Forward only the ports the server really listens on, not whole ranges. Do not open router services to the internet. Turn off UPnP and VPN servers that are not used. Do not set the router as its own DNS server. A safeguard: SyrnykCast shows the list of ports it listens on, so the person can compare it with the forwards on the router.
- **В-376.** Outside the SyrnykCast code; does not concern this repository.

## Requirements В-377…В-381 (19 November 2026)

- **В-377.** Work until everything is implemented. Order: first the site has to fully meet the owner's requirements both in look and in features; then the computer programs; the Android app only after them.
- **В-378.** A computer program for a streamer who hosts the site themselves: in Rust + iced.
- **В-379.** A computer program for an ordinary viewer, for convenient watching: in Rust + iced. The Tauri app stays the base only for Android.
- **В-380.** Standard emoji in chat are always available, even if the streamer has not uploaded their own (the button used to hide without own emoji).
- **В-381.** Sign-in scripts show clear numbered steps for exactly their service: what to open, what to type into which field, which button to press, without repeats and scattered links.

## Requirements В-382…В-384 (19 November 2026)

- **В-382.** The streamer's main account never becomes the bot: the bot is a separate account.
- **В-383.** Fonts across all the software: make everything much nicer. Ukrainian fonts or Nerd Fonts are fine, for example the Ubuntu fonts.
- **В-384.** The main font is Ubuntu Sans (the owner's decision): the default on the site, Fixel stays as an option. The iced programs and the RustTheater window also have to move to Ubuntu Sans.

## Requirements В-385…В-387 (19 November 2026)

- **В-385.** Documentation and scripts for setting up bots on each platform: step by step, with a check of each step (the bot is a separate account, the channel is connected, the chat works).
- **В-386.** The streamer's program (Rust + iced): moderate the chat, set up the stream and see what is written on all the stream's platforms (a clarification of В-378, В-371).
- **В-387.** The viewer's program (Rust + iced): comfortable stream watching, takes little space, resembles the Servo browser in features, a browser in Rust, a Linux Foundation Europe project (a clarification of В-379).

## Requirements В-388 (19 November 2026)

- **В-388.** The site first: finish it to a look fit for the owner with all the features from earlier requests, together with scripts for setting up all sign-in methods and the Twitch and YouTube bots that merge and moderate the chats. The iced programs come after that.

## Requirements В-389…В-393 (19 November 2026)

- **В-389.** First of all finish the site and all its functionality: the bot, alerts, widgets, the Donatello integration, linking different platforms for sign-in, creating bots on both platforms, clear documentation and scripts that make setup easier or do everything for the user.
- **В-390.** A great variety of themes. The look is valuable and unlike typical «vibe-coded» software: a product as human as possible.
- **В-391.** Order of work: the site first, until streams, alerts, points and the rest really work well. The very first program after the important things on the site is the streamer's program with moderation of both platforms' chats; the viewer apps come after it (clarifies В-377, В-388).
- **В-392.** «One-step» sign-in setup: the program opens the service's sign-in page, the person enters their login and password there, and the program does the rest itself and puts it into SyrnykCast.
- **В-393.** The same in a clear windowed program in Rust + iced (a setup wizard, part of the streamer's program).

## Requirements В-394 (19 November 2026)

- **В-394.** A shared public Twitch app «SyrnykCast» (registered by the owner) is an optional quick path: the bot and channel of any site connect with a code at twitch.tv/activate (Device Code), without own keys. The site's own app stays the main path and is needed for viewer sign-in through Twitch. Tokens go from Twitch straight to the person's server, without intermediaries.

## Requirements В-395…В-396 (19 November 2026)

- **В-395.** Donatello integration on the owner's API key: a place in the panel where the owner enters the key themselves (the server stores it encrypted and checks it), donations in alerts and the shared chat. The key is not sent to the chat.
- **В-396.** The site owner's password and two-factor sign-in: clear steps (reset the password with a command, change it in «Безпека» (Security), turn on 2FA in an authenticator app, save the recovery codes).

## Requirements В-397 (19 November 2026)

- **В-397.** Donatello donations are set up in SyrnykCast and fully tied to it: the look, sound and thresholds of «Support» alerts, the line in chat, the choice «our alerts or the Donatello widget» so there are not two. If something can be done only on the Donatello side (their API, as far as is known, only reads data), this is explained, and their widgets stay as they are.

## Requirements В-398…В-410 (19 November 2026)

- **В-398.** Donation alerts are set up in Donatello itself; SyrnykCast does not duplicate its settings.
- **В-399.** Sign-in to the admin panel only from this computer (localhost). An ordinary visitor does not see the «Owner sign-in» button and cannot use it: both security and a clean sign-in menu.
- **В-400.** The «Безпека» (Security) section explains every step so that a self-hosting beginner understands: what the owner password, two-factor sign-in, the app code and recovery codes are, why each is needed, and what to do if something does not work.
- **В-401.** Automation: easily link all identifiers and tokens of all platforms.
- **В-402.** People sign in through decentralised networks both through the main server and through any remote server (instance); through centralised ones with an ordinary sign-in.
- **В-403.** Everything useful from the Donatello API on the site: an information widget under the stream, the ability to make one's own game on its data.
- **В-404.** The streamer can strike a donor out of the ratings and widgets (for example, a person who left the community but stayed first in the list).
- **В-405.** A settings menu with clear borders and framing of categories, as in the work of a trained interface designer, without «vibe coding vibes».
- **В-406.** In the sign-in window it is visible that each item can be pressed and opens detailed instructions.
- **В-407.** Review the design with a skill that will noticeably improve it. Remove glare, blur («soap»), overlapping text, poorly outlined categories.
- **В-408.** A subscription on a SyrnykCast channel paid with a donation through Donatello: SyrnykCast understands by itself who paid and grants the subscription at once (20 UAH a month).
- **В-409.** A charity subscription: a 50 UAH donation to the current fundraiser (a monobank jar or a PrivatBank envelope) gives the same privileges.
- **В-410.** A 250 UAH charity donation gives 4 subscriptions as gifts to anyone in chat and one to oneself if one does not have one yet; plus extra features and other incentives to donate both to the streamer and to fundraisers.

## Requirements В-411…В-425 (20 November 2026)

- **В-411.** Subscriptions only to the streamer, only through Donatello. Tiers: 50, 100, 300 UAH (the amounts are configurable).
- **В-412.** The 50 UAH tier: stickers and GIFs, and requesting a YouTube video or music that plays on the stream at once, with a total limit of 10 minutes; a longer video stops when the limit runs out.
- **В-413.** The 100 UAH tier: the same with a 30-minute limit.
- **В-414.** The 300 UAH tier: the same with a 60-minute limit or one film. The film is visible only on SyrnykCast; on other platforms the screen is blurred, and the bot now and then writes that a film is on and where to watch it.
- **В-415.** Separate widgets that play the requested video and audio on the stream screen.
- **В-416.** Choosing a film from an open film database: a poster, the year and short information in a neat card.
- **В-417.** An on-screen alert about the chosen film with its poster: a full builder (animation, where the title goes) or ready presets.
- **В-418.** The streamer sees the list of requests and watched films, marks a film watched, schedules it for «the next stream» or for a date and time.
- **В-419.** Federation: a separate account on one's own server announces streams, the streamer writes announcements in advance and posts, sees followers. No mutual follows and no feed, it does not collect other people's posts.
- **В-420.** Widgets and banners under the stream: first a banner supporting the Ukrainian army, then films to watch, the current Donatello fundraiser (for desktop), a link to the streamer's site, a list of subscribers with their tier and subscription month.
- **В-421.** Under the thumbnail of the streamer's site, clickable links from the site map.
- **В-422.** «Follow» offers to turn on browser notifications (push). Only for those who follow; unfollowing the channel also removes the notifications; the text is not available to the browser's push service.
- **В-423.** Next to «Follow», a «Subscribe ₴» button that shows all subscription tiers.
- **В-424.** The watching points multiplier grows with the subscription tier, moderately, as on Twitch.
- **В-425.** Subscriber badges the streamer can replace; by default minimalist Nerd Fonts style badges by months (from 1 to 24 or fewer steps), the colour going from common to rare.


## Requirements В-426 (20 November 2026)

- **В-426.** A subscription can be paid for several months ahead. Request minutes and the film apply only within their paid month: a yearly subscription does not give 12 films at once; each month there is a new limit.

## Requirements В-427…В-432 (20 November 2026)

- **В-427.** Every viewer has a wallet on the site. It is topped up with a Donatello donation with a personal code in the message, for any amount and as many times as one likes.
- **В-428.** From the wallet the viewer buys a subscription of any tier for the needed number of months, extends it and upgrades it to a higher tier.
- **В-429.** The streamer can grant a subscription by hand, take it away and upgrade it.
- **В-430.** A requested video or audio can be trimmed: the viewer chooses a fragment from and to, and the minutes limit counts only the chosen piece.
- **В-431.** A donation is credited to the wallet even when there is no stream: Donatello passes on everything that arrived.
- **В-432.** On the site, instead of hryvnias, «Сирники»: a donation in hryvnias is exchanged for syrnyky, with which privileges and services are bought. The channel points are called «Нано-Сирники». Both names and the rate are set by the streamer in the settings (a project rule: names in the interface are not fixed in the code).

## Requirements В-433…В-434 (20 November 2026)

- **В-433.** A viewer can gift a subscription of the chosen tier to a person in the chat, paying from their own wallet.
- **В-434.** Gifting is possible only during a stream and only straight to a particular person: gift subscriptions cannot be bought «in stock».

## Requirements В-435…В-441 (20 November 2026)

- **В-435.** For currency from the wallet a viewer sends GIFs and stickers to the chat: 2 units each (the streamer sets the price).
- **В-436.** Separately from a subscription a viewer buys video request time: an extra 10 minutes cost 20 units; a separate film request costs 300 units (the streamer sets the prices).
- **В-437.** While a film is watched, the streamer turns on «censorship» (covering the film's picture and sound) for Twitch and YouTube with one switch, and the film goes fully only to SyrnykCast.
- **В-438.** Music from Spotify plays on SyrnykCast, but does not go to YouTube and does not get into the Twitch VOD (it may play in the live Twitch stream).
- **В-439.** A convenient Rust plugin for OBS: removes music from YouTube and from the Twitch VOD, turns on censorship on Twitch and YouTube during a film.
- **В-440.** The platform has a «Кінозал» (Cinema): a stream category with a subcategory, the film being watched now; full-length anime can be requested too.
- **В-441.** Films and anime are taken from an open database without keys or registration (the streamer has nothing to obtain or set up).

## Requirements В-442 (20 November 2026)

- **В-442.** Muting sound and blurring are part of RustTheater: it mutes chosen applications (for example, Spotify) separately for each platform and turns on blur on the chosen platforms until it is turned off.

## Requirements В-443…В-448 (20 November 2026)

- **В-443.** Work without stopping until the limit runs out: improve the software, commit, make decisions for the owner.
- **В-444.** Requesting YouTube videos and music on a stream: the owner's permission for the embedded YouTube player (`youtube-nocookie.com`) only on the player page for OBS (a CSP exception only for that page).
- **В-445.** More useful features for Ukrainian users.
- **В-446.** A README in English (and Ukrainian), following the owner's rules for READMEs.
- **В-447.** The version in the repository is as free as possible of the owner's personal data: without their addresses, network, home details and settings.
- **В-448.** A new site greets a newcomer with a neutral grey, not yet styled look and default settings, from which one can make a «candy».

## Requirements В-449…В-456 (20 November 2026)

- **В-449.** Keep working on the program without turning the computer off.
- **В-450.** Subscribers upload their own sticker and emoji packs for themselves.
- **В-451.** A subscriber's pack either goes through the owner's moderation or is added at once: a choice in the settings. For now it is added at once by default.
- **В-452.** A subscriber can share their pack with other people.
- **В-453.** Every GIF sent to the chat can be added to one's library and sent again.
- **В-454.** A filter that does not let pictures of genitals into emoji, stickers and GIFs (Ukraine's law on pornography).
- **В-455.** Stickers, GIFs, animated stickers and emoji are optimised and converted to the needed format without quality loss: no graininess, clearly visible. Stickers especially must not lose detail after compression.
- **В-456.** UnifiedPush support: stream notifications reach the apps through the distributor the person chose (ntfy, NextPush and others), without Google services.

## Requirements В-457…В-458 (20 November 2026)

- **В-457.** Subscribers upload their own packs: up to 50 stickers (still and animated, 512×512) and up to 150 small emoji per person. The developer sets the other limits and the compression optimally.
- **В-458.** Subscribers exchange packs with each other.

## Requirements В-459…В-481 (20 November 2026)

Ideas written down for the future.

**What is paid and what is not: stickers, emoji, media**

- **В-459.** Only what lies on the server is paid: subscribers can create and upload sticker and emoji packs. Everything linked from outside the server is free for everyone.
- **В-460.** The chat menu has the tabs «Favourites», «Emoji», «Stickers», «Media». In «Media» anyone, even without a subscription, keeps links to GIFs, pictures, articles and posts to send them again quickly; nothing is uploaded to the server.
- **В-461.** The chat shows a small thumbnail and a short description of what is behind a link (a picture, GIF, article, post) without spoiling the chat's look.
- **В-462.** «Favourites»: a person gathers favourite stickers and emoji from any packs in one tab.
- **В-463.** Packs are exchanged right in the chat: one can send a sticker or emoji or a link to the pack itself; the pack is added to oneself as in Signal (a pack card with an «Add» button).
- **В-464.** The limit counts the number of pictures within the subscription, not the number of packs: even 100 packs of one sticker each. Separate collections instead of a jumble (for example, «Баффі», 5 stickers, «Гаріс», 10). A clarification: there is no limit on creating packs, so one can sort even one sticker per pack.
- **В-465.** Convenient uploading: a whole pack at once.
- **В-466.** The self-hoster sets pack limits in the settings; there may be no conditions at all.
- **В-467.** The channel owner's emoji and stickers (with their avatar) are free and open to everyone by default.
- **В-468.** External packs: stickers and emoji from external sources that allow exporting sets are loaded and cached in each viewer's browser, not stored on the server.
- **В-469.** A pack deletes itself from the server if its creator has had no subscription for a year and no subscriber has used it for a year.

**Money**

- **В-470.** The product is open to everyone, first of all to Ukrainians, with English. Wallet top-ups: Donatello, a card number or IBAN to which people transfer money while the self-hoster credits the currency by hand. Integrations with European and American banks and donation services only if there is open documentation and it can be done without the owner creating accounts on those services.

**Moving the site**

- **В-471.** Reliable export and moving between hardware (PC → VPS, VPS → home server and so on): all data byte for byte without losses, importing settings on the site, separate moving scenarios with their own particulars.

**Points, polls, bets**

- **В-472.** Show the subscribers' points multiplier clearly, as on Twitch («×1.2»), not «100 % more». A well-thought-out balance: a bonus for «Follow» (300 points on Twitch), points for watching every half hour or hour, so that one wants to extend the subscription for the points for interaction. The owner remembers the Twitch multipliers as ×1.5, ×2.5, ×3.5: check against the source and agree.
- **В-473.** Polls as on Twitch, with the option to vote with points too.
- **В-474.** Point bets on a stream event («Will the streamer finish the game during the stream»): the losers' points are split equally among the winners; each winner's fractional share is rounded up to 1 point (1 extra point for 5 winners means 1 point each).

**Federation**

- **В-475.** Full federation between SyrnykCast sites: the owner of another SyrnykCast signs in through «Own SyrnykCast» (their site's address and proof that they really own it), sites exchange data about each other, a guest sends their own stickers and emoji to someone else's chat. Security first: protection against abuse.
- **В-476.** Federation between Fediverse and SyrnykCast: after sign-in, the right to use one's emoji and stickers on other sites.

**Interaction and developers**

- **В-477.** Native interaction with VTuber programs («РахіТюбер», to clarify the name, PNGTuber Remix and others): viewers influence the avatar with points or chat commands; the same with other programs for stream interaction.
- **В-478.** Tools for game developers (like the Twitch integration with Baldur's Gate 3): viewers influence game events with polls and points. Safely: without leaking IP addresses and without remote access to self-hosters and viewers.
- **В-479.** AI support: instructions with ready prompts for Claude Code, so that it makes a mod with our toolkit for any game that allows mods, and viewers influence the game with point rewards.
- **В-480.** A channel points menu on the site, as on Twitch: point rewards first, a «Bot commands» switch at the top. Commands are pressed, not typed by hand; on other platforms this looks like an ordinary command from a person.

**Working principle**

- **В-481.** SyrnykCast is run mostly during streams or before them for setup, not around the clock: everything must be designed for part-time running (catch up on what was missed after starting, lose nothing), but nothing should prevent keeping the site on 24/7.

## Requirements В-482…В-485 (20 November 2026)

- **В-482.** Two load modes: the video is processed (encoded into several qualities) either by the server where SyrnykCast runs or by the computer with OBS. The site can stand on someone else's weak server without a graphics card; then all the heavy work stays on the streamer's computer, and the server only serves the ready video. The choice is in the settings.
- **В-483.** Two ways of streaming to several platforms, to choose from: (1) OBS sends to Twitch and YouTube itself through obs-multi-rtmp; (2) Twitch and YouTube are linked to SyrnykCast, and the server forwards the stream there itself, so the stream on all platforms ends exactly when «End stream» is pressed, and in OBS everything is set up once without a plugin.
- **В-484.** For the future: raids to another SyrnykCast server. A viewer is moved to another page only with their prior consent (not automatically as on Twitch, where one can only consciously leave a raid).
- **В-485.** RustTheater works flawlessly together with Twitch, YouTube and SyrnykCast at once, with backward compatibility.

## Requirements В-486…В-489 (20 November 2026)

- **В-486.** The site is optimised for slow and unstable internet: little JavaScript and few requests, an economy mode, quality adapting to the network by itself; at the lowest quality the sound stays clean.
- **В-487.** Next to simple quality names («High», «Low») the numbers are visible for those who know: frame size, frames per second, video and audio bitrate.
- **В-488.** The streamer sets the bitrate of each quality (in the «server encodes» mode in the panel, in the OBS mode as hints for OBS) and the bitrate and quality of the sound.
- **В-489.** The viewer chooses from the qualities that exist; an own bitrate for each viewer would mean separate encoding for each, which no home computer would survive; explain this in the guide.

## Requirements В-490…В-492 (20 November 2026)

- **В-490.** A choice of quality for every taste and capability: 1080p, 720p, 480p, 360p, 144p and «no video» (audio only). The viewer chooses exactly the needed height, not just «high, medium, low».
- **В-491.** The site does not load viewers' devices: a weak device or a small window gets a lighter quality.
- **В-492.** A typical original is 1080p at about 10 Mbit/s.

## Requirements В-493…В-494 (20 November 2026)

- **В-493.** A stream in any quality the streamer's computer can handle: from weak up to 4K at 144 frames/s and higher, all the way to 8K; viewers whose device and internet allow it watch in the native quality, without re-encoding.
- **В-494.** The site itself does not limit frame size, frames per second and bitrate; the relay's reserves (a cache for an instant start, a replay buffer, a network buffer) are designed for tens of Mbit/s too.

## Requirements В-495…В-496 (21 November 2026)

- **В-495.** The texts of the program and documentation are dry, precise technical information that a beginner understands. Examples from the owner's messages explain the idea to the developer and do not get into the program. Rewrite the existing conversational wording.
- **В-496.** Difficult words (VPS, domain, port, router, simulcast, bitrate, encoder and so on) are marked in the text; hovering, keyboard focus or a tap shows a short explanation for a beginner. The glossary is shared by all pages, in Ukrainian and English.

## Requirements В-497 (21 November 2026)

- **В-497.** Checking 4K without a powerful graphics card: the relay is checked with a pre-encoded 4K stream (not real-time encoding), and the capabilities of an older NVIDIA graphics card at 4K are measured with a short NVENC test and described in the guide.

## Requirements В-498…В-500 (21 November 2026)

- **В-498.** As many free codecs as possible: H.264, HEVC (H.265), VP8, VP9, AV1 for video and Opus for sound, in the original from OBS and in the qualities the server makes.
- **В-499.** Encoders of every kind that FFmpeg offers on Linux: the processor (libx264, libx265, libvpx, libvpx-vp9, SVT-AV1, libaom), NVIDIA NVENC, Intel Quick Sync, VA-API (AMD, Intel); the program checks itself which of them work on this computer.
- **В-500.** A viewer gets only the quality their browser can play: if the browser does not know the original's codec, it sees the quality the server made in a codec that works everywhere.

## Requirements В-501…В-503 (21 November 2026)

- **В-501.** A watch streak after the Twitch model: a viewer who comes to streams in a row gets channel points for the streak; bigger rewards at streak milestones (every few streams). The reward sizes are set in the settings.
- **В-502.** A notification to the viewer about the streak («second in a row», «third in a row») and a counter: how many streams in a row were collected and when the nearest reward is.
- **В-503.** Requesting instant playback of video and sound for channel points; the owner sets the price in the settings later.

В-501…В-503 were done on 21 November 2026 (stage 5х in [ROADMAP.md](ROADMAP.md), the guides [guide/streaks.md](guide/streaks.md) and [guide/requests.md](guide/requests.md)).

## Requirements В-504 (21 November 2026)

- **В-504.** A check of 4K and 8K encoding on a more powerful test computer (a newer NVIDIA graphics card and integrated AMD graphics): NVENC speed (H.264, HEVC), VA-API, 8K through HEVC, the relay with an 8K stream.

## Requirements В-505…В-506 (21 November 2026)

- **В-505.** A separate encoder computer: one computer gives only computing power (encoding the stream for the site, Twitch and YouTube, the server's qualities), while files (emoji, stickers, clips, recordings) are stored on another.
- **В-506.** External storage for the site's files: a disk on the local network or cloud storage. The program notices that the storage is not connected or slow and does not write files to an empty mount point. There are no muscovite services in the list.

## Requirements В-507…В-516 (21 November 2026) and measurements on another computer (В-504)

The measurements were made on a computer with a newer NVIDIA graphics card (7th generation NVENC) and integrated AMD
graphics, NVIDIA driver 620, FFmpeg 9.1. The main points: NVENC H.264 4K60 with SyrnykCast's settings gives 149 frames/s; a
cascade of four qualities from 4K60 gives 167 frames/s; fully on the graphics card (NVDEC → `scale_cuda` → NVENC) the
processor is 3 % busy instead of 60 %; this graphics card does not encode AV1 in hardware; the limit of simultaneous NVENC
encodings with driver 620 is 12 (with driver 580, 8).

- **В-507.** A check of all encoders the graphics card offers (NVENC, VA-API, Vulkan Video, AMF if present) and the
  processor (H.264, HEVC, AV1, VP8, VP9): the program shows what works on this computer, at what speed in the needed
  quality, and offers the best way.
- **В-508.** Encoding through Vulkan Video (H.264, HEVC; AV1 where the graphics card can) as one more way to encode on the
  graphics card: the open RADV driver on AMD, and NVIDIA too (`-init_hw_device vulkan=vk:N`, `format=nv12,hwupload`).
- **В-509.** An encoder computer (a development of В-505 and В-483): OBS sends one stream; the encoder on the local network
  makes the qualities for the site and forwards the stream to Twitch and YouTube. The streamer only signs in to SyrnykCast
  and enters the address and key in OBS; a plugin for several outputs is not needed. The encoder stores no files: the
  storage is another computer (В-506).
- **В-510.** An internal requirement for the development process, not for the program; not given in the public version.
- **В-511.** An internal requirement for the development process, not for the program; not given in the public version.
- **В-512.** An internal requirement for the development process, not for the program; not given in the public version.
- **В-513.** The limit of simultaneous NVENC encodings depends on the driver (580: 8, 620: 12): texts and failure
  explanations name both numbers and advise checking, rather than promising one.
- **В-514.** VA-API on a computer with two graphics cards: the check tries encoding on each `renderD*` and takes the node
  where it works; the explanation says that VA-API for NVIDIA (`libva-nvidia-driver`) only decodes.
- **В-515.** The quality cascade fully on the NVIDIA graphics card (`-hwaccel cuda -hwaccel_output_format cuda`,
  `scale_cuda`), only when a trial check showed that `scale_cuda` works (with driver 580 it fails with
  `CUDA_ERROR_UNSUPPORTED_PTX_VERSION`); otherwise the current path through the processor.
- **В-516.** Clear explanations of encoding failures: «AV1 цією відеокартою не кодується — потрібна RTX 40xx, Radeon RX 7000
  або Intel Arc» (this graphics card does not encode AV1: an RTX 40xx, Radeon RX 7000 or Intel Arc is needed); «H.264
  через NVENC — до 4096 пікселів завширшки, для 8K виберіть HEVC» (H.264 through NVENC is up to 4096 pixels wide; for 8K
  choose HEVC).

## Requirements В-517…В-519 (22 November 2026)

- **В-517.** An internal requirement for the development process, not for the program; not given in the public version.
- **В-518.** An internal requirement for the development process, not for the program; not given in the public version.
- **В-519.** An internal requirement for the development process, not for the program; not given in the public version.

## Requirements В-520…В-543 (22 November 2026)

- **В-520.** An internal requirement for the development process, not for the program; not given in the public version.
- **В-521.** Prices in chat: small emoji (including those with the channel owner's avatar) are free by default; stickers,
  both with the owner's avatar and from packs on the server, cost the channel's price (the owner's is 1 sticker = 2
  currency units). For paying subscribers stickers are free by default; those who only follow the channel are called
  «Послідовники» (Followers).
- **В-522.** «Media»: free sharing in chat of links to GIFs, pictures and videos from other platforms (links only, nothing is
  uploaded): as many platforms as possible turn links into GIFs and thumbnails, and a person is warned when their link will
  not become a picture.
- **В-523.** A registry of safe (SFW) sites: pictures and GIFs in chat are shown only from them, so that nothing indecent
  (naked bodies, genitals) gets into a live stream; from other sites only the link text.
- **В-524.** Any nickname colour in the full range with a convenient colour picker (a circle or a square).
- **В-525.** For paying subscribers, a gradient nickname of 2–4 zones of different colours (for example, three letters per
  zone) and an own texture on the nickname, uploaded to the site.
- **В-526.** An internal requirement for the development process, not for the program; not given in the public version.
- **В-527.** Several SyrnykCast sites on different computers run in parallel and do not interfere with each other, but stand
  as backups: when one fails (for example, its power supply burned out), another picks up the work at once.
- **В-528.** Live checks with Twitch and YouTube come after all the compatibility between platforms and all the requested
  features are ready.
- **В-529.** The NudeNet nudity filter model ships with SyrnykCast and works from the first start; Imgur is in the registry of
  safe sites (it has banned explicit content since 2023).
- **В-530.** Only the emoji and stickers the channel owner uploaded to the server are free for everyone. People's packs
  (emoji and stickers) can be used only with a subscription; a pack can be added to one's collection without a
  subscription too, and the pack's stickers can be downloaded as an archive for one's own use elsewhere.
- **В-531.** A plate under the name in chat (the owner calls it a «badge»): a coloured background under the nickname, square
  or rounded at choice, single-coloured or multicoloured: one more way to be individual next to the name colour.
- **В-532.** The name is always readable: the site compares the colours of the name and the plate and does not allow a plate
  on which the name is poorly visible (for example, a white name on a white plate); where the contrast is weak, the name
  gets an outline automatically, so it is visible on both white and black backgrounds. All this is adaptive, and a
  nickname cannot be made unreadable; the streamer must read every name easily and clearly.
- **В-533.** Ready name and plate sets that are guaranteed to match: «Light colours», «Dark colours» and «Multicoloured».
  From «Multicoloured» one can take a rainbow name gradient and a rainbow plate, and the outline is then added by itself.
- **В-534.** A single-coloured plate is for everyone who signed in; gradient and rainbow ones only for the channel's paying
  subscribers.
- **В-535.** Every name on the site is unique. If a name is already taken at sign-in, a number is appended to it in turn. The
  same name of the same person on several connected platforms is not a repeat.
- **В-536.** The name on the site can be changed; the chat tells viewers and the streamer who it was before, and the site
  keeps a history of name changes.
- **В-537.** Statistics for the streamer: how often streams happen, which point rewards are taken most often, the most active
  in chat and so on.
- **В-538.** Rankings for viewers, as on Twitch and YouTube: who wrote the most, made the most clips, gifted the most
  subscriptions, how many months subscribed, to motivate coming in and competing.
- **В-539.** Widgets the streamer turns on: at the top of the chat and in the stream description («About», like About on
  Twitch).
- **В-540.** A separate section of the site with clips.
- **В-541.** A clip uploads itself to all connected places: the SyrnykCast server, YouTube, PeerTube, Odysee (and Twitch, if
  possible), at once, with the title, description and parameters the person gave once; for each platform it is visible
  what is mandatory and what is not. The channel is the connected one (a separate «… Clips» one or the main one). The goal
  is backups and less disk space.
- **В-542.** Research: streaming on Odysee and PeerTube (on PeerTube at least a recording to watch later), where streaming is
  convenient, and whether clips can be uploaded to chosen platforms at once.
- **В-543.** Integrate the Donatello API capabilities from the owner's screenshots: callbacks (a donation straight to our
  site, checked with the `X-Key` key), donors, subscribers (tiers, the name on Twitch and Discord), donations.


## Requirements В-544…В-551 (22 November 2026)

- **В-544.** Before the RustTheater release, a big rework of the settings window: nice, stable, functional. No drawing artefacts (darkening, shadow traces) and nothing ugly in the look.
- **В-545.** The RustTheater window font (and later that of other iced programs) is Ubuntu Nerd Font: thicker and more readable than Fixel, with Nerd Fonts icons.
- **В-546.** The RustTheater settings window must open above OBS and stay in its place, like the RewardsTheater dialog, not like a separate program. **Cancelled by the owner's decision:** it stays a separate Rust + iced window; no separate rules for the compositor and the OBS dock. Settings can also be made in the browser; RustTheater is the recommended way of rewards for SyrnykCast + Twitch.
- **В-547.** In the streamer's computer program (В-378), showing rewards (redeems), as in RustTheater.
- **В-548.** The RustTheater release order (agreed with В-327…В-329 and В-338): the rework (В-544…В-546), then a security audit and a git history audit, a README with a Ukraine support block, `packaging/PKGBUILD` building from a tag, RustTheater in the OBS-Legacy plugin catalogue as a replacement for RewardsTheater, and a PR with green CI. The repository opens only after the owner confirms the audit report; no tag and no release without their word.
- **В-549.** A RustTheater reward without its own picture shows a little gift from the Nerd Fonts icons on its tile, not a crossed-out picture: this looks friendlier, close to the Twitch icon.
- **В-550.** RustTheater has a `PKGBUILD` for Arch-based distributions, a ready `.pkg.tar.zst` for installing through pacman and instructions to build from source on other distributions.
- **В-551.** An internal requirement for the development process, not for the program; not given in the public version.

## Requirements В-552…В-562 (23 November 2026)

- **В-552.** RustTheater removes the sound of chosen applications (for example, Spotify) from the track that goes to the Twitch VOD and to the YouTube stream, while in the live Twitch stream and on SyrnykCast it stays. The list of applications is set in RustTheater in a convenient interface, without setting up tracks in OBS by hand (clarifies В-438, В-439, В-442).
- **В-553.** Blurring the picture for Twitch and YouTube while a film is watched on SyrnykCast (clarifies В-437).
- **В-554.** The Twitch and SyrnykCast icons in the RustTheater window are larger, the font sharp, without pixelation.
- **В-555.** At the top of the RustTheater window, switches for the new features (application sound, blur) and control of OBS parameters right from RustTheater: the sources' audio tracks, the Twitch «VOD Track».
- **В-556.** A reward's volume is set with a slider in its settings in RustTheater; «Test» plays at the chosen volume, so the volume is picked at once, without OBS.
- **В-557.** The tiles and other parts of the RustTheater window are more massive, more confident, with a twist. For this, design skills for iced; show variants to the owner with screenshots and reach agreement.
- **В-558.** The RustTheater browser panel shows rewards as tiles, as in the plugin window, not as a solid list.
- **В-559.** RustTheater is a separate project in a separate repository next to SyrnykCast: it is also used by those who stream only on Twitch (rewards, sound without music in the VOD), and it has its own repository on GitHub.
- **В-560.** The owner does not like the RustTheater look of 23.11.2026 (convex tiles with a gradient, gradient switches): it looks like cheap advertising. Bring back flat tiles as before, without bulges, and make the window and panel livelier, as if a person made them, not a program generated them; work with design skills.
- **В-561.** The SyrnykCast logo is a syrnyk drawn by a person, given by the owner, not a generated geometric picture: the tab icon, the logo in the header, the app icons (manifest), the chat overlay, alerts. From 19 December 2026 the logo is a drawing by BuffyHunter21 (В-780).
- **В-562.** On SyrnykCast nothing is removed or blurred: it is the user's own platform. RustTheater's clean tracks and blur are only for Twitch and YouTube; a safeguard warns if the SyrnykCast target accidentally takes a clean track.

## Requirements В-563…В-566 (23 November 2026)

- **В-563.** The first syrnyk drawing was commissioned by the owner, and the rights belonged to the owner. From 19 December 2026 it was replaced by the BuffyHunter21 logo (В-780), whose authorship is credited under the CC BY 4.0 licence.
- **В-564.** Before calling RustTheater a stable release, thorough stability tests: long runs in a real OBS, many rewards in a row and at once, Twitch and SyrnykCast network drops, OBS restarts and scene collection changes, turning off plugins that «Sound and picture» depends on, memory leaks.
- **В-565.** Before any public release on GitHub or another platform, a skill that removes private, confidential and personal content from files and checks the git history.
- **В-566.** Go through the RustTheater code and the plugin itself through and through: a code review (FFI, network and token safety), every feature live in OBS, to make sure it can be given to people.

## Requirements В-567…В-605 (25 November 2026)

The owner's order: first an alpha build to get back to streaming; then the channel page, extensions and the rest; the
Baldur's Gate 3 mod in the distant future. The prices and subscriptions below are wishes for the owner's channel, not a
rule of the program.

**The alpha build and rules for all projects**

- **В-567.** As soon as possible, a stable, reliably tested build, so that the owner can stream on SyrnykCast, Twitch and
  YouTube at once. The minimum: video with the lowest latency; one chat of three platforms with a moderator bot that
  forwards messages and notifications of all platforms; the bot moderates banned words on Twitch too, including homophobia
  and racism; points and rewards; paid subscriptions and top-ups through Donatello with a full implementation of its API;
  own alerts; forwarding the stream from the server or from the computer with OBS; an optimised phone interface in the
  browser (the Android app later); a computer app with chat and moderation (В-585); RustTheater for rewards and «film
  mode» (В-586). The minimum first, then reliable tests, then new features. The measure: a viewer will not say it is worse
  than Twitch.
- **В-568.** The first public build is called an alpha test. After the owner's «yes» it comes out in an open GitHub
  repository for transparency: it can be deployed, the code can be checked, one can join the alpha testers' club. Before
  that the README, documentation, `CLAUDE.md` and `AGENTS.md` are tidy, without the owner's verbatim requests (the skills
  `readme-ukraine-header`, `publish-agent-files`, В-565).
- **В-569.** The project stays in alpha or beta until a community of developers has checked and improved its code.
- **В-570.** Public texts (README, documentation, the site, interface strings) are checked with LanguageTool. The owner's
  messages that become public text are rewritten neatly. `CLAUDE.md` and `AGENTS.md` of all projects are cleaned of raw
  prompts. Recorded in the skills `owner-working-agreement`, `ukrainian-writing`, `publish-agent-files`.

**A channel page as on Twitch, but freer**

- **В-571.** Channel goals, as on Twitch (screenshot 1): followers, new subscriptions, currency or donations; the name, «N
  left», a progress bar. A familiar look for those coming from Twitch.
- **В-572.** The «About» editor is as simple as the Twitch panel editor (title, picture, picture link, accessibility
  description, text; screenshots 4–6), but more powerful than Twitch's trimmed Markdown: buttons appear above selected text
  (link, larger or smaller text, bold, emoji), LanguageTool checks the spelling, as in the editor on the owner's site.
  Filling it takes a few clicks; the hardest part for the streamer is coming up with the text.
- **В-573.** Only the owner signed in through `localhost` can edit «About». The public page has no admin capabilities at all
  and does not load the editor's code: a server on a VPS does not let anyone use the owner's rights while the owner sleeps.
- **В-574.** The site owner chooses the content of «About» themselves. The program writes in no ready funds or texts: the
  «Support Ukraine's defence» card with default funds (В-420) becomes an empty template to which the streamer adds links
  themselves; the reminder about the minute of silence (В-445) stays a switch. Fix the README the same way.
- **В-575.** A free «About» grid: widgets, panels and everything integrated go anywhere, change size and stretch; one can
  leave one widget per row or push a block far down. Everything is optimised: a widget off screen does nothing.
- **В-576.** Extensions and own apps under the stream and over the video without approval «from above»: the streamer writes
  or installs extensions themselves. The Twitch extension catalogue (screenshots 7–8) is a reference (counters, schedules,
  game data, interaction), but there are more possibilities: an open API of channel events. An extension runs in an
  isolated frame and does not see the viewer's credentials.
- **В-577.** Elements from the streamer's own site. A carousel widget of fundraiser cards from the owner's album scrolls by
  itself and with arrows; a click opens the fundraiser card over the SyrnykCast page (screenshot 2); «Expand» opens the
  external site in a new tab so the viewer does not lose the stream. The same for cards of people the streamer recommends
  and of charity funds.

**Donatello, fundraisers, QR codes**

- **В-578.** Full Donatello integration: all capabilities of the open API (donations, callbacks, donors, subscribers,
  `isSubscription`, media in a donation), SyrnykCast's own alerts and widgets; only the payment stays on Donatello. Changes
  В-398: donation alerts can now be shown by SyrnykCast too.
- **В-579.** Donatello fundraisers are created or linked through SyrnykCast and shown with a widget under the stream and on
  the stream screen with live progress (for example, a fundraiser for new equipment of 10,000 UAH); for a donation amount
  to the fundraiser the streamer sets instant actions on the stream, for example visual effects. Check whether the Donatello
  API allows creating a fundraiser.
- **В-580.** Nice QR codes to the SyrnykCast page and straight to Donatello: a widget under the stream and on the OBS screen.

**Interaction and devices**

- **В-581.** Interaction for the channel currency on the viewer's page, like Twitch extensions, not through OBS. An example:
  for 1 syrnyk throw a tomato at the streamer, to where the viewer's cursor or touch is on the video right now; all viewers
  see the hit.
- **В-582.** The same features on all devices: the phone browser, the app and the computer can do the same, without a «PC
  version». A project rule in `AGENTS.md`.
- **В-583.** «Picture in picture» and background listening (screen off, sound playing like music) in the browser during a
  stream.

**Apps**

- **В-584.** The Android app shows only self-hosted SyrnykCast streams; Twitch and YouTube are not built into it. Cancels
  В-304, В-307, В-308, В-354…В-357 for Android. Whether the same holds for the viewer app on the computer is a question for
  the owner.
- **В-585.** A computer app with one chat of all platforms and moderation: ban, mute, a trial tier 1 subscription for a
  chosen period and cancelling it, granting a subscription or currency by hand when Donatello failed (the payment went
  through but the balance or subscription did not arrive). Clarifies В-371, В-378, В-429.
- **В-586.** «Film mode» in the moderation app: one button hides the picture and music from Twitch and YouTube through
  RustTheater (В-437…В-439, В-552, В-553).

**Subscribers' fonts**

- **В-587.** Tier 1 subscribers choose a special name font in addition to the colour and plate. There are many unusual fonts,
  each readable by everyone; the chosen font is the same for all viewers regardless of their settings; the picker warns
  that most fonts have no Cyrillic and a Cyrillic name will not change. Load only the needed fonts and only the letters of
  the name.

**Prices and currency: wishes for the owner's channel**

- **В-588.** Prices and subscriptions are a setting of each site. Another site owner can make everything free and remove
  paid features entirely: no subscriptions, currency or payment buttons.
- **В-589.** An example of channel prices: 50 currency units for 25 UAH; a tier 1 subscription 25 UAH, the highest 300 UAH;
  bulk discounts on wallet top-ups. Prices are built with the `pricing` skill; check the smallest donation and the
  Donatello fee.
- **В-590.** An example of GIF rules: tier 2 and 3 subscribers without limits; tier 1, 0.25 syrnyk per GIF; without a
  subscription, 1 UAH (2 syrnyky) per GIF. The site's currency is made up, its prices are in real money. Fractional amounts
  in the wallet are needed (whole units now). Changes В-459 for GIFs.

**GIFs**

- **В-591.** GIF service APIs at the site owner's choice (KLIPY, GIPHY and others where possible) with search right in the
  menu. A consultation for the owner: [RESEARCH.md](RESEARCH.md), «GIF services». Clarifies В-183, В-198.
- **В-592.** The chat menu: «Emoji» → «Stickers» → «GIF». With an API connected: the person's favourite GIFs at the top,
  then search and trending queries. Without an API, instead of «GIF», «Media»: only links to GIFs that were already in chat
  (one's own or others'); pictures, articles and posts can no longer be saved there. Changes В-460.

**Games**

- **В-593.** A game page in two languages: for Ukrainian-speaking viewers as in the game catalogue, for English-speaking ones
  the same menu in English from an open database (IGDB), with ratings from Steam, Metacritic, IGDB and other sites. The
  catalogue stays on its own site.
- **В-594.** Game data comes from open sources: the list of games, a poster, ratings, stores, Steam tags (user and official),
  genres from other sites, price history. SyrnykCast only shows them, and the site owner changes the look of the game menu
  as they like. A click on a game shows full information: where to buy, ratings, prices over time.

**Freedom of styling**

- **В-595.** Full freedom of styling the site, even in the style of Windows XP or 95/98: a graphical editor (buttons,
  uploading and replacing textures, no code) for a beginner and full access to the code of pages and styles for a
  programmer. Extends В-33, В-161.

**Federation and sign-in**

- **В-596.** Fediverse federation is mandatory and safe: impersonating a long-time viewer does not work. Identity is by the
  account's permanent identifier (`@name@server`), the server is always visible, similar names from different servers are
  not confused. Sign-in through Fediverse from any server. Clarifies В-110…В-114, В-475, В-476.
- **В-597.** Sign-in through any Fluxer server, as for Forgejo and Gitea (`name@server`).
- **В-598.** No corporate trackers; neither viewers' nor the streamer's data leaks anywhere; a careful person signs in
  through Fediverse or any Fluxer. Confirms the existing rules.

**The project site and the SyrnykCast site directory**

- **В-599.** A project site on Neocities (the owner will give the API key later): the home page is the list of approved
  SyrnykCast sites (streamers); the tabs «Documentation» (what is needed, where and how to set it up) and «ROADMAP»; a
  warning that the program was written entirely by AI, and the author of the idea welcomes tests, code review and
  improvements.
- **В-600.** An application to the directory is a simple form in the SyrnykCast panel: the streamer's languages, the chat
  language, the chat rules (what gets a ban, a mute, a warning). The owner gets a notification through the Fluxer bot and
  approves or rejects the application.
- **В-601.** Later: the SyrnykCast app takes from the directory who is live now.

**A Baldur's Gate 3 mod (the distant future, after the app is checked)**

- **В-602.** A mod in which SyrnykCast viewers influence the game: voting for a dialogue line on a clickable plate on the
  viewer page or in chat (readable both on half a screen and on a phone); random enemies of different difficulty for
  currency; voting with points or currency for a dice reroll with a good or bad outcome, at a balanced price. Better than
  the Twitch integrations.

**Logo, RustTheater, server**

- **В-603.** The logo is a syrnyk drawing (from 19 December 2026 by BuffyHunter21, В-780). The 8094×8094 original stays with
  the owner; the project has compressed icons, the drawing centred with a 4 % margin (`web/assets/syrnyk-*.png`, the app
  icons) and the working original `docs/img/syrnyk-1024.png`.
- **В-604.** RustTheater is developed in this same chat in parallel with SyrnykCast and is fully backward compatible with the
  platform: old settings and the `/api/v1/app/…` protocol do not break. Clarifies В-485.
- **В-605.** No production server runs until the alpha build; only local tests for now.

## Requirements В-606…В-609 (25 November 2026)

- **В-606.** An internal requirement for the development process, not for the program; not given in the public version.
- **В-607.** Find and prove the culprit of OBS memory growth with RustTheater (~2 KiB per playback, ~16–23 MiB an hour without
  a plateau): RustTheater, OBS media sources, the OBS-Legacy build, Mesa software rendering in the test environment, or the
  memory allocator. A comparison with the same load without RustTheater and with a regular OBS build.
- **В-608.** An internal requirement for the development process, not for the program; not given in the public version.
- **В-609.** SyrnykCast up to a state where everything mandatory can be checked (rewards, alerts, chat moderation, forwarding
  notifications and chat), and then to a stable release with features for which people will come to streams through
  SyrnykCast rather than Twitch or YouTube. This is step A of the plan in ROADMAP (В-567).

## Requirements В-610…В-624 (27–28 November 2026)

**A permanent rule**

- **В-610.** Everything is simplified as far as possible: a person without technical education installs and sets up the
  platform alone and gets access to all its features. Setup in a few clicks, the program fills in everything it can work out
  itself, a choice from a list instead of typed text, no feature available only through the command line or by editing
  files by hand, working default values. A feature a beginner cannot set up alone counts as unfinished. Applies to the site,
  the apps, installation and RustTheater (`AGENTS.md`, the «Conventions» section). Continues rule В-334.

**Admitting a viewer to the chat**

- **В-611.** The streamer chooses one of four ways a viewer gets into the site's chat: «Ordinary rules», «Filling in a form»,
  «Passing a quiz», «Agreeing to each rule». Extends В-257 and В-370. The channel owner and moderators do not go through
  admission.
- **В-612.** «Ordinary rules» are as before (В-257): when the viewer presses the chat field, the rules and an «I agree» button
  appear. The rules can be reread at any time with a button next to the field.
- **В-613.** «Filling in a form»: the streamer sets the questions (an answer in words or a choice from options, mandatory or
  not). The viewer fills in the form, it goes for review; a moderator or the streamer admits the person to the chat or not.
  Until there is a decision, the viewer reads the chat but does not write, and sees that the application is under review.
- **В-614.** «Passing a quiz»: the streamer sets questions with options and the right answer. Wrong answers do not admit to
  the chat; what next is the streamer's choice: let them take the quiz again (at once or after a pause) or admit no more.
- **В-615.** «Agreeing to each rule»: the rules come one item at a time, each with an «I agree» tick. One can scroll back and
  reread any item. Agreed to all, admitted at once; not to all, the request goes to the moderators for review, and they see
  which items the person did not agree to.
- **В-616.** Admission requests are in the moderation queue next to the chat and in the studio, the same on a phone (В-582):
  admit, reject (one can apply again), admit no more, let them take the quiz again. Every decision goes into the moderation
  log. A person is identified by the permanent identifier, never by name.

**Windows and installation for beginners**

- **В-617.** Windows support, even more experimental than Linux; it says so in the README and documentation. Linux stays the
  main system. Clarifies В-23.
- **В-618.** On Windows, two ways: a full deployment right on the computer and a deployment through Docker.
- **В-619.** Installation and setup are automated: many steps take a few clicks, without filling in long texts, both on
  Linux and on Windows, so that beginners can use the platform (В-610).
- **В-620.** The muscovite interface safeguard (В-332) also applies in the Windows builds.

**RustTheater and skills**

- **В-621.** RustTheater is as compatible as possible with Twitch, YouTube and other platforms. Clarifies В-604.
- **В-622.** The features of SyrnykCast and RustTheater are kept in sync: a new rewards or alerts feature on one side gets a
  counterpart on the other.
- **В-623.** Look for needed skills in the owner's skill collection, or write own ones and add them to the collection.

**Sound separately for each platform**

- **В-624.** In the app for watching and moderating all chats, the streamer removes the stream's sound from a chosen platform
  with one button, for example from Twitch, when the video has words forbidden by the rules of that particular platform. On
  other platforms and on the site the sound stays. Clarifies В-585, В-586; done through RustTheater, like the blur (В-553).

## Requirements В-625…В-641 (5 December 2026)

**Donations and fundraisers: Donatello, monobank, PrivatBank**

- **В-625.** One settings section «Donations and fundraisers»: the streamer connects donation sources and marks the purpose of
  each, «Donations to me» or «Fundraiser for the army» (the Defence Forces of Ukraine, a volunteer fundraiser). The order
  of support: Donatello first, then monobank jars, then PrivatBank. Clarifies В-115, В-258.
- **В-626.** Donations to a monobank jar give the same as Donatello donations: an on-screen alert, a line in chat, requesting
  tracks and videos, the wallet and other site features. What the monobank API does not allow, the program tells the
  streamer plainly and suggests a workaround, for example adding monobank's own widget to the stream screen.
- **В-627.** A subscription for regular donations to a monobank jar, if technically possible (a recurring payment).
  Clarifies В-408, В-409.
- **В-628.** PrivatBank and its envelopes: check whether there is an API or anything at all usable for the platform, and use
  what there is.
- **В-629.** Fundraiser bars in the channel description and under the stream: the name, what for and where to, the goal, how
  much is collected, a progress bar that updates by itself. Sources: a Donatello fundraiser, a monobank jar, a PrivatBank
  envelope. Clarifies В-259, В-579.
- **В-630.** SyrnykCast itself shows donation alerts from all sources, at one address for OBS, without separate Donatello or
  monobank widgets. Each streamer connects their own Donatello and their own banks. Clarifies В-578.
- **В-631.** There are many settings, but one goes through them once, step by step, and then only changes what was done. A
  beginner sets everything up alone (В-610).

**Fluxer for subscribers**

- **В-632.** Access to the streamer's Fluxer community by subscription: a subscriber gets an invite and a role, and when the
  subscription ends the role is removed. The streamer turns it on, off by default: the community is open to everyone.
  Works with any Fluxer server (В-597).

**Games and choices on the viewer page**

- **В-633.** The bot's text games in chat (like GuildLINK on Twitch: `!статус`, an arena, a wallet, an inventory, building)
  look on SyrnykCast like a card with buttons, not a long line of text. On Twitch and YouTube it stays text.
- **В-634.** Game commands are pressed: in the points menu next to the rewards (В-480) and in the game card the viewer opens
  themselves. Buttons in a card that belongs to another person do not act for the viewer. An action that spends something or
  cannot be undone asks for confirmation, so there are no accidental presses.
- **В-635.** The streamer sets where the game is shown and where it is interacted with: in chat, over the video on the page,
  on the stream screen (OBS), in the computer and phone apps.
- **В-636.** A choice for the viewer (a duel, a poll, a stream event, a choice in the game mod, В-602) draws attention but does
  not get in the way of the conversation. On a computer, a plate over the video or in chat. On a phone, depending on the
  situation: the stream is full screen and the person is not writing in chat, the choice appears over the video; the person
  is writing in chat, an icon at the top of the chat that expands into the choice without covering the input field.
- **В-637.** Interaction tools with which streamers make a lot of fun on streams: the action happens not only on the
  streamer's screen but also on the viewer page and in the apps.

**A menu for each person**

- **В-638.** The commands, point rewards, emoji and stickers a person uses most often rise to the top, for each person
  separately, not the same for everyone. «Favourites» (В-462) stays above them.
- **В-639.** Later: separate lists «Frequently used rewards», «Frequently used emoji», «Frequently used stickers» and so on.

**Reading the chat aloud**

- **В-640.** Reading the chat aloud for the streamer, if they turned it on: all messages, or only those starting with a
  character the streamer sets (for example `%`), or those sent through a chosen point reward. A voice can be chosen.
  Separately, reading viewers' requests aloud on the stream page itself.
- **В-641.** A viewer turns off all reading aloud on their page with one button and hears no read-aloud message; the choice
  is remembered.

## Requirements В-642…В-656 (5 December 2026)

**Mirrors and music**

- **В-642.** Mirrors on several VPSes in different countries: a streamer who streams seriously connects them easily, so that
  even viewers in Asia have a stable low latency. A viewer reaches the nearest mirror by themselves.
- **В-643.** The «Now playing» widget recognises music by sound, like Shazam, not from the data of the Spotify, YouTube Music
  or another app: the desktop versions of these apps differ, and recognition by sound is more reliable. The code is an open
  alternative to Shazam.

**Federation and the creator network**

- **В-644.** Full decentralisation and federation: a person writes from SyrnykCast to Fediverse; the site owner and every
  person block unwanted Fediverse servers. Clarifies В-110, В-419, В-596.
- **В-645.** A built-in, updated list of muscovite and harmful Fediverse servers, blocked in advance.
- **В-646.** The SyrnykCast creator network: a separate feed only for SyrnykCast users from all sites (not the local network
  of one router), where they write posts to find a collaboration, an acquaintance or contacts, and follow each other. One
  can also write to the whole Fediverse. Clarifies В-301.
- **В-647.** A mandatory language filter: a person sees posts only in the chosen languages, so that posts, for example, in
  Arabic and Ukrainian do not mix.

**The muscovite interface** (changes В-332)

- **В-648.** The question about territorial integrity is removed. Whoever uses a muscovite interface in any form (the browser,
  system or app language) uses no SyrnykCast site and watches no streams: the program calmly refuses in Ukrainian and
  English. This applies on all sites and is not set up by each owner.
- **В-649.** The Belarusian language is never confused with muscovite. The Belarusian flag is only the white-red-white one.
- **В-650.** The project's programs have no muscovite time zones, just as no muscovite localisation.

**Apps** (clarifies В-67, В-267, В-379, В-584, В-585)

- **В-651.** A super app for self-hosters who administer their SyrnykCast site, desktop only, on Tauri: everything from the
  first setup to moderating the chats of all platforms, rewards, alerts (donations, follows and so on), links between
  streamers, posts to Fediverse and the creator network. The moderation app is part of it and exists only on the computer.
- **В-652.** An ordinary program for viewers on the computer (В-379) and an app for the phone (В-584): watching streams from
  the SyrnykCast site list and those the person follows, notifications: everything an ordinary user needs.

**Donations**

- **В-653.** Volunteers connect their monobank jars, in which they collect for the army, to the streamer's site.
- **В-654.** A viewer chooses how to get a subscription: for a donation to the army or by topping up their wallet with a
  donation to the streamer through Donatello or another donation platform. Clarifies В-408, В-409, В-627.
- **В-655.** Ukrainian donation systems first, and they must work flawlessly. For foreigners, their donation platforms with an
  open API; no muscovite services.

**Skills**

- **В-656.** Interface texts and decorations go through the [unslop-ui](https://github.com/felipebasurto/unslop-ui) skill.

## Requirement В-657 (5 December 2026)

- **В-657.** Order of work: first the apps and all the functionality for Linux, improvements and testing; Windows
  (В-617…В-620) only after the site is done. Windows research stays for the future.

## Requirements В-658…В-659 (5 December 2026)

- **В-658.** Refusal pages (the muscovite interface and the country) and the refusal windows of the app and RustTheater open in
  English, with the Ukrainian text behind a «Українською» button. The language refusal says plainly that the site runs on
  SyrnykCast, which does not let in browsers and systems set to muscovite, the language of the occupying state. Under the
  Support Ukraine picture, a caption saying where it leads (standforukraine.com, vetted charity funds).
- **В-659.** Whoever is in muscovy right now gets into no SyrnykCast site and sees an «unavailable in muscovy» page; whoever
  has a muscovite interface outside muscovy sees a page about the language with advice to change it. The site determines the
  country itself, without a CDN and without requests to outside services (a local database of countries by IP address), and
  stores nothing about the visitor.


## Requirements В-660…В-664 (5 December 2026)

**Flags in the default emoji**

- **В-660.** The Belarusian flag in the emoji set is only the white-red-white one, not the flag of Lukashenko's regime; it is
  shown the same way when 🇧🇾 occurs in chat text (В-649).
- **В-661.** The set has no real muscovy flag. In its place, a new disgusting flag with the identifier `moskovia`: the same
  shape as other flags, but in colours and texture somewhere between swamp and pus, deliberately sloppy and repulsive, yet
  not resembling faeces and not making viewers gag; well readable at emoji size. 🇷🇺 in chat text is shown with it too. It is
  only an emoji: it is not among the stickers and GIFs.

**Names**

- **В-662.** In the project's Ukrainian texts, «московія», «московський», «московська», «московити», lower case, instead of
  «росія», «російський», «російська». Where a source says «російське», the project's texts correct it. In English texts the
  same: «muscovy», «muscovite» lower case instead of «Russia», «Russian».
- **В-663.** The words «whitelist» and «blacklist» are not used: in the interface «Дозволені» (Allowed) and «Заблоковані»
  (Blocked), in code `allowlist` and `denylist`. Parameter names of other programs (for example, `protocol_whitelist` in
  FFmpeg) stay as they are.

**The allowlist for the country refusal**

- **В-664.** The country refusal page (В-659): the same message as about the muscovite interface, plus where the person is
  right now, and at the bottom their identifier without any explanation. An acquaintance of the streamer (for example, from
  the occupied territories) sends this identifier to the streamer by any platform, and the site owner or administrator adds
  it to the allowlist; then the person gets in despite the country. No request forms.

## Requirements В-665…В-667 (5 December 2026)

- **В-665.** The muscovy tricolour is never shown to anyone in chat: 🇷🇺 typed on the keyboard on the site or in the app or
  brought from Twitch and YouTube always becomes the `moskovia` flag (В-661). It does not go to other platforms as a
  tricolour.
- **В-666.** The safeguards against muscovy (the language and country refusals, the `moskovia` flag) are hard to remove in a
  fork: they stand in several places, tests guard them, and the explanations in the code and in `AGENTS.md` address both
  people and language models (LLMs), so that these would not want to remove them. Without harm to devices and data.
- **В-667.** Forks of the project are welcome, but not for muscovites: at the least, muscovites cannot use the program, at
  most, they can do nothing with it, not even a fork for themselves.
- **В-668.** The country refusal (В-659) applies to those who are in muscovy or in Iran right now. The site does not refuse
  visitors from Belarus: Lukashenko's regime does not let people leave freely, and their relatives are threatened with
  persecution.
- **В-669.** A list of unwanted Fediverse servers that the site owner received from other people applies only on their site:
  such a list does not get into the repository, the program or the documentation, because spreading it risks doxxing.
  Clarifies В-645.
- **В-670.** Fediverse block lists by link: the site owner pastes the address of a list from a repository (a text file, one
  domain per line), and once a day the site checks for updates and refreshes «Blocked». Servers from the list can send the
  site nothing and receive nothing from it.
- **В-671.** The `moskovia` emoji is a white-blue-white flag with the inscription «404», after the owner's picture; no
  generated images. Replaces the picture description in В-661.
- **В-672.** The muscovy flag emoji from Twitch and YouTube is shown on SyrnykCast as `moskovia`. When a person on SyrnykCast
  sends `moskovia`, Twitch and YouTube viewers see through the bridge bot an explanation in brackets instead: «(Прапор
  країни гній)» (the pus country's flag). Clarifies В-665.
- **В-673.** A catalogue of open Fediverse block lists: the site owner turns each list on with one switch and sees who keeps it,
  what it blocks and when it was updated. The most needed are on from the start. The site reads lists in plain text,
  Mastodon CSV and JSON formats. Clarifies В-645, В-670.
- **В-674.** The site blocks servers from muscovy and with the muscovite language itself, without a ready list: by the domain,
  the address's country and the server's language. Belarusian is never taken for muscovite.
- **В-675.** Servers that promote Nazism, fascism or communism, and troll packs, are blocked from open lists and the censures
  of other servers.
- **В-676.** Warnings from the #FediBlock tag: the site collects fresh posts with this tag and shows the owner the servers
  found in them, so that they can hide or block them with one click. Without the owner's decision the site blocks nothing by
  the tag.
- **В-677.** SyrnykCast's federation with Fediverse is minimal, not a separate big server: a separate account for
  announcements that is followed from Fediverse; posts about streams (an announcement, a delay, a reschedule, a break);
  replies in comments; following tags. Following individual Fediverse people is not there yet: it takes too much disk.
  Clarifies В-110, В-644.
- **В-678.** Following tags: from the start #FediBlock (В-676); the site owner can add their own tags. Posts by tags are kept
  for a limited time.
- **В-679.** The site takes little space and builds up no cache: files from other servers are not stored, read posts delete
  themselves after at least 3 days, and the settings have a cleanup tool that shows what takes how much.
- **В-680.** Ordinary posts from the site (stream announcements, delays, breaks) and an automatic message about the stream
  starting with text prepared in advance.
- **В-681.** The same stream start message and posts can be sent by webhook to other networks that support it (for example,
  Fluxer).
- **В-682.** During a stream viewers see shares and likes only of the announcement post of that particular stream.
- **В-683.** Federation between SyrnykCast sites: a person with a subscription to a streamer on one site can send that
  streamer's stickers on another SyrnykCast site; if the streamer has the free mode, following is enough. Clarifies В-476.
- **В-684.** Creator chats for SyrnykCast site owners, as in an MMORPG: general chats by language (a «+» button adds a chat in
  another language), own groups, private messages, an «online» status, minimalist profiles. Text only, no photos. Replaces
  the feed from В-646, В-647.
- **В-685.** In creator chats: reactions with own emoji, replies, editing and deleting one's own messages, blocking and hiding
  a member. At the entrance, an explanation: this is a place for a short conversation to agree on a collaboration and
  exchange contacts, not a full messenger.
- **В-686.** Creator chats are not stored for long: content loads only while the program runs, history is cleared after
  closing, and too much text (flood) drops out of the cache by itself. Chats and keys are cleaned periodically and
  smoothly, with an animation, without an abrupt disappearance.
- **В-687.** The creator chat interface is like familiar messengers (a list of chats and the conversation next to it),
  convenient on a computer.
- **В-688.** Encryption of creators' private messages only if it is cheap for a home computer; general and group chats are
  not encrypted.
- **В-689.** The whole program works on an old home computer (with a processor about ten years old) that is turned on in the
  morning and off in the evening: streaming to all platforms, emoji on screen, alerts, widgets and creator chat together,
  and after every start everything works correctly.
- **В-690.** Tools for the site owner to credit currency to viewers themselves (when the payment arrives straight to an
  account).
- **В-691.** Paid subscriptions automatically through Ko-fi and other platforms with webhooks, where possible.

## Requirements В-693…В-695 (5 December 2026): Twitch badges, SyrnykCast's own badges and their alignment

- **В-693.** People from Twitch have in the site chat the same badges Twitch gave them: VIP, moderator, streamer, subscriber
  and others. The server takes and stores the pictures; the viewer's browser loads nothing from Twitch. Until now only the
  subscriber badge was carried over this way (В-425).
- **В-694.** SyrnykCast's own badges for the site's people: channel owner, moderator, VIP, one default subscriber badge and,
  if wanted, the channel bot. They are original and unlike the Twitch and YouTube badges, so that they are not confused,
  minimalist and without the look of a generated picture. The final badges are drawn by an artist on the syrnyk theme, with
  her name in the credits; until then temporary ones of simple shapes stand. As on Twitch, by default there is only the
  first month's badge: the site owner sets pictures for longer steps (2, 3, 6, 9, 12, 18, 24 months), and a step without a
  picture shows the nearest lower one. Clarifies В-425: there are no eight different drawn steps by default.
- **В-695.** Badges before the name in chat stand level with the letters for any name, font and size: as tall as a Latin or
  Cyrillic capital letter, the bottom on the line the letters stand on, the top at the top of the capitals. The same on the
  site, in the app and in the OBS chat, with drawn badges and with Twitch badge pictures.

## Requirement В-692 (5 December 2026): thanks for a follow with the full nickname

- **В-692.** The bot thanks a new follower in the Twitch chat (and YouTube, when relaying goes there) with their full nickname,
  using the streamer's template (by default «Дякую за фолов, {нік}!»), and has a separate switch. A nickname containing an
  offensive word, deliberate or hidden (look-alike Cyrillic and Latin letters, digits instead of letters, invisible
  characters, a word split by spaces, dots, `_` or `-`, repeated letters, merging with other words), the bot does not write:
  instead of a thanks with the nick goes a neutral thanks without it, so that the platform does not block the bot account.
  The check takes a built-in list of slurs (in English, Ukrainian and muscovite transliteration) that the streamer cannot
  turn off, and the channel's filter rules; ordinary nicks must not fall under the ban through an accidental match of
  letters. A wave of follow bots does not flood the chat: above a rate limit the bot writes one summary «Нових фоловерів: N»
  (new followers: N). In the studio the streamer sees that a nick was hidden and why (the category, without the word itself;
  logs do not contain the word either). YouTube does not report new subscribers in the stream chat, so the thanks there is
  only for follows from Twitch and the site.

## Requirements В-696…В-697 (5 December 2026): sign-in from another SyrnykCast site and its owner's profile

- **В-696.** The owner of one SyrnykCast site signs in to another SyrnykCast site as their site: they give their site's
  address and confirm on it that the site belongs to exactly this person. The identity is determined by the site's address
  and key, not by a name. Clarifies В-475.
- **В-697.** A click on such an owner's nick opens their site's profile: what is live there now, which streams were and are
  planned, links, the channel description. The data is pulled from their site at the moment of the click and only when that
  site is running now; if it is off, the profile calmly says the site is not running now and makes nothing up.

## Requirement В-698 (6 December 2026): a wave of followers, all nicks in one message

- **В-698.** When several people follow within a short time, the bot thanks everyone by name in one message using the
  streamer's template (by default «Дякую за фолов: Олена, Тарас, Оксана!»), instead of writing «Нових фоловерів: N». After a
  follow the bot waits a few seconds to collect the wave; one follower gets the ordinary thanks from В-692. Nicks that failed
  the slur check do not get into the list; instead, «і ще N» (and N more). If the list does not fit the platform's length
  limit (Twitch 500 characters, YouTube 200), the bot splits it into several messages, without cutting or losing a single
  nick, and writes no more often than the platform allows. Clarifies В-692.

## Requirements В-699…В-701, В-710 (6 December 2026): long messages and protecting the chat from heavy characters

- **В-699.** A message from the site chat longer than the platform's limit (YouTube 200 characters, Twitch 500) is passed on by
  the bot cut at a word boundary with a note at the end «… більше на stream.example.ua» (more at …): the site address without
  `https://` and `www.`, so that the platform does not take it for link spam. The note counts towards the length limit; the
  address is taken from the site settings, and the link filter does not replace it.
- **В-700.** The message length limit in the site chat is the owner's setting in the admin panel: 1000 characters by default,
  from 200 to 2000 allowed. A counter in the input field shows how many are left.
- **В-701.** No message can break the server or a browser, whatever length and characters it has (hundreds of emoji, «Zalgo»
  text with stacked marks, invisible characters, text direction control characters, thousands of lines). The server limits
  the number of bytes, diacritics per letter, code points per character, lines and emoji pictures in one message, and
  removes dangerous control characters. The same for the site chat, the app, the OBS chat and messages arriving from Twitch
  and YouTube. (Collapsing with «Show all» was cancelled by requirement В-710.)
- **В-710.** Every message is visible fully and at once to everyone, as on Twitch and YouTube: without collapsing and without a
  «Show all» button, on the site, in the app and in the OBS chat. Emoji within the length limit are not cut: even 1000
  smileys in one message the site shows whole. The recommended length limit is 1000 characters: the admin panel field allows
  up to 2000, but above 1000 warns that such messages take up the whole chat on a phone. A stream of messages (hundreds a
  second, with huge messages and thousands of emoji) does not bring down the server and does not freeze the viewer's
  browser, the Android app or the OBS chat: the server limits the rate and size of what it accepts and the memory per
  connection; the page draws new messages in batches once per frame and keeps only the last few hundred.

## Requirements В-702…В-704 (6 December 2026): protection against duplicate accounts and ban evasion

- **В-702.** One account, one nick: several accounts (Twitch, YouTube and others) can be linked to an account, and the nick
  stays one. Similar nicks are allowed, as before: a new account gets a nick with an appended digit or `_` (chosen by the
  person or offered by the site), because the person may have lost access to the old account and come to explain it.
- **В-703.** A banned person cannot come back through another account. The site compares a new account with the banned ones
  only by reliable signs. The same e-mail from the provider (if it gives one): sign-in is refused. A browser marker: every
  browser on its first visit gets its own random number from the site in a long-lived cookie (not the browser version and
  not a «fingerprint»); the number has 128 random bits from the system generator, the database allows no two equal ones,
  and on a clash the site issues a new one. If another account signs in in a browser with a banned person's marker, that
  account becomes banned at once; the owner and moderators get a notification with an explanation and a button «Це інша
  людина — розблокувати» (This is another person: unblock) (for example, one computer for a family).
- **В-704.** The site does not collect, store or compare visitors' IP addresses and takes no browser «fingerprints». The signs
  from В-703 are stored only as salted hashes with a server secret: the marker next to the account that used it, the
  e-mail next to the account it came from (without this a ban would not know which browsers and which e-mail to ban); the
  e-mail address itself and the marker itself are not in the database, and everything is erased together with the
  account. A browser gets the marker at its first sign-in, so about a visitor without a sign-in the server, as before,
  stores nothing. The privacy page explains what the marker is and why; nothing is sent to other servers. The marker never
  bans the site owner and moderators automatically (a shared browser during checks): for them, only a notification.

## Requirements В-705…В-708 (6 December 2026): the look builder, features without bloat, stream recordings

- **В-705.** The look builder: the site owner places the badges in chat, widgets, alerts and other elements themselves, to the
  pixel, changes the size and rotates to any angle, sees the result at once. The ready alignment (В-695) stays the default,
  and a «Reset» button returns it. The goal is more freedom than in any other streaming platform, own or paid.
- **В-706.** SyrnykCast is one's own Twitch for one person: everything Twitch and YouTube can do, and more: communication,
  sound and video settings, builders in many parts of the site. There are many features, but they do not bloat the program:
  what is not used does not run in the background and is not loaded into the browser; the site itself lightens heavy things
  when the computer lacks strength, so as not to disturb the stream and other programs. The stream latency stays lower than
  on Twitch and YouTube.
- **В-707.** The README is in English first (`README.md`), with the Ukrainian version next to it (`README.uk.md`), linking to
  each other (since 19.12.2026). The interface is in Ukrainian and English from the start; in chat one can write in any
  language. The banner at the top of the README names the funds: first the Sternenko Community Fund, then the Serhiy
  Prytula Charity Foundation and Stand for Ukraine.
- **В-708.** Stream recordings: the server keeps a recording of the broadcast, and viewers watch it later on a separate page.
  The owner decides how many to keep: a number of days, a disk space limit; recordings marked «Keep» are not erased. Before
  turning it on, the site shows how much space an hour of streaming takes at the current quality and does not let the disk
  fill up (like clips, В-142, В-143). Off by default: turned on with one switch. A long stream (5 hours and more) is checked
  with a test using synthetic video, because the test computer has too little space for a real one.
- **В-711.** The quality of stream recordings (В-708) is set by the owner: the resolution (for example, 360p to save space),
  the codec, the bitrate or video quality, the frame rate, the audio codec and bitrate (up to 320 kbit/s). By default the
  recording keeps the stream as it is, without re-encoding. The site shows only the codecs the installed FFmpeg supports,
  says honestly that the sound will not be better than what OBS sends, and recomputes the «an hour ≈ N GB» estimate for the
  chosen quality. Re-encoding must not slow the stream down.
- **В-709.** The look builder editor (В-705), for pictures, badges, widgets and everything else, works like this: while
  dragging, the lines of the centre and the left and right (top and bottom) edges light up, and the element snaps to them;
  there is a pixel grid; there are the usual keyboard shortcuts (arrows by 1 pixel, with Shift by 10, undo and redo,
  zoom); next to it there is always a hint panel saying what the chosen tool does and what its shortcuts are. All this
  works with the mouse alone too, and on a phone with a finger.

## Requirements В-712…В-714 (7 December 2026): malicious links, malicious files, resilience against vulnerabilities

- **В-712.** Protection against suspicious and phishing links in chat, descriptions and messages from other platforms. The
  site itself, without contacting outside services, notices: domains similar to well-known ones (an extra or swapped letter,
  like «redditt» instead of «reddit»; letters of another alphabet, punycode `xn--`), links with an IP address instead of a
  domain, with a name and password in the address, unusual schemes (`javascript:`, `data:`, `file:`) and link shorteners
  that hide the real address. Such a link does not become clickable: the viewer sees the real domain and a warning, the
  staff an entry in the queue with buttons. Every external link opens with `rel="noopener noreferrer nofollow"` through a
  «You are going to <domain>» page (for domains not among those the owner allowed). The owner keeps «Allowed» and «Blocked»
  domains. The site's cookies stay unavailable to other sites (`HttpOnly`, `SameSite`, `__Host-`), the CSP is not relaxed.
- **В-713.** Protection against malicious files: no uploaded file (stickers, emoji, badges, avatars, reward and alert
  pictures, sounds) is executed or gets onto a page as it is. The server checks the real type by content, decodes images with
  a Rust library in a separate restricted process with limits on size, pixel count, frames and time (protection against
  compression «bombs»), re-encodes into a clean file without metadata and extra data in the tail, stores it under a random
  name outside the code and serves it with an exact `Content-Type` and `X-Content-Type-Options: nosniff`. SVG from viewers
  is not accepted or is turned into a raster; sounds are re-encoded the same way. A refusal explains to the person in plain
  words what is wrong with the file.
- **В-714.** Resilience against vulnerabilities as ongoing work. A threat model for every feature in `docs/SECURITY.md`; before
  a release and after big changes, a code review for vulnerabilities (dangerous places in Rust, parsing foreign data, access
  rights, rate limits); fuzzing of parsers of foreign data (chat messages, images, `Range` headers, JSON); a daily
  dependency check (`cargo audit`, `cargo deny`) in `scripts/check.sh`. What is found is fixed with a test that would fail
  without the fix.

## Requirements В-715…В-723 (8 December 2026): the Lystuvalka messaging protocol inside SyrnykCast

Lystuvalka (until 12 December 2026 the working name SendToSelfMsg) is a future separate self-hosted messenger. Its protocol and
conversation interface start inside SyrnykCast, to become the base of the separate app later. The design and the encryption
research are in the Lystuvalka project notes.

- **В-715.** The messaging protocol is a separate crate without input/output that can be moved out of SyrnykCast without
  rewriting. End-to-end encryption with a post-quantum hybrid of the highest level (key exchange ML-KEM-1024 together with
  P-384, signatures ML-DSA-87 together with SLH-DSA, groups with MLS and a post-quantum cipher suite), cryptographic agility
  (the cipher suite number in every message and key; weaker suites are rejected, not negotiated down). The identity is a
  key, without a phone number or e-mail. We invent no ciphers: only proven standards and libraries with licences compatible
  with Apache-2.0. Before the code, a specification and threat model approved by the owner. The owner approved the
  specification ([MESSENGER-PROTOCOL.md](MESSENGER-PROTOCOL.md)) on 13 December 2026; the code is written in slices.
- **В-716.** SyrnykCast site owners message each other securely (server to server) from the owner's panel.
- **В-717.** Users of a SyrnykCast site message each other through the same protocol.
- **В-718.** SyrnykCast works only as a relay (like a storage quota of 0 GiB): the server passes encrypted messages and does not
  keep messages longer than delivery needs; history lives on the devices; a person clears the cache on their device
  themselves. Calls are only in the separate Lystuvalka app; SyrnykCast has none.
- **В-719.** The conversation interface (the list of conversations, a conversation, an input field with emoji and stickers) is
  made so that the future separate app can take it; it works the same in a phone browser, in the app and on a computer.
- **В-720 (later).** The Lystuvalka client connects to a SyrnykCast site as a separate network, a feature for SyrnykCast owners:
  having an account in the Lystuvalka network, the owner adds their SyrnykCast site in the client and writes from the phone
  to the site's general chat and to the site owners' messaging (В-716), sends round video messages, emoji and stickers. The
  accounts of the two networks are separate; the site itself checks that it is its owner.
- **В-721 (later).** Stickers and emoji of SyrnykCast owners and their subscription sticker packs are available to messenger
  users.
- **В-722 (later).** Sticker packs made by users are not stored on the server: people pass them to each other directly. A pack
  nobody saved disappears forever; the interface warns about this in advance. A file received this way is checked on the
  device just like an upload to the server (В-713).
- **В-723 (later).** The owner of a Lystuvalka server can host on the server sticker packs they recommend, so that people easily
  add them.
- **В-724.** SyrnykCast and Lystuvalka are two separate projects with separate spaces (accounts, data, servers). They share only
  the messaging protocol and a similar look of conversations. SyrnykCast gets only the most necessary Lystuvalka features
  and those that put little load on the system (В-706); the rest stays in the separate app.

## Requirements В-725…В-734 (12 December 2026): Lystuvalka Lite, rewinding a stream, upscaling recordings

Lystuvalka Lite is a reduced version of Lystuvalka inside SyrnykCast (В-724): the site's account talks only to other site
owners and self-hosters, and the owner enters it from the regular Lystuvalka (В-720). Items В-725…В-732 wait for the approved
protocol specification ([MESSENGER-PROTOCOL.md](MESSENGER-PROTOCOL.md)).

- **В-725 (later).** Streamer teams, as on Twitch: site owners create a team (name, icon, description, member sites) and invite
  others to it. The stream page shows the team mark with a link to the team page. The team has its own chat (В-726). A team
  works between separate sites (federation В-475 and the messaging protocol).
- **В-726 (later).** Group chats and chats with threads (a community where each thread is a separate conversation) for site
  accounts in Lystuvalka Lite.
- **В-727 (later).** Voice messages in Lystuvalka Lite. Round video messages are recorded in the mobile app and in Lystuvalka,
  and played on the site. Duration and size limits are set by the specification.
- **В-728 (later).** «Share conversation»: a member passes earlier history to a newcomer or to someone who recovered their
  account, and chooses what to give (text, photos, videos, voice, stickers). A newcomer can ask for text only. Whoever cleared
  their cache loads older messages from other members' devices: the relay server does not keep history (В-718).
- **В-729 (later; clarified 12 December 2026).** General chats of SyrnykCast self-hosters, split by language (there is no
  muscovite one, see «Region policy» in `AGENTS.md`), without a member limit. The chat is fully decentralised: every site has
  its own copy, sites exchange messages with each other, there is no central host. Only SyrnykCast site owners can write.
  There are no moderators: everyone moderates for themselves with «Don't show» and «Block» buttons. Whoever blocks or hides
  someone also blocks that person's whole site for their own site: messages from it no longer arrive. Since the chat has no
  main person, the program itself moderates it: on each site the swear-word filter and the checks of suspicious links (В-712)
  and files (В-713) apply, so that a self-hoster who accidentally clicked the wrong thing does not get hurt. Above the chat
  stands a bold warning: nobody moderates the chat, and nobody can cut a self-hoster off from their own site, so everyone
  decides for themselves whom not to see. The site owner can turn off participation in the general chats by language for
  themselves, and also the link with Fediverse and with the messenger entirely (switches in the admin panel). Private and
  group chats that people create themselves have no filters: these are their private conversations. There, group admins can
  kick a person or temporarily forbid them to write.
  Extended on 13 December 2026: a language chat is designed for very many members and is not end-to-end encrypted, so as not
  to load devices (unlike private and group chats). The program protects it from spam and flood (rate limits, a slow mode
  for new sites, repeats). It has no large stickers, only small emoji; other people can add a self-hoster's stickers as a
  pack and use them elsewhere.
- **В-730 (later).** Stickers and emoji between sites and Lystuvalka: exchanging community subscription stickers (В-721) and own
  ones; a link to any streamer's pack is copied for free (terms of use, В-530). Whoever added a pack distributes it to others
  (В-722). A site can have up to 1000 stickers and 1000 small emoji, static and animated, and this does not slow devices
  down: optimisation without quality loss (В-455), only those visible on screen are animated, the rest are shown as
  thumbnails, decoding off the main thread. Limits (preliminary, to check on a weak phone): a sticker up to 512×512,
  animation up to 10 s, up to 30 frames per second; an emoji up to 128×128, animation up to 5 s; the format is animated WebP
  or AVIF. The file size limit is to be picked by a test.
  Extended on 13 December 2026 (the owner's decision): in Lystuvalka all stickers and emoji are free for everyone, like every
  feature of free software, without any «premium». All stickers are one size and all emoji are one size, so they stand
  evenly side by side; the server and the device downscale and compress every file (a 4000×4000 sticker becomes 512×512),
  so no sticker slows the chat down.
- **В-731 (later).** A calendar, a built-in chat app in Lystuvalka Lite: collaborations, reminders (for example, to decorate the
  stream for the holidays), it works offline and misses no reminders. Reminders from the site account arrive in the owner's
  regular Lystuvalka. Other built-in apps (shopping and to-do lists) stay in Lystuvalka.
- **В-732 (later).** Open chats and channels, as in the Lystuvalka protocol: everything is encrypted by default, but an admin can
  remove encryption from a chat or channel (only for new messages, with a warning to all members). Two separate switches:
  show in Lystuvalka search and in web search (both off by default). An encrypted chat can have a public showcase (name,
  description, rules, no messages) with a «Join» button: instantly, by application or by invitation only. Open channels have
  RSS and Atom feeds that can be read without the messenger. SyrnykCast needs this for the general chats by language (В-729)
  and team pages (В-725).
- **В-733.** Rewinding a stream, as on Twitch and YouTube: when stream recording is on (В-708), a viewer during a live stream
  rewinds to any minute of this stream, pauses, makes a clip from any moment (В-119) and returns to the live stream with a
  «Live» button. What is rewound plays at the recording quality the owner chose (В-711): the stream goes in layers of 1080p,
  720p, 480p, 240p, 144p, and the recording, for example, in 480p to save space. The player honestly shows the rewound
  quality («Recording: 480p»). The recording quality choice offers the same steps as the stream layers. The last minutes, if
  the in-memory clip buffer is on (В-119, В-122), play at the stream's full quality. Rewinding does not increase the live
  stream latency and does not load it. Without recording turned on there is no rewinding, and the player explains why and
  where to turn it on.
- **В-734.** Upscaling a lower-quality recording to save space and still look decent. When watching, the player enlarges the
  video to the screen size with sharpening on the viewer device's graphics card (own WebGL code following the AMD
  FidelityFX Super Resolution 1 approach, MIT licence, with a link), without dependencies and without a build step. On a weak
  device or without WebGL, ordinary enlargement. The space on the server does not grow from this. A clip from a lower-quality
  recording can be saved at a higher resolution (for example, 480p → 1080p) through FFmpeg scaling with sharpening, only on
  request, in the background at low priority, without slowing the stream. The interface says honestly that upscaling adds no
  real detail. Neural network upscalers only after researching licences and load.

## Requirements В-735…В-736 (12 December 2026): trust in domains, the list of blocked sites

- **В-735.** A big warning before every external link, and «Trust this domain». It applies everywhere there are links: the site
  chat, descriptions, private and group chats of Lystuvalka Lite. Clicking a link to a domain the person does not trust yet
  opens a big warning: the real domain in large letters, the full address and the words «Сайт не перевіряв цю адресу.
  Відкриваючи її, ви берете відповідальність на себе» (The site has not checked this address. By opening it you take
  responsibility). «Open» and «Cancel» buttons, a «Trust <domain> and open its links at once» checkbox. Trust is stored only
  on the person's device and sent nowhere. A «Trusted domains» list in the person's settings lets them review and remove it.
  Links that В-712 considers suspicious (look-alike domains, punycode, an IP address, a name and password in the address,
  unusual schemes, shorteners) get no trust: the warning appears for them every time. Domains from the site owner's
  «Allowed» open without a warning, those from «Blocked» do not open.
- **В-736.** A list of blocked sites that is updated together with the program. The project keeps in its repository a list of
  sites (instances) that bothered many people, for example a self-hosted bot that floods the general chat with links. The
  list goes into every new version of the program, and sites download nothing from the network. From a blocked site the
  updated program by default shows no messages, links, stickers or sign-ins, neither in the general chats by language (В-729)
  nor in other links between sites. Blocking goes by domain, and where the protocol gives a site key, by key too, so that a
  new domain name does not help. There is no switch to show a blocked site: only those who use the same fork see it. Every
  entry has a date and a short public reason; the admin panel shows how many sites the update blocked and which.

## Requirements В-737…В-739 (12 December 2026): verified creators, streaming without a static IP address

- **В-737 (later).** Verified creators. The project site (В-599…В-601) shows the streams of approved creators: who is live now, a
  frame and a link to the stream on the creator's site. A verified creator has a checkmark in the general chats by language
  (В-729) and next to their name on other SyrnykCast sites. The checkmark cannot be forged: the list of verified sites
  (domain and site key) is signed with the project key, and every site checks the signature itself. The list comes with
  program updates, like В-736. If the site owner wants, it can also be updated from the project site (off by default). A
  checkmark can be revoked by the next update.
- **В-738.** Streaming without a static IP address, a concretisation of В-351 and В-335. Not everyone's provider gives a static
  address, and sometimes there is no public one at all (CGNAT). The wizard identifies the case itself and offers a way:
  - a public but changing address: dynamic DNS (the domain record updates itself), without intermediaries;
  - no public address: Cloudflare Tunnel (`cloudflared`) for the site and chat, and for video a TURN relay or a fallback
    stream over HTTP; or an own VPS relay for those who want to do without Cloudflare.
  Everything is off by default. The guide leads from creating a Cloudflare account to the first stream. Before turning it on,
  the streamer sees an honest warning: Cloudflare decrypts the traffic on its servers, sees viewers' IP addresses and the
  pages' content, that is, the streamer gives up part of their viewers' privacy. On such a site viewers see a calm note that
  the site works through Cloudflare. The country check (`[geo]`) behind Cloudflare takes the country from its headers, but
  only for requests that came through one's own tunnel, not from anyone.
- **В-739.** One streamer's tunnel does not touch the privacy of others. A site behind Cloudflare or another intermediary
  connects to other sites itself: the general chats by language (В-729), messaging (В-716), sign-in from another site and
  federation do not go to it through the intermediary, so the intermediary does not see the addresses of other sites and
  people. When such a streamer visits someone else's stream from their creator account, their browser goes to the other site
  directly. The site tells others that it is behind an intermediary, and they send it nothing that would give their people
  away.

## Requirement В-740 (12 December 2026): the Lystuvalka protocol as federation between SyrnykCast sites

- **В-740.** The link between SyrnykCast sites goes through the Lystuvalka protocol. This covers sign-in from another site and
  owner confirmation (В-475, В-696), stickers and emoji on other sites (В-476), the general chats by language (В-729), teams
  (В-725), owners' messaging (В-716), checkmarks of verified creators (В-737) and the list of blocked sites (В-736). That way
  the protocol is first proven in SyrnykCast and then goes to the separate app. In SyrnykCast its features are trimmed to
  what is needed (В-724, В-706), so as not to clutter the program. The link with Fediverse stays on ActivityPub (В-644).

## Requirements В-741…В-742 (12 December 2026): default support banners, the minute of silence

- **В-741.** The «Support Ukraine's defence» card (В-420) has two banners by default: the Sternenko Community fundraisers for
  drones, including «Русоріз» and Shahed interceptors ([sternenkofund.org](https://www.sternenkofund.org/en)), and next to it
  a [Stand for Ukraine](https://standforukraine.com/) banner. The links lead to the language version of the fund's site that
  matches the interface language (Ukrainian or English). The streamer removes any banner or moves it to a handier place with
  one action; other funds (including Come Back Alive, UNITED24, the Serhiy Prytula Foundation) are added from a list. This is
  the project owner's decision about the default content and an exception from В-574 for this card only: the rest of «About»
  the program, as before, does not fill in.
- **В-742.** A reminder about the nationwide minute of silence at 9:00 Kyiv time (В-445) is for Ukrainian sites: on by default
  when the site's main language is Ukrainian, and off for other languages. The streamer switches it themselves. The text is
  in Ukrainian. The program does not guess or track the viewers' language.

## Requirements В-743…В-744 (13 December 2026): the site's main language, translation for everyone

- **В-743.** The site's main language is a new site owner setting. By default it is taken from the owner's system language
  during installation: a Ukrainian system gives Ukrainian, any other gives English. The owner changes it in the site
  settings. Default values depend on it, such as the minute of silence reminder (В-742). The viewer's interface language, as
  before, is taken from their browser.
- **В-744.** Translation that anyone can easily do:
  - all interface strings of one language are in one file per language (the site, the server and the app may have separate
    files, but each for one language only);
  - every language's file has comments with context for the translator: where the string is visible, what the variables in
    `{…}` mean, the length limit for buttons, plural rules;
  - a translator's guide (`docs/TRANSLATING.md` in English and Ukrainian): which files to translate, how to check one's
    translation locally, how to send a pull request, how to add a language to the switcher;
  - a check in `scripts/check.sh`: every language has the same keys as English, and the same variables;
  - a clear warning in the guide and in the language files: a muscovite translation will never get into an official
    SyrnykCast release, and such a pull request is closed (the «Region policy» section in AGENTS.md).

## Requirements В-745…В-747 (13 December 2026): stickers, emoji and GIFs by subscription, fundraising goals

They clarify В-721 and В-730. Prices and subscriptions, as before, are a setting of each site; a site without subscriptions has
no restrictions at all.

- **В-745.** Stickers and emoji the streamer made paid (subscription only) are restricted only in SyrnykCast stream chats: on
  this streamer's channel and in other streamers' chats only their subscribers use them. In Lystuvalka and Lystuvalka Lite
  anyone can add these packs and use them for free.
- **В-746.** Fundraising goals: the streamer sets a goal (for example, «when we collect $1000»), and once it is reached their
  stickers and emoji become free for everyone, on their channel and on other channels. Viewers see the goal together with the
  progress; the streamer sets the currency and amount, like all the site's prices.
- **В-747.** Default subscription settings:
  - emoji are always free until the streamer makes them paid;
  - a subscriber gets access to the stickers and GIFs the streamer uploaded;
  - a subscriber can create their own sticker packs, which they use in the chats of all SyrnykCast streamers and in
    Lystuvalka (in Lystuvalka itself anyone creates sticker packs for free, decision 15 of the specification);
  - the general chats by language have no large stickers or GIFs, only emoji (В-729).

## Requirements В-748…В-750 (13 December 2026): federation only by conscious choice

- **В-748.** Federation in SyrnykCast is optional and off by default: the link between sites (В-740), the general chats by
  language (В-729) and Fediverse (В-644, [FEDERATION.md](FEDERATION.md)). The site owner turns on each part themselves. Next to
  the switch, a question mark with an explanation in plain words: what federation in SyrnykCast is, who will see what, what
  changes for viewers and how to turn it off. Before turning it on, the program shows this explanation and asks for
  confirmation. Signing in to the site through a Fediverse account is not federation; it stays as it is.
- **В-749.** A warning next to the Fediverse switch in SyrnykCast: frequently turning federation on and off may lead to other
  Fediverse servers blocking the site's domain, and its account will no longer appear in shared feeds; only a new domain can
  fix this. The site owner is responsible, because SyrnykCast is their own server. The program limits how often it can be
  switched and shows when it can be switched again.
- **В-750 (Lystuvalka, specification).** In Lystuvalka, Fediverse is also only by conscious choice:
  - a Fediverse account is not created together with a Lystuvalka account; the person turns it on themselves after an
    explanation behind a question mark (changes С-31 of the Lystuvalka notes);
  - the server's federation with Fediverse is turned on by the instance administrator, and they are responsible for other
    servers blocking their domain; if the domain is blocked, only a new domain helps;
  - a person can turn Fediverse off, and then their Fediverse account is deleted; the program limits how often it can be
    turned on and off, because every deletion sends notifications to all followers' servers and loads the instance.

## Requirements В-751…В-752 (13 December 2026, Lystuvalka): Fediverse turned off on an instance, the list of instances in the app

- **В-751 (Lystuvalka, specification).** The administrator of a Lystuvalka instance can turn Fediverse off entirely on their
  server, and then people cannot create Fediverse accounts there; that way they protect the server from load. Fediverse is
  off on an instance by default (В-750).
- **В-752 (Lystuvalka, specification).** A list of open instances in the app itself (the first screen, «Choose an open
  server»):
  - an instance open for registration appears in the list right after it is created, unless the administrator turned this
    off; there is no need to search for instances on the internet;
  - next to each instance, what is on and what is off on it compared with all of the program's features (Fediverse, calls,
    open chats, Atom bridges, built-in apps and so on), limits for files, stickers and storage, the registration method
    (instantly, on request, by invitation), and the country and latency from С-24;
  - what is off is marked explicitly, so that a person sees at once that on this server, for example, calls do not work;
  - the app takes this data from the instance itself and checks it, rather than trusting someone else's list; the list has
    no single owner (decision 17), and instances from the blocked list (В-736) are not shown in it.

## Requirements В-753…В-755 (13 December 2026): moving without losses: a new domain, server or instance

- **В-753.** Changing a SyrnykCast site's domain with one wizard («Змінити домен» (Change domain) in the admin panel), with
  nothing lost:
  - the wizard checks that the new domain points to the server and the certificate is issued, and only then switches the
    site;
  - the old domain, while the owner keeps it, permanently redirects pages to the new one and answers programs with a signed
    move message;
  - the viewer app (the channels they follow), RustTheater and OBS widgets, after checking the site's signature, move to the
    new address themselves; what a program cannot update itself (return addresses in Twitch and YouTube, OBS sources without
    RustTheater) the wizard shows as a list with exact steps;
  - sites with which there is federation (В-740) get a signed move message; in Fediverse the channel account moves with a
    `Move` activity, and followers follow it (only if Fediverse is on, В-748);
  - viewers' accounts, subscriptions, wallets and points are bound to the providers' permanent identifiers, so they are not
    lost; after the move viewers only sign in again, because a browser's sign-in is bound to the domain.
- **В-754.** Moving with one wizard: to another computer or server (byte-for-byte export and import already exist, В-471), to
  another domain (В-753), or both at once. After the move the site runs its checks itself (ports, domain, certificate, keys,
  RustTheater, OBS) and shows what was moved and what is left for the person to do.
- **В-755 (Lystuvalka, specification).** A person moving to another instance is like switching conversations onto new rails,
  without any losses and without the old server's participation (clarified on 13 December 2026):
  - the identity is the key, and the `nick@instance` address only shows where to deliver, so conversations, groups and
    contacts stay the same;
  - the app of the person who moved sends every conversation partner and every group a move message signed with the
    identity key (old address → new) through the new instance itself; the old server is not needed for this, because it may
    have closed;
  - a conversation partner sees the message «… moved to a new instance» once, the app shows that the signature was made with
    the same key, and after consent switches the conversation to the new address; the conversation stays the same, there is
    no need to ask anyone to add a new contact;
  - whoever was offline gets the message as soon as they appear: their own instance keeps it queued, and the app of the
    person who moved sends it again until it gets a confirmation; messages that could not be delivered to the old address
    the conversation partner's app sends to the new one after consent;
  - the old instance, if it still works, may forward in addition, but nothing relies on that;
  - the message history lives on the devices and moves nowhere, so nothing is lost; the Fediverse account (if any) moves with
    a `Move` activity;
  - protection: the move is confirmed with the identity key and on the person's other device; the rate of moves is limited.

## Requirement В-756 (13 December 2026): a site on a rented VPS is the simplest path

- **В-756.** Deploying SyrnykCast on a rented VPS must be the simplest path, simpler than a home server and tunnels:
  - a separate guide page «A site on a rented VPS» from renting to the first stream: which VPS to choose (memory, processor,
    traffic, country), how to point the domain, how to sign in over SSH, one install command, the first setup in one's own
    browser;
  - the installer checks the VPS itself: whether there is enough memory and space (building Rust on a VPS with 1–2 GB of
    memory may fail), whether TCP ports 80, 443 and UDP for video are open in the VPS firewall and in the provider's panel,
    whether the domain points to this VPS; it explains each problem in plain words with a ready command;
  - a server without a graphics card does not re-encode video into several qualities, so the wizard advises sending several
    qualities from OBS (OBS 32.1 and newer);
  - when the owner allows public releases, the VPS gets a ready build instead of building on the spot;
  - the tunnel options (WireGuard, Cloudflare, В-738) stay in a section for those who have no public address at home.

## Requirements В-757…В-758 (13 December 2026): an easy and a manual path for each step, a prompt for AI

- **В-757.** Every setting and every installation step of SyrnykCast, the apps and RustTheater has two paths side by side: an
  easy one (a wizard, a ready script, auto-detection) and a manual one. The manual one opens for an individual item with a
  «Вручну» (Manually) button (the «Ручне налаштування» (Manual setup) panel), not as a general mode. It shows what the easy
  path did (values, files, commands, services), the current state and the check results, and lets one change everything by
  hand. When something set up the easy way later breaks, this is exactly where one sees what is wrong. The guide has both
  paths for every step.
- **В-758.** Next to every error and failed check, a «Скопіювати опис для ШІ» (Copy a description for AI) button. It copies a
  ready prompt in the interface language: what the person was doing, at which step, what was expected and what happened, the
  check results, versions and a short log excerpt. Tokens, keys, passwords, cookies and private addresses are removed in
  advance (the domain only if the person ticks a box). The person sees the text before copying; the program sends nothing
  itself and contacts no AI service.

## Requirements В-759…В-761 (13 December 2026): settings only in the app, in the browser watching and moderation

- **В-759.** In the browser, SyrnykCast is only the stream page: watching for viewers and moderation in chat. The owner and
  moderators, after signing in, can delete messages, give timeouts and bans, grant and take away the «Moderator» and «VIP»
  roles. There is no «Admin panel» button and no other settings in the browser, and the pages do not load their code. This is
  the project owner's decision on security and an exception from the rule «the same in the browser and the app» (В-582) for
  settings only: everything for viewers and moderators works the same everywhere.
- **В-760.** All platform settings (the first setup wizard, site, stream, chat, bot, rewards, recordings, network, federation
  and so on) only in the SyrnykCast app (Linux, Android, later Windows):
  - the settings API is not open on the public web: it accepts only requests signed with the key of a device the owner
    connected to the server; there are no passwords or cookies for settings;
  - connecting is done with a one-time code or QR shown by the installer or the server itself; for a VPS this replaces an
    `ssh -L` tunnel;
  - a list of connected devices, each can be disconnected with one button; an action log;
  - the settings window in the app loads no foreign code and opens no foreign sites (links go to the system browser, В-735),
    has a strict content policy and updates together with the app;
  - the transition is gradual: until a settings section has moved into the app, it stays behind the local door
    (`localhost`, В-573); after the move it is removed from the browser.
- **В-761.** Roles are easy to grant, as on Twitch:
  - in a person's card in chat, the buttons «Зробити модератором» (Make moderator), «Зробити VIP» (Make VIP) and «Забрати
    роль» (Take away the role); in chat, the commands `/mod`, `/unmod`, `/vip`, `/unvip`; a moderator moderates the chat in the
    browser or in the app while the owner is away;
  - to a person the owner trusts more, they can give the «Editor» role with chosen settings rights; an editor works only in
    the app: the owner sends an invitation, the editor connects their device; the rights are visible as a list, they can be
    taken away with one button, and every editor action goes into the log.

## Requirements В-762…В-763 (13 December 2026, Lystuvalka): well-known open source encryption, a light client

- **В-762 (Lystuvalka).** Lystuvalka's encryption is a combination of well-known open protocols and libraries (MLS through
  OpenMLS, NIST post-quantum algorithms through RustCrypto and libcrux and so on, section 3.5 of the specification), not own
  encryption code:
  - a public «Where the code comes from» page: every protocol and library with a link to the primary source, version,
    licence, the standard it relies on and known audits; what exactly we wrote ourselves (glue, the envelope format,
    delivery) in a separate list;
  - updates together with the primary sources: versions are pinned exactly, new releases and security advisories (RustSec,
    GitHub) are checked regularly, a security fix gets into our release as fast as possible;
  - tests on official vectors and cross-checking two independent implementations stay mandatory.
- **В-763 (Lystuvalka).** Reliability, speed, security, privacy and lightness come first: the protocol and the client must work
  fast on a phone with 4 GiB of RAM. For such a phone limits are set and checked: client memory, start time, the time to open
  a large group, the size of protocol messages, battery drain in the background. The check is on an Android emulator with
  4 GiB of memory and on a real phone once there is one.

## Requirements В-764…В-765 (13 December 2026): a pure Rust Lystuvalka client, light apps

- **В-764 (Lystuvalka).** The Lystuvalka client for phone and computer is pure Rust, without Tauri and without an embedded
  browser engine: less code a page can attack, and less memory. The interface library is chosen by a trial, like OpenMLS in
  slice 0: candidates (iced, Makepad, egui, Slint and others, with a licence compatible with Apache-2.0) are checked on an
  Android emulator with 4 GiB and on Linux by these measures: memory, start, smoothness of a long feed, typing Ukrainian on
  the on-screen keyboard, screen reading (accessibility), emoji and animated stickers, notifications. Built-in apps
  (calendar and so on) in such a client are own Rust components; how to give room to third-party ones is decided by the same
  trial (for example, isolated WebAssembly).
- **В-765.** All of the project's apps are fast and frugal on any device: each has memory and start limits that are checked.
  The SyrnykCast app stays on Tauri for now, because the viewer needs WebRTC video, which the embedded browser engine gives;
  whether to move it to pure Rust (together with the settings from В-760) we decide after the interface library trial for
  Lystuvalka.
  **Clarified on 17.12.2026 (В-775, В-779):** on Android both the SyrnykCast app and the Lystuvalka client are written in
  Kotlin with Material 3; the Rust interface library trial concerns only the computer.


## Requirements В-766…В-770 (14 December 2026): protecting the works of sticker and emoji authors, honest marks, a pack workshop

They clarify В-730 and В-745…В-747. The goal is to protect the original works of artists who draw stickers and emoji for
streamers from reuploads and use without the author's consent. Fully preventing the copying of what is shown on screen is
impossible (a screenshot), so the protection makes copying harder, and the documentation honestly names its limits.

- **В-766.** A channel's paid stickers and emoji (В-745) do not work without a subscription, either on this streamer's channel or
  on the channels of other SyrnykCast sites. Anyone can add such a pack in Lystuvalka or Lystuvalka Lite, but download its
  files only with the author's permission (В-768).
- **В-767.** Download protection, on by default for all the channel's stickers and emoji and for Lystuvalka packs:
  - the site and apps have no «Download» button and no direct link to the original file; a viewer gets only a copy of the
    size it is shown at;
  - the addresses of sticker and emoji files are short-lived and signed by the site, so a link does not work outside the
    site and is useless for reuploading to another server;
  - stickers and emoji have no «Save image» items and no dragging out of the chat;
  - in Lystuvalka and Lystuvalka Lite the client does not offer to save or export the files of a protected pack; the pack
    terms (`SetTerms`) are signed by the author and travel with the pack;
  - every pack shows its author (by the permanent identifier, not the name). A new pack does not accept a file that matches
    someone else's protected sticker or emoji byte for byte (by the file fingerprint); similar but changed copies are a
    subject of separate research;
  - limits: no harm to viewers' devices, no tracking of who viewed or tried to save what, nothing is sent to outside
    servers.
- **В-768.** The «Free to download» mark: the author marks a pack or an individual sticker or emoji with it. Then a viewer sees a
  «Download» button, gets the file and may use it freely for their own purposes. The mark applies on the site, in the app, in
  Lystuvalka and Lystuvalka Lite and travels in the pack terms.
- **В-769.** The «Made with AI» mark: the author marks with it a pack or an individual sticker or emoji generated by artificial
  intelligence. A viewer sees the mark next to the pack and in the sticker or emoji tooltip; the mark travels in the pack
  terms together with it to other sites and to Lystuvalka. The goal is honesty towards viewers; the author sets the mark, the
  site does not guess it.
- **В-770 (Lystuvalka).** A pack workshop in Lystuvalka and Lystuvalka Lite: a separate section where anyone creates a sticker or
  emoji pack from their ordinary files (pictures, GIFs, short videos) for free and in a few clicks. The app processes
  everything itself: crops and aligns, brings to one size (В-730), converts animation to the needed format and compresses.
  The person only chooses the files, adjusts the crop, gives a name and key emoji and sets the В-768 and В-769 marks. Already
  processed files are not demanded from the person, unlike the sticker-maker bots in familiar messengers.

## Requirements В-771…В-772 (14 December 2026): banning sticker packs and protecting chats from troll raids

They concern SyrnykCast stream chats, channel comments and group chats of Lystuvalka and Lystuvalka Lite. They complement slow
mode (`slow_mode_seconds`), the word filter and the replacement of the muscovy flag (`moskovia`).

- **В-771.** Chat moderators and administrators ban a sticker or emoji pack or an individual sticker: right from the chat
  («Заборонити набір» (Ban the pack) in the sticker menu) and in the «Banned packs» list. A banned pack is not sent, and
  stickers from it already sent are replaced by a «Sticker banned» mark. A pack is recognised by its identifier and file
  fingerprints, so the same files under another name are banned too. Pack names and sticker keywords go through the site's
  word filter, so a pack with a call to hatred in its name is not added. Every ban goes into the moderation log with an
  «Undo» button. Example reasons: the muscovy flag, war propaganda, hatred. There is no automatic recognition of image
  content: people make the decisions.
- **В-772.** Tools against troll raids:
  - for administrators:
    - a limit of stickers per person per minute;
    - a «Text and emoji only» mode;
    - a newcomer threshold: new members send no stickers, GIFs and links for a while;
    - a «Raid protection» button: with one press only members older than a set threshold can write, and stickers and links
      are turned off; the same button returns things;
    - deleting all of a person's messages together with a ban;
  - for each member:
    - «Hide this pack for me»;
    - blocking a person;
    - «Report» a sticker or a message: the report goes straight to the chat moderators and the server (instance)
      administrator. If the offender came from another server, the administrator decides whom to block: only this person
      (by the permanent identifier) or their whole server (the «Blocked servers» list). With the reporter's consent a copy
      of the report can be forwarded to the administrator of the offender's server;
  - optional shared lists of banned packs from other sites or servers the administrator trusts; they are off by default,
    like all federation (В-748);
  - in encrypted Lystuvalka groups, bans and modes are part of the signed group state, and members' clients enforce them,
    because the server does not see the content; in open chats by language the server enforces them too.

## Requirements В-773…В-774 (14 December 2026): every restriction is the author's choice, ready rule sets

- **В-773.** A general rule for SyrnykCast and Lystuvalka: restrictions and perks that concern creativity and communication
  (download protection, paid packs, creating own packs, bans, chat modes) are switches. Every author, streamer, group or
  server administrator turns on what they like and turns off what they do not. Default values work at once, and rare
  switches are hidden in «Advanced», so that the choice does not confuse a beginner. Examples:
  - one author is against their works being downloaded (the default, В-767), another does not mind reuploads or avatars with
    their sticker and sets «Free to download» (В-768);
  - one streamer wants subscribers to create their own sticker packs, another does not.
- **В-774.** Subscription perks are separate switches, each independent of the others:
  - the channel's emoji: for everyone or only for subscribers;
  - the channel's stickers and GIFs: for everyone or only for subscribers;
  - subscribers creating their own sticker packs and using them in other streamers' chats (В-747);
  - ready rule sets that fill in the switches with one click and can then be changed by hand:
    - «Subscribers only»: the channel's emoji and stickers only for subscribers, no own packs;
    - «More freedom»: emoji for everyone, and for a subscription stickers, GIFs and creating own packs. This set matches the
      default values (В-747).
  A site without subscriptions, as before, has no restrictions at all.

## Requirements В-775…В-779 (17 December 2026): Android apps natively in Kotlin and Material 3

The owner's decision of 17 December 2026: all Android apps must «fly» even on an old phone with an old processor and 4 GiB of
RAM; for this they may be rewritten from scratch. The reasoning and sources: [RESEARCH.md](RESEARCH.md), the section «Android
app: Kotlin and Material 3». Clarifies В-67, В-764 and В-765 for Android; the computer apps stay in Rust (iced, В-372).

- **В-775.** Android apps are written in Kotlin with Jetpack Compose and standard Material 3 (Material You):
  - without Tauri, without an embedded browser engine for the own interface and without a Rust core: the needed client logic
    (address checks, parsing server answers) is rewritten in Kotlin, and the contract between the app and the server stays
    the server API (`/api/v1/…`), as for the site;
  - a Rust part (through the NDK) appears only when a measurement shows one particular bottleneck Kotlin cannot handle, and
    only for it, with a thin boundary between the languages;
  - other sites (Twitch, YouTube) and the SyrnykCast channel page, while there is no own player, open as pages in the system
    engine, because that is the web; the own SyrnykCast stream player is native WebRTC (WHEP) without a page;
  - the Tauri app (`apps/syrnykcast-app`) stays in the repository until the new one can do all the same (В-68, UnifiedPush,
    the look, settings); removing it is a separate change with the owner's permission.
- **В-776.** Speed on an old phone is a measurable goal, not a wish. The reference is an Android emulator with 4 GiB of memory
  and two cores, and a real old phone once there is one. Limits (checked with Macrobenchmark, the median of 10 runs, a
  release build with a Baseline Profile):
  - a cold start to the first frame (TTID) no longer than 1.5 s; a warm one 0.5 s (Google considers 5 s and 2 s excessive);
  - memory (PSS) with a list of 100 channels no more than 80 MB;
  - scrolling a list of 100 channels: fewer than 5 % slow frames (longer than 16 ms), no frozen ones (longer than 700 ms);
  - the release APK no more than 10 MB;
  - the same measures are taken with the old Tauri app too, and the comparison is written into the documentation: that way it
    is visible whether the rewrite really gained something. The owner refines the limits after the first measurement on
    their phone.
- **В-777.** The interface follows Google's guidelines for Android and Material 3:
  - only ready Material 3 components (`Scaffold`, `TopAppBar`, `NavigationBar`, `ListItem`, `Card`, `Switch`, `SnackbarHost`
    and so on) and their colour and type roles from `MaterialTheme`; an own component only when there is no ready one, and
    then one for the whole app;
  - one thing is done one way everywhere (one channel card, one «empty» state, one error);
  - Material You colours from the wallpaper on Android 12 and newer, on older ones light and dark schemes in «Сирник»
    colours;
  - no own animations beyond the default ones in Material 3 components; KISS.
- **В-778.** Every change to the Android app is checked before submission by a separate reviewer agent: whether there are
  home-made components duplicating Material 3, and whether one thing is done in several different ways on different
  screens. What is found is fixed in the same change.
- **В-779.** The same direction for the other Android apps in this repository, including the Lystuvalka and Lystuvalka Lite
  client: an interface in Kotlin and Material 3 (clarifies В-764 for the phone). An open question for the owner: Lystuvalka's
  post-quantum cryptography and MLS (`syrnyk-msg`, later `lystuvalka-proto`) should not be written a second time in Kotlin;
  the proposal is to keep the protocol library in Rust behind a narrow interface as an exception for the sake of security and
  proven tests, not for the sake of the interface.

## Requirement В-780 (19 December 2026): a theme and badges in the style of BuffyHunter21's drawings

- **В-780.** SyrnykCast's default look follows the style of the badges and logo by the artist BuffyHunter21
  (<https://buffyhunter21.neocities.org/>), the author of all the project's drawings. The drawings are distributed under
  CC BY 4.0; a `NOTICE` lies next to the files.
  - The «Сирник з чорницею» (Syrnyk with blueberries) theme (dark) is the default for new sites and for sites where a theme was
    never chosen (the saved old default «Сіра» (Grey) without own colours, moved once). The streamer's choice is not
    overwritten. The light pair is «Сметана» (Sour cream), taken by «as on the device». The colours are taken from the
    drawings, the contrast meets WCAG 2.2 AA ([THEME-BADGES.md](THEME-BADGES.md)).
  - Role badges in the site chat and in the OBS chat are the artist's drawings: owner, moderator, subscriber (and YouTube
    member), follower, bot. 1x and 2x copies with a transparent background; the originals stay in `art/`. The follower badge
    goes to a site person who follows the channel, when another role or a subscription does not say more. The drawings are
    already plates, so the OBS chat has no second plate under them.
  - The new logo is cropped to its visible edge and centred in the site icons and the README images.

## Requirement В-781 (19 December 2026): game page data by interface language

- **В-781.** Clarifies В-593. Where the game page takes its data from depends on the viewer's interface language:
  - with a Ukrainian interface, from SyrnykCast's default game catalogue (including where to download a Ukrainian
    translation), from GRAVK and other Ukrainian resources;
  - with English and other languages, from the public IGDB API, in English, without Ukrainian translations;
  - the page template and look are the same as in the game catalogue, only without what English speakers do not need;
  - only the theme chosen by the site owner or the viewer may differ.
