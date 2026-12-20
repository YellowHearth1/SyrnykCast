# Forgejo

[Українською](forgejo.uk.md)

The card is needed so that viewers sign in through **your** Forgejo server. People from other servers need no application: they sign in with a code in their profile.

First enter the server's address in the card, for example `https://git.example.ua`. It must be public and start with `https://`.

## The quick way

1. On your server open `/user/settings/applications`.
2. In the **Access tokens** section press **Generate new token**.
3. Give it any name. Under **Select permissions**, for **user** choose **Read and write**, then press **Generate token**.
4. Paste the token into the card and press **«Створити застосунок»** (Create the application).
5. You can delete the token: the site does not keep it.

## Or step by step on the service

1. On the same page find **Manage OAuth2 applications**.
2. Fill in **Application name** and **Redirect URIs** with the values from the card.
3. Keep **Confidential client** and press **Create application**.
4. Copy the **Client ID** and **Client secret**.

The **«Зберегти й перевірити»** (Save and check) button asks the service at once whether the keys fit. The values to copy are in the service's card on the **«Вхід»** (Sign-in) tab of the admin panel, which is in Ukrainian for now.

The same can be done with a script that saves the keys itself: `scripts/login/forgejo.sh` ([login scripts](../login-scripts.md)).

If something went wrong: [common problems](../troubleshooting.md#a-service-does-not-accept-the-keys).
