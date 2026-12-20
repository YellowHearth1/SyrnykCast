# Codeberg

[Українською](codeberg.uk.md)

## The quick way

1. Open <https://codeberg.org/user/settings/applications>.
2. In the **Access tokens** section press **Generate new token**.
3. Give it any name. Under **Select permissions**, for **user** choose **Read and write**, then press **Generate token**.
4. Paste the token into the Codeberg card and press **«Створити застосунок»** (Create the application).
5. The token is no longer needed; you can delete it on the same page.

## Or step by step on the service

1. On the same page find **Manage OAuth2 applications**.
2. In the **Create a new OAuth2 application** block fill in **Application name** and **Redirect URIs**.
3. Keep **Confidential client** and press **Create application**.
4. Copy the **Client ID** and **Client secret**.

The **«Зберегти й перевірити»** (Save and check) button asks the service at once whether the keys fit. The values to copy are in the service's card on the **«Вхід»** (Sign-in) tab of the admin panel, which is in Ukrainian for now.

The same can be done with a script that saves the keys itself: `scripts/login/codeberg.sh` ([login scripts](../login-scripts.md)).

If something went wrong: [common problems](../troubleshooting.md#a-service-does-not-accept-the-keys).
