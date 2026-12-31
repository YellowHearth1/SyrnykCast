//! Who may ask what: every address of the site is asked by a guest, by a viewer without roles and by
//! the owner's browser from another site. The addresses are read from the source, so a new one
//! cannot be forgotten: it refuses strangers, or stands in a list here with the reason.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use reqwest::redirect::Policy;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::net::{SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use syrnykcast::app::App;
use syrnykcast::config::Config;
use syrnykcast::oauth::Endpoints;
use syrnykcast::server;
use tokio::net::TcpListener;

/// What a stranger may change without signing in, and what guards it instead.
const OPEN_TO_GUESTS: &[(&str, &str)] = &[
    // The way in itself: the one-time code, the password, codes of other servers.
    (
        "POST /api/v1/setup",
        "the one-time code from the server's computer",
    ),
    ("POST /api/v1/login", "the password"),
    ("POST /api/v1/logout", "ends only the asker's own session"),
    (
        "POST /api/v1/auth/proof/start",
        "the first step of signing in",
    ),
    (
        "POST /api/v1/auth/proof/verify",
        "the second step of signing in",
    ),
    // An app asks for a connection and gets it only when the owner allows it in the panel.
    (
        "POST /api/v1/app/pair/collect",
        "the secret of that request",
    ),
    // Other services speak here; each has a key of its own.
    ("POST /api/v1/donatello/callback", "the key from Donatello"),
    ("POST /api/v1/monobank/hook/{secret}", "the secret address"),
    ("POST /api/v1/kofi/webhook", "the token from Ko-fi"),
    ("POST /api/v1/buy-me-a-coffee/webhook", "the signature"),
    ("POST /api/v1/patreon/webhook", "the signature"),
    // Notifications of an app without an account: only the asker's own.
    (
        "POST /api/v1/push/app",
        "the address is confirmed by a code sent to it",
    ),
    ("POST /api/v1/push/app/confirm", "that code"),
    (
        "DELETE /api/v1/push/app",
        "takes away only the address it names",
    ),
    // The video of the broadcast, open to everybody who watches.
    ("POST /whep", "limits of the relay"),
    ("DELETE /whep/{token}", "the viewer's own token"),
    ("POST /whep/{token}/quality", "the viewer's own token"),
];

/// What answers something else than «no», though nothing happens.
const NOT_FOUND_FIRST: &[(&str, &str)] = &[(
    "POST /api/v1/mod/filter-queue/{id}",
    "the needed right depends on the message, and there is none under this id",
)];

/// What another site's page may ask with the owner's browser: no cookie counts there.
const WITHOUT_COOKIES: &[(&str, &str)] = &[
    ("PUT /api/v1/app/redemptions/{id}", "a token in the header"),
    ("POST /api/v1/app/rewards", "a token in the header"),
    ("PUT /api/v1/app/rewards/{id}", "a token in the header"),
    ("DELETE /api/v1/app/rewards/{id}", "a token in the header"),
    (
        "POST /api/v1/app/pair/collect",
        "the secret of that request",
    ),
    ("POST /api/v1/donatello/callback", "the key from Donatello"),
    ("POST /api/v1/monobank/hook/{secret}", "the secret address"),
    ("POST /api/v1/kofi/webhook", "the token from Ko-fi"),
    ("POST /api/v1/buy-me-a-coffee/webhook", "the signature"),
    ("POST /api/v1/patreon/webhook", "the signature"),
    ("POST /whep", "limits of the relay"),
    ("DELETE /whep/{token}", "the viewer's own token"),
    ("POST /whep/{token}/quality", "the viewer's own token"),
    ("POST /whip", "the stream key in the header"),
    ("DELETE /whip/{token}", "the stream key in the header"),
];

/// The value of a constant such as `crate::kofi::WEBHOOK_PATH`.
fn constant(path: &str) -> String {
    let (module, name) = path
        .strip_prefix("crate::")
        .and_then(|path| path.rsplit_once("::"))
        .unwrap_or_else(|| {
            panic!("the address of a route is neither a text nor a constant: {path}")
        });
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join(module.replace("::", "/"))
        .with_extension("rs");
    let text = std::fs::read_to_string(source).unwrap();
    let (_, value) = text
        .split_once(&format!("const {name}: &str = \""))
        .unwrap_or_else(|| panic!("{path} is not a text"));
    value.split('"').next().unwrap().to_owned()
}

/// «METHOD /address» of every route in the source of the server, tests of the modules left out.
fn addresses() -> BTreeSet<String> {
    fn files(folder: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files(&path, out);
            } else if path.extension().is_some_and(|kind| kind == "rs") {
                out.push(path);
            }
        }
    }
    let mut sources = Vec::new();
    files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src/http"),
        &mut sources,
    );
    let mut found = BTreeSet::new();
    for source in sources {
        let text = std::fs::read_to_string(&source).unwrap();
        let text = text.split("#[cfg(test)]").next().unwrap();
        for route in text.split(".route(").skip(1) {
            // The methods stand between the address and the bracket that closes `.route(`.
            let (address, rest) = route.split_once(',').unwrap();
            let address = address.trim();
            let address = match address.strip_prefix('"') {
                Some(address) => address.trim_end_matches('"').to_owned(),
                None => constant(address),
            };
            let mut depth = 1;
            let end = rest
                .find(|letter| {
                    depth += match letter {
                        '(' => 1,
                        ')' => -1,
                        _ => 0,
                    };
                    depth == 0
                })
                .unwrap();
            let methods = &rest[..end];
            for method in ["get", "post", "put", "patch", "delete"] {
                let named = methods.match_indices(&format!("{method}(")).any(|(at, _)| {
                    !methods[..at]
                        .ends_with(|letter: char| letter.is_alphanumeric() || letter == '_')
                });
                if named {
                    found.insert(format!("{} {address}", method.to_uppercase()));
                }
            }
        }
    }
    found
}

struct Site {
    base: String,
    app: Arc<App>,
    data_dir: PathBuf,
    client: reqwest::Client,
}

/// The folder of a failed test stays, to look into.
impl Drop for Site {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            std::fs::remove_dir_all(&self.data_dir).ok();
        }
    }
}

/// A site with its owner; background work is not started, so nothing asks an outside service.
async fn site() -> (Site, String) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let data_dir = std::env::temp_dir().join(format!(
        "syrnyk-rights-{}",
        syrnykcast::crypto::random_id().unwrap()
    ));
    let udp = UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let text = format!(
        "base_url = 'http://{address}'\ndata_dir = '{}'\ntrusted_proxy = false\n\
         [media]\nudp_bind = '{udp}'\nannounce = '{udp}'\n",
        data_dir.display()
    );
    let (app, _background) = server::build(Config::parse(&text).unwrap(), Endpoints::default())
        .await
        .unwrap();
    let service =
        syrnykcast::http::router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await });
    let site = Site {
        base: format!("http://{address}"),
        app,
        data_dir,
        client: reqwest::Client::builder()
            .redirect(Policy::none())
            .build()
            .unwrap(),
    };
    let code = std::fs::read_to_string(site.data_dir.join("setup-code")).unwrap();
    let answer = site
        .client
        .post(format!("{}/api/v1/setup", site.base))
        .header("origin", &site.base)
        .json(&json!({"code": code.trim(), "display_name": "Стример", "password": "дуже довгий пароль"}))
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 200);
    let cookie = answer.headers()["set-cookie"].to_str().unwrap();
    let owner = cookie.split(';').next().unwrap().to_owned();
    (site, owner)
}

impl Site {
    /// A viewer who signed in and has no roles.
    async fn viewer(&self, owner: &str) -> String {
        self.app
            .db
            .run(|db| {
                db.execute(
                    "INSERT INTO people (id, display_name, name_key, created_at) VALUES ('viewer', 'Глядач', 'глядач', 1)",
                    [],
                )
            })
            .await
            .unwrap();
        let token = syrnykcast::people::create_session(&self.app, "viewer".into(), 1)
            .await
            .unwrap();
        format!("{}={token}", owner.split('=').next().unwrap())
    }

    /// Asks one address and returns the status with the answer. A body the server does not
    /// understand is corrected by what it says about it, so the answer is about the right to ask.
    async fn ask(&self, address: &str, cookie: &str, origin: &str) -> (u16, String) {
        let (method, path) = address.split_once(' ').unwrap();
        let mut path = path.to_owned();
        if address == "GET /api/v1/mod/user" {
            path.push_str("?platform=twitch&id=1");
        }
        while let (Some(from), Some(to)) = (path.find('{'), path.find('}')) {
            path.replace_range(from..=to, "1");
        }
        let mut body: Option<Value> = None;
        let (mut last, mut said) = (String::new(), String::new());
        for _ in 0..80 {
            let mut request = self
                .client
                .request(method.parse().unwrap(), format!("{}{path}", self.base))
                .header("cookie", cookie)
                .header("origin", origin);
            if let Some(body) = &body {
                request = request.json(body);
            }
            let answer = request.send().await.unwrap();
            let status = answer.status().as_u16();
            let text = answer.text().await.unwrap();
            let after = |beginning: &str| text.strip_prefix(beginning);
            let wrong = after("Failed to deserialize the JSON body into the target type: ")
                // A null in the place of a word from a list is not even JSON to the server.
                .or_else(|| after("Failed to parse the request body as JSON: "));
            if let Some(wrong) = wrong {
                correct(body.get_or_insert_with(|| json!({})), &mut last, wrong);
                wrong.clone_into(&mut said);
            } else if status == 415 && body.is_none() {
                body = Some(json!({}));
            } else {
                return (status, text);
            }
        }
        panic!("{address}: no body was found for it; {body:?} after «{said}»");
    }
}

/// Puts right the one thing the server complains about: «quiet.from: invalid type: null, expected a
/// string at line 1 column 9». Inside a tagged enum it does not say where, so `last`, the field added
/// last, is meant.
fn correct(body: &mut Value, last: &mut String, wrong: &str) {
    let quoted = |text: &str| text.split('`').nth(1).unwrap_or_default().to_owned();
    let (place, wrong) = match wrong.split_once(": ") {
        Some((place, rest)) if !place.contains(' ') => (place, rest),
        _ => ("", wrong),
    };
    let mut at = String::new();
    for step in place.split(['.', '[', ']']).filter(|step| !step.is_empty()) {
        at.push('/');
        at.push_str(step);
    }
    if wrong.starts_with("missing field") {
        let field = quoted(wrong);
        body.pointer_mut(&at).unwrap()[&field] = Value::Null;
        *last = format!("{at}/{field}");
        return;
    }
    let unfinished = |value: &Value| value.is_null() || value == "1" || value == 1;
    if !body.pointer(&at).is_some_and(unfinished) && last.starts_with(&at) {
        at.clone_from(last);
    }
    let Some((_, expected)) = wrong.split_once("expected ") else {
        panic!("the server's word about a body is not understood: {wrong}");
    };
    let expected = expected.split(" at line").next().unwrap();
    *body.pointer_mut(&at).unwrap() = if wrong.starts_with("unknown variant") {
        quoted(expected).into()
    } else if expected.contains("tagged enum") {
        json!({})
    } else if ["value", "string", "variant", "enum"]
        .iter()
        .any(|word| expected.contains(word))
    {
        "1".into()
    } else if expected.contains("bool") {
        true.into()
    } else if expected.contains("sequence") || expected.contains("tuple") {
        json!([])
    } else if expected.contains("struct") || expected.contains("map") {
        json!({})
    } else {
        1.into()
    };
}

fn listed(list: &[(&str, &str)], address: &str) -> bool {
    list.iter().any(|(known, _)| *known == address)
}

/// Every address of a list still exists, so the lists do not outlive what they describe.
fn all_exist(list: &[(&str, &str)], addresses: &BTreeSet<String>) {
    for (address, _) in list {
        assert!(addresses.contains(*address), "{address} is no more");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_address_refuses_those_without_the_right() {
    let addresses = addresses();
    assert!(addresses.len() > 400, "{}", addresses.len());
    for list in [OPEN_TO_GUESTS, NOT_FOUND_FIRST, WITHOUT_COOKIES] {
        all_exist(list, &addresses);
    }
    let (site, owner) = site().await;
    let viewer = site.viewer(&owner).await;
    let mut wrong = Vec::new();
    for address in &addresses {
        let changes = !address.starts_with("GET ");
        let guarded = address.contains(" /api/v1/admin/") || address.contains(" /api/v1/mod/");
        let mut look = async |who: &str, cookie: &str, origin: &str, open: bool| {
            let (status, answer) = site.ask(address, cookie, origin).await;
            // Guessing the tokens of apps is slowed down.
            if status == 429 && address.contains(" /api/v1/app/") {
                return;
            }
            // Another site is refused before anything else is looked at.
            let refused = status == 403 || (status == 401 && who != "another site");
            if refused == open {
                let word = if open {
                    "needlessly in the list"
                } else {
                    "not refused"
                };
                wrong.push(format!("{who}, {word}: {address} → {status} {answer}"));
            }
        };
        let missing = listed(NOT_FOUND_FIRST, address);
        if changes || guarded {
            let open = missing || listed(OPEN_TO_GUESTS, address);
            look("a guest", "", &site.base, open).await;
        }
        if guarded {
            look("a viewer", &viewer, &site.base, missing).await;
        }
        if changes {
            let open = listed(WITHOUT_COOKIES, address);
            for origin in ["https://stream.example.ua", "null", ""] {
                look("another site", &owner, origin, open).await;
            }
        }
    }
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}
