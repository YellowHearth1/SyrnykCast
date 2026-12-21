# A Fluxer community for subscribers

[Українська](fluxer-community.uk.md)

The channel's subscribers get a one-time invite to your community on [Fluxer](https://fluxer.app/), and those who signed
in to the site with Fluxer also get the subscriber role while the subscription lasts (В-632). When the subscription ends,
the bot takes the role back. Nobody is removed from the community: the subscribers' channels simply disappear for them.

## What to prepare on Fluxer

1. In Fluxer's developer settings, create an application with a bot and copy the bot's token.
2. Add the bot to your community. Give its role the **«Create invites»** and **«Manage roles»** permissions.
3. Create a **«Subscriber»** role and channels only that role can see. The bot's role must be **above** the subscribers'
   role: Fluxer only lets it give lower roles.
4. Turn on developer mode and copy the numbers of the community, of the channel the invite leads to and of the
   subscribers' role.

## How to connect

Owner panel → **«Підключення» → «Спільнота Fluxer»** (Connections → Fluxer community). Paste the bot's token and the three
numbers and press **«Підключити»** (Connect). The server checks at once whether the bot is in the community, has both
permissions and has its role above the subscribers' one, and says in plain words what is missing. Fix it on Fluxer and
press **«Перевірити й зберегти»** (Check and save): the token need not be pasted again.

The server keeps the token encrypted and shows it nowhere else. If the token leaked, create a new one in Fluxer's
developer settings and paste it here.

## What subscribers see

In the **«Subscribe»** window, under the line about their subscription, a **«Fluxer community»** section appears with a
**«Get an invite»** button. The invite works once and for a day. Fluxer has no way to add a person to a community without
an invite, so they join themselves.

- **Those who signed in to the site with Fluxer** get the role within a few minutes of joining. The **«I'm in the
  community»** button asks the server to check at once.
- **Those who never signed in with Fluxer** join without the role: the site doesn't know who they are on Fluxer. Adding
  a Fluxer sign-in in their profile on the site is enough.

The roles are checked every five minutes and right after the site starts, so a subscription that ended while the site
was off also loses its role. If the site became [free](free-site.md), everyone loses the role.

## Limits

- For now only the main Fluxer server (fluxer.app) works. Separate Fluxer servers are not joined together yet, and the
  role goes to whoever signed in to the site through the same server as the bot.
- **«Відключити»** (Disconnect) stops invites and role checks, but the roles already given stay on Fluxer: remove them
  there if needed.
