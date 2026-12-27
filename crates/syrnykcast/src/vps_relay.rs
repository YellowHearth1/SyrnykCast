//! A VPS of the owner's as the site's public address (В-738): the full path for a home connection
//! without a public address (CGNAT), video included.
//!
//! The home computer keeps an outgoing WireGuard tunnel to the VPS. The VPS forwards TCP 80, the
//! HTTPS port and the video port (UDP, and TCP for networks without UDP) into the tunnel with DNAT
//! only, so the home server still sees every visitor's own address: country refusal, bot
//! protection and Caddy work as with a public address. Replies have to leave through the tunnel too, so at home everything sent from the
//! tunnel address goes by a routing table of its own (`ip rule from … lookup`), and the video
//! relay binds to the tunnel address. Nothing else of the home computer goes through the VPS.
//!
//! The wizard generates both sides: a `wg-quick` file for this computer and one script the owner
//! pastes into the VPS. Keys come from WireGuard's own `wg` program and are kept sealed.

use crate::crypto::SecretBox;
use crate::tunnel::{TokenError, write_private};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// Name of the tunnel interface on both sides.
pub const INTERFACE: &str = "wg-syrnyk";
/// The home end of the tunnel. A /30 of its own, unlikely to meet a home network's range.
pub const HOME_ADDRESS: Ipv4Addr = Ipv4Addr::new(10, 66, 66, 2);
/// The VPS end of the tunnel.
pub const VPS_ADDRESS: Ipv4Addr = Ipv4Addr::new(10, 66, 66, 1);
/// WireGuard's usual port on the VPS.
pub const WIREGUARD_PORT: u16 = 51820;
/// Routing table at home for everything sent from the tunnel address; also the rule's priority.
pub const ROUTE_TABLE: u32 = 51820;
/// Keeps the tunnel open through the home router's NAT while nothing is streamed.
const KEEPALIVE_SECONDS: u16 = 25;
/// File in the data directory with the sealed private keys of both sides.
pub(crate) const KEYS_FILE: &str = "vps-relay.sealed";
/// Label the keys are sealed under.
const KEYS_LABEL: &str = "vps_relay_keys";
/// Folder in the data directory with the generated files.
pub const OUTPUT_DIR: &str = "vps-relay";

/// Ports the VPS forwards to the home computer: the video port goes over UDP and TCP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForwardedPorts {
    /// HTTPS port of the site.
    pub https: u16,
    /// UDP port of the video relay.
    pub media: u16,
}

/// Private keys of both ends, as `wg genkey` prints them.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PrivateKeys {
    home: String,
    vps: String,
}

/// All four keys, checked to be plain WireGuard keys before they reach a file.
#[derive(Debug, Clone)]
pub struct Keys {
    home_private: String,
    home_public: String,
    vps_private: String,
    vps_public: String,
}

/// Why the relay files could not be made.
#[derive(Debug, thiserror::Error)]
pub enum RelayError {
    /// WireGuard's tools are not installed.
    #[error("не знайдено програми wg: встановіть пакунок wireguard-tools")]
    NoWireguardTools,
    /// `wg` printed something that is not a key.
    #[error("програма wg видала незрозумілий ключ")]
    BadKey,
    /// Running `wg` failed.
    #[error("не вдалося запустити wg: {0}")]
    Io(#[from] std::io::Error),
    /// Sealing or storing the keys failed.
    #[error(transparent)]
    Store(#[from] TokenError),
}

/// True for a WireGuard key: 32 bytes in standard base64, 44 characters ending with `=`.
#[must_use]
pub fn key_looks_valid(key: &str) -> bool {
    key.len() == 44
        && key.ends_with('=')
        && key[..43]
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'+' || byte == b'/')
}

async fn wg(args: &[&str], input: Option<&str>) -> Result<String, RelayError> {
    let mut child = match Command::new("wg")
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(child) => child,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(RelayError::NoWireguardTools);
        }
        Err(error) => return Err(error.into()),
    };
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        stdin.write_all(text.as_bytes()).await?;
        stdin.write_all(b"\n").await?;
    }
    let output = child.wait_with_output().await?;
    let key = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if output.status.success() && key_looks_valid(&key) {
        Ok(key)
    } else {
        Err(RelayError::BadKey)
    }
}

async fn public_key(private: &str) -> Result<String, RelayError> {
    if !key_looks_valid(private) {
        return Err(RelayError::BadKey);
    }
    wg(&["pubkey"], Some(private)).await
}

fn keys_path(data_dir: &Path) -> PathBuf {
    data_dir.join(KEYS_FILE)
}

/// The keys of both ends: the saved ones, or new ones from `wg genkey`, sealed before use. Keeping
/// them means saving the wizard again does not break a VPS that is already set up.
///
/// # Errors
/// Fails without WireGuard's tools or when the keys cannot be stored.
pub async fn load_or_create_keys(secrets: &SecretBox, data_dir: &Path) -> Result<Keys, RelayError> {
    let saved = std::fs::read(keys_path(data_dir))
        .ok()
        .and_then(|sealed| secrets.open(KEYS_LABEL, &sealed).ok())
        .and_then(|plain| serde_json::from_slice::<PrivateKeys>(&plain).ok())
        .filter(|keys| key_looks_valid(&keys.home) && key_looks_valid(&keys.vps));
    let private = match saved {
        Some(keys) => keys,
        None => {
            let keys = PrivateKeys {
                home: wg(&["genkey"], None).await?,
                vps: wg(&["genkey"], None).await?,
            };
            let plain = serde_json::to_vec(&keys).map_err(std::io::Error::other)?;
            let sealed = secrets.seal(KEYS_LABEL, &plain).map_err(TokenError::from)?;
            write_private(&keys_path(data_dir), &sealed)?;
            keys
        }
    };
    Ok(Keys {
        home_public: public_key(&private.home).await?,
        vps_public: public_key(&private.vps).await?,
        home_private: private.home,
        vps_private: private.vps,
    })
}

/// Forgets the keys, when the owner leaves the VPS path.
pub fn forget_keys(data_dir: &Path) {
    // A missing file is the wanted result already.
    let _ = std::fs::remove_file(keys_path(data_dir));
    let _ = std::fs::remove_dir_all(data_dir.join(OUTPUT_DIR));
}

/// True when the VPS address can be a server on the internet.
#[must_use]
pub fn vps_address_usable(address: Ipv4Addr) -> bool {
    crate::netguard::is_public_ip(IpAddr::V4(address))
}

/// The `wg-quick` file for this computer, `/etc/wireguard/wg-syrnyk.conf`.
#[must_use]
pub fn home_config(keys: &Keys, vps: Ipv4Addr) -> String {
    let mut text = String::new();
    // `Table = off` keeps wg-quick from routing the whole computer through the VPS: only what is
    // sent from the tunnel address (replies to visitors) takes the tunnel.
    let _ = write!(
        text,
        "# SyrnykCast: the site's public address is the VPS {vps}. Generated by `syrnykcast setup`.\n\
         [Interface]\n\
         PrivateKey = {private}\n\
         Address = {HOME_ADDRESS}/30\n\
         Table = off\n\
         PostUp = ip -4 rule add from {HOME_ADDRESS} lookup {ROUTE_TABLE} priority {ROUTE_TABLE}\n\
         PostUp = ip -4 route add default dev %i table {ROUTE_TABLE}\n\
         PreDown = ip -4 rule del from {HOME_ADDRESS} lookup {ROUTE_TABLE} priority {ROUTE_TABLE}\n\
         \n\
         [Peer]\n\
         PublicKey = {vps_public}\n\
         Endpoint = {vps}:{WIREGUARD_PORT}\n\
         # Visitors' packets arrive with their own addresses, so any source is accepted from the VPS.\n\
         AllowedIPs = 0.0.0.0/0\n\
         PersistentKeepalive = {KEEPALIVE_SECONDS}\n",
        private = keys.home_private,
        vps_public = keys.vps_public,
    );
    text
}

/// The nftables rules of the VPS: forward the site's ports into the tunnel, change nothing else.
#[must_use]
pub fn vps_rules(ports: ForwardedPorts) -> String {
    let tcp = tcp_list(ports);
    // The first two lines make loading the file again replace the table instead of doubling it.
    format!(
        "table ip syrnykcast_relay\n\
         delete table ip syrnykcast_relay\n\
         table ip syrnykcast_relay {{\n\
         \tchain prerouting {{\n\
         \t\ttype nat hook prerouting priority dstnat; policy accept;\n\
         \t\tiifname != \"{INTERFACE}\" tcp dport {{ {tcp} }} dnat to {HOME_ADDRESS}\n\
         \t\tiifname != \"{INTERFACE}\" udp dport {media} dnat to {HOME_ADDRESS}\n\
         \t}}\n\
         }}\n",
        media = ports.media,
    )
}

/// One script for the VPS, pasted into its terminal as root: installs WireGuard and nftables if
/// needed, writes the tunnel and the forwarding rules, and starts the tunnel now and after reboot.
#[must_use]
pub fn vps_script(keys: &Keys, ports: ForwardedPorts) -> String {
    format!(
        "#!/bin/sh\n\
         # SyrnykCast: this VPS forwards the site and its video to the home computer over WireGuard.\n\
         # Run as root on the VPS. Generated by `syrnykcast setup`; it holds the VPS's private key.\n\
         set -eu\n\
         umask 077\n\
         if ! command -v wg >/dev/null || ! command -v nft >/dev/null; then\n\
         \tif command -v apt-get >/dev/null; then apt-get update && apt-get install -y wireguard-tools nftables\n\
         \telif command -v dnf >/dev/null; then dnf install -y wireguard-tools nftables\n\
         \telif command -v pacman >/dev/null; then pacman -S --needed --noconfirm wireguard-tools nftables\n\
         \telse echo 'Install wireguard-tools and nftables, then run this script again.' >&2; exit 1\n\
         \tfi\n\
         fi\n\
         mkdir -p /etc/wireguard\n\
         cat > /etc/wireguard/{INTERFACE}.nft <<'RULES'\n\
         {rules}\
         RULES\n\
         cat > /etc/wireguard/{INTERFACE}.conf <<'TUNNEL'\n\
         [Interface]\n\
         PrivateKey = {vps_private}\n\
         Address = {VPS_ADDRESS}/30\n\
         ListenPort = {WIREGUARD_PORT}\n\
         PostUp = sysctl -q -w net.ipv4.ip_forward=1\n\
         PostUp = nft -f /etc/wireguard/{INTERFACE}.nft\n\
         PostDown = nft delete table ip syrnykcast_relay\n\
         \n\
         [Peer]\n\
         PublicKey = {home_public}\n\
         AllowedIPs = {HOME_ADDRESS}/32\n\
         TUNNEL\n\
         if command -v systemctl >/dev/null; then\n\
         \tsystemctl enable wg-quick@{INTERFACE}\n\
         \tsystemctl restart wg-quick@{INTERFACE}\n\
         else\n\
         \twg-quick down {INTERFACE} 2>/dev/null || true\n\
         \twg-quick up {INTERFACE}\n\
         fi\n\
         echo 'The tunnel is ready. Open UDP {WIREGUARD_PORT}, TCP {tcp_list} and UDP {media} in the VPS provider firewall.'\n",
        rules = vps_rules(ports),
        vps_private = keys.vps_private,
        home_public = keys.home_public,
        tcp_list = tcp_list(ports),
        media = ports.media,
    )
}

/// TCP ports the VPS forwards: the site's and, for viewers whose network blocks UDP, the video port
/// over TCP (ICE-TCP), each once.
fn tcp_list(ports: ForwardedPorts) -> String {
    let mut list = vec![80, ports.https, ports.media];
    list.sort_unstable();
    list.dedup();
    list.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Whether this site sends its video through the owner's VPS: the relay listens on the tunnel.
#[must_use]
pub fn in_use(config: &crate::config::Config) -> bool {
    config.media.udp_bind.ip() == std::net::IpAddr::V4(HOME_ADDRESS)
}

/// The dinit service that brings the tunnel up at boot, `/etc/dinit.d/wg-syrnyk`. The site's own
/// service restarts until the tunnel is there, so no ordering between the two is needed.
#[must_use]
pub fn dinit_service() -> String {
    format!(
        "# SyrnykCast: the WireGuard tunnel to the owner's VPS. Generated by `syrnykcast setup`.\n\
         type = scripted\n\
         command = /usr/bin/wg-quick up {INTERFACE}\n\
         stop-command = /usr/bin/wg-quick down {INTERFACE}\n\
         depends-on = network.target\n"
    )
}

/// The OpenRC service that brings the tunnel up at boot, `/etc/init.d/wg-syrnyk`.
#[must_use]
pub fn openrc_service() -> String {
    format!(
        "#!/sbin/openrc-run\n\
         # SyrnykCast: the WireGuard tunnel to the owner's VPS. Generated by `syrnykcast setup`.\n\
         description=\"SyrnykCast: WireGuard tunnel to the VPS\"\n\
         \n\
         depend() {{\n\
         \tneed net\n\
         \tbefore syrnykcast\n\
         }}\n\
         \n\
         start() {{\n\
         \tebegin \"Starting the tunnel {INTERFACE}\"\n\
         \t/usr/bin/wg-quick up {INTERFACE}\n\
         \teend $?\n\
         }}\n\
         \n\
         stop() {{\n\
         \tebegin \"Stopping the tunnel {INTERFACE}\"\n\
         \t/usr/bin/wg-quick down {INTERFACE}\n\
         \teend $?\n\
         }}\n"
    )
}

/// The one script the owner runs at home with `sudo`: installs the tunnel file and a service for
/// whichever init system the computer has, and starts the tunnel now and after every reboot.
/// Running it again after the wizard changed something replaces the files and restarts the tunnel.
#[must_use]
pub fn home_install_script() -> String {
    format!(
        "#!/bin/sh\n\
         # SyrnykCast: install the tunnel to the VPS on this computer. Generated by `syrnykcast setup`.\n\
         set -eu\n\
         cd \"$(dirname \"$0\")\"\n\
         install -D -m 600 {INTERFACE}.conf /etc/wireguard/{INTERFACE}.conf\n\
         if command -v dinitctl >/dev/null && [ -d /etc/dinit.d ]; then\n\
         \tdinitctl stop {INTERFACE} 2>/dev/null || true\n\
         \tinstall -m 644 {INTERFACE}.dinit /etc/dinit.d/{INTERFACE}\n\
         \tdinitctl reload {INTERFACE} 2>/dev/null || true\n\
         \tdinitctl enable {INTERFACE} 2>/dev/null || dinitctl start {INTERFACE}\n\
         elif command -v rc-update >/dev/null; then\n\
         \tinstall -m 755 {INTERFACE}.openrc /etc/init.d/{INTERFACE}\n\
         \trc-update add {INTERFACE} default\n\
         \trc-service {INTERFACE} restart\n\
         elif command -v systemctl >/dev/null; then\n\
         \tsystemctl enable wg-quick@{INTERFACE}\n\
         \tsystemctl restart wg-quick@{INTERFACE}\n\
         else\n\
         \twg-quick down {INTERFACE} 2>/dev/null || true\n\
         \twg-quick up {INTERFACE}\n\
         \techo 'No dinit, OpenRC or systemd found: after a reboot run sudo wg-quick up {INTERFACE}' >&2\n\
         \texit 0\n\
         fi\n\
         echo 'The tunnel to the VPS is up and starts by itself after a reboot.'\n"
    )
}

/// The command the wizard shows for this computer.
#[must_use]
pub fn home_command(folder: &Path) -> String {
    format!("sudo sh '{}'", folder.join("install-home.sh").display())
}

/// Where the relay binds and what it announces in the VPS path: the tunnel address locally, the
/// VPS's address to viewers.
#[must_use]
pub fn media_addresses(vps: Ipv4Addr, media_port: u16) -> (SocketAddr, SocketAddr) {
    (
        SocketAddr::new(IpAddr::V4(HOME_ADDRESS), media_port),
        SocketAddr::new(IpAddr::V4(vps), media_port),
    )
}

/// True when this computer has the tunnel's home address, that is, the tunnel is up.
#[must_use]
pub fn tunnel_is_up() -> bool {
    std::net::UdpSocket::bind((HOME_ADDRESS, 0)).is_ok()
}

/// Writes the generated files into the data directory and returns their folder.
///
/// # Errors
/// Fails when the folder or a file cannot be written.
pub fn write_files(
    data_dir: &Path,
    keys: &Keys,
    vps: Ipv4Addr,
    ports: ForwardedPorts,
) -> std::io::Result<PathBuf> {
    let folder = data_dir.join(OUTPUT_DIR);
    std::fs::create_dir_all(&folder)?;
    write_private(
        &folder.join(format!("{INTERFACE}.conf")),
        home_config(keys, vps).as_bytes(),
    )?;
    write_private(
        &folder.join("vps-setup.sh"),
        vps_script(keys, ports).as_bytes(),
    )?;
    write_private(
        &folder.join(format!("{INTERFACE}.dinit")),
        dinit_service().as_bytes(),
    )?;
    write_private(
        &folder.join(format!("{INTERFACE}.openrc")),
        openrc_service().as_bytes(),
    )?;
    write_private(
        &folder.join("install-home.sh"),
        home_install_script().as_bytes(),
    )?;
    Ok(folder)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// An obviously made-up key: one letter 43 times and the padding, as long as a real one.
    fn fake_key(letter: char) -> String {
        format!("{}=", letter.to_string().repeat(43))
    }

    fn keys() -> Keys {
        Keys {
            home_private: fake_key('h'),
            home_public: fake_key('H'),
            vps_private: fake_key('v'),
            vps_public: fake_key('V'),
        }
    }

    const PORTS: ForwardedPorts = ForwardedPorts {
        https: 443,
        media: 3478,
    };
    // A public resolver stands in for a VPS: documentation ranges count as not public.
    const VPS: Ipv4Addr = Ipv4Addr::new(9, 9, 9, 9);

    #[test]
    fn keys_are_recognised() {
        let keys = keys();
        for key in [
            &keys.home_private,
            &keys.home_public,
            &keys.vps_private,
            &keys.vps_public,
        ] {
            assert!(key_looks_valid(key), "{key}");
        }
        assert!(!key_looks_valid("short="));
        let real_length = fake_key('k');
        assert!(
            !key_looks_valid(&real_length.replacen('k', "\n", 1)),
            "no line breaks"
        );
        assert!(
            !key_looks_valid(&real_length.replace('=', "k")),
            "the padding is there"
        );
        assert!(
            !key_looks_valid(&real_length.replacen('k', "'", 1)),
            "nothing a file could break on"
        );
    }

    #[test]
    fn home_sends_only_its_replies_through_the_vps() {
        let text = home_config(&keys(), VPS);
        assert!(text.contains(&format!("PrivateKey = {}", fake_key('h'))));
        assert!(text.contains(&format!("PublicKey = {}", fake_key('V'))));
        assert!(
            !text.contains(&fake_key('v')),
            "the VPS's private key stays out"
        );
        assert!(text.contains("Endpoint = 9.9.9.9:51820"));
        assert!(
            text.contains("Table = off"),
            "the whole computer is not routed through the VPS"
        );
        assert!(text.contains("ip -4 rule add from 10.66.66.2 lookup 51820"));
        assert!(text.contains("AllowedIPs = 0.0.0.0/0"));
        assert!(text.contains("PersistentKeepalive = 25"));
    }

    #[test]
    fn the_vps_forwards_the_site_ports_without_hiding_visitors() {
        let rules = vps_rules(PORTS);
        assert!(rules.contains("tcp dport { 80, 443, 3478 } dnat to 10.66.66.2"));
        assert!(rules.contains("udp dport 3478 dnat to 10.66.66.2"));
        assert!(
            rules.contains("iifname != \"wg-syrnyk\""),
            "no loop back into the tunnel"
        );
        assert!(
            !rules.contains("masquerade") && !rules.contains("snat"),
            "visitors keep their addresses"
        );
        assert!(rules.starts_with("table ip syrnykcast_relay\ndelete table ip syrnykcast_relay\n"));
        assert!(
            vps_rules(ForwardedPorts {
                https: 80,
                media: 3479
            })
            .contains("tcp dport { 80, 3479 }")
        );

        let script = vps_script(&keys(), PORTS);
        assert!(script.contains(&format!("PrivateKey = {}", fake_key('v'))));
        assert!(script.contains(&format!("PublicKey = {}", fake_key('H'))));
        assert!(
            !script.contains(&fake_key('h')),
            "the home private key stays home"
        );
        assert!(script.contains("AllowedIPs = 10.66.66.2/32"));
        assert!(script.contains("ListenPort = 51820"));
        assert!(script.contains("systemctl enable wg-quick@wg-syrnyk"));
        // Every heredoc is closed, so the shell does not swallow the rest of the script.
        assert_eq!(
            script.matches("<<'RULES'").count(),
            script.lines().filter(|line| *line == "RULES").count()
        );
        assert_eq!(
            script.matches("<<'TUNNEL'").count(),
            script.lines().filter(|line| *line == "TUNNEL").count()
        );
    }

    /// `sh -n` reads a script without running it: a broken quote or heredoc fails here.
    fn shell_accepts(script: &str) -> bool {
        use std::io::Write;
        let mut child = std::process::Command::new("sh")
            .arg("-n")
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(script.as_bytes())
            .unwrap();
        child.wait().unwrap().success()
    }

    #[test]
    fn the_tunnel_starts_by_itself_after_a_reboot() {
        let dinit = dinit_service();
        assert!(dinit.contains("type = scripted"));
        assert!(dinit.contains("command = /usr/bin/wg-quick up wg-syrnyk"));
        assert!(dinit.contains("stop-command = /usr/bin/wg-quick down wg-syrnyk"));
        assert!(dinit.contains("depends-on = network.target"));
        let openrc = openrc_service();
        assert!(openrc.starts_with("#!/sbin/openrc-run\n"));
        assert!(openrc.contains("need net") && openrc.contains("before syrnykcast"));
        let install = home_install_script();
        for line in [
            "install -D -m 600 wg-syrnyk.conf /etc/wireguard/wg-syrnyk.conf",
            "install -m 644 wg-syrnyk.dinit /etc/dinit.d/wg-syrnyk",
            "dinitctl enable wg-syrnyk",
            "install -m 755 wg-syrnyk.openrc /etc/init.d/wg-syrnyk",
            "rc-update add wg-syrnyk default",
            "systemctl enable wg-quick@wg-syrnyk",
        ] {
            assert!(install.contains(line), "{line}");
        }
        assert_eq!(
            home_command(Path::new("/var/lib/syrnykcast/vps-relay")),
            "sudo sh '/var/lib/syrnykcast/vps-relay/install-home.sh'"
        );
        for script in [install, openrc, vps_script(&keys(), PORTS)] {
            assert!(shell_accepts(&script), "{script}");
        }
    }

    #[test]
    fn video_binds_to_the_tunnel_and_is_announced_on_the_vps() {
        let (bind, announce) = media_addresses(VPS, 3478);
        assert_eq!(bind, "10.66.66.2:3478".parse().unwrap());
        assert_eq!(announce, "9.9.9.9:3478".parse().unwrap());
        assert!(vps_address_usable(VPS));
        assert!(!vps_address_usable(Ipv4Addr::new(192, 168, 1, 10)));
        assert!(!vps_address_usable(Ipv4Addr::new(100, 64, 1, 1)));
    }

    #[tokio::test]
    async fn keys_are_kept_sealed_and_reused() {
        if Command::new("wg").arg("--version").output().await.is_err() {
            // Without wireguard-tools there is nothing to generate keys with; covered by the check.
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "syrnyk-vps-relay-{}",
            crate::crypto::random_id().unwrap()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let secrets = SecretBox::load_or_create(&dir.join("secret.key")).unwrap();
        let first = load_or_create_keys(&secrets, &dir).await.unwrap();
        let again = load_or_create_keys(&secrets, &dir).await.unwrap();
        assert_eq!(first.home_public, again.home_public);
        assert_eq!(first.vps_private, again.vps_private);
        assert_ne!(first.home_public, first.vps_public);
        let on_disk = std::fs::read(keys_path(&dir)).unwrap();
        assert!(
            !on_disk
                .windows(12)
                .any(|window| window == &first.home_private.as_bytes()[..12])
        );
        let folder = write_files(&dir, &first, VPS, PORTS).unwrap();
        for file in [
            "vps-setup.sh",
            "install-home.sh",
            "wg-syrnyk.conf",
            "wg-syrnyk.dinit",
            "wg-syrnyk.openrc",
        ] {
            assert!(folder.join(file).exists(), "{file}");
        }
        forget_keys(&dir);
        assert!(!keys_path(&dir).exists() && !folder.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
