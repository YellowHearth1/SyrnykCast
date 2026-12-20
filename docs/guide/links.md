# Links: warnings, trusted domains and blocked sites

[Українською](links.uk.md)

The site checks every link by itself (В-712, В-735, В-736): in messages from the site, Twitch and YouTube, and in the
channel description, panels, social links and chat rules. Nothing needs setting up; the protection works at once. The
site sends addresses nowhere: the lists of well-known sites, link shorteners and blocked sites are built into the
program.

## What a viewer sees

- **An ordinary link** to another site opens in a new tab through a big warning. It shows the real domain in large
  letters, the full address below it and the words «This site has not checked this address. By opening it, you take
  responsibility for it». The buttons are «Open» and «Cancel». The other site does not learn where the person came from.
- **A trusted domain** opens at once, without the warning: the warning page moves on by itself. How to add one is in
  «Trusted domains» below.
- **A suspicious link** does not open at all. In its place the message shows the mark «⚠ Suspicious link: domain». Tap
  it, and the full address and an explanation in plain words appear. Such a domain cannot be trusted: the warning shows
  every time.
- **A link to an allowed domain** opens at once, without the warning. Links to the site itself are always allowed.
- **A link to a blocked domain** does not open at all, the same as a suspicious one, but with the mark «⚠ Blocked
  link».

It works the same in a browser on a phone, on a computer and in the app.

### In the SyrnykCast app

The app has no tabs and no address bar, so the warning appears in the same window where the stream or the chat is open.
After «Open» the address opens in the browser chosen in the system, and the app window goes back to the stream.
«Cancel» also goes back to the stream. Links to a trusted domain, to an allowed domain and donation buttons for other
sites open in the system browser at once. Sign-in through Twitch, YouTube and other services stays in the app.

On Android, donation buttons open in the app itself for now; the «Back» gesture returns to the stream. Links from the chat
and the channel description, trusted domains included, open in the browser, as on a computer.

## Trusted domains

On the big warning, under the address, there is a box «Trust *domain* and open its links right away». Tick it and press
«Open»: from then on links to this domain open without the warning.

- Trust covers only this domain. Subdomains have to be marked separately: trusting `example.org` does not open
  `shop.example.org` without the warning.
- The list is kept only in this browser or app on this device and is sent nowhere: neither to the site nor to the
  owner. Another device has its own list.
- You can see and clear the list in the «Appearance» window (the palette button at the top of the page), in the trusted
  domains section: each domain has a remove button.
- If the browser does not let the site store anything (for example, some private windows), there is no box, and the
  warning shows every time.
- Suspicious and blocked links cannot be trusted: they have no box.

## What the site considers suspicious

| Sign | Example |
|---|---|
| The domain differs from a well-known one by a letter or two | `redditt.com` instead of `reddit.com`, `twltch.tv` |
| Letters of other alphabets that look like Latin ones | a Cyrillic «а» in `pаypal.com` |
| A well-known site's name as part of someone else's domain | `paypal-login.com`, `steamcommunity.com.gift.example` |
| A domain written in `xn--` code (punycode) | `xn--pypal-4ve.com` |
| An IP address instead of a name | `http://192.0.2.10/login` |
| A name or password before the address | `https://www.twitch.tv@192.0.2.10/` leads to `192.0.2.10` |
| A link shortener that hides the real address | `bit.ly`, `t.co`, `tinyurl.com` |
| A link that runs code or a file | `javascript:`, `data:`, `file:`, `vbscript:` |

The site compares domains with its built-in list of well-known sites: social networks, Twitch, YouTube, Discord, Steam,
payment services and Ukrainian banks. The same site under another ending (`google.com.ua`, `github.io`) is not
considered suspicious if the name has no swapped letters.

## What the staff does

A message with a suspicious link stays in the chat, and the staff gets an entry in the «Removed by the filter» queue (the
shield button under the chat). The entry shows the real domain and the reason. The buttons:

- **Ban** and **Timeout**: punish the author where they wrote the message.
- **Allow domain**: the site made a mistake; links to this domain will open at once.
- **Block domain**: links to this domain will never open again.
- **Skip**: close the entry. The link stays unclickable anyway.

There is no immunity for links: otherwise one person could post fakes without a check. Only the site owner sees the
«Allow» and «Block» buttons.

## Allowed and blocked domains

The owner keeps both lists in the «Removed by the filter» queue, in the «Allowed and blocked domains» section: one domain
per line, subdomains count (`example.org` covers `www.example.org` too). You can paste a full address; the site keeps
only the domain. If a line does not look like a domain, or the same domain is in both lists, the site says so and saves
nothing.

An allowed domain lifts the «looks like a well-known one», «other alphabet», `xn--`, IP address and shortener
suspicions. A name or password in the address and a link that runs code stay suspicious always.

## The list of blocked sites that comes with the program

Besides your lists, the program has its own list of blocked sites (В-736). The project keeps it in its repository: it
gets sites running this same program that bothered many people, for example when a site's own bot floods shared chats
with links. The list changes only with the program: the site downloads nothing from the network.

- Links to a site on the list do not open, even if its domain is among your «Allowed». The reason shows in the «⚠
  Blocked link» mark and on the «This link does not open» page.
- The app does not show such sites in the shared streamer list and does not let you add them to your channels.
- A site is recognized by its domain together with subdomains, and in the shared streamer list also by the site's key,
  so a new domain name does not help.
- Each entry has a date and a short public reason. The list your version of the program got is shown in the «Removed by
  the filter» queue, in the «Allowed and blocked domains» section: how many sites and which.
- There is no switch to show a site from the list.

In the current version the list is empty. How the list file is built is described in
[docs/BLOCKED-SITES.md](../BLOCKED-SITES.md).

## If something is wrong

- **An ordinary link is marked suspicious.** Open the queue, find the entry and press «Allow domain».
- **A «Link not found» page.** The message was deleted or hidden, or the address was changed in the channel description;
  such a link no longer opens.
- **There is no «Trust…» box.** The browser does not let the site store data, or JavaScript is off. The link still opens
  with the «Open» button.
- **A trusted domain shows the warning again.** Each browser and each device has its own list of trusted domains;
  clearing the site's data in the browser erases it too.
- **In the app nothing opened after «Open».** No default browser is chosen in the system. On Linux it is chosen in the
  desktop settings («Default applications» → «Web browser»). If you press «Open» several times in a row, the app opens
  the address only once every two seconds.
- **A link to a site from the blocked list does not open, although the domain is allowed.** That is by design: the
  program's list is stronger than your lists.
