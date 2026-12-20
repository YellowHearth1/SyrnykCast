//! Decentralised sign-in: proving control of a profile on Fediverse, PeerTube, Bluesky, any
//! Forgejo or Gitea server, or of one's own domain. No application keys are needed.
//!
//! The person puts a long random code into their public profile and the server reads it back
//! from the account's home server. Nothing can be guessed, no message is sent to anyone, and the
//! identity stored is the permanent ActivityPub actor address or Bluesky DID, never the handle.
//! This closes the impersonation paths described in `docs/RESEARCH.md`.

use crate::crypto::random_id;
use crate::netguard::{GuardError, GuardedClient, MAX_DOCUMENT_BYTES};
use serde_json::Value;
use std::future::Future;
use thiserror::Error;
use url::Url;

const ACTIVITY_JSON: &str = "application/activity+json, application/ld+json; profile=\"https://www.w3.org/ns/activitystreams\"";
const ACTOR_TYPES: &[&str] = &["Person", "Service", "Application", "Group", "Organization"];
const MAX_USER_CHARS: usize = 64;

/// A profile proof failed.
#[derive(Debug, Error)]
pub enum ProofError {
    /// The account text is malformed.
    #[error("вкажіть акаунт у форматі ім'я@сервер")]
    BadAccount,
    /// The Bluesky handle is malformed.
    #[error("вкажіть адресу Bluesky, наприклад olena.bsky.social")]
    BadHandle,
    /// The account was not found or the server answered incorrectly.
    #[error("не вдалося знайти цей акаунт: {0}")]
    Lookup(String),
    /// The profile document is not trustworthy.
    #[error("сервер акаунта надіслав некоректний профіль")]
    BadActor,
    /// The code is not in the profile yet.
    #[error("код не знайдено у профілі. Збережіть профіль і спробуйте ще раз за хвилину")]
    CodeMissing,
}

impl From<GuardError> for ProofError {
    fn from(error: GuardError) -> Self {
        Self::Lookup(error.to_string())
    }
}

/// Reads remote documents. The real implementation refuses private addresses.
pub trait DocumentFetcher {
    /// Downloads one document.
    fn fetch(
        &self,
        url: &Url,
        accept: &str,
    ) -> impl Future<Output = Result<Vec<u8>, GuardError>> + Send;
}

impl DocumentFetcher for GuardedClient {
    async fn fetch(&self, url: &Url, accept: &str) -> Result<Vec<u8>, GuardError> {
        GuardedClient::fetch(self, url, accept, MAX_DOCUMENT_BYTES).await
    }
}

/// A profile found on a home server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteProfile {
    /// Permanent identity.
    pub subject: String,
    /// Readable handle.
    pub handle: String,
    /// Address read during verification.
    pub fetch_url: String,
    /// Picture of the profile, if any.
    pub avatar_url: String,
}

/// Creates the code the person places in their profile.
///
/// # Errors
/// Fails when the system random source fails.
pub fn new_code() -> Result<String, crate::crypto::CryptoError> {
    Ok(format!("syrnyk-proof-{}", random_id()?))
}

/// Splits `name@server` or `@name@server` strictly.
///
/// # Errors
/// Returns [`ProofError::BadAccount`] for anything else.
pub fn parse_account(text: &str) -> Result<(String, String), ProofError> {
    let text = text.trim();
    let text = text.strip_prefix('@').unwrap_or(text);
    let (user, host) = text.split_once('@').ok_or(ProofError::BadAccount)?;
    let user_is_valid = !user.is_empty()
        && user.chars().count() <= MAX_USER_CHARS
        && user
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if !user_is_valid {
        return Err(ProofError::BadAccount);
    }
    let url = Url::parse(&format!("https://{host}/")).map_err(|_| ProofError::BadAccount)?;
    let parsed = url.host_str().ok_or(ProofError::BadAccount)?;
    if !parsed.eq_ignore_ascii_case(host) || url.port().is_some() {
        return Err(ProofError::BadAccount);
    }
    Ok((user.to_owned(), parsed.to_ascii_lowercase()))
}

fn self_link(document: &Value) -> Option<&str> {
    document["links"].as_array()?.iter().find_map(|link| {
        let kind = link["type"].as_str().unwrap_or_default();
        let is_activity = kind.starts_with("application/activity+json")
            || kind.starts_with("application/ld+json");
        (link["rel"] == "self" && is_activity)
            .then(|| link["href"].as_str())
            .flatten()
    })
}

/// Validates an actor document fetched from `source`, returning its permanent id and handle.
///
/// # Errors
/// Returns [`ProofError::BadActor`] when the document claims to be an actor on another server.
pub fn validate_actor(actor: &Value, source: &Url) -> Result<(String, String), ProofError> {
    let id = actor["id"].as_str().ok_or(ProofError::BadActor)?;
    let id_url = Url::parse(id).map_err(|_| ProofError::BadActor)?;
    if id_url.scheme() != "https" || id_url.origin() != source.origin() {
        return Err(ProofError::BadActor);
    }
    if !actor["type"]
        .as_str()
        .is_some_and(|kind| ACTOR_TYPES.contains(&kind))
    {
        return Err(ProofError::BadActor);
    }
    let user = actor["preferredUsername"]
        .as_str()
        .ok_or(ProofError::BadActor)?;
    let host = id_url.host_str().ok_or(ProofError::BadActor)?;
    Ok((id.to_owned(), format!("{user}@{host}")))
}

/// Finds a Fediverse or PeerTube account.
///
/// # Errors
/// Fails when the account cannot be resolved or its profile is invalid.
pub async fn find_fediverse(
    fetcher: &impl DocumentFetcher,
    account: &str,
) -> Result<RemoteProfile, ProofError> {
    let (user, host) = parse_account(account)?;
    let mut webfinger = Url::parse(&format!("https://{host}/.well-known/webfinger"))
        .map_err(|_| ProofError::BadAccount)?;
    webfinger
        .query_pairs_mut()
        .append_pair("resource", &format!("acct:{user}@{host}"));
    let body = fetcher
        .fetch(&webfinger, "application/jrd+json, application/json")
        .await?;
    let document: Value = serde_json::from_slice(&body).map_err(|_| ProofError::BadActor)?;
    let href = self_link(&document).ok_or(ProofError::BadActor)?;
    let actor_url = Url::parse(href).map_err(|_| ProofError::BadActor)?;
    let actor_body = fetcher.fetch(&actor_url, ACTIVITY_JSON).await?;
    let actor: Value = serde_json::from_slice(&actor_body).map_err(|_| ProofError::BadActor)?;
    let (subject, handle) = validate_actor(&actor, &actor_url)?;
    let avatar_url = actor["icon"]["url"]
        .as_str()
        .filter(|url| url.starts_with("https://"))
        .unwrap_or_default()
        .to_owned();
    Ok(RemoteProfile {
        fetch_url: subject.clone(),
        subject,
        handle,
        avatar_url,
    })
}

fn actor_mentions_code(actor: &Value, code: &str) -> bool {
    let in_field = |name: &str| actor[name].as_str().is_some_and(|text| text.contains(code));
    let in_attachment = actor["attachment"].as_array().is_some_and(|items| {
        items.iter().any(|item| {
            item["value"]
                .as_str()
                .is_some_and(|text| text.contains(code))
        })
    });
    in_field("summary") || in_field("name") || in_attachment
}

/// Checks that the code is visible on the account's own profile.
///
/// # Errors
/// Fails when the profile cannot be read, changed identity or lacks the code.
pub async fn verify_fediverse(
    fetcher: &impl DocumentFetcher,
    profile: &RemoteProfile,
    code: &str,
) -> Result<(), ProofError> {
    let url = Url::parse(&profile.fetch_url).map_err(|_| ProofError::BadActor)?;
    let body = fetcher.fetch(&url, ACTIVITY_JSON).await?;
    let actor: Value = serde_json::from_slice(&body).map_err(|_| ProofError::BadActor)?;
    let (subject, _) = validate_actor(&actor, &url)?;
    if subject != profile.subject {
        return Err(ProofError::BadActor);
    }
    if actor_mentions_code(&actor, code) {
        Ok(())
    } else {
        Err(ProofError::CodeMissing)
    }
}

fn bluesky_url(api: &str, actor: &str) -> Result<Url, ProofError> {
    let mut url = Url::parse(&format!("{api}/app.bsky.actor.getProfile"))
        .map_err(|_| ProofError::BadHandle)?;
    url.query_pairs_mut().append_pair("actor", actor);
    Ok(url)
}

/// Finds a Bluesky account.
///
/// # Errors
/// Fails for malformed handles and unknown accounts.
pub async fn find_bluesky(
    fetcher: &impl DocumentFetcher,
    api: &str,
    handle: &str,
) -> Result<RemoteProfile, ProofError> {
    let handle = handle.trim().trim_start_matches('@').to_ascii_lowercase();
    let valid = handle.contains('.')
        && handle.len() <= 253
        && handle
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    if !valid {
        return Err(ProofError::BadHandle);
    }
    let url = bluesky_url(api, &handle)?;
    let profile: Value = serde_json::from_slice(&fetcher.fetch(&url, "application/json").await?)
        .map_err(|_| ProofError::BadActor)?;
    let subject = profile["did"]
        .as_str()
        .filter(|did| did.starts_with("did:"))
        .ok_or(ProofError::BadActor)?;
    let fetch_url = bluesky_url(api, subject)?;
    let avatar_url = profile["avatar"]
        .as_str()
        .filter(|url| url.starts_with("https://"))
        .unwrap_or_default()
        .to_owned();
    Ok(RemoteProfile {
        subject: subject.to_owned(),
        handle,
        fetch_url: fetch_url.into(),
        avatar_url,
    })
}

/// Checks that the code is in the Bluesky profile description.
///
/// # Errors
/// Fails when the profile cannot be read, changed identity or lacks the code.
pub async fn verify_bluesky(
    fetcher: &impl DocumentFetcher,
    profile: &RemoteProfile,
    code: &str,
) -> Result<(), ProofError> {
    let url = Url::parse(&profile.fetch_url).map_err(|_| ProofError::BadActor)?;
    let value: Value = serde_json::from_slice(&fetcher.fetch(&url, "application/json").await?)
        .map_err(|_| ProofError::BadActor)?;
    if value["did"].as_str() != Some(profile.subject.as_str()) {
        return Err(ProofError::BadActor);
    }
    if value["description"]
        .as_str()
        .is_some_and(|text| text.contains(code))
    {
        Ok(())
    } else {
        Err(ProofError::CodeMissing)
    }
}

fn forge_user_url(host: &str, user: &str) -> Result<Url, ProofError> {
    let mut url =
        Url::parse(&format!("https://{host}/api/v1/users/")).map_err(|_| ProofError::BadAccount)?;
    url.path_segments_mut()
        .map_err(|_| ProofError::BadAccount)?
        .pop_if_empty()
        .push(user);
    Ok(url)
}

/// Finds an account on any Forgejo or Gitea server.
///
/// # Errors
/// Fails for malformed accounts and servers that do not answer like Forgejo or Gitea.
pub async fn find_forge(
    fetcher: &impl DocumentFetcher,
    account: &str,
) -> Result<RemoteProfile, ProofError> {
    let (user, host) = parse_account(account)?;
    let url = forge_user_url(&host, &user)?;
    let value: Value = serde_json::from_slice(&fetcher.fetch(&url, "application/json").await?)
        .map_err(|_| ProofError::BadActor)?;
    let id = value["id"]
        .as_i64()
        .filter(|id| *id > 0)
        .ok_or(ProofError::BadActor)?;
    let login = value["login"].as_str().ok_or(ProofError::BadActor)?;
    let avatar_url = value["avatar_url"]
        .as_str()
        .filter(|url| url.starts_with("https://"))
        .unwrap_or_default()
        .to_owned();
    Ok(RemoteProfile {
        subject: format!("{host}:{id}"),
        handle: format!("{login}@{host}"),
        fetch_url: url.into(),
        avatar_url,
    })
}

/// Checks that the code is in the Forgejo or Gitea profile description.
///
/// # Errors
/// Fails when the profile changed owner or lacks the code.
pub async fn verify_forge(
    fetcher: &impl DocumentFetcher,
    profile: &RemoteProfile,
    code: &str,
) -> Result<(), ProofError> {
    let url = Url::parse(&profile.fetch_url).map_err(|_| ProofError::BadActor)?;
    let value: Value = serde_json::from_slice(&fetcher.fetch(&url, "application/json").await?)
        .map_err(|_| ProofError::BadActor)?;
    let host = url.host_str().ok_or(ProofError::BadActor)?;
    let id = value["id"].as_i64().ok_or(ProofError::BadActor)?;
    if format!("{host}:{id}") != profile.subject {
        return Err(ProofError::BadActor);
    }
    if value["description"]
        .as_str()
        .is_some_and(|text| text.contains(code))
    {
        Ok(())
    } else {
        Err(ProofError::CodeMissing)
    }
}

/// Prepares sign-in with one's own domain. The code goes into a file on that domain.
///
/// # Errors
/// Returns [`ProofError::BadAccount`] when the text is not a plain domain name.
pub fn find_domain(text: &str) -> Result<RemoteProfile, ProofError> {
    let text = text
        .trim()
        .trim_start_matches("https://")
        .trim_end_matches('/');
    let url = Url::parse(&format!("https://{text}/.well-known/syrnykcast-proof"))
        .map_err(|_| ProofError::BadAccount)?;
    let host = url
        .host_str()
        .ok_or(ProofError::BadAccount)?
        .to_ascii_lowercase();
    let is_plain = host.contains('.') && url.port().is_none() && text.eq_ignore_ascii_case(&host);
    if !is_plain || host.parse::<std::net::IpAddr>().is_ok() || host.starts_with('[') {
        return Err(ProofError::BadAccount);
    }
    Ok(RemoteProfile {
        subject: host.clone(),
        handle: host,
        fetch_url: url.into(),
        avatar_url: String::new(),
    })
}

/// Checks the proof file on the domain.
///
/// # Errors
/// Fails when the file is missing or does not contain the code.
pub async fn verify_domain(
    fetcher: &impl DocumentFetcher,
    profile: &RemoteProfile,
    code: &str,
) -> Result<(), ProofError> {
    let url = Url::parse(&profile.fetch_url).map_err(|_| ProofError::BadActor)?;
    let body = fetcher
        .fetch(&url, "text/plain")
        .await
        .map_err(|_| ProofError::CodeMissing)?;
    if String::from_utf8_lossy(&body).contains(code) {
        Ok(())
    } else {
        Err(ProofError::CodeMissing)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;

    #[derive(Default)]
    struct FakeWeb(HashMap<String, Value>);

    impl DocumentFetcher for FakeWeb {
        async fn fetch(&self, url: &Url, _accept: &str) -> Result<Vec<u8>, GuardError> {
            self.0
                .get(url.as_str())
                .map(|value| value.to_string().into_bytes())
                .ok_or(GuardError::Status(404))
        }
    }

    fn site(actor: Value) -> FakeWeb {
        let mut web = FakeWeb::default();
        web.0.insert(
            "https://social.example.ua/.well-known/webfinger?resource=acct%3Aolena%40social.example.ua".into(),
            json!({"links": [{"rel": "self", "type": "application/activity+json", "href": "https://social.example.ua/users/olena"}]}),
        );
        web.0
            .insert("https://social.example.ua/users/olena".into(), actor);
        web
    }

    fn actor(summary: &str) -> Value {
        json!({"id": "https://social.example.ua/users/olena", "type": "Person", "preferredUsername": "olena", "summary": summary})
    }

    #[test]
    fn every_spelling_of_an_account_means_one_account() {
        for text in [
            "olena@social.example.ua",
            "@olena@social.example.ua",
            " olena@SOCIAL.example.ua ",
        ] {
            assert_eq!(
                parse_account(text).unwrap(),
                ("olena".into(), "social.example.ua".into()),
                "{text}"
            );
        }
    }

    #[test]
    fn tricky_account_strings_are_refused() {
        for text in [
            "olena",
            "@",
            "a@b@c",
            "olena@evil.example/social.example.ua",
            "olena@evil.example#x",
            "olena@evil.example:8443",
            "olena@user:pw@evil.example",
            "оле на@social.example.ua",
            "olena@",
        ] {
            assert!(parse_account(text).is_err(), "{text}");
        }
    }

    #[tokio::test]
    async fn identity_is_the_actor_address_and_the_code_proves_control() {
        let web = site(actor("мій профіль syrnyk-proof-abc"));
        let found = find_fediverse(&web, "@olena@social.example.ua")
            .await
            .unwrap();
        assert_eq!(found.subject, "https://social.example.ua/users/olena");
        verify_fediverse(&web, &found, "syrnyk-proof-abc")
            .await
            .unwrap();
        assert!(matches!(
            verify_fediverse(&web, &found, "syrnyk-proof-other").await,
            Err(ProofError::CodeMissing)
        ));
    }

    #[tokio::test]
    async fn a_server_cannot_claim_an_actor_on_another_server() {
        let forged = json!({"id": "https://victim.example/users/admin", "type": "Person", "preferredUsername": "admin", "summary": "x"});
        let web = site(forged);
        assert!(matches!(
            find_fediverse(&web, "olena@social.example.ua").await,
            Err(ProofError::BadActor)
        ));
    }

    #[tokio::test]
    async fn profile_swapped_after_the_start_is_refused() {
        let web = site(
            json!({"id": "https://social.example.ua/users/other", "type": "Person", "preferredUsername": "other", "summary": "code"}),
        );
        let profile = RemoteProfile {
            subject: "https://social.example.ua/users/olena".into(),
            handle: "olena@social.example.ua".into(),
            fetch_url: "https://social.example.ua/users/olena".into(),
            avatar_url: String::new(),
        };
        assert!(matches!(
            verify_fediverse(&web, &profile, "code").await,
            Err(ProofError::BadActor)
        ));
    }

    #[tokio::test]
    async fn bluesky_identity_is_the_did() {
        let mut web = FakeWeb::default();
        let body = json!({"did": "did:plc:abc", "handle": "olena.bsky.social", "description": "привіт syrnyk-proof-1"});
        web.0.insert(
            "https://api.test/app.bsky.actor.getProfile?actor=olena.bsky.social".into(),
            body.clone(),
        );
        web.0.insert(
            "https://api.test/app.bsky.actor.getProfile?actor=did%3Aplc%3Aabc".into(),
            body,
        );
        let found = find_bluesky(&web, "https://api.test", "@Olena.bsky.social")
            .await
            .unwrap();
        assert_eq!(found.subject, "did:plc:abc");
        verify_bluesky(&web, &found, "syrnyk-proof-1")
            .await
            .unwrap();
        assert!(
            verify_bluesky(&web, &found, "syrnyk-proof-2")
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn forge_accounts_work_on_any_server_and_keep_the_instance_in_the_identity() {
        let mut web = FakeWeb::default();
        let user = json!({"id": 9, "login": "olena", "description": "syrnyk-proof-7", "avatar_url": "https://git.example.ua/a.png"});
        web.0
            .insert("https://git.example.ua/api/v1/users/olena".into(), user);
        let found = find_forge(&web, "olena@git.example.ua").await.unwrap();
        assert_eq!(found.subject, "git.example.ua:9");
        assert_eq!(found.avatar_url, "https://git.example.ua/a.png");
        verify_forge(&web, &found, "syrnyk-proof-7").await.unwrap();
        assert!(matches!(
            verify_forge(&web, &found, "other").await,
            Err(ProofError::CodeMissing)
        ));
    }

    #[tokio::test]
    async fn a_renamed_forge_account_is_not_accepted_as_the_old_one() {
        let mut web = FakeWeb::default();
        web.0.insert(
            "https://git.example.ua/api/v1/users/olena".into(),
            json!({"id": 10, "login": "olena", "description": "code"}),
        );
        let profile = RemoteProfile {
            subject: "git.example.ua:9".into(),
            handle: "olena@git.example.ua".into(),
            fetch_url: "https://git.example.ua/api/v1/users/olena".into(),
            avatar_url: String::new(),
        };
        assert!(matches!(
            verify_forge(&web, &profile, "code").await,
            Err(ProofError::BadActor)
        ));
    }

    #[tokio::test]
    async fn a_domain_is_proved_by_a_file_on_it() {
        let profile = find_domain("https://Olena.example.ua/").unwrap();
        assert_eq!(profile.subject, "olena.example.ua");
        let mut web = FakeWeb::default();
        web.0.insert(
            "https://olena.example.ua/.well-known/syrnykcast-proof".into(),
            json!("syrnyk-proof-5"),
        );
        verify_domain(&web, &profile, "syrnyk-proof-5")
            .await
            .unwrap();
        assert!(
            verify_domain(&web, &profile, "syrnyk-proof-6")
                .await
                .is_err()
        );
        for bad in [
            "localhost",
            "127.0.0.1",
            "olena.example.ua/path",
            "olena.example.ua:8443",
        ] {
            assert!(find_domain(bad).is_err(), "{bad}");
        }
    }
}
