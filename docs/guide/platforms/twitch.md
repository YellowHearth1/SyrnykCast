# Twitch

[Українською](twitch.uk.md)

The keys let viewers sign in through Twitch and are needed by the bot and the shared chat.

## Creating the application

1. Open <https://dev.twitch.tv/console/apps/create> and sign in. Twitch requires [two-factor sign-in](https://www.twitch.tv/settings/security) on this account.
2. **Name:** the name must be unique across Twitch.
3. **OAuth Redirect URLs:** paste the site's address from the card. With **Add**, add a second address, `http://localhost:8081/auth/callback/twitch`: the bot connects through it from the server's computer.
4. **Category:** Chat Bot. If there is a **Client Type** field, choose **Confidential**.
5. Tick **I'm not a robot** and press **Create**.
6. In the list press **Manage**, copy the **Client ID**, press **New Secret** and copy the secret. A new secret cancels the previous one.
7. Paste the values into the Twitch card on the «Вхід» (Sign-in) tab.

## The bot and the shared chat

In detail, with every feature: [Twitch and YouTube bots](../bots.md).

1. On the **«Бот і платформи»** (Bot and platforms) tab, opened as `http://localhost:8081`, connect **Twitch: акаунт бота** (Twitch: bot account). Sign in with a separate account for the bot.
2. Connect **Twitch: ваш канал** (Twitch: your channel) with your main account.
3. In your channel's chat make the bot a moderator: `/mod bot_name`.

The **«Зберегти й перевірити»** (Save and check) button asks the service at once whether the keys fit. The values to copy are in the service's card on the **«Вхід»** (Sign-in) tab of the admin panel, which is in Ukrainian for now.

The same can be done with a script that saves the keys itself: `scripts/login/twitch.sh` ([login scripts](../login-scripts.md)).

If something went wrong: [common problems](../troubleshooting.md#a-service-does-not-accept-the-keys).
