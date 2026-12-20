# GitHub

[Українською](github.uk.md)

## Creating the application

1. Open <https://github.com/settings/applications/new>. This is the same path as **Settings → Developer settings → OAuth Apps → New OAuth App**.
2. Fill in **Application name**, **Homepage URL** and **Authorization callback URL** with the values from the card.
3. Do not turn on **Enable Device Flow**; press **Register application**.
4. Copy the **Client ID**, press **Generate a new client secret** and copy the secret. GitHub shows it only once.
5. Paste the values into the GitHub card on the «Вхід» (Sign-in) tab.

The **«Зберегти й перевірити»** (Save and check) button asks the service at once whether the keys fit. The values to copy are in the service's card on the **«Вхід»** (Sign-in) tab of the admin panel, which is in Ukrainian for now.

The same can be done with a script that saves the keys itself: `scripts/login/github.sh` ([login scripts](../login-scripts.md)).

If something went wrong: [common problems](../troubleshooting.md#a-service-does-not-accept-the-keys).
