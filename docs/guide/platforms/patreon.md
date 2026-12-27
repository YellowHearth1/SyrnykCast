# Patreon

[Українською](patreon.uk.md)

This sign-in is for the patrons of your Patreon page. The site asks only for the name, the avatar and the account's
permanent number (the `identity` permission), neither the e-mail nor the list of memberships. A paid charge of a patron
who signed in this way gives a tier of the site for a month, if you matched the tiers in the **Patreon** section of the
creator's panel ([how it works](../patreon.md#a-tier-of-the-site-for-a-charge)).

1. Sign in to patreon.com with the creator's account and open
   [Clients & API Keys](https://www.patreon.com/portal/registration/register-clients) in the developer portal.
2. Create a client: any name and description, and under **Redirect URIs** paste the address from the Patreon card on
   the **«Вхід»** (Sign-in) tab. If the portal asks for the API version, choose 2.
3. Copy the **Client ID** and **Client Secret** into the card's fields. The creator's tokens on the same page are not
   needed by the site: do not paste them anywhere.

The **«Зберегти й перевірити»** (Save and check) button asks Patreon at once whether the keys fit.

The fields of Patreon's form are named as Patreon's documentation describes them (December 2026). The real sign-in
through Patreon has not been tried on the live service yet: if something is off, say what Patreon showed.

If something went wrong: [common problems](../troubleshooting.md#a-service-does-not-accept-the-keys).
