# Changes

[Українською](CHANGELOG.uk.md)

What changed in each version, for people who run a site. A version's section becomes the text of its release page.

## Unreleased

No version has been published yet; run SyrnykCast from the `main` branch. The first version will hold everything the
[README](README.md) describes. Added most recently:

- **A short break in OBS** no longer splits the stream: the site waits and goes on with the same broadcast.
  When the streamer's internet goes away, viewers learn of it in 3 seconds instead of 14 seconds of a still picture.
- **Donatello donations:** the video of a donation plays through the queue of requests, and a subscription payment is
  called monthly.
- **Backups** every day and before an update that changes the database, with a way back from the panel. Recordings and the
  other copies stay in place, and an old version leaves a database that a newer one has changed alone and says how to go back.
- **A damaged database** does not push out the good copies: the server checks the database before every copy, and when a
  copy fails, the home page of the panel and a webhook say so. When the damage keeps the server from starting, its log has
  the command that restores the newest copy.
- **When the power goes out** during a stream, the recording loses its last seconds and not the last five minutes, and a
  short stream no longer disappears whole.
- **After a power cut** the computer starts sooner than the router. The server now keeps looking for the address of the
  video until the network is there, so the picture comes back by itself, and it follows a name that moved.
- **A donation** is on the disk before the payment service hears that it arrived, so a power cut a second later does not
  lose it.
- **Disk space:** what takes it, a warning in good time and a way to make the database smaller.
- **Kick and other services** that take RTMP or RTMPS get the stream at their address.
- **Roles:** the owner decides what each role allows and makes new ones; a helper sees only their sections of the panel.
- **Your own account:** a viewer deletes it without asking anybody.
- **Sign out on all other devices:** everyone ends their other sign-ins themselves, and the owner ends every sign-in of
  a person whose account was stolen. An open page whose sign-in ended loses the chat at once.
- **Chat search** for moderators: by a word or a name in the Studio, and everything a person wrote in their card.
- **A new stream key** ends the broadcast that came with the old one at once, so a stranger's broadcast on the channel
  stops with one press.
- **The action log** in the panel: who banned whom, gave a role, changed a key or a setting. Moderators see only
  moderation.
- **A person's points** in their card: give some or take some by hand.
- **Recent streams** in the Studio: the title and the game of an earlier broadcast with one press.
- **A stream for signed-in people only:** switched on in the middle of a broadcast, it stops for guests at once.
- **A link to the site** shows a card in messengers: the channel, and during a stream its title, game and a frame of it.
- **Recordings** have covers, and a recording, a moment of it or a clip has a link of its own.
  The owner can show the stream chat beside them.
- **A clip from a recording** begins and ends where you chose. Before, when OBS makes keyframes rarely, it began some seconds
  earlier, and its end was missing by as much.
- **Chapters of a recording:** a new game begins one by itself, and the streamer marks a moment with a button in the
  Studio or `/marker` in the chat.
- **Keys for the player,** as on other video sites: pause, sound, full screen, 10 seconds back and forward.
- **A recording as one file** for an editor or YouTube: the parts joined, the sound AAC.
- **The picture after a loss:** when a viewer's network drops out for some seconds or loses the beginning of the stream, the
  picture returns at once and not with the next keyframe from OBS, which may be 2 to 8 seconds away.
- **B-frames,** which OBS makes unless told otherwise, no longer turn a stream over RTMP into a slideshow: viewers get the
  qualities the server makes, at the full frame rate, or without those the backup way, a few seconds later. The Studio
  says which field in OBS puts it right.
- **Rare keyframes:** the Studio says when OBS makes one only every few seconds: when packets are lost between OBS and the
  site, the picture of the viewers is spoilt until the next one. One field in OBS puts it right. A stream over RTMP now
  begins with the first such frame and not with the second.
- **Whether OBS shows your alerts:** under each address for OBS the panel says whether the page is open now, and what to
  check when it is not. A test alert that nobody saw says so. With the panel open on the server's computer there is a
  second address beside it, for OBS on another computer.
- **Why OBS did not connect:** the Studio says that the key is wrong or which UDP port is closed, and what to do about it.
- **A rehearsal:** the Studio shows the picture and the sound from OBS before the start, and viewers, notifications and
  recordings do not; then one press opens the same stream to everyone.
- **The player on other sites:** the owner names the sites, and they show the stream in a frame. A small frame takes a
  lighter quality.
- **The next stream** goes into a viewer's calendar.
- **The state of the server:** its processor, memory and network over the last hour, and the latest troubles, in the
  panel.
- **The bot on Twitch** no longer loses its place after several changes of the settings while the chat is quiet.
- **The setup wizard** keeps a settings file with a mistake in it, says why a server stopped right after
  the start, and refuses ports that would clash.
- **Qualities made by the server** no longer drift from the sound when packets from OBS are lost.
- **The panel in two windows:** commands, timers and channel friends added in another window no longer disappear.
- **Polls with a large audience** load the server less: open pages gather the votes and ask once in a few seconds.
- **Large sites:** a ban, clearing the chat, a bot raid on Twitch, deleting an account and removing old messages no longer
  stop the chat when the database holds a million messages.
- **The action log** finds rare events, such as sign-ins and changed keys, however many messages were deleted since.
- **A wrong clock** of the server's computer is named in the panel and beside a refused two-factor code, with the command
  that sets it.
- **A new version:** the panel says when one is out.
- **Donations to a monobank jar without a token on the server:** the site reads them from a file another program writes.
- **A viewer's choice for a jar donation:** a GIF, a sound, a vote or a video by a short code in the comment.
- **Where alerts stand:** a constructor puts them anywhere on a scene of 1920×1080, resizes and turns them.
- **One source for OBS:** the chat, the goals, the poll and the alerts on one page, each placed in a constructor.
- **Badges in the site's chat:** the same constructor as for the chat in OBS moves, resizes and turns them.
- **Cards under the stream** go anywhere: a constructor gives every card and panel a width, a column and room above.
- **The start of a broadcast:** when hundreds of viewers open the page together, it appears almost twice as fast.
  Each of them joining the video no longer holds it up for those who already watch. With 500 viewers the site takes a
  megabit less of the connection.
- **Qualities on a weak computer:** when the server cannot make them all in time, it leaves the heaviest out and the rest stays steady.
- **A viewer's bad network:** when it loses data, the quality no longer falls for nothing, the picture hardly stops and
  lost sound comes a second time. On a narrow connection the stops every half a minute are gone.
- **A bad network between OBS and the server:** the server asks OBS for what was lost. Before, every loss spoilt the
  picture for all viewers until the next keyframe.
- **The stream on Twitch and YouTube** comes back about 3 seconds after its connection breaks instead of 12.
- **A busy chat** no longer slows a viewer's weak computer or phone down, and the logos of Twitch and YouTube in the
  messages are not asked of the server each time anew. A phone's keyboard no longer hides the last messages, and
  a message that came by two ways is shown once.
- **The first picture** comes sooner to a viewer who is far from the server or on a mobile network: 2.4 seconds after
  the page is opened instead of 4 with 150 ms to the server and back, 1.4 instead of 3.1 when the page is opened again.
- **A changing home address:** the domain follows a new address within a minute or two instead of up to ten.
- **A connection that dies without a word** (the router reconnected, the phone slept) no longer leaves the chat standing: it
  comes back by itself within seconds, together with the video, and what was written and did not get through stays in the box. The chat and the alerts in OBS
  show what they missed in the last 10 minutes. The server's connection to the YouTube chat comes back the same way:
  before, it stayed silent after such a break until a restart.
- **A viewer's new address** (the router reconnected, the phone went from Wi-Fi to mobile): the video returns within a few
  seconds. Before, the page could wait for an answer on a dead connection until somebody reloaded it.
- **A new domain:** the panel shows which services still have the site's old address (sign-in, donations, OBS) with the
  new ones to copy, and a button checks that both domains lead to the site. The setup wizard leads visitors of the old
  domain to the new one by itself.
- **A restart of the server** under a broadcast, as for an update: the picture is back in two or three seconds instead of ten.
- **A phone whose storage is full** no longer leaves the site without styles and code: files reach the page even when there
  is no room to keep them.
- **Sound without a picture in Firefox:** until the browser has downloaded its H.264 decoder, or when it does not take the stream's profile live, the stream comes the backup way.
- **A mistake in one request** no longer ends the stream for everybody: it ends only that request, and a mistake in one viewer's connection to the video ends only that connection.
  A viewer who overloads the server on purpose from their connection does not slow the video down for the rest either.
