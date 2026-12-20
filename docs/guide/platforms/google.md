# Google

[Українською](google.uk.md)

This sign-in is for viewers who come from YouTube. The site asks only for the name, the avatar and the account's permanent number. It needs neither the e-mail nor access to YouTube.

Create a **separate project** for sign-in, not the one for the YouTube bot. Then viewers' sign-in does not depend on the bot's limits.

1. In [Google Cloud](https://console.cloud.google.com/) create a project: the project list at the top, **New project**.
2. Open [Google Auth Platform → Branding](https://console.cloud.google.com/auth/branding) and press **Get Started**. Give the name and e-mail, choose **External** under **Audience**, add a contact e-mail, agree to the rules and press **Create**.
3. In [Audience](https://console.cloud.google.com/auth/audience) press **Publish app**. Without it only test accounts added by hand can sign in.
4. On the [Clients](https://console.cloud.google.com/auth/clients) page press **Create Client** and choose **Web application**.
5. Under **Authorized redirect URIs** add the address from the Google card.
6. Press **Create** and copy the **Client ID** and **Client secret**. The secret is shown only once.

The **«Зберегти й перевірити»** (Save and check) button asks the service at once whether the keys fit. The values to copy are in the service's card on the **«Вхід»** (Sign-in) tab of the admin panel, which is in Ukrainian for now.

The same can be done with a script that saves the keys itself: `scripts/login/google.sh` ([login scripts](../login-scripts.md)).

If something went wrong: [common problems](../troubleshooting.md#a-service-does-not-accept-the-keys).
