# YouTube

[Українською](youtube.uk.md)

The keys are needed only by the bot and the shared chat. Viewers do not sign in to the site through Google with these keys.

## Creating the application

1. In [Google Cloud](https://console.cloud.google.com/) create a project: the project list at the top, **New project**.
2. Turn on [YouTube Data API v3](https://console.cloud.google.com/apis/library/youtube.googleapis.com) with the **Enable** button.
3. Open [Google Auth Platform → Branding](https://console.cloud.google.com/auth/branding) and press **Get Started**. Give the name and e-mail, choose **External** under **Audience**, add a contact e-mail, agree to the rules and press **Create**.
4. In [Audience](https://console.cloud.google.com/auth/audience), in the **Test users** block, press **Add users** and add the bot's Google account.
5. On the [Clients](https://console.cloud.google.com/auth/clients) page press **Create Client** and choose **Web application**.
6. Under **Authorized redirect URIs** add both addresses from the card: the site's address and `http://localhost:8081/auth/callback/youtube`.
7. Press **Create** and copy the **Client ID** and **Client secret**. The secret is shown only once.

## Important: the Testing mode

While the application is in **Testing** mode, Google cancels the bot's access after 7 days. To avoid that, publish the application with **Publish app** in Audience. Google may warn that the application is not verified: for your own bot account that is expected.

## Connecting the bot

In detail, with every feature: [Twitch and YouTube bots](../bots.md).

On the **«Бот і платформи»** (Bot and platforms) tab, opened as `http://localhost:8081`, press **Підключити** (Connect) next to **YouTube: акаунт бота** (YouTube: bot account). Give this account moderator rights in your chat.

The **«Зберегти й перевірити»** (Save and check) button asks the service at once whether the keys fit. The values to copy are in the service's card on the **«Вхід»** (Sign-in) tab of the admin panel, which is in Ukrainian for now.

The same can be done with a script that saves the keys itself: `scripts/login/youtube.sh` ([login scripts](../login-scripts.md)).

If something went wrong: [common problems](../troubleshooting.md#a-service-does-not-accept-the-keys).
