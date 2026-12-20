//! Helps the owner connect sign-in services: checks saved keys and, where a service has an API for
//! it, creates the application so nothing has to be copied by hand.
//!
//! A key check sends the saved keys to the service's token address with an authorization code that
//! cannot exist. The service looks at the keys first, so its refusal says which part is wrong and
//! no sign-in or account is touched. Twitch has a documented way to test keys directly.

use crate::app::{App, AppError};
use crate::netguard::read_capped;
use crate::oauth::{self, LoginError, ProviderKeys};
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

/// Sent where a real authorization code would go.
const IMPOSSIBLE_CODE: &str = "syrnykcast-key-check";
/// Answers to these requests are a few hundred bytes.
const MAX_ANSWER_BYTES: usize = 64 * 1024;
/// Scope of applications created on GitLab; sign-in reads only the profile.
const GITLAB_SCOPE: &str = "read_user";
/// Public service used when the owner leaves the server address empty.
const CODEBERG: &str = "https://codeberg.org";

/// What a service said about the saved keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyVerdict {
    /// The service accepted the id and the secret.
    Accepted,
    /// The service does not know this id.
    WrongId,
    /// The id exists, the secret does not fit it.
    WrongSecret,
    /// The id or the secret is wrong; the service does not say which.
    WrongKeys,
    /// The keys fit, but the return address is not registered.
    WrongRedirect,
    /// No answer, or one this program does not understand.
    Unclear,
}

/// The result shown next to the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct KeyCheck {
    /// Machine-readable outcome.
    pub verdict: KeyVerdict,
    /// Explanation for the owner.
    pub message: &'static str,
}

fn is_forge(provider: &str) -> bool {
    matches!(provider, "codeberg" | "forgejo" | "gitea")
}

fn lowercase_field(value: &Value, name: &str) -> String {
    value[name].as_str().unwrap_or_default().to_lowercase()
}

/// Reads a standard OAuth 2 refusal, where a bad code means the keys themselves were fine.
fn standard_answer(error: &str) -> KeyVerdict {
    match error {
        "invalid_grant" => KeyVerdict::Accepted,
        "invalid_client" => KeyVerdict::WrongKeys,
        "redirect_uri_mismatch" => KeyVerdict::WrongRedirect,
        _ => KeyVerdict::Unclear,
    }
}

/// Turns the answer of a token address into a verdict.
///
/// The wording differs per service. It was taken from each service's documentation or source and
/// from its real answers to made-up keys (November 2026).
#[must_use]
pub fn read_token_answer(provider: &str, status: u16, body: &[u8]) -> KeyVerdict {
    let value: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let error = lowercase_field(&value, "error");
    let description = lowercase_field(&value, "error_description");
    match provider {
        "github" => match error.as_str() {
            "bad_verification_code" => KeyVerdict::Accepted,
            "incorrect_client_credentials" => KeyVerdict::WrongKeys,
            "redirect_uri_mismatch" => KeyVerdict::WrongRedirect,
            _ if status == 404 => KeyVerdict::WrongId,
            _ => KeyVerdict::Unclear,
        },
        "twitch" => match lowercase_field(&value, "message").as_str() {
            _ if status == 200 && value["access_token"].is_string() => KeyVerdict::Accepted,
            "invalid client" => KeyVerdict::WrongId,
            "invalid client secret" => KeyVerdict::WrongSecret,
            _ => KeyVerdict::Unclear,
        },
        "youtube" | "google" if error == "invalid_client" => {
            if description.contains("not found") {
                KeyVerdict::WrongId
            } else if description.contains("unauthorized") {
                KeyVerdict::WrongSecret
            } else {
                KeyVerdict::WrongKeys
            }
        }
        "fluxer" if value["code"] == "INVALID_FORM_BODY" => {
            let about_id = value["errors"]
                .as_array()
                .is_some_and(|errors| errors.iter().any(|item| item["path"] == "client_id"));
            if about_id {
                KeyVerdict::WrongId
            } else {
                KeyVerdict::Unclear
            }
        }
        _ if is_forge(provider) => forge_answer(&error, &description),
        _ => standard_answer(&error),
    }
}

/// Forgejo and Gitea check, in order: the id, the secret, the return address, the code.
fn forge_answer(error: &str, description: &str) -> KeyVerdict {
    match error {
        "invalid_client" => KeyVerdict::WrongId,
        "invalid_grant" => KeyVerdict::Accepted,
        "unauthorized_client" if description.contains("client secret") => KeyVerdict::WrongSecret,
        "unauthorized_client" if description.contains("redirect uri") => KeyVerdict::WrongRedirect,
        "unauthorized_client" if description.contains("not authorized") => KeyVerdict::Accepted,
        _ => KeyVerdict::Unclear,
    }
}

fn message_for(provider: &str, verdict: KeyVerdict) -> &'static str {
    match verdict {
        KeyVerdict::Accepted if is_forge(provider) => {
            "Ключі правильні, адреса повернення збігається."
        }
        KeyVerdict::Accepted => {
            "Ключі правильні. Адресу повернення сервіс перевірить під час першого справжнього входу."
        }
        KeyVerdict::WrongId => "Сервіс не знає такого Client ID. Скопіюйте його ще раз.",
        KeyVerdict::WrongSecret => {
            "Client ID правильний, а секрет ні. Створіть новий секрет і вставте його сюди."
        }
        KeyVerdict::WrongKeys => {
            "Сервіс не прийняв Client ID або секрет. Скопіюйте обидва значення ще раз."
        }
        KeyVerdict::WrongRedirect => {
            "Ключі правильні, але сервіс не знає цієї адреси повернення. Додайте її в налаштуваннях застосунку."
        }
        KeyVerdict::Unclear => {
            "Сервіс не дав зрозумілої відповіді. Перевірте адресу сервера або спробуйте за хвилину."
        }
    }
}

async fn ask_service(app: &App, provider: &str, keys: &ProviderKeys) -> KeyVerdict {
    let Ok(url) = oauth::token_url(app, provider, keys).await else {
        return KeyVerdict::Unclear;
    };
    let redirect = oauth::redirect_uri(app, provider);
    let credentials = [
        ("client_id", keys.client_id.as_str()),
        ("client_secret", keys.client_secret.as_str()),
    ];
    let mut form = credentials.to_vec();
    if provider == "twitch" {
        form.push(("grant_type", "client_credentials"));
    } else {
        form.extend([
            ("grant_type", "authorization_code"),
            ("code", IMPOSSIBLE_CODE),
            ("redirect_uri", redirect.as_str()),
        ]);
    }
    let sent = oauth::token_client(app, provider)
        .post(url)
        .header(ACCEPT, "application/json")
        .form(&form)
        .send()
        .await;
    let Ok(response) = sent else {
        return KeyVerdict::Unclear;
    };
    let status = response.status().as_u16();
    match read_capped(response, MAX_ANSWER_BYTES).await {
        Ok(body) => read_token_answer(provider, status, &body),
        Err(_) => KeyVerdict::Unclear,
    }
}

/// Asks the service about the saved keys. `None` means no keys are saved yet.
///
/// # Errors
/// Fails when the saved keys cannot be read.
pub async fn check_keys(app: &App, provider: &str) -> Result<Option<KeyCheck>, AppError> {
    let Some(keys) = oauth::provider_keys(app, provider)
        .await?
        .filter(|keys| !keys.client_id.is_empty())
    else {
        return Ok(None);
    };
    let verdict = ask_service(app, provider, &keys).await;
    Ok(Some(KeyCheck {
        verdict,
        message: message_for(provider, verdict),
    }))
}

/// Creating an application failed.
#[derive(Debug, Error)]
pub enum CreateError {
    /// This service has no API for it.
    #[error("Цей сервіс не дає створити застосунок автоматично. Зробіть це за кроками вище.")]
    NotSupported,
    /// The address is missing or may not be contacted.
    #[error("Вкажіть публічну адресу сервера, що починається з https://.")]
    BadAddress,
    /// The token was refused or lacks the permission.
    #[error("Сервер не прийняв токен або токен не має потрібного дозволу.")]
    TokenRefused,
    /// The server refused for another reason.
    #[error("Сервер не створив застосунок, код відповіді {0}.")]
    Refused(u16),
    /// No usable answer.
    #[error("Сервер не дав зрозумілої відповіді. Спробуйте за хвилину.")]
    BadAnswer,
    /// Internal failure.
    #[error(transparent)]
    App(#[from] AppError),
}

#[derive(Deserialize)]
struct ForgeApplication {
    client_id: String,
    client_secret: String,
}

#[derive(Deserialize)]
struct GitlabApplication {
    application_id: String,
    secret: String,
}

fn parse_created(provider: &str, body: &[u8]) -> Option<(String, String)> {
    let pair = if provider == "gitlab" {
        let created: GitlabApplication = serde_json::from_slice(body).ok()?;
        (created.application_id, created.secret)
    } else {
        let created: ForgeApplication = serde_json::from_slice(body).ok()?;
        (created.client_id, created.client_secret)
    };
    (!pair.0.is_empty() && !pair.1.is_empty()).then_some(pair)
}

/// The value is marked sensitive, so no debug output can show it.
fn token_header(scheme: &str, token: &str) -> Result<HeaderValue, CreateError> {
    let mut value = HeaderValue::from_str(&format!("{scheme} {token}"))
        .map_err(|_| CreateError::TokenRefused)?;
    value.set_sensitive(true);
    Ok(value)
}

/// Creates a sign-in application on Codeberg, Forgejo, Gitea or a GitLab server of the owner and
/// saves its keys. The personal token is used for this one request and is never stored.
///
/// # Errors
/// Fails when the service cannot do this, refuses the token or gives no usable answer.
pub async fn create_application(
    app: &App,
    provider: &str,
    base_url: &str,
    token: &str,
) -> Result<ProviderKeys, CreateError> {
    if !is_forge(provider) && provider != "gitlab" {
        return Err(CreateError::NotSupported);
    }
    // GitLab's API works only for administrators, which nobody is on gitlab.com.
    let default = if provider == "codeberg" { CODEBERG } else { "" };
    let mut keys = ProviderKeys {
        base_url: base_url.to_owned(),
        ..ProviderKeys::default()
    };
    let base = oauth::instance_url(app, &keys, default)
        .map_err(|_: LoginError| CreateError::BadAddress)?;
    let base = base.as_str().trim_end_matches('/');
    let name = app.site().site_name.clone();
    let redirect = oauth::redirect_uri(app, provider);
    let client = oauth::token_client(app, provider);
    let request = if provider == "gitlab" {
        client
            .post(format!("{base}/api/v4/applications"))
            .header(AUTHORIZATION, token_header("Bearer", token)?)
            .form(&[
                ("name", name.as_str()),
                ("redirect_uri", redirect.as_str()),
                ("scopes", GITLAB_SCOPE),
                ("confidential", "true"),
            ])
    } else {
        client
            .post(format!("{base}/api/v1/user/applications/oauth2"))
            .header(AUTHORIZATION, token_header("token", token)?)
            .json(&json!({
                "name": name,
                "redirect_uris": [redirect],
                "confidential_client": true,
            }))
    };
    let response = request
        .header(ACCEPT, "application/json")
        .send()
        .await
        .map_err(|_| CreateError::BadAnswer)?;
    let status = response.status().as_u16();
    if matches!(status, 401 | 403) {
        return Err(CreateError::TokenRefused);
    }
    if status != 201 {
        return Err(CreateError::Refused(status));
    }
    let body = read_capped(response, MAX_ANSWER_BYTES)
        .await
        .map_err(|_| CreateError::BadAnswer)?;
    let (client_id, client_secret) =
        parse_created(provider, &body).ok_or(CreateError::BadAnswer)?;
    keys.client_id = client_id;
    keys.client_secret = client_secret;
    app.save_secret(format!("provider:{provider}"), &keys)
        .await?;
    Ok(keys)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn verdict(provider: &str, status: u16, body: Value) -> KeyVerdict {
        read_token_answer(provider, status, body.to_string().as_bytes())
    }

    #[test]
    fn github_answers_are_understood() {
        let cases = [
            (
                200,
                json!({"error": "bad_verification_code"}),
                KeyVerdict::Accepted,
            ),
            (
                200,
                json!({"error": "incorrect_client_credentials"}),
                KeyVerdict::WrongKeys,
            ),
            (
                200,
                json!({"error": "redirect_uri_mismatch"}),
                KeyVerdict::WrongRedirect,
            ),
            (404, json!({"error": "Not Found"}), KeyVerdict::WrongId),
            (500, json!({}), KeyVerdict::Unclear),
        ];
        for (status, body, expected) in cases {
            assert_eq!(verdict("github", status, body.clone()), expected, "{body}");
        }
    }

    #[test]
    fn twitch_answers_are_understood() {
        let good = json!({"access_token": "x", "expires_in": 1, "token_type": "bearer"});
        assert_eq!(verdict("twitch", 200, good), KeyVerdict::Accepted);
        let unknown = json!({"status": 400, "message": "invalid client"});
        assert_eq!(verdict("twitch", 400, unknown), KeyVerdict::WrongId);
        let secret = json!({"status": 403, "message": "invalid client secret"});
        assert_eq!(verdict("twitch", 403, secret), KeyVerdict::WrongSecret);
        assert_eq!(verdict("twitch", 200, json!({})), KeyVerdict::Unclear);
    }

    #[test]
    fn google_says_which_key_is_wrong() {
        let unknown = json!({"error": "invalid_client", "error_description": "The OAuth client was not found."});
        assert_eq!(verdict("youtube", 401, unknown), KeyVerdict::WrongId);
        let secret = json!({"error": "invalid_client", "error_description": "Unauthorized"});
        assert_eq!(verdict("youtube", 401, secret), KeyVerdict::WrongSecret);
        let good = json!({"error": "invalid_grant", "error_description": "Malformed auth code."});
        assert_eq!(verdict("youtube", 400, good), KeyVerdict::Accepted);
    }

    #[test]
    fn forgejo_and_gitea_report_each_check_in_turn() {
        let cases = [
            (
                "invalid_client",
                "cannot load client with client id: 'x'",
                KeyVerdict::WrongId,
            ),
            (
                "unauthorized_client",
                "invalid client secret",
                KeyVerdict::WrongSecret,
            ),
            (
                "unauthorized_client",
                "invalid empty client secret",
                KeyVerdict::WrongSecret,
            ),
            (
                "unauthorized_client",
                "unexpected redirect URI",
                KeyVerdict::WrongRedirect,
            ),
            (
                "unauthorized_client",
                "client is not authorized",
                KeyVerdict::Accepted,
            ),
            ("unsupported_grant_type", "", KeyVerdict::Unclear),
        ];
        for provider in ["codeberg", "forgejo", "gitea"] {
            for (error, description, expected) in cases {
                let body = json!({"error": error, "error_description": description});
                assert_eq!(
                    verdict(provider, 400, body),
                    expected,
                    "{provider} {description}"
                );
            }
        }
    }

    #[test]
    fn gitlab_and_fluxer_use_the_standard_codes() {
        for provider in ["gitlab", "fluxer"] {
            assert_eq!(
                verdict(provider, 400, json!({"error": "invalid_grant"})),
                KeyVerdict::Accepted
            );
            assert_eq!(
                verdict(provider, 401, json!({"error": "invalid_client"})),
                KeyVerdict::WrongKeys
            );
        }
        let bad_id = json!({"code": "INVALID_FORM_BODY", "errors": [{"path": "client_id", "code": "INVALID_SNOWFLAKE_FORMAT"}]});
        assert_eq!(verdict("fluxer", 400, bad_id), KeyVerdict::WrongId);
        let other = json!({"code": "INVALID_FORM_BODY", "errors": [{"path": "code"}]});
        assert_eq!(verdict("fluxer", 400, other), KeyVerdict::Unclear);
    }

    #[test]
    fn garbage_is_never_taken_for_success() {
        for provider in [
            "github", "twitch", "youtube", "gitlab", "codeberg", "fluxer",
        ] {
            assert_eq!(
                read_token_answer(provider, 200, b"<html>"),
                KeyVerdict::Unclear,
                "{provider}"
            );
            assert_eq!(
                read_token_answer(provider, 200, b""),
                KeyVerdict::Unclear,
                "{provider}"
            );
        }
    }

    #[test]
    fn created_applications_are_read_per_service() {
        let forge = br#"{"id": 1, "client_id": "abc", "client_secret": "gto_s"}"#;
        assert_eq!(
            parse_created("forgejo", forge),
            Some(("abc".into(), "gto_s".into()))
        );
        let gitlab = br#"{"id": 2, "application_id": "def", "secret": "gloas-s"}"#;
        assert_eq!(
            parse_created("gitlab", gitlab),
            Some(("def".into(), "gloas-s".into()))
        );
        assert_eq!(
            parse_created("forgejo", br#"{"client_id": "abc", "client_secret": ""}"#),
            None
        );
        assert_eq!(parse_created("gitlab", forge), None);
    }

    #[test]
    fn the_token_header_hides_its_value() {
        let header = token_header("token", "very-secret").unwrap();
        assert!(header.is_sensitive());
        assert!(!format!("{header:?}").contains("very-secret"));
        assert!(token_header("token", "line\nbreak").is_err());
    }
}
