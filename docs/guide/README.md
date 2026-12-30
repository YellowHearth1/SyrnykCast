# SyrnykCast owner's guide

[Українською](README.uk.md)

The guide is written for a person who does not program. Read it in order or open the section you need. Every page is
also in Ukrainian; the settings themselves are in Ukrainian for now, so their labels are given in Ukrainian with an
English gloss.

## Where to start

1. [Installation](install.md): Docker or the plain program, the domain and the ports. The simplest is [a site on a rented VPS](vps.md): from renting to the first stream. No static or even public IP address: [streaming without a static IP address](no-static-ip.md).
2. [First start](first-run.md): creating the owner and the «Що зробити спершу» (What to do first) list.
3. [Connecting OBS](obs.md): the address, the key and the encoding settings.
4. [Settings sections](admin.md): what each tab does.
5. [Twitch and YouTube bots](bots.md): streaming on three platforms and one shared chat.
6. [Chat on the stream screen](chat-overlay.md): messages of every platform on top of the stream in OBS.
7. [Donations from Donatello](donatello.md): donations in the chat and in on-screen alerts.
8. [Video and music requests](requests.md): viewers request a piece of a YouTube video and it plays on stream; instant playback for points skips the queue.
9. [«Кінозал» (Cinema)](cinema.md): films and anime on request from open databases, the «Зараз дивимось» (Now watching) card.
10. [Browser notifications about the stream](notifications.md): viewers who follow learn that the stream has started, even when the site is closed.
11. [Stickers in the chat](stickers.md): large pictures and GIFs from your set for the channel's currency, compressed without graininess.
12. [Polls and bets](votes.md): a question above the chat with a free vote and votes for points, bets in points with an even split of the winnings.
13. [Watch streaks](streaks.md): points for streams in a row and bigger rewards at milestones.
14. [Admission to the chat](chat-admission.md): rules with «Погоджуюся» (I agree), each rule separately, a form or a quiz; requests go to moderators.
15. [Name colour, gradient and plate](names.md): a viewer picks the colour of their name and a plate under it; a subscriber gets a gradient of 2–4 colours, a texture and a rainbow plate; the name always stays readable.
16. [Moving the site](moving.md): to a VPS, to a home server, between Docker and the plain program, with an archive checked byte by byte.
17. [Streaming to Twitch and YouTube through the server](restream.md): OBS sends the stream only to the site and the server forwards it; «Зупинити трансляцію» (Stop streaming) ends the stream everywhere.
18. [A separate encoder computer](encoder-computer.md): another computer on the local network makes the qualities for viewers and forwards to the platforms.
19. [Glossary](glossary.md): what VPS, port, domain, bitrate, encoder and other words from the settings mean.
20. [Picture in picture and the stream with the screen off](background-play.md): a viewer watches in a small window over other programs or listens like music; without the picture no traffic is spent.
21. [A free site](free-site.md): one switch removes subscriptions, the currency and payment buttons, and stickers, video requests and films become free for everyone.
22. [Links: warnings, trusted domains and blocked sites](links.md): a big warning before another site, «Довірені домени» (Trusted domains), look-alike domains, the queue, allowed and blocked domains and the list of blocked sites that comes with the program.
23. [A banned person does not come back with another account](ban-evasion.md): the same e-mail or the same browser; the «Схоже на обхід бана» (Looks like ban evasion) queue with a button to unblock a different person.
24. [Stream recordings](recordings.md): the server records streams and viewers watch and rewind them later; how long they are kept, the space limit, the recording quality.
25. [Emoji and stickers for subscribers, a fundraising goal](paid-stickers.md): the channel's emoji and stickers for everyone or only for subscribers; a fundraising goal opens them for everyone.
26. [«Вручну» (Manually) and «Скопіювати опис для ШІ» (Copy a description for AI)](manual-and-ai.md): the «Ручне налаштування» (Manual setup) panel next to each step shows what the wizard did and lets you change it by hand; a description of the problem for a chat assistant, without secrets or addresses.
27. [Donations from Ko-fi](kofi.md): donations and membership payments from Ko-fi in the chat the same second, by the Ko-fi token.
28. [Donations from Buy Me a Coffee](buy-me-a-coffee.md): donations and memberships from Buy Me a Coffee in the chat the same second, only with the service's signature.
29. [Router security](router-security.md): which ports to forward, which never, and what to check in the router itself.
30. [Statistics and ratings](stats.md): what the streamer sees in «Статистика» (Statistics), the CSV file of streams, the ratings for viewers and how to stay out of them.
31. [A monobank jar](monobank.md): top-ups of your jar in the chat, viewers' wallets and the fundraising goal; a read-only personal token.
32. [A Fluxer community for subscribers](fluxer-community.md): a one-time invite and the subscriber role while the subscription lasts.
33. [ПриватБанк](privatbank.md): an envelope with a link and a QR code for any card; for a sole-trader account, donation transfers in the chat, viewers' wallets and the goal.
34. [Tomatoes thrown at the stream](tomatoes.md): for the channel's currency, on the spot of the picture a viewer aims at; everyone on the site sees it.
35. [Chat read aloud](tts.md): chosen messages read by your computer's voice, heard only by you.
36. [The server on an old computer](weak-computer.md): what the server takes between and during streams, and what helps when there is little to spare.
37. [New patrons from Patreon](patreon.md): each new pledge in the chat the same second, only with the service's signature; a charge gives a tier of the site to a patron who signed in with Patreon.
38. [Alerts on the stream](alerts.md): adding them to OBS, the constructor of their place and size on the scene, a place of its own for every kind.
39. [A viewer's choice in the jar's comment](jar-choice.md): a GIF, a sound, a vote or a video by a short code, a list of codes for Twitch, a check without money.
40. [The scene for OBS](scene.md): the chat, the goals, the poll and the alerts in one source, placed in the panel.

## Sign-in and platforms

| Service | What for | Keys needed |
|---|---|---|
| [Twitch](platforms/twitch.md) | viewer sign-in, bot, shared chat | yes |
| [YouTube](platforms/youtube.md) | bot and shared chat | yes |
| [Google](platforms/google.md) | sign-in of viewers from YouTube | yes |
| [Patreon](platforms/patreon.md) | patrons' sign-in, a tier of the site for a charge | yes |
| [GitHub](platforms/github.md) | viewer sign-in | yes |
| [GitLab](platforms/gitlab.md) | viewer sign-in | yes |
| [Codeberg](platforms/codeberg.md) | viewer sign-in | yes, can be created automatically |
| [Forgejo](platforms/forgejo.md) | sign-in through your server | yes, can be created automatically |
| [Gitea](platforms/gitea.md) | sign-in through your server | yes, can be created automatically |
| [Fluxer](platforms/fluxer.md) | viewer sign-in | yes |
| [Steam](platforms/steam.md) | viewer sign-in | no |
| [Bluesky](platforms/bluesky.md) | viewer sign-in | no |
| [Fediverse](platforms/fediverse.md) | viewer sign-in | no |
| [PeerTube](platforms/peertube.md) | viewer sign-in | no |

The easiest way to connect them is with [login scripts](login-scripts.md): each service with one script,
without copying anything into the panel.

The steps for the platforms were checked against their documentation and source code in November 2026. They have not
been walked through on real accounts yet, and services sometimes rename buttons. If a label differs, look for the
closest one in meaning.

## When the site is already running

- [Viewers' privacy](privacy.md): how the site does not collect IP addresses and what to set up in Caddy.
- [Backups](backup.md): what the server copies by itself, what to keep and how to restore.
- [Room on the disk](disk-space.md): what takes it and what the server does before it runs out.
- [The state of the server](server-health.md): whether the computer copes, and the latest troubles without a terminal.
- [Updating and rolling back](update.md): how to move to a new version and back.
- [Common problems](troubleshooting.md): a forgotten password, no video, a service that refuses the keys.

A short version is on the site itself at `/help`.
