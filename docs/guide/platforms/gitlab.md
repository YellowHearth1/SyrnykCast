# GitLab

[Українською](gitlab.uk.md)

## GitLab.com or your server by hand

1. Open your profile's applications: on gitlab.com this is <https://gitlab.com/-/user_settings/applications>. The menu path: avatar → **Edit profile** → **Access** → **Applications**.
2. Press **Add new application**.
3. Fill in **Name** and **Redirect URI** with the values from the card.
4. Keep **Confidential** on, tick only `read_user` under **Scopes** and press **Save application**.
5. Copy the **Application ID** into the Client ID field and the **Secret** into the secret field.

For your own server, enter its address in the card.

## The quick way for your own server

If you administer a GitLab server, create a personal token with the `api` permission, enter the server's address and paste the token into the **«Швидкий спосіб»** (Quick way) block. This does not work on gitlab.com: the applications API is open only to a server's administrators.

The **«Зберегти й перевірити»** (Save and check) button asks the service at once whether the keys fit. The values to copy are in the service's card on the **«Вхід»** (Sign-in) tab of the admin panel, which is in Ukrainian for now.

The same can be done with a script that saves the keys itself: `scripts/login/gitlab.sh` ([login scripts](../login-scripts.md)).

If something went wrong: [common problems](../troubleshooting.md#a-service-does-not-accept-the-keys).
