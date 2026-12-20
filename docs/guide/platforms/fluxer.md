# Fluxer

[Українською](fluxer.uk.md)

1. Open [Fluxer](https://web.fluxer.app), press your avatar at the bottom left and choose **User Settings → Applications**. If there is no such item, turn on **Developer Mode** in the app's settings.
2. Press **New Application** and give it a name.
3. Add the **Redirect URI** from the card.
4. Copy the **Application ID** into the Client ID field and the **Client Secret** into the secret field. The secret is shown only when it is created or reset.

The menu path comes from third-party Fluxer documentation; the official one describes only the API. If the item looks different, look for an applications or developer section.

For your own Fluxer server, enter its address in the card.

The **«Зберегти й перевірити»** (Save and check) button asks the service at once whether the keys fit. The values to copy are in the service's card on the **«Вхід»** (Sign-in) tab of the admin panel, which is in Ukrainian for now.

The same can be done with a script that saves the keys itself: `scripts/login/fluxer.sh` ([login scripts](../login-scripts.md)).

If something went wrong: [common problems](../troubleshooting.md#a-service-does-not-accept-the-keys).
