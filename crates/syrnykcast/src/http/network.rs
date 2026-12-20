//! The owner's network check (В-738): how visitors reach the site and whether the parts that keep
//! it reachable — Cloudflare Tunnel's connector, the dynamic DNS updater or the tunnel to the
//! owner's VPS — are working.

use super::{ApiResult, require_owner};
use crate::app::App;
use crate::config::{Config, DyndnsProvider, TunnelProvider};
use crate::{dyndns, netplan, tunnel, vps_relay, wizard};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/v1/admin/network", get(status))
}

/// The path visitors take: directly, directly with a record kept up to date, through the owner's
/// VPS, or through Cloudflare Tunnel.
const fn path_name(tunnel: TunnelProvider, dyndns: DyndnsProvider, vps: bool) -> &'static str {
    match (tunnel, dyndns) {
        (TunnelProvider::Cloudflare, _) => "cloudflare_tunnel",
        _ if vps => "vps_relay",
        (TunnelProvider::None, DyndnsProvider::None) => "direct",
        (TunnelProvider::None, _) => "dynamic_dns",
    }
}

async fn status(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let config = &app.config;
    let vps = vps_relay::in_use(config);
    Ok(Json(json!({
        "path": path_name(config.tunnel.provider, config.dyndns.provider, vps),
        "domain": config.base_url.host_str(),
        "proxy": config.tunnel.provider.public_name(),
        "tunnel": app.tunnel.status(),
        "dyndns": app.dyndns.status(),
        "vps": vps.then(|| json!({
            "address": config.media.announce,
            "tunnel_up": vps_relay::tunnel_is_up(),
        })),
        "manual": manual(config),
    })))
}

/// What the easy way set up, for the «Вручну» panels of the cards (В-757): ports, files, the
/// commands the server runs, and whether Caddy answers on this computer.
fn manual(config: &Config) -> Value {
    let https_port = config.base_url.port().unwrap_or(443);
    let relay_folder = config.data_dir.join(vps_relay::OUTPUT_DIR);
    json!({
        "https_port": https_port,
        "app_address": config.bind.to_string(),
        "media_port": config.media.udp_bind.port(),
        "data_dir": config.data_dir,
        "caddyfile": netplan::CADDYFILE,
        "caddy_answers": wizard::local_port_open(https_port),
        "tunnel_service": config.tunnel_address().map(|address| format!("http://localhost:{}", address.port())),
        "tunnel_token_file": config.data_dir.join(tunnel::TOKEN_FILE),
        "dyndns_token_file": config.data_dir.join(dyndns::TOKEN_FILE),
        "dyndns_every_minutes": dyndns::CHECK_EVERY.as_secs() / 60,
        "dyndns_provider": match config.dyndns.provider {
            DyndnsProvider::Cloudflare => "Cloudflare",
            DyndnsProvider::Desec => "deSEC",
            DyndnsProvider::None => "",
        },
        "relay_folder": &relay_folder,
        "relay_interface": vps_relay::INTERFACE,
        "relay_port": vps_relay::WIREGUARD_PORT,
        "relay_command": vps_relay::home_command(&relay_folder),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_names_what_visitors_go_through() {
        let (none, cloudflare) = (TunnelProvider::None, TunnelProvider::Cloudflare);
        assert_eq!(path_name(none, DyndnsProvider::None, false), "direct");
        assert_eq!(path_name(none, DyndnsProvider::Desec, false), "dynamic_dns");
        assert_eq!(path_name(none, DyndnsProvider::None, true), "vps_relay");
        assert_eq!(
            path_name(cloudflare, DyndnsProvider::None, false),
            "cloudflare_tunnel"
        );
    }
}
