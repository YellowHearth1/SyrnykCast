# Viewers' privacy

[Українською](privacy.uk.md)

A viewer can watch a stream calmly without leaving their IP address on the server. The same is written for viewers in
plain words on the `/privacy` page.

## What the program does

- **The database.** It has no field for IP addresses, the browser version or the sign-in location. An automated test
  checks this for every table and searches the database files for addresses.
- **The browser marker and the e-mail** (В-703, В-704). At the first sign-in the browser gets a cookie with a random
  number — the [browser marker](glossary.md). The site keeps only its hash, made with the server's secret,
  next to the accounts that signed in from this browser, and the verified e-mail from Twitch or Google, also only as a
  hash, next to the sign-in account. The marker itself and the e-mail itself are not in the database; everything is
  erased together with the account. Without sign-in the site gives no marker cookie. Why this exists and how the
  moderators' queue works is in [a banned person does not come back](ban-evasion.md).
- **The payer of a membership.** The subscription code stands only in the first membership payment on Ko-fi or Buy Me a
  Coffee. To recognise the next ones the site keeps the payer's e-mail as a hash made with the server's secret (table
  `foreign_payers`); the e-mail itself is not in the database, and the hash is erased together with the account.
- **What a person uses most** (В-638). For each account the site counts which bot commands, rewards for points, emoji
  and stickers the person picks: how many times and when last, up to a hundred in each menu (the `menu_usage` table).
  Only the person themselves sees the list, in the menu; it is erased together with the account. Nothing is counted
  without sign-in.
- **Your own data as one file.** «Мій акаунт» → «Завантажити мої дані» (My account → Download my data) gives a JSON file
  with everything the site keeps about the person: profile, linked accounts, messages, wallet, subscriptions, orders,
  stickers, clips, sanctions. It has no passwords, sign-in sessions, notification addresses or ban-evasion marks. An
  automatic test makes sure every table about a person is either in the file or deliberately left out.
- **Where you are signed in.** At the bottom of the «Мій акаунт» (My account) window the site says whether you are signed
  in anywhere else, and **Sign out on all other devices** ends all those sign-ins at once: for a lost phone or someone
  else's computer. The site keeps only the time of a sign-in, without the device or the address.
- **A person can delete their account** themselves: "My account" → "Delete account", confirmed with their name. The
  profile, linked accounts, messages (and what others quoted from them), clips, sticker packs, points, the wallet, the
  subscription, complaints and sanctions on the site disappear. Film orders without the name and entries of the
  moderators' log stay. Pictures are removed within a few days, and in the [backups](backup.md) the person stays until
  newer ones replace them. While a ban or a timeout is in force only the owner can delete the account: the owner panel →
  «Люди й ролі» (People and roles).
- **The chat** is kept for as many days as you choose in «Налаштування» → «Скільки зберігати чат» (Settings → How long
  to keep the chat), one day on a new site. The server removes older messages every hour; the statistics keep only how
  many messages each person wrote that day. A site that already had a chat before this setting removes nothing until
  you choose a period.
- **New versions.** Once a day the server asks GitHub which version of SyrnykCast is the newest. GitHub sees the server's
  address and the program's name and version, and nothing about the site or its people. The «Версія» (Version) card in
  «Сайт» (Site) switches this off.
- **Logs.** The program does not write addresses. Libraries that could show them are limited even if someone turns on
  a detailed log.
- **Protection from bots.** Limits are counted by an irreversible fingerprint of the address. The key is random, lives
  only in memory and changes every hour, and the old fingerprints disappear with it.
- **The owner and moderators** see no addresses anywhere in the interface.
- **Viewers** do not see each other's addresses: the video goes through the server.
- **Third-party services** get no addresses: the site has no counters, ads, external fonts or third-party servers for
  WebRTC.
- **Links in the chat** are read by the server itself, not by viewers' browsers: the thumbnail and the page title are
  kept on your site, so the linked site does not learn viewers' addresses until someone opens the link themselves. The
  thumbnail picture passes the nudity filter.
- **The database files** are readable only by the server's account, and deleted data is overwritten.

## What you need to do: Caddy

Caddy stands in front of the site and sees addresses too. Without setup it writes failed requests together with them
into its log. This was checked on a real Caddy.

The site block must have `handle_errors` and must not have a `log` directive:

```caddyfile
stream.example.ua {
	reverse_proxy syrnykcast:8080 {
		flush_interval -1
	}
	handle_errors {
		respond "Сервер тимчасово недоступний" {err.status_code}
	}
}
```

The `syrnykcast setup` wizard and the `deploy/container/Caddyfile` file already do this. If you have your own Caddyfile,
add the block by hand.

Old records stay in the container's log until it is created anew:

```bash
docker compose up -d --force-recreate caddy
```

## What we do not promise

- While a viewer is connected, the address is in the server's memory: without it video cannot be sent.
- A person with full access to the server's computer can see the connections with network tools. Providers see the fact
  of a connection too.
- A viewer for whom this matters can use a VPN. Tor usually does not suit video, because WebRTC needs UDP.
- Your own home address is visible to viewers through the domain and WebRTC. Only a VPS can hide it.

## The muscovite interface

SyrnykCast sites and the app do not work with a muscovite interface, because muscovy is waging a war against Ukraine.
If the browser's or the system's languages include muscovite in any form (`ru`, `ru-RU`, `ru-BY` and so on), every page,
stream and request to the site gets a calm refusal in English, with the Ukrainian text under the «Українською» button.
This is not a setting of a single site: all SyrnykCast sites work this way.

Belarusian (`be`, `be-BY`, `be-tarask`, `be-Latn`) is never taken for muscovite.

To open the site, choose another language in the browser or system settings, for example Ukrainian or English, and
remove muscovite from the list. Then reload the page or start the app again.

The site sees only the language the browser itself names in every request (the `Accept-Language` header). Nothing is
kept, written to logs or sent anywhere; there is no list of people who were refused.

## Refusal by country and «Дозволені» (Allowed)

The site does not open for those who are currently in muscovy or Iran. Belarus is not on this list: Lukashenko's regime
does not let people leave the country freely. The list of countries is the `blocked` line in the `[geo]` section of the
settings file; by default it is `["RU", "IR"]`.

**What a visitor sees.** A page in English, with the Ukrainian text under the «Українською» button: the site is not
available in this country, where the person is now, and at the bottom a 12-character code, for example
`7K3M-Q9XA-2PRD`. There is no explanation next to the code. Whoever is outside these countries but has a browser with a
muscovite interface sees the language refusal (the section above).

**How to let a person in.** A person you trust (for example, from the occupied territories) sends you the code through
any messenger. Open the creator's panel → «Безпека» (Security) → the card for the allowed list of the country refusal,
paste the code into the field for the code from the refusal page, add a note if you like and press «Додати» (Add). From
then on the site lets this browser in despite the country. The «Прибрати» (Remove) button next to the code closes access
again. The language refusal applies to allowed people too.

The code is kept in the person's browser cookie: in another browser or after clearing cookies a new code appears, and
it has to be added again.

**How the site knows the country.** The server itself downloads the free DB-IP «IP to Country Lite» country database from
`download.db-ip.com` a minute after the start and then once a month (DB-IP updates it on the first day). This is the only
outgoing request, and it holds no data about visitors. The server looks up the country in its own copy by the visitor's
IP address; behind Caddy this is the address Caddy passes on, and a forged `X-Forwarded-For` header from outside is not
taken into account. If a proxy or CDN in front of the site adds a country header itself, put its name in the
`country_header` line; then both ways work. The database is distributed under CC BY 4.0, so the refusal page links to
DB-IP.

**What is kept.** In the server's memory only the address sets of the countries on the refusal list, so the server does
not know other visitors' countries. The site records neither addresses nor codes of refused visitors; the database holds
only the codes that you or the administrators added.

**If something is wrong.** The allowed-list card shows when the country database was updated. A red line means that
there is no database yet or it is out of date: check that the server's computer can reach the internet, and restart the
site. While there is no database, the country refusal does not work, and the language refusal works as always.
