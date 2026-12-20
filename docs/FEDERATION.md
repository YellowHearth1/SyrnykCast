# A plan for safe federation

[Українською](FEDERATION.uk.md)

Status: not implemented yet. First reread [ActivityPub](https://www.w3.org/TR/activitypub/) and
[Mastodon's signature requirements](https://docs.joinmastodon.org/spec/security/), both checked on 18.11.2026.

## What the owner needs

A channel account, for example `@stream@domain`, that people can follow. Stream announcements go to followers. Comments
under posts appear in the chat; likes and reposts show as one quiet line. These events are not passed on to Twitch or
YouTube.

## How to prevent impersonation

1. **Identity is the actor's IRI.** The name, avatar, `preferredUsername` and handle are only for display.
2. **The chat always shows `name · user@server`** for Fediverse events. Showing the name alone is not allowed.
3. **Federated events take no names** of registered people and get no role or verification badges.
4. **Fediverse sign-in stays a separate mechanism** with a code in the profile. An incoming activity creates no session.
5. If two actors have similar names, the domain is shown in full anyway.

## Required check of every incoming activity

1. Limit the body size and the request rate per server and per actor.
2. Check the HTTP signature: `(request-target)`, `host`, `date`, `digest`. Match `Digest` against the body, allow `Date`
   only within a short window.
3. Fetch the key through `GuardedClient`. `publicKey.owner` must match the actor, and the actor must point to this key.
4. `activity.actor` must match the key's owner. Activities where these values differ are rejected.
5. The origin of the activity's `id` and of the object's author must match the actor. For `Create`, the `attributedTo`
   author equals `actor`.
6. `Undo` and `Delete` are allowed only to the same actor that made the original event.
7. `Like` and `Announce` are accepted only for this channel's posts.
8. A comment is accepted only as a direct reply to a channel post. The text is cleaned to plain text and passes the word
   filter.
9. Repeated `id`s are rejected. The object fetch depth is one.
10. Blocked actors and domains are cut off before any processing.

## Outgoing requests

A separate RSA key for the account, its private part encrypted with `SecretBox`. A delivery queue with limited
parallelism, retries and switching off dead servers. All addresses only through `GuardedClient`.

## Look in the chat

A comment: a chat line with the Fediverse badge and `user@server`. Likes and reposts are grouped: «3 likes, 1 repost» in a
narrow line, no more than once a minute. There are no notifications about viewers joining.

## Tests before turning it on

A forged signature, a different `keyId`, another actor's key, `actor` ≠ the key's owner, an old `Date`, a changed body, a
foreign `attributedTo`, `Undo` from another actor, a repeat, a private address, a very large body, the same names for two
actors.

# Channel elements

Each element is a separate data type that the server downloads, cleans and caches itself. The viewer contacts no
outside services, and the page embeds no foreign scripts. Display starts only after scrolling to the description.

| Element | How to get it |
|---|---|
| A fundraiser or fund card | Title, description, image and link by hand |
| Donatello | The owner's token, the server reads the data. Check the API in the panel |
| A Monobank jar, a PrivatBank envelope | First a link card. The amount only if there is an official way to read it |
| The latest YouTube video | The channel's RSS, the thumbnail is copied to the server, the player only after a press |
| The latest PeerTube video | The instance's API through `GuardedClient` |
| The latest Bluesky or Fediverse post | Public APIs, text without HTML |
| A Spotify playlist | The cover and a link, the player only after a press, because embedding connects an outside site |
