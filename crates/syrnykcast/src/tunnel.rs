//! Cloudflare Tunnel for a home connection without a usable public address (В-738).
//!
//! The owner creates the tunnel in Cloudflare's dashboard and pastes its token into the setup
//! wizard. The token is stored sealed with the site's other secrets, and the server runs
//! `cloudflared` itself, handing the token over in the `TUNNEL_TOKEN` environment variable so it
//! never shows in the process list. `cloudflared` opens outgoing connections only, so the router
//! needs no open ports. Off by default: Cloudflare decrypts the traffic and sees every visitor's
//! address, which the owner accepts explicitly in the wizard.

use crate::app::App;
use crate::crypto::{CryptoError, SecretBox};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use syrnyk_bridge::now_ms;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

/// File in the data directory holding the sealed tunnel token.
pub(crate) const TOKEN_FILE: &str = "cloudflare-tunnel.sealed";
/// Label the token is sealed under, so it cannot be swapped with another secret.
const TOKEN_LABEL: &str = "cloudflare_tunnel_token";
/// Dashboard tokens are base64 of a small JSON object; anything far outside this is a paste error.
const TOKEN_LENGTH: std::ops::RangeInclusive<usize> = 60..=4096;
/// First wait after `cloudflared` stops; it doubles up to the maximum while it keeps failing.
const FIRST_RETRY: Duration = Duration::from_secs(5);
const LAST_RETRY: Duration = Duration::from_secs(5 * 60);
/// A run this long counts as healthy, so the next failure starts the waits from the beginning.
const HEALTHY_RUN: Duration = Duration::from_secs(10 * 60);
/// Longest error text kept for the owner's check.
const DETAIL_LIMIT: usize = 300;
/// Runs of base64-like characters at least this long are hidden from the kept text, in case a
/// future `cloudflared` prints a token or a credential.
const SECRET_RUN: usize = 40;

/// What the tunnel is doing, for the owner's checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// No tunnel in the settings.
    Off,
    /// The tunnel is on, but no token was saved.
    NoToken,
    /// `cloudflared` is not installed.
    NotInstalled,
    /// `cloudflared` runs and has not connected yet.
    Starting,
    /// At least one connection to Cloudflare is up.
    Connected,
    /// `cloudflared` stopped; the server starts it again after a pause.
    Stopped,
}

/// The tunnel's state and the last thing worth telling the owner.
#[derive(Debug, Clone, Serialize)]
pub struct TunnelStatus {
    /// Current phase.
    pub phase: Phase,
    /// Last error or exit message from `cloudflared`, with anything secret-looking hidden.
    pub detail: String,
    /// When the phase began.
    pub since_ms: i64,
}

/// Shared tunnel state.
#[derive(Debug)]
pub struct TunnelState(Mutex<TunnelStatus>);

impl Default for TunnelState {
    fn default() -> Self {
        Self(Mutex::new(TunnelStatus {
            phase: Phase::Off,
            detail: String::new(),
            since_ms: now_ms(),
        }))
    }
}

impl TunnelState {
    /// A copy of the current state.
    #[must_use]
    pub fn status(&self) -> TunnelStatus {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set(&self, phase: Phase, detail: impl Into<String>) {
        let mut status = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if status.phase != phase {
            status.since_ms = now_ms();
        }
        status.phase = phase;
        status.detail = detail.into();
    }
}

fn token_path(data_dir: &Path) -> PathBuf {
    data_dir.join(TOKEN_FILE)
}

/// True when the text can be a token copied from Cloudflare's dashboard: one run of base64
/// characters of a sensible length. The wizard checks this before saving.
#[must_use]
pub fn token_looks_valid(token: &str) -> bool {
    TOKEN_LENGTH.contains(&token.len())
        && token.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=' | b'-' | b'_')
        })
}

/// The token from whatever the owner pasted: the bare token, or the whole install command shown
/// in the dashboard (`cloudflared service install eyJ…`), whose last word is the token.
#[must_use]
pub fn token_from_paste(text: &str) -> Option<String> {
    let last = text.split_whitespace().last()?;
    token_looks_valid(last).then(|| last.to_owned())
}

/// Seals the token into the data directory, readable by the server's user only.
///
/// # Errors
/// Fails when sealing or writing fails.
pub fn save_token(secrets: &SecretBox, data_dir: &Path, token: &str) -> Result<(), TokenError> {
    let sealed = secrets.seal(TOKEN_LABEL, token.as_bytes())?;
    write_private(&token_path(data_dir), &sealed)?;
    Ok(())
}

/// Writes a file only the server's user can read, replacing the old one in a single step.
pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let temporary = path.with_extension("tmp");
    // A leftover from an interrupted write would block `create_new`.
    let _ = std::fs::remove_file(&temporary);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(&temporary, path)
}

/// Removes the saved token, when the owner turns the tunnel off.
pub fn forget_token(data_dir: &Path) {
    // A missing file is the wanted result already.
    let _ = std::fs::remove_file(token_path(data_dir));
}

/// The saved token, if there is one and it opens with this site's key.
#[must_use]
pub fn load_token(secrets: &SecretBox, data_dir: &Path) -> Option<String> {
    let sealed = std::fs::read(token_path(data_dir)).ok()?;
    let plain = secrets.open(TOKEN_LABEL, &sealed).ok()?;
    String::from_utf8(plain).ok()
}

/// The token could not be stored.
#[derive(Debug, thiserror::Error)]
pub enum TokenError {
    /// Sealing failed.
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    /// Writing the file failed.
    #[error("не вдалося записати токен тунелю: {0}")]
    Io(#[from] std::io::Error),
}

/// What one line of `cloudflared`'s log says.
#[derive(Debug, PartialEq, Eq)]
enum LogLine {
    Connected,
    Error(String),
    Other,
}

fn read_log_line(line: &str) -> LogLine {
    if line.contains("Registered tunnel connection") {
        return LogLine::Connected;
    }
    // `cloudflared` writes «<time> ERR <message>»; the time is of no use to the owner.
    match line.split_once(" ERR ") {
        Some((_, message)) => LogLine::Error(hide_secrets(message.trim())),
        None => LogLine::Other,
    }
}

/// Replaces long base64-like runs with «…» and shortens the text.
fn hide_secrets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.len() >= SECRET_RUN {
            out.push('…');
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for character in text.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '+' | '/' | '=' | '-' | '_') {
            run.push(character);
        } else {
            flush(&mut run, &mut out);
            out.push(character);
        }
    }
    flush(&mut run, &mut out);
    out.chars().take(DETAIL_LIMIT).collect()
}

/// Keeps `cloudflared` running while the server runs. Does nothing when no tunnel is set.
pub async fn run(app: Arc<App>) {
    let Some(address) = app.config.tunnel_address() else {
        return;
    };
    let mut wait = FIRST_RETRY;
    loop {
        let Some(token) = load_token(&app.secrets, &app.config.data_dir) else {
            app.tunnel.set(Phase::NoToken, "");
            return;
        };
        let started = Instant::now();
        let mut command = Command::new("cloudflared");
        command
            .args(["tunnel", "--no-autoupdate", "run"])
            .env("TUNNEL_TOKEN", token)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                app.tunnel.set(Phase::NotInstalled, "");
                tokio::time::sleep(LAST_RETRY).await;
                continue;
            }
            Err(error) => {
                app.tunnel.set(Phase::Stopped, error.to_string());
                tokio::time::sleep(LAST_RETRY).await;
                continue;
            }
        };
        app.tunnel.set(Phase::Starting, "");
        tracing::info!(%address, "cloudflared started");
        if let Some(stderr) = child.stderr.take() {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                match read_log_line(&line) {
                    LogLine::Connected => app.tunnel.set(Phase::Connected, ""),
                    LogLine::Error(message) => {
                        let phase = app.tunnel.status().phase;
                        app.tunnel.set(phase, message);
                    }
                    LogLine::Other => {}
                }
            }
        }
        let exit = child.wait().await;
        let detail = match exit {
            Ok(status) => format!("cloudflared зупинився ({status})"),
            Err(error) => error.to_string(),
        };
        let last_error = app.tunnel.status().detail;
        app.tunnel.set(
            Phase::Stopped,
            if last_error.is_empty() {
                detail
            } else {
                last_error
            },
        );
        tracing::warn!("cloudflared stopped; it will be started again");
        wait = if started.elapsed() >= HEALTHY_RUN {
            FIRST_RETRY
        } else {
            (wait * 2).min(LAST_RETRY)
        };
        tokio::time::sleep(wait).await;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const TOKEN: &str = "eyJhIjoiMDEyMzQ1Njc4OWFiY2RlZiIsInQiOiI1ZjNjLTExMTEtMjIyMiIsInMiOiJabUZyWlhObFkzSmxkQT09In0=";

    #[test]
    fn a_pasted_install_command_gives_its_token() {
        assert_eq!(token_from_paste(TOKEN).as_deref(), Some(TOKEN));
        assert_eq!(
            token_from_paste(&format!("sudo cloudflared service install {TOKEN}\n")).as_deref(),
            Some(TOKEN)
        );
        assert_eq!(token_from_paste("my-tunnel"), None);
        assert_eq!(token_from_paste(""), None);
        assert_eq!(token_from_paste(&format!("{TOKEN};rm")), None);
    }

    #[test]
    fn the_token_is_sealed_on_disk() {
        let dir = std::env::temp_dir().join(format!(
            "syrnyk-tunnel-token-{}",
            crate::crypto::random_id().unwrap()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let secrets = SecretBox::load_or_create(&dir.join("secret.key")).unwrap();
        assert_eq!(load_token(&secrets, &dir), None);
        save_token(&secrets, &dir, TOKEN).unwrap();
        let on_disk = std::fs::read(token_path(&dir)).unwrap();
        assert!(
            !on_disk
                .windows(10)
                .any(|window| window == &TOKEN.as_bytes()[..10])
        );
        assert_eq!(load_token(&secrets, &dir).as_deref(), Some(TOKEN));
        let other = SecretBox::load_or_create(&dir.join("other.key")).unwrap();
        assert_eq!(load_token(&other, &dir), None);
        forget_token(&dir);
        assert_eq!(load_token(&secrets, &dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn log_lines_give_the_state_and_hide_secrets() {
        assert_eq!(
            read_log_line(
                "2026-12-12T10:00:00Z INF Registered tunnel connection connIndex=0 location=waw01 protocol=quic"
            ),
            LogLine::Connected
        );
        assert_eq!(
            read_log_line("2026-12-12T10:00:00Z ERR Provided Tunnel token is not valid."),
            LogLine::Error("Provided Tunnel token is not valid.".into())
        );
        assert_eq!(
            read_log_line(&format!("2026-12-12T10:00:00Z ERR bad token {TOKEN} here")),
            LogLine::Error("bad token … here".into())
        );
        assert_eq!(
            read_log_line("2026-12-12T10:00:00Z INF Starting tunnel"),
            LogLine::Other
        );
    }

    #[test]
    fn the_phase_keeps_its_start_time_while_it_lasts() {
        let state = TunnelState::default();
        state.set(Phase::Starting, "");
        let since = state.status().since_ms;
        state.set(Phase::Starting, "still");
        assert_eq!(state.status().since_ms, since);
        assert_eq!(state.status().detail, "still");
        state.set(Phase::Connected, "");
        assert_eq!(state.status().phase, Phase::Connected);
    }
}
