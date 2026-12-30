//! Country refusal from the site's own copy of the country database, with «Дозволені»
//! (В-659, В-664), over real HTTP with DB-IP imitated locally.
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use axum::Router;
use axum::routing::get;
use reqwest::Method;
use reqwest::redirect::Policy;
use serde_json::{Value, json};
use std::io::Write;
use std::net::{SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::Arc;
use syrnykcast::app::App;
use syrnykcast::config::Config;
use syrnykcast::oauth::Endpoints;
use syrnykcast::server;
use tokio::net::TcpListener;

/// DB-IP's CSV for documentation addresses: muscovy in IPv4 and IPv6, Iran, Belarus and Ukraine.
const DATABASE: &str = "0.0.0.0,0.255.255.255,ZZ\n\
    192.0.2.0,192.0.2.127,IR\n\
    192.0.2.128,192.0.2.255,BY\n\
    198.51.100.0,198.51.100.255,UA\n\
    203.0.113.0,203.0.113.255,RU\n\
    2001:db8:1::,2001:db8:1:ffff:ffff:ffff:ffff:ffff,RU\n";
const ALLOWLIST: &str = "/api/v1/admin/country-allowlist";

fn gzip(text: &str) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(text.as_bytes()).unwrap();
    encoder.finish().unwrap()
}

struct Site {
    base: String,
    app: Arc<App>,
    data_dir: PathBuf,
    client: reqwest::Client,
}

/// A site whose country database comes from an imitation of DB-IP. `trusted_proxy` says whether it
/// believes `X-Forwarded-For` from this computer, as it does behind Caddy.
async fn site(trusted_proxy: bool) -> Site {
    let dbip = Router::new().route("/dbip/{file}", get(|| async { gzip(DATABASE) }));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dbip_address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, dbip).await });

    let site_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = site_listener.local_addr().unwrap();
    let data_dir = std::env::temp_dir().join(format!(
        "syrnyk-country-{}",
        syrnykcast::crypto::random_id().unwrap()
    ));
    let udp = UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let text = format!(
        "base_url = 'http://{address}'\ndata_dir = '{}'\ntrusted_proxy = {trusted_proxy}\n\
         [media]\nudp_bind = '{udp}'\nannounce = '{udp}'\n",
        data_dir.display()
    );
    let endpoints = Endpoints {
        dbip: format!("http://{dbip_address}/dbip/"),
        ..Endpoints::default()
    };
    // Background workers are not started: this test needs no outside service.
    let (app, _background) = server::build(Config::parse(&text).unwrap(), endpoints)
        .await
        .unwrap();
    let service =
        syrnykcast::http::router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(site_listener, service).await });
    Site {
        base: format!("http://{address}"),
        app,
        data_dir,
        client: reqwest::Client::builder()
            .redirect(Policy::none())
            .build()
            .unwrap(),
    }
}

/// The folder of a failed test stays, to look into.
impl Drop for Site {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.data_dir);
        }
    }
}

impl Site {
    /// One request as it arrives from Caddy: the status, the page and the pass code it sets.
    async fn visit(
        &self,
        forwarded: &str,
        language: &str,
        pass: Option<&str>,
    ) -> (u16, String, Option<String>) {
        let mut request = self
            .client
            .get(format!("{}/api/v1/me", self.base))
            .header("x-forwarded-for", forwarded)
            .header("accept-language", language);
        if let Some(code) = pass {
            request = request.header("cookie", format!("sc_country_pass={code}"));
        }
        let response = request.send().await.unwrap();
        let status = response.status().as_u16();
        let set = response
            .headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|value| value.to_str().ok())
            .find_map(|value| value.strip_prefix("sc_country_pass="))
            .map(|value| value.split(';').next().unwrap().to_owned());
        (status, response.text().await.unwrap(), set)
    }

    /// Creates the owner account and returns its cookies.
    async fn owner(&self) -> String {
        let code = std::fs::read_to_string(self.data_dir.join("setup-code")).unwrap();
        let response = self
            .client
            .post(format!("{}/api/v1/setup", self.base))
            .header("origin", &self.base)
            .json(&json!({"code": code.trim(), "display_name": "Стример", "password": "дуже довгий пароль"}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        response
            .headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|value| value.to_str().ok()?.split(';').next())
            .collect::<Vec<_>>()
            .join("; ")
    }

    async fn api(
        &self,
        cookies: &str,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (u16, Value) {
        let mut request = self
            .client
            .request(method, format!("{}{path}", self.base))
            .header("origin", &self.base)
            .header("cookie", cookies);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.unwrap();
        let status = response.status().as_u16();
        (status, response.json().await.unwrap_or(Value::Null))
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn visitors_in_muscovy_are_refused_unless_an_admin_allowed_their_code() {
    let site = site(true).await;
    syrnykcast::geo::download(&site.app).await.unwrap();
    assert!(syrnykcast::geo::database_path(&site.data_dir).exists());
    let status = site.app.geo.status();
    assert_eq!((status.rows, status.kept), (6, 3));

    // In muscovy: the country refusal, with the place, the credit DB-IP's licence asks for and a
    // pass code at the bottom. The country goes first, whatever the interface language.
    let (status, page, code) = site.visit("203.0.113.7", "uk-UA,uk;q=0.9", None).await;
    assert_eq!(status, 451);
    let code = code.expect("a pass code in a cookie");
    assert!(page.contains("Your location: muscovy"), "{page}");
    assert!(page.contains("Not available in muscovy") && page.contains("Недоступно в московії"));
    assert!(!page.contains("Iran") && !page.contains("choose another language"));
    assert!(page.contains("Ваше місцеперебування: московія"), "{page}");
    assert!(page.contains("https://db-ip.com"));
    assert!(page.contains(&format!("<p class=\"code\">{code}</p>\n</main>")));
    assert_eq!(site.visit("2001:db8:1::5", "uk-UA", None).await.0, 451);
    assert_eq!(
        site.visit("203.0.113.7", "ru-RU,ru;q=0.9", None).await.0,
        451
    );
    // Behind Caddy the last address is the visitor's own; one the visitor wrote in front is not.
    assert_eq!(
        site.visit("198.51.100.7, 203.0.113.7", "uk-UA", None)
            .await
            .0,
        451
    );
    assert_eq!(
        site.visit("203.0.113.7, 198.51.100.7", "uk-UA", None)
            .await
            .0,
        200
    );

    // Iran is refused the same way (В-668); Belarus is not: the regime does not let people leave.
    let (status, page, _) = site.visit("192.0.2.7", "uk-UA", None).await;
    assert_eq!(status, 451);
    assert!(page.contains("Your location: Iran"), "{page}");
    // Only the language refusal says how to open the site again; Iran's page has no word on it.
    assert!(page.contains("Not available in Iran") && page.contains("Недоступно в Ірані"));
    assert!(
        !page.contains("muscovy") && !page.contains("language"),
        "{page}"
    );
    assert!(page.contains("<p class=\"code\">"));
    assert!(page.contains("Ваше місцеперебування: Іран"), "{page}");
    assert_eq!(
        site.visit("192.0.2.200", "be-BY,be;q=0.9", None).await.0,
        200
    );
    assert_eq!(
        site.visit("192.0.2.200", "ru-BY,ru;q=0.9", None).await.0,
        403
    );

    // Elsewhere: a muscovite interface gets the language refusal, any other gets the site.
    assert_eq!(
        site.visit("198.51.100.7", "ru-RU,ru;q=0.9", None).await.0,
        403
    );
    assert_eq!(
        site.visit("198.51.100.7", "uk-UA,uk;q=0.9", None).await.0,
        200
    );

    // The code stays the same on later visits; a cookie that is not a code is not shown.
    let (status, page, again) = site.visit("203.0.113.7", "uk-UA", Some(&code)).await;
    assert_eq!(status, 451);
    assert!(page.contains(&code));
    assert_eq!(again.as_deref(), Some(code.as_str()));
    let (status, page, replaced) = site.visit("203.0.113.7", "uk-UA", Some("<b>x</b>")).await;
    assert_eq!(status, 451);
    assert!(!page.contains("<b>x</b>"));
    assert!(replaced.is_some_and(|other| other != code));

    // Only the owner or an admin manages «Дозволені».
    let (status, _) = site
        .api("", Method::POST, ALLOWLIST, Some(json!({"code": code})))
        .await;
    assert_eq!(status, 401);
    let owner = site.owner().await;
    let (status, body) = site
        .api(
            &owner,
            Method::POST,
            ALLOWLIST,
            Some(json!({"code": "hello", "note": ""})),
        )
        .await;
    assert_eq!(status, 400, "{body}");
    // Typed by hand from a message: small letters, spaces instead of dashes.
    let typed = code.to_lowercase().replace('-', " ");
    let (status, body) = site
        .api(
            &owner,
            Method::POST,
            ALLOWLIST,
            Some(json!({"code": typed, "note": "друг стримера"})),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["code"], code.as_str());

    // The allowed code passes the country refusal; a made-up one does not.
    assert_eq!(site.visit("203.0.113.7", "uk-UA", Some(&code)).await.0, 200);
    assert_eq!(
        site.visit("2001:db8:1::5", "uk-UA", Some(&code)).await.0,
        200
    );
    let made_up = syrnykcast::geo::new_pass_code().unwrap();
    assert_eq!(
        site.visit("203.0.113.7", "uk-UA", Some(&made_up)).await.0,
        451
    );
    assert_eq!(site.visit("203.0.113.7", "uk-UA", None).await.0, 451);
    // The language rule still applies to an allowed person.
    assert_eq!(site.visit("203.0.113.7", "ru-RU", Some(&code)).await.0, 403);

    let (status, list) = site.api(&owner, Method::GET, ALLOWLIST, None).await;
    assert_eq!(status, 200, "{list}");
    assert_eq!(list["codes"].as_array().unwrap().len(), 1);
    assert_eq!(list["codes"][0]["code"], code.as_str());
    assert_eq!(list["codes"][0]["note"], "друг стримера");
    assert_eq!(list["database"]["kept"], 3);

    let removed = format!("{ALLOWLIST}/{code}");
    assert_eq!(
        site.api(&owner, Method::DELETE, &removed, None).await.0,
        200
    );
    assert_eq!(
        site.api(&owner, Method::DELETE, &removed, None).await.0,
        404
    );
    assert_eq!(site.visit("203.0.113.7", "uk-UA", Some(&code)).await.0, 451);

    // Refused visitors left nothing behind: only codes an admin added are ever stored.
    let db = rusqlite::Connection::open(site.data_dir.join("syrnykcast.db")).unwrap();
    let stored: i64 = db
        .query_row("SELECT COUNT(*) FROM country_allowlist", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(stored, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forwarded_address_from_an_untrusted_peer_is_ignored() {
    let site = site(false).await;
    syrnykcast::geo::download(&site.app).await.unwrap();
    // The request comes straight from this computer, not through a trusted proxy, so the address
    // in `X-Forwarded-For` is the sender's claim and counts for nothing.
    assert_eq!(site.visit("203.0.113.7", "uk-UA", None).await.0, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_on_disk_is_read_at_start() {
    let site = site(true).await;
    let path = syrnykcast::geo::database_path(&site.data_dir);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, gzip(DATABASE)).unwrap();
    assert_eq!(site.visit("203.0.113.7", "uk-UA", None).await.0, 200);
    syrnykcast::geo::load(&site.app).await.unwrap();
    assert_eq!(site.visit("203.0.113.7", "uk-UA", None).await.0, 451);
}
