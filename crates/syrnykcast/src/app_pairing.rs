//! Connecting a program such as RustTheater to the site by its address alone, without copying a
//! token — the way a TV signs in to an account. The program asks for a connection and shows a short
//! code; the owner sees the same code in the creator's panel and approves it; the program then
//! collects its program token once (see `app_tokens`).
//!
//! Safeguards, so that only the real owner of the site connects a program (В-366…В-369):
//! - the site takes requests only while the owner has opened a ten-minute window for them in the
//!   creator's panel; at any other time every request is refused;
//! - the panel never shows the codes: the owner types the code their own RustTheater shows, so a
//!   request made by a stranger cannot be approved by a careless click;
//! - approving needs the owner's signed-in session (not a moderator's), and closes the window;
//! - collecting the token needs a 256-bit secret only the asking program knows, and a token is
//!   handed out once; one address can have at most two requests waiting, all addresses ten;
//! - a program may ask for more than rewards (the stream address and key, `app_tokens::SCOPE_STREAM`);
//!   the panel says so next to the request, and approving it grants exactly what was asked;
//! - requests live in memory only: a restart forgets them, and the program simply asks again.
//!   The address of a request is kept only as a hash, for the limit, and never shown or logged.

use crate::app::{App, ServerEvent};
use crate::crypto::{random_id, random_token, sha256_hex};
use crate::rewards::RewardError;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use syrnyk_bridge::now_ms;

/// How long a request waits for the owner, milliseconds.
pub const REQUEST_TTL_MS: i64 = 10 * 60_000;
/// Requests at a time; more are refused until some are answered or expire.
pub const MAX_PENDING: usize = 10;
/// Requests at a time from one address.
pub const MAX_PENDING_PER_ADDRESS: usize = 2;
/// How long the window for requests stays open after the owner opens it, milliseconds.
pub const WINDOW_MS: i64 = 10 * 60_000;
/// Characters of a code: no 0, O, 1, I or L, which are easy to mix up.
const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
/// Characters in a code (shown as two groups of four).
const CODE_LENGTH: usize = 8;

/// Requests to connect, kept by id.
#[derive(Default)]
pub struct Pairings {
    requests: Mutex<HashMap<String, Request>>,
    /// Until when the owner takes requests, Unix milliseconds; zero when closed.
    open_until: Mutex<i64>,
}

struct Request {
    code: String,
    name: String,
    /// Scopes the token will get, already limited to known ones.
    scopes: Vec<String>,
    secret_hash: String,
    /// Hash of the asking address, for the per-address limit only.
    address_key: String,
    from_this_computer: bool,
    created_at: i64,
    state: State,
}

enum State {
    Pending,
    /// The owner approved; the token waits for the program to collect it.
    Approved(String),
    Denied,
}

/// What the program gets back when it asks.
#[derive(Debug, Serialize)]
pub struct Started {
    /// Request id, for collecting.
    pub id: String,
    /// The secret the program collects with; only its hash is kept.
    pub secret: String,
    /// The code to compare in the creator's panel, `ABCD-EFGH`.
    pub code: String,
    /// How long the owner has to approve, milliseconds.
    pub expires_in_ms: i64,
}

/// A request as the owner sees it: never with its code, which the owner types from the program.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Pending {
    /// What the program calls itself, for example «RustTheater в OBS».
    pub name: String,
    /// The request came from the computer the site runs on.
    pub from_this_computer: bool,
    /// The program also asks for the stream address and key, to set up OBS by itself.
    pub wants_stream: bool,
    /// When it was made, Unix milliseconds.
    pub created_at: i64,
}

/// Where a request stands, for the program.
#[derive(Debug, PartialEq, Eq)]
pub enum Collected {
    /// Still waiting for the owner.
    Waiting,
    /// Approved: the program token, handed out this once.
    Token(String),
    /// The owner refused.
    Denied,
    /// Unknown, expired, or a wrong secret.
    Gone,
}

/// Why a request could not be made.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum PairError {
    /// The owner has not opened the window for requests.
    #[error(
        "Сайт зараз не приймає підключень програм. Власник сайту має спершу відкрити в панелі автора «Нагороди» → «Програми» → «Чекати на підключення»."
    )]
    Closed,
    /// Too many requests wait already.
    #[error("Забагато запитів на підключення. Зачекайте кілька хвилин і спробуйте ще раз.")]
    TooMany,
    /// No randomness.
    #[error("Не вдалося створити запит.")]
    Random,
}

/// `ABCD-EFGH` or `abcdefgh` as `ABCDEFGH`.
fn normalise(code: &str) -> String {
    code.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn new_code() -> Result<String, PairError> {
    let mut value = u128::from_str_radix(&random_id().map_err(|_| PairError::Random)?, 16)
        .map_err(|_| PairError::Random)?;
    let base = CODE_ALPHABET.len() as u128;
    let mut code = String::with_capacity(CODE_LENGTH + 1);
    for index in 0..CODE_LENGTH {
        if index == CODE_LENGTH / 2 {
            code.push('-');
        }
        code.push(char::from(CODE_ALPHABET[(value % base) as usize]));
        value /= base;
    }
    Ok(code)
}

impl Pairings {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Request>> {
        self.requests.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn prune(requests: &mut HashMap<String, Request>, now: i64) {
        requests.retain(|_, request| now - request.created_at < REQUEST_TTL_MS);
    }

    /// Opens the window for requests; returns when it closes.
    pub fn open(&self) -> i64 {
        let until = now_ms() + WINDOW_MS;
        *self
            .open_until
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = until;
        until
    }

    /// Closes the window for requests; waiting requests can still be approved by their code.
    pub fn close(&self) {
        *self
            .open_until
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = 0;
    }

    /// Until when requests are taken, or none when closed.
    pub fn open_until(&self) -> Option<i64> {
        let until = *self
            .open_until
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        (until > now_ms()).then_some(until)
    }

    /// A new request from a program at an address (only its hash is kept).
    ///
    /// # Errors
    /// The window is closed, too many requests wait, or there is no randomness.
    pub fn start(
        &self,
        name: &str,
        scopes: &[String],
        address: &str,
        from_this_computer: bool,
    ) -> Result<Started, PairError> {
        if self.open_until().is_none() {
            return Err(PairError::Closed);
        }
        let name = crate::app_tokens::clean_name(name).unwrap_or_else(|_| "RustTheater".to_owned());
        let address_key = sha256_hex(address.as_bytes());
        let now = now_ms();
        let mut requests = self.lock();
        Self::prune(&mut requests, now);
        let waiting = |same_address: bool| {
            requests
                .values()
                .filter(|request| matches!(request.state, State::Pending))
                .filter(|request| !same_address || request.address_key == address_key)
                .count()
        };
        if waiting(false) >= MAX_PENDING || waiting(true) >= MAX_PENDING_PER_ADDRESS {
            return Err(PairError::TooMany);
        }
        let mut code = new_code()?;
        while requests
            .values()
            .any(|request| normalise(&request.code) == normalise(&code))
        {
            code = new_code()?;
        }
        let id = random_id().map_err(|_| PairError::Random)?;
        let secret = random_token().map_err(|_| PairError::Random)?;
        requests.insert(
            id.clone(),
            Request {
                code: code.clone(),
                name,
                scopes: crate::app_tokens::granted_scopes(scopes),
                secret_hash: sha256_hex(secret.as_bytes()),
                address_key,
                from_this_computer,
                created_at: now,
                state: State::Pending,
            },
        );
        Ok(Started {
            id,
            secret,
            code,
            expires_in_ms: REQUEST_TTL_MS,
        })
    }

    /// The program asks whether it was approved. An approved token is handed out once.
    pub fn collect(&self, id: &str, secret: &str) -> Collected {
        let mut requests = self.lock();
        Self::prune(&mut requests, now_ms());
        let matches = requests.get(id).is_some_and(|request| {
            crate::crypto::secrets_equal(&request.secret_hash, &sha256_hex(secret.as_bytes()))
        });
        if !matches {
            return Collected::Gone;
        }
        match requests.get(id).map(|request| &request.state) {
            Some(State::Pending) => Collected::Waiting,
            Some(State::Approved(_)) => match requests.remove(id).map(|request| request.state) {
                Some(State::Approved(token)) => Collected::Token(token),
                _ => Collected::Gone,
            },
            Some(State::Denied) => {
                requests.remove(id);
                Collected::Denied
            }
            None => Collected::Gone,
        }
    }

    /// Requests waiting for the owner, newest first.
    pub fn pending(&self) -> Vec<Pending> {
        let mut requests = self.lock();
        Self::prune(&mut requests, now_ms());
        let mut list: Vec<Pending> = requests
            .values()
            .filter(|request| matches!(request.state, State::Pending))
            .map(|request| Pending {
                name: request.name.clone(),
                from_this_computer: request.from_this_computer,
                wants_stream: request
                    .scopes
                    .iter()
                    .any(|scope| scope == crate::app_tokens::SCOPE_STREAM),
                created_at: request.created_at,
            })
            .collect();
        list.sort_by_key(|request| std::cmp::Reverse(request.created_at));
        list
    }

    /// The name and scopes of the waiting request with this code.
    fn waiting(&self, code: &str) -> Option<(String, Vec<String>)> {
        let code = normalise(code);
        self.lock()
            .values()
            .find(|request| {
                matches!(request.state, State::Pending) && normalise(&request.code) == code
            })
            .map(|request| (request.name.clone(), request.scopes.clone()))
    }

    fn answer(&self, code: &str, state: State) -> bool {
        let code = normalise(code);
        let mut requests = self.lock();
        Self::prune(&mut requests, now_ms());
        match requests.values_mut().find(|request| {
            matches!(request.state, State::Pending) && normalise(&request.code) == code
        }) {
            Some(request) => {
                request.state = state;
                true
            }
            None => false,
        }
    }
}

fn announce(app: &App) {
    let open = u32::try_from(app.pairings.pending().len()).unwrap_or(u32::MAX);
    app.publish(ServerEvent::AppPairs { open });
}

/// A program asks to connect; the owner is told in the creator's panel.
///
/// # Errors
/// The window is closed, too many requests wait, or there is no randomness.
pub fn request(
    app: &App,
    name: &str,
    scopes: &[String],
    address: &str,
    from_this_computer: bool,
) -> Result<Started, PairError> {
    let started = app
        .pairings
        .start(name, scopes, address, from_this_computer)?;
    announce(app);
    Ok(started)
}

/// The owner approves the request with this code: a program token with the scopes the request
/// asked for is made for it. Returns the name of the program, or none when no such request waits.
///
/// # Errors
/// Fails when the token cannot be made.
pub async fn approve(app: &App, code: &str) -> Result<Option<String>, RewardError> {
    let Some((name, scopes)) = app.pairings.waiting(code) else {
        return Ok(None);
    };
    let (_, secret) = crate::app_tokens::create(app, name.clone(), scopes).await?;
    let answered = app.pairings.answer(code, State::Approved(secret));
    // One connection per opening: the next program needs the owner to open the window again.
    app.pairings.close();
    announce(app);
    Ok(answered.then_some(name))
}

/// The owner refuses the request with this code.
pub fn deny(app: &App, code: &str) -> bool {
    let answered = app.pairings.answer(code, State::Denied);
    announce(app);
    answered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_easy_to_read_and_compare() {
        for _ in 0..200 {
            let code = new_code().unwrap();
            assert_eq!(code.len(), CODE_LENGTH + 1);
            assert_eq!(&code[4..5], "-");
            assert!(!code.contains(['0', 'O', '1', 'I', 'L']), "{code}");
        }
        assert_eq!(normalise(" abcd-efgh "), "ABCDEFGH");
    }

    #[test]
    fn requests_are_taken_only_while_the_owner_has_opened_the_window() {
        let pairings = Pairings::default();
        assert_eq!(
            pairings
                .start("RustTheater", &[], "1.2.3.4", false)
                .unwrap_err(),
            PairError::Closed
        );
        assert!(pairings.open_until().is_none());
        pairings.open();
        assert!(pairings.open_until().is_some());
        assert!(pairings.start("RustTheater", &[], "1.2.3.4", false).is_ok());
        pairings.close();
        assert_eq!(
            pairings
                .start("RustTheater", &[], "1.2.3.4", false)
                .unwrap_err(),
            PairError::Closed
        );
    }

    #[test]
    fn a_request_is_collected_once_and_only_with_its_secret() {
        let pairings = Pairings::default();
        pairings.open();
        let started = pairings
            .start("RustTheater в OBS", &[], "127.0.0.1", true)
            .unwrap();
        assert_eq!(
            pairings.collect(&started.id, &started.secret),
            Collected::Waiting
        );
        assert_eq!(pairings.collect(&started.id, "wrong"), Collected::Gone);
        assert_eq!(pairings.pending()[0].name, "RustTheater в OBS");
        assert!(pairings.pending()[0].from_this_computer);
        // The owner may type the code without the dash and in small letters.
        assert!(pairings.answer(
            &started.code.to_lowercase().replace('-', ""),
            State::Approved("sca_x".into())
        ));
        assert!(pairings.pending().is_empty());
        assert_eq!(
            pairings.collect(&started.id, &started.secret),
            Collected::Token("sca_x".into())
        );
        assert_eq!(
            pairings.collect(&started.id, &started.secret),
            Collected::Gone
        );

        let refused = pairings.start("", &[], "127.0.0.1", false).unwrap();
        assert_eq!(pairings.pending()[0].name, "RustTheater");
        assert!(!pairings.pending()[0].wants_stream);
        assert!(pairings.answer(&refused.code, State::Denied));
        assert_eq!(
            pairings.collect(&refused.id, &refused.secret),
            Collected::Denied
        );
        assert!(!pairings.answer("ZZZZ-ZZZZ", State::Denied));
    }

    #[test]
    fn a_request_for_the_stream_key_says_so_and_carries_only_known_scopes() {
        let pairings = Pairings::default();
        pairings.open();
        let asked = ["stream".to_owned(), "everything".to_owned()];
        let started = pairings
            .start("RustTheater в OBS", &asked, "127.0.0.1", true)
            .unwrap();
        assert!(pairings.pending()[0].wants_stream);
        assert_eq!(
            pairings.waiting(&started.code).map(|(_, scopes)| scopes),
            Some(vec!["rewards".to_owned(), "stream".to_owned()])
        );
    }

    #[test]
    fn only_a_few_requests_wait_at_a_time() {
        let pairings = Pairings::default();
        pairings.open();
        // One address cannot take all the places.
        for _ in 0..MAX_PENDING_PER_ADDRESS {
            pairings
                .start("RustTheater", &[], "5.6.7.8", false)
                .unwrap();
        }
        assert_eq!(
            pairings
                .start("RustTheater", &[], "5.6.7.8", false)
                .unwrap_err(),
            PairError::TooMany
        );
        for n in MAX_PENDING_PER_ADDRESS..MAX_PENDING {
            pairings
                .start("RustTheater", &[], &format!("10.0.0.{n}"), false)
                .unwrap();
        }
        assert_eq!(
            pairings
                .start("RustTheater", &[], "10.9.9.9", false)
                .unwrap_err(),
            PairError::TooMany
        );
        // The panel never shows codes.
        assert!(
            !serde_json::to_string(&pairings.pending())
                .unwrap()
                .contains("code")
        );
    }
}
