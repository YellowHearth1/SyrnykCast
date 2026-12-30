//! Cloudflare's visitor headers count only on the tunnel door (В-738), over real HTTP: the country
//! and address checks believe them there, the public listener ignores them, and the owner's local
//! door refuses any request that came through Cloudflare.
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use axum::Router;
use axum::routing::get;
use reqwest::redirect::Policy;
use std::io::Write;
use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;
use syrnykcast::app::App;
use syrnykcast::config::Config;
use syrnykcast::oauth::Endpoints;
use syrnykcast::server;
use tokio::net::TcpListener;

/// DB-IP's CSV for documentation addresses: muscovy and Ukraine.
const DATABASE: &str = "0.0.0.0,0.255.255.255,ZZ\n\
    198.51.100.0,198.51.100.255,UA\n\
    203.0.113.0,203.0.113.255,RU\n";

fn gzip(text: &str) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(text.as_bytes()).unwrap();
    encoder.finish().unwrap()
}

/// Serves `router` on a fresh loopback port and returns its base address.
async fn serve(router: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await });
    format!("http://{address}")
}

struct Doors {
    public: String,
    tunnel: String,
    local: String,
    client: reqwest::Client,
    data_dir: std::path::PathBuf,
}

/// The folder of a failed test stays, to look into.
impl Drop for Doors {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.data_dir);
        }
    }
}

/// A site with the Cloudflare tunnel on, its country database loaded, and all three listeners.
async fn site() -> (Arc<App>, Doors) {
    let dbip = serve(Router::new().route("/dbip/{file}", get(|| async { gzip(DATABASE) }))).await;
    let data_dir = std::env::temp_dir().join(format!(
        "syrnyk-tunnel-{}",
        syrnykcast::crypto::random_id().unwrap()
    ));
    let udp = UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    // The public listener believes `X-Forwarded-For` from this computer, as behind Caddy; the
    // Cloudflare headers must still count for nothing there.
    let text = format!(
        "base_url = 'https://stream.example.ua'\ndata_dir = '{}'\ntrusted_proxy = true\n\
         [media]\nudp_bind = '{udp}'\nannounce = '{udp}'\n[tunnel]\nprovider = 'cloudflare'\n",
        data_dir.display()
    );
    let endpoints = Endpoints {
        dbip: format!("{dbip}/dbip/"),
        ..Endpoints::default()
    };
    let (app, _background) = server::build(Config::parse(&text).unwrap(), endpoints)
        .await
        .unwrap();
    syrnykcast::geo::download(&app).await.unwrap();
    let doors = Doors {
        public: serve(syrnykcast::http::router(Arc::clone(&app))).await,
        tunnel: serve(syrnykcast::http::tunnel::router(Arc::clone(&app))).await,
        local: serve(syrnykcast::http::local::router(Arc::clone(&app))).await,
        data_dir,
        client: reqwest::Client::builder()
            .redirect(Policy::none())
            .build()
            .unwrap(),
    };
    (app, doors)
}

impl Doors {
    /// The status of one request with the given Cloudflare headers, as a browser in Ukraine sends it.
    async fn status(&self, base: &str, host: &str, headers: &[(&str, &str)]) -> u16 {
        let mut request = self
            .client
            .get(format!("{base}/api/v1/status"))
            .header("host", host)
            .header("accept-language", "uk-UA,uk;q=0.9");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        request.send().await.unwrap().status().as_u16()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn cloudflare_headers_count_only_through_the_sites_own_tunnel() {
    let (_app, doors) = site().await;
    let host = "stream.example.ua";

    // Through the tunnel: Cloudflare's country and address are the visitor's.
    assert_eq!(
        doors
            .status(&doors.tunnel, host, &[("cf-ipcountry", "RU")])
            .await,
        451
    );
    assert_eq!(
        doors
            .status(
                &doors.tunnel,
                host,
                &[("cf-connecting-ip", "203.0.113.7"), ("cf-ipcountry", "XX")]
            )
            .await,
        451,
        "a muscovite address is refused even when Cloudflare finds no country"
    );
    assert_eq!(
        doors
            .status(
                &doors.tunnel,
                host,
                &[("cf-connecting-ip", "198.51.100.7"), ("cf-ipcountry", "UA")]
            )
            .await,
        200
    );
    // `X-Forwarded-For` is not read on the tunnel door: a visitor can write anything there.
    assert_eq!(
        doors
            .status(
                &doors.tunnel,
                host,
                &[
                    ("cf-connecting-ip", "198.51.100.7"),
                    ("x-forwarded-for", "203.0.113.7")
                ]
            )
            .await,
        200
    );

    // The same headers sent to the public listener are someone's text and change nothing.
    assert_eq!(
        doors
            .status(
                &doors.public,
                host,
                &[("cf-connecting-ip", "203.0.113.7"), ("cf-ipcountry", "RU")]
            )
            .await,
        200
    );
    // The public listener keeps its own rules: the address Caddy forwards is still checked.
    assert_eq!(
        doors
            .status(&doors.public, host, &[("x-forwarded-for", "203.0.113.7")])
            .await,
        451
    );

    // The owner's local door answers this computer, but never a request that came through
    // Cloudflare, so a tunnel aimed at the wrong port cannot open it to the internet.
    assert_eq!(doors.status(&doors.local, "localhost", &[]).await, 200);
    assert_eq!(
        doors
            .status(
                &doors.local,
                "localhost",
                &[("cf-ray", "8f0c2a1b3c4d5e6f-KBP")]
            )
            .await,
        403
    );
    assert_eq!(
        doors
            .status(
                &doors.local,
                "localhost",
                &[("cf-connecting-ip", "198.51.100.7")]
            )
            .await,
        403
    );
}

/// A site behind the tunnel says so on its privacy page and in `/api/v1/status` (В-738, В-739).
#[tokio::test(flavor = "multi_thread")]
async fn a_tunnelled_site_tells_viewers_and_other_sites_about_cloudflare() {
    let (_app, doors) = site().await;
    let privacy = doors
        .client
        .get(format!("{}/privacy", doors.public))
        .header("host", "stream.example.ua")
        .header("accept-language", "uk-UA,uk;q=0.9")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        privacy.contains("id=\"cloudflare\""),
        "the Cloudflare section is there"
    );
    assert!(privacy.contains("її бачить лише Cloudflare"));
    assert!(privacy.contains("only Cloudflare, which this site runs through"));
    assert!(
        !privacy.contains("її не отримують"),
        "no line promises that no third party sees the address"
    );
    assert!(!privacy.contains("{{"), "every placeholder is filled");

    let status: serde_json::Value = doors
        .client
        .get(format!("{}/api/v1/status", doors.public))
        .header("host", "stream.example.ua")
        .header("accept-language", "uk-UA,uk;q=0.9")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(status["proxy"], "cloudflare");
}
