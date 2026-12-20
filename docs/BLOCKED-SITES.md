# The list of blocked sites (В-736)

[Українською](BLOCKED-SITES.uk.md)

The project keeps in the repository a list of SyrnykCast sites that bothered many people: for example, when a site's
own bot keeps flooding shared chats with links. The list is part of every new version of the program. Sites and the app
download nothing from the network, so the list changes only with a program update.

By default the updated program does not show a site from the list: no messages, no links, no stickers, no sign-in. There
is no switch to show it; only those who use a fork without this entry see it.

## Where it is and how it is read

| What | Where |
|---|---|
| The list file | `crates/syrnyk-core/data/blocked-sites.toml` |
| Reading and checking entries | `syrnyk_core::blocked_sites` (`BlockedSites::parse`, `BlockedSites::built_in`) |
| Links in the chat and on the `/go` page | `syrnyk_core::link_safety::check_with`: a site from the list gives `Verdict::Blocked` and the reason `Concern::Listed` |
| The shared streamer list in the app | `syrnyk_client::directory::merge` (by domain and key) |
| Adding a channel in the app | `syrnyk_client::blocked_reason` |
| What the owner sees | `GET /api/v1/admin/link-domains`, the `project` field; the «Removed by the filter» queue, the «Allowed and blocked domains» section |

The file is built into the program at compile time (`include_str!`). The `the_shipped_list_is_valid` test does not let a
version be built with a damaged file. Tests put in their own list through `Endpoints::blocked_sites`; the file itself has
no examples.

## Entry format

```toml
[[site]]
domain = "spam.example"          # the site's domain; subdomains are blocked too
key = "<64 hex characters>"      # optional: the site's key from the shared streamer list
added = "2026-12-12"             # date added, YYYY-MM-DD
reason_uk = "Бот цього сайту засипає спільні чати посиланнями."
reason_en = "A bot of this site floods shared chats with links."
```

- A `domain`, a `key` or both are needed. The domain is just the name, without `https://`, a path or a port.
- `key` is the site's public key (32 bytes, BIP-340) with which it signs its record in the shared streamer list
  (`syrnyk_client::directory`). By its key a site is recognized even after moving to a new domain.
- Both reasons are required: one line, up to 200 characters. The reason is public: what happened, not who is to blame.
  No people's names, addresses or other personal data.
- An unknown field or a wrong date, domain or key makes the `the_shipped_list_is_valid` test fail: an entry is never
  silently skipped.

## How to add a site

1. Make sure the site bothered many people and there is evidence (screenshots, logs) that can be shown publicly.
2. Add an entry to the file, with the date and the reasons in both languages.
3. Run `scripts/check.sh`.
4. The change ships with the next version of the program. The owner of each site sees in the admin panel how many and
   which sites are blocked in their version.

## For future links between sites

Each new link between SyrnykCast sites checks the list before showing anything:

- **Shared chats by language (В-729).** Messages, links, stickers and sign-in from a site on the list are not shown.
  Check both the site's domain and the key its messages are signed with:
  `BlockedSites::built_in().for_site(origin, key)`.
- **Sign-in from another SyrnykCast site.** Refuse a site on the list before any request to it.
- **Sticker sets from other sites.** Don't download or show sets from sites on the list.

As of 12.12.2026 the program has no shared chats, no sign-in from another SyrnykCast site and no sticker sets from other
sites yet: the list applies to links in the chat and the channel description, to the shared streamer list and to adding
a channel in the app.
