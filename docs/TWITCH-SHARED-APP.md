# The shared Twitch application «SyrnykCast»

[Українською](TWITCH-SHARED-APP.uk.md)

The owner's decision (В-394): an optional quick path, so that the bot and the Twitch channel of any SyrnykCast site
connect with a code on `twitch.tv/activate`, without the site's own application. The main path is the site's own
application (`scripts/login/twitch.sh`), and only it lets viewers sign in through Twitch.

## How it works

- The site asks Twitch for a code (Device Code Grant Flow, `https://id.twitch.tv/oauth2/device`), the person signs in on
  Twitch's page and confirms the code, and Twitch hands the tokens **straight to that person's server**. No server of
  ours sits in between.
- The application is **public** (Public): there is no secret; the Client ID is public by Twitch's design and written into
  SyrnykCast's code (`SHARED_CLIENT_ID` in `crates/syrnykcast/src/twitch_device.rs`). While it is empty, there is no
  «By code» button.
- Tokens live 4 hours and are renewed without a secret; Twitch forgets an unused refresh token after 30 days.

## Risk

Twitch writes: «Do not share client IDs among applications». SyrnykCast on different sites is one and the same program,
like an OBS plugin with one Client ID, but Twitch may decide otherwise and block the application. Then the sites that
chose this path have to move to their own application; the rest notice nothing.

## What the owner does (once)

You need a Twitch account with a confirmed e-mail and two-factor sign-in turned on (without it Twitch does not let you
into the console).

1. Open <https://dev.twitch.tv/console/apps/create>.
2. **Name** — `SyrnykCast`. The name must be unique across Twitch; if it is taken, use `SyrnykCast Bot`.
3. **OAuth Redirect URLs** — enter `http://localhost` and press **Add**. This address is not used for the code.
4. **Category** — `Chat Bot`.
5. **Client Type** — **Public**.
6. Tick «I'm not a robot» and press **Create**.
7. Next to the application press **Manage** and copy the **Client ID**. The secret (**New Secret**) is not needed.

The Client ID is not a secret. It goes into `SHARED_CLIENT_ID`, and the code connection is checked first on a test
site and then on the live one.
