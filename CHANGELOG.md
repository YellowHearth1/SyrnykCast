# Changes

[Українською](CHANGELOG.uk.md)

What changed in each version, for people who run a site. A version's section becomes the text of its release page.

## Unreleased

No version has been published yet; run SyrnykCast from the `main` branch. The first version will hold everything the
[README](README.md) describes. Added most recently:

- **A short break in OBS** no longer splits the stream: the site waits and goes on with the same broadcast.
- **Backups** every day and before an update that changes the database, with a way back from the panel.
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
- **Chapters of a recording:** a new game begins one by itself, and the streamer marks a moment with a button in the
  Studio or `/marker` in the chat.
- **Keys for the player,** as on other video sites: pause, sound, full screen, 10 seconds back and forward.
- **A recording as one file** for an editor or YouTube: the parts joined, the sound AAC.
- **A rehearsal:** the Studio shows the picture and the sound from OBS before the start, and viewers, notifications and
  recordings do not; then one press opens the same stream to everyone.
- **The player on other sites:** the owner names the sites, and they show the stream in a frame.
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
