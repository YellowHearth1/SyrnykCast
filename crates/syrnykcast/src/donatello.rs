//! Donations from Donatello (donatello.to), a Ukrainian support service
//! (requirements В-395 and В-103).
//!
//! The owner pastes the API key from the Donatello panel; the server keeps it encrypted, checks the
//! latest donations every few seconds and turns each new one into a «Підтримка» notice in chat, which
//! the on-screen alerts show like a Super Chat and which goes to the other platforms by the same
//! relay settings as other notices.
//!
//! The API (`docs/RESEARCH.md`):
//! `GET /me` and `GET /donates?page=0&size=20`, with the key in the `X-Token` header. Donatello's
//! own description is behind its sign-in, so saving a key also reads the first page of donations:
//! a change in their fields shows up as a clear error right away instead of silent missing alerts.

use crate::app::{App, AppError};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use syrnyk_bridge::now_ms;
use thiserror::Error;
use tokio::task::JoinHandle;

/// Encrypted storage key of the API key.
const SECRET_KEY: &str = "donatello";
/// Settings key of the donations already announced.
const SEEN_KEY: &str = "donatello_seen";
/// Donations read per check; more than this many between two checks would be unusual.
const PAGE_SIZE: u32 = 20;
/// Donation ids remembered, so none is announced twice, even after a restart.
const SEEN_LIMIT: usize = 200;
/// Older pages read after a long pause: ten pages of twenty donations fit in [`SEEN_LIMIT`].
const CATCH_UP_PAGES: u32 = 10;
/// Longest pause between checks after errors.
const LONGEST_PAUSE: Duration = Duration::from_secs(300);
/// Longest API key accepted; Donatello keys are much shorter.
const MAX_KEY_CHARS: usize = 200;
/// Longest donor name shown.
pub(crate) const MAX_NAME_CHARS: usize = 40;
/// Longest donation message kept, the same as a chat message of a new site: the donor paid for
/// these words, so the chat shows them whole. The alert in OBS shows less (`alert-message.js`).
pub(crate) const MAX_MESSAGE_CHARS: usize = 1_000;
/// Name shown when the donor hid it or it did not pass the word filter.
pub(crate) const ANONYMOUS: &str = "Анонім";
/// Settings key of the donors the streamer hides from the board (В-404).
const HIDDEN_KEY: &str = "donatello_hidden";
/// Settings key of whether the board is shown under the stream.
const BOARD_KEY: &str = "donatello_board";
/// Checks between two reads of the totals and the list of donors: about once a minute.
const BOARD_EVERY: u32 = 6;
/// Donors on the board.
pub const TOP_SIZE: usize = 10;
/// Latest donations on the board.
const RECENT_SIZE: usize = 5;
/// Most hidden donors.
const MAX_HIDDEN: usize = 200;
/// Encrypted storage key of the callback key (В-543).
const CALLBACK_SECRET_KEY: &str = "donatello_callback";
/// Settings key of the moment the last callback arrived.
const CALLBACK_AT_KEY: &str = "donatello_callback_at";
/// Where the streamers' pages are; the name of a page follows.
const PAGES: &str = "https://donatello.to/";
/// Longest donation id accepted from a callback; Donatello's look like `D41-123123`.
const MAX_PUB_ID_CHARS: usize = 64;
/// Starts the id this server gives a donation that came from Donatello without one.
const OWN_ID: &str = "own-";

/// Saving or using the key failed.
#[derive(Debug, Error)]
pub enum DonatelloError {
    /// The key cannot be a Donatello key.
    #[error("Це не схоже на ключ API Donatello. Скопіюйте його ще раз з панелі Donatello.")]
    BadKey,
    /// Donatello refused the key.
    #[error(
        "Donatello не прийняв ключ{0}. Перевірте, що скопійовано весь ключ, або створіть новий у панелі Donatello."
    )]
    Refused(String),
    /// Donatello answered in an unknown way.
    #[error(
        "Donatello відповів не так, як очікувалося ({0}). Можливо, вони змінили API: напишіть про це розробникам SyrnykCast."
    )]
    Unexpected(String),
    /// Donatello could not be reached.
    #[error("Не вдалося зв'язатися з donatello.to. Перевірте інтернет і спробуйте за хвилину.")]
    Unreachable,
    /// Internal failure.
    #[error(transparent)]
    App(#[from] AppError),
}

#[derive(Serialize, Deserialize)]
struct StoredKey {
    token: String,
}

impl fmt::Debug for StoredKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("StoredKey(<hidden>)")
    }
}

/// What the creator's panel shows about Donatello.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct DonatelloStatus {
    /// A key is saved and the last check worked.
    pub connected: bool,
    /// Donatello nickname of the account the key belongs to.
    pub nickname: String,
    /// The name of the account's Donatello page, ready to stand in an address.
    pub page: String,
    /// Last successful check, Unix milliseconds.
    pub checked_at: i64,
    /// What went wrong last time, for the owner.
    pub error: String,
}

/// One person on the board: the name and how much they gave in all.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct Supporter {
    /// Name as written in Donatello.
    pub name: String,
    /// Amount as people read it, `1 500 ₴`.
    pub amount: String,
}

/// What Donatello says about the channel, as last read; names are not yet filtered.
#[derive(Debug, Clone, Default)]
struct Snapshot {
    page: String,
    total_amount: i64,
    total_count: i64,
    /// The most generous donors with their totals. Donatello gives only ten of them, so this is
    /// never everybody who gave.
    top: Vec<(String, i64)>,
    recent: Vec<Supporter>,
    updated_at: i64,
}

/// The public board under the stream: totals, top donors and the latest donations, without the
/// donors the streamer hid. Its JSON is also what a self-made game or widget can read.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct Board {
    /// The board is switched on and Donatello is connected.
    pub enabled: bool,
    /// The channel's Donatello page, for the «Підтримати» button.
    pub page_url: String,
    /// Sum of all donations, `12 345 ₴`.
    pub total: String,
    /// Number of donations.
    pub count: i64,
    /// The most generous donors: ten at most, and fewer when the streamer hid some of them, because
    /// Donatello names no one after the tenth.
    pub top: Vec<Supporter>,
    /// The latest public donations.
    pub recent: Vec<Supporter>,
    /// When Donatello was last read, Unix milliseconds.
    pub updated_at: i64,
}

/// The running check and its last result.
#[derive(Default)]
pub struct DonatelloState {
    status: Mutex<Option<DonatelloStatus>>,
    task: Mutex<Option<JoinHandle<()>>>,
    snapshot: Mutex<Option<Snapshot>>,
}

impl DonatelloState {
    fn set_status(&self, status: Option<DonatelloStatus>) {
        *self.status.lock().unwrap_or_else(PoisonError::into_inner) = status;
    }

    fn update(&self, change: impl FnOnce(&mut DonatelloStatus)) {
        if let Some(status) = self
            .status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
        {
            change(status);
        }
    }

    fn replace_task(&self, task: Option<JoinHandle<()>>) {
        let old = std::mem::replace(
            &mut *self.task.lock().unwrap_or_else(PoisonError::into_inner),
            task,
        );
        if let Some(old) = old {
            old.abort();
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Me {
    nickname: String,
    #[serde(default)]
    page: String,
    #[serde(default)]
    donates: Totals,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Totals {
    #[serde(default)]
    total_amount: Value,
    #[serde(default)]
    total_count: Value,
}

/// Donatello's list of donors: only the ten who gave most, whatever the page asked for.
#[derive(Deserialize)]
struct ClientList {
    #[serde(default)]
    clients: Vec<ClientTotal>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientTotal {
    #[serde(default)]
    client_name: String,
    #[serde(default)]
    total_amount: Value,
}

/// A number Donatello may send as a number or as text.
fn whole(value: &Value) -> i64 {
    match value {
        Value::Number(number) => number.as_f64().map_or(0, |n| n.round() as i64),
        Value::String(text) => text.trim().parse::<f64>().map_or(0, |n| n.round() as i64),
        _ => 0,
    }
}

/// `12345` as `12 345 ₴`, with thin groups that keep to one line.
fn hryvnias(amount: i64) -> String {
    let digits = amount.abs().to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('\u{a0}');
        }
        grouped.push(digit);
    }
    format!("{}{grouped}\u{a0}₴", if amount < 0 { "−" } else { "" })
}

/// A name in the form the hidden list compares: trimmed, in lower case, without hidden characters.
#[must_use]
pub fn name_key(name: &str) -> String {
    shorten(name, MAX_NAME_CHARS).to_lowercase()
}

#[derive(Deserialize)]
struct DonationPage {
    content: Vec<Donation>,
}

/// Text that Donatello may also leave out or send as `null`.
fn text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Donation {
    /// Donatello's number of the donation; some come without one, see [`Donation::numbered`].
    #[serde(default, deserialize_with = "text")]
    pub_id: String,
    #[serde(default, deserialize_with = "text")]
    client_name: String,
    #[serde(default, deserialize_with = "text")]
    message: String,
    #[serde(default)]
    amount: Value,
    #[serde(default, deserialize_with = "text")]
    currency: String,
    /// When it was made; only tells donations without a number apart.
    #[serde(default)]
    created_at: Value,
    /// Read as the donor's or streamer's choice to show the donation publicly; when it is false
    /// the name and words stay hidden and only the amount is shown.
    #[serde(default = "shown")]
    is_published: bool,
    /// The collection the donation was made to. Open clients name it `goal` or
    /// `goalWidgetName`, so both are read and anything but text counts as none (В-579).
    #[serde(default)]
    goal: Value,
    #[serde(default)]
    goal_widget_name: Value,
    /// The donation is one month of a Donatello subscription (В-543).
    #[serde(default)]
    is_subscription: Value,
    /// The video the donor picked and the second it starts from (`donatello_media`).
    #[serde(default)]
    interaction_media: Value,
    #[serde(default)]
    interaction_media_start_time: Value,
}

/// A mark Donatello may send as `true`, as a number or as text, like its amounts.
fn marked(value: &Value) -> bool {
    match value {
        Value::Bool(mark) => *mark,
        Value::Number(number) => number.as_i64() == Some(1),
        Value::String(text) => matches!(text.trim(), "1" | "true"),
        _ => false,
    }
}

impl Donation {
    /// Gives a donation without a number one of its own, made of what never changes in it: the time,
    /// the donor, the words and the sum. Otherwise all of them would share the empty number, and
    /// every one after the first would pass for seen.
    fn numbered(mut self) -> Self {
        self.pub_id = self.pub_id.trim().to_owned();
        if self.pub_id.is_empty() {
            let parts = json!([
                self.created_at,
                self.client_name,
                self.message,
                self.amount,
                self.currency
            ]);
            let digest = Sha256::digest(parts.to_string().as_bytes());
            self.pub_id = format!("{OWN_ID}{}", hex::encode(&digest[..12]));
        }
        self
    }

    /// The name of the Donatello collection the donation was made to; empty for none.
    fn collection(&self) -> &str {
        [&self.goal, &self.goal_widget_name]
            .into_iter()
            .find_map(|value| value.as_str().filter(|name| !name.trim().is_empty()))
            .unwrap_or("")
    }

    /// The video that came with the donation, if any.
    fn video(&self) -> crate::donatello_media::Video {
        crate::donatello_media::Video {
            donation_id: format!("dn-{}", self.pub_id),
            name: shorten(&self.client_name, MAX_NAME_CHARS),
            message: self.message.clone(),
            link: self.interaction_media.clone(),
            start: self.interaction_media_start_time.clone(),
            shown: self.is_published,
        }
    }
}

const fn shown() -> bool {
    true
}

/// Where Donatello stands, or `None` when no key is saved.
#[must_use]
pub fn status(app: &App) -> Option<DonatelloStatus> {
    app.donatello
        .status
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Checks the key with Donatello, saves it encrypted and starts watching for donations. The
/// donations made before this moment are not announced.
///
/// # Errors
/// Fails when the key is malformed or refused, or Donatello answers in an unknown way.
pub async fn connect(
    app: &Arc<App>,
    token: &str,
    actor: &str,
) -> Result<DonatelloStatus, DonatelloError> {
    let token = token.trim();
    if token.is_empty()
        || token.chars().count() > MAX_KEY_CHARS
        || !token.chars().all(|c| c.is_ascii_graphic())
    {
        return Err(DonatelloError::BadKey);
    }
    let me: Me = serde_json::from_value(get(app, token, "me", &[]).await?)
        .map_err(|_| DonatelloError::Unexpected("me".into()))?;
    let page = latest(app, token, 0).await?;
    // A new key for a page watched before: what came since the last check still tops wallets up.
    let known: Vec<String> = app.load_setting(SEEN_KEY).await?.unwrap_or_default();
    let mut seen: VecDeque<String> = known.into();
    adopt_unnumbered(&page, &mut seen);
    if !seen.is_empty() {
        for donation in page.iter().filter(|one| !seen.contains(&one.pub_id)) {
            credit(app, donation).await?;
        }
        if page.len() >= PAGE_SIZE as usize
            && !page.iter().any(|donation| seen.contains(&donation.pub_id))
        {
            catch_up(app, token, &mut seen).await?;
        }
    }
    // Donatello lists the newest first.
    for donation in page.into_iter().rev() {
        if !seen.contains(&donation.pub_id) {
            seen.push_back(donation.pub_id);
        }
    }
    while seen.len() > SEEN_LIMIT {
        seen.pop_front();
    }
    app.save_setting(SEEN_KEY, &Vec::from(seen.clone())).await?;
    app.save_secret(
        SECRET_KEY.into(),
        &StoredKey {
            token: token.to_owned(),
        },
    )
    .await?;
    app.audit(actor, "donatello_connected", &me.nickname, "")
        .await?;
    let status = DonatelloStatus {
        connected: true,
        nickname: me.nickname,
        page: page_name(&me.page),
        checked_at: now_ms(),
        error: String::new(),
    };
    app.donatello.set_status(Some(status.clone()));
    let task = tokio::spawn(watch(Arc::clone(app), token.to_owned(), seen));
    app.donatello.replace_task(Some(task));
    Ok(status)
}

/// Forgets the key and stops watching.
///
/// # Errors
/// Fails when the database cannot be written.
pub async fn disconnect(app: &App, actor: &str) -> Result<(), AppError> {
    app.donatello.replace_task(None);
    app.donatello.set_status(None);
    *app.donatello
        .snapshot
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = None;
    app.delete_secret(SECRET_KEY.into()).await?;
    app.audit(actor, "donatello_disconnected", "", "").await
}

/// Starts watching at server start when a key is saved.
///
/// # Errors
/// Fails when the stored key cannot be read.
pub async fn resume(app: &Arc<App>) -> Result<(), AppError> {
    let Some(stored) = app.load_secret::<StoredKey>(SECRET_KEY.into()).await? else {
        return Ok(());
    };
    let seen: Vec<String> = app.load_setting(SEEN_KEY).await?.unwrap_or_default();
    app.donatello.set_status(Some(DonatelloStatus::default()));
    let task = tokio::spawn(watch(Arc::clone(app), stored.token, seen.into()));
    app.donatello.replace_task(Some(task));
    Ok(())
}

/// Checks for new donations until the key is removed or replaced.
async fn watch(app: Arc<App>, token: String, mut seen: VecDeque<String>) {
    let every = app.endpoints.donatello_poll;
    let mut pause = every;
    let mut until_board = 0;
    loop {
        if until_board == 0 {
            match read_board(&app, &token).await {
                Ok(snapshot) => {
                    *app.donatello
                        .snapshot
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner) = Some(snapshot);
                    until_board = BOARD_EVERY;
                }
                Err(error) => tracing::warn!(%error, "Donatello board could not be read"),
            }
        }
        until_board = until_board.saturating_sub(1);
        tokio::time::sleep(pause).await;
        match check(&app, &token, &mut seen).await {
            Ok(()) => {
                pause = every;
                app.donatello.update(|status| {
                    status.connected = true;
                    status.checked_at = now_ms();
                    status.error.clear();
                });
            }
            Err(error) => {
                tracing::warn!(%error, "Donatello check failed");
                pause = (pause * 2).min(LONGEST_PAUSE);
                let text = error.to_string();
                app.donatello.update(|status| {
                    status.connected = false;
                    status.error = text;
                });
            }
        }
    }
}

/// Versions before the ids of [`Donation::numbered`] noted all donations without a number as one empty
/// id. Those on the first page now were seen or missed long ago: they are noted under their own
/// ids, so none of them shows as new. Returns whether there was such a note.
fn adopt_unnumbered(page: &[Donation], seen: &mut VecDeque<String>) -> bool {
    let before = seen.len();
    seen.retain(|id| !id.is_empty());
    if seen.len() == before {
        return false;
    }
    for donation in page.iter().rev() {
        if donation.pub_id.starts_with(OWN_ID) && !seen.contains(&donation.pub_id) {
            seen.push_back(donation.pub_id.clone());
        }
    }
    true
}

/// Announces the donations not seen before, oldest first.
async fn check(app: &App, token: &str, seen: &mut VecDeque<String>) -> Result<(), DonatelloError> {
    let page = latest(app, token, 0).await?;
    if adopt_unnumbered(&page, seen) {
        app.save_setting(SEEN_KEY, &Vec::from(seen.clone())).await?;
    }
    let mut fresh: Vec<Donation> = page
        .into_iter()
        .filter(|donation| !seen.contains(&donation.pub_id))
        .collect();
    if fresh.is_empty() {
        return Ok(());
    }
    // A whole page of new donations means the server was off for a while: older pages may hold
    // more, and their codes must still reach the wallets.
    if fresh.len() >= PAGE_SIZE as usize && !seen.is_empty() {
        catch_up(app, token, seen).await?;
    }
    // Donatello lists the newest first.
    fresh.reverse();
    for donation in fresh {
        // The money first: counting twice does nothing, while a donation noted as seen too early
        // would be lost if the server stopped in between.
        credit(app, &donation).await?;
        seen.push_back(donation.pub_id.clone());
        while seen.len() > SEEN_LIMIT {
            seen.pop_front();
        }
        app.save_setting(SEEN_KEY, &Vec::from(seen.clone())).await?;
        let video = donation.video();
        announce(app, donation).await?;
        crate::donatello_media::take(app, video).await?;
    }
    Ok(())
}

/// Reads older pages after a long pause until a donation seen before turns up, and tops wallets
/// up from them. Their words are not shown: a chat full of yesterday's donations helps nobody.
async fn catch_up(
    app: &App,
    token: &str,
    seen: &mut VecDeque<String>,
) -> Result<(), DonatelloError> {
    for page in 1..=CATCH_UP_PAGES {
        let donations = latest(app, token, page).await?;
        let full = donations.len() >= PAGE_SIZE as usize;
        let mut reached_seen = false;
        for donation in donations {
            if seen.contains(&donation.pub_id) {
                reached_seen = true;
                continue;
            }
            credit(app, &donation).await?;
            seen.push_back(donation.pub_id);
        }
        if reached_seen || !full {
            break;
        }
    }
    Ok(())
}

/// Tops up the wallet whose code the message carries, live or not; even an
/// unpublished donation counts, its words just stay hidden. Every donation, with a code or
/// without, also counts towards a running fundraising goal (В-746).
async fn credit(app: &App, donation: &Donation) -> Result<(), AppError> {
    // A free site has no currency; the donation stays a plain donation (requirement В-588).
    if app.site().free_site {
        return Ok(());
    }
    if let Some(hryvnias) = hryvnias_paid(&donation.amount, &donation.currency) {
        crate::fund_goal::count_donation(
            app,
            format!("dn-{}", donation.pub_id),
            hryvnias,
            donation.collection(),
        )
        .await?;
        crate::wallet::credit_donation(
            app,
            format!("dn-{}", donation.pub_id),
            &donation.message,
            hryvnias,
        )
        .await?;
    }
    Ok(())
}

/// Whole hryvnias of a donation, or `None` for another currency: the rate is set per hryvnia.
fn hryvnias_paid(amount: &Value, currency: &str) -> Option<u32> {
    let currency = currency.trim().to_ascii_uppercase();
    if !(currency.is_empty() || currency == "UAH") {
        return None;
    }
    u32::try_from(whole(amount)).ok()
}

/// The message without the subscription code, which is for the server, not for the chat.
pub(crate) fn without_code(message: &str) -> String {
    message
        .split_whitespace()
        .filter(|word| syrnyk_core::wallet::find_code(word).is_none())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The donor's words as the chat shows them: without the subscription code and hidden characters,
/// and ending at a word with «…» when they are longer than [`MAX_MESSAGE_CHARS`].
pub(crate) fn donor_words(message: &str) -> String {
    let clean = shorten(&without_code(message), usize::MAX);
    syrnyk_core::relay::shorten_with_note(&clean, MAX_MESSAGE_CHARS, None)
}

async fn announce(app: &App, donation: Donation) -> Result<(), AppError> {
    let (name, words) = if donation.is_published {
        (
            shorten(&donation.client_name, MAX_NAME_CHARS),
            donor_words(&donation.message),
        )
    } else {
        (String::new(), String::new())
    };
    let line = crate::chat::Donation {
        id: format!("dn-{}", donation.pub_id),
        name: if name.is_empty() {
            ANONYMOUS.to_owned()
        } else {
            name
        },
        amount: amount_text(&donation.amount, &donation.currency),
        message: words,
        source: "Donatello",
        choice: None,
    };
    if marked(&donation.is_subscription) {
        crate::chat::announce_monthly_donation(app, line).await
    } else {
        crate::chat::announce_donation(app, line).await
    }
}

/// Reads the totals, the donors and the latest public donations for the board.
async fn read_board(app: &App, token: &str) -> Result<Snapshot, DonatelloError> {
    let me: Me = serde_json::from_value(get(app, token, "me", &[]).await?)
        .map_err(|_| DonatelloError::Unexpected("me".into()))?;
    let clients: ClientList = serde_json::from_value(get(app, token, "clients", &[]).await?)
        .map_err(|_| DonatelloError::Unexpected("clients".into()))?;
    let mut top: Vec<(String, i64)> = clients
        .clients
        .iter()
        .map(|client| {
            (
                shorten(&client.client_name, MAX_NAME_CHARS),
                whole(&client.total_amount),
            )
        })
        .filter(|(name, amount)| !name.is_empty() && *amount > 0)
        .collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let recent = latest(app, token, 0)
        .await?
        .into_iter()
        .filter(|donation| donation.is_published && !donation.client_name.trim().is_empty())
        .map(|donation| Supporter {
            name: shorten(&donation.client_name, MAX_NAME_CHARS),
            amount: amount_text(&donation.amount, &donation.currency),
        })
        .collect();
    Ok(Snapshot {
        page: page_name(&me.page),
        total_amount: whole(&me.donates.total_amount),
        total_count: whole(&me.donates.total_count),
        top,
        recent,
        updated_at: now_ms(),
    })
}

/// Donors the streamer hid, as the names were written.
///
/// # Errors
/// Fails when the settings cannot be read.
pub async fn hidden(app: &App) -> Result<Vec<String>, AppError> {
    Ok(app
        .load_setting::<Vec<String>>(HIDDEN_KEY)
        .await?
        .unwrap_or_default())
}

/// Replaces the list of hidden donors.
///
/// # Errors
/// Fails when the settings cannot be written.
pub async fn set_hidden(
    app: &App,
    actor: &str,
    names: Vec<String>,
) -> Result<Vec<String>, AppError> {
    let mut list: Vec<String> = Vec::new();
    for name in names.iter().map(|name| shorten(name, MAX_NAME_CHARS)) {
        if !name.is_empty() && !list.iter().any(|known| name_key(known) == name_key(&name)) {
            list.push(name);
        }
    }
    list.truncate(MAX_HIDDEN);
    app.save_setting(HIDDEN_KEY, &list).await?;
    app.audit(actor, "donatello_hidden", "", &list.len().to_string())
        .await?;
    Ok(list)
}

/// Whether the board is shown under the stream.
///
/// # Errors
/// Fails when the settings cannot be read.
pub async fn board_shown(app: &App) -> Result<bool, AppError> {
    Ok(app.load_setting::<bool>(BOARD_KEY).await?.unwrap_or(false))
}

/// Shows or hides the board under the stream.
///
/// # Errors
/// Fails when the settings cannot be written.
pub async fn show_board(app: &App, shown: bool) -> Result<(), AppError> {
    app.save_setting(BOARD_KEY, &shown).await
}

/// The ten donors Donatello listed, with totals, for the panel where the streamer hides people.
#[must_use]
pub fn top_donors(app: &App) -> Vec<Supporter> {
    app.donatello
        .snapshot
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .map(|snapshot| {
            snapshot
                .top
                .iter()
                .map(|(name, amount)| Supporter {
                    name: name.clone(),
                    amount: hryvnias(*amount),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Names from the latest public donations that are not among [`top_donors`]: the board shows these
/// people too, so the streamer has to be able to hide them.
#[must_use]
pub fn other_donors(app: &App) -> Vec<String> {
    app.donatello
        .snapshot
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .map(others)
        .unwrap_or_default()
}

fn others(snapshot: &Snapshot) -> Vec<String> {
    let mut known: Vec<String> = snapshot
        .top
        .iter()
        .map(|(name, _)| name_key(name))
        .collect();
    let mut names = Vec::new();
    for supporter in &snapshot.recent {
        let key = name_key(&supporter.name);
        if !known.contains(&key) {
            known.push(key);
            names.push(supporter.name.clone());
        }
    }
    names
}

/// The name of the streamer's page. Donatello gives either the name alone or the whole address of the
/// page; an address on any other site is no Donatello page, so it gives an empty name.
fn page_name(page: &str) -> String {
    let page = page.trim();
    let address = if page.contains("://") {
        page.to_owned()
    } else if page.starts_with("donatello.to/") || page.starts_with("www.donatello.to/") {
        format!("https://{page}")
    } else {
        format!("{PAGES}{}", page.trim_start_matches('/'))
    };
    url::Url::parse(&address)
        .ok()
        .filter(|url| {
            matches!(url.scheme(), "http" | "https")
                && matches!(url.host_str(), Some("donatello.to" | "www.donatello.to"))
        })
        .map(|url| url.path().trim_matches('/').to_owned())
        .unwrap_or_default()
}

/// The address of the page called `name`, as [`page_name`] gives it.
#[must_use]
pub fn page_address(name: &str) -> String {
    format!("{PAGES}{name}")
}

/// The channel's Donatello page while Donatello is connected and has named it, for the QR code
/// on the stream screen (В-580).
#[must_use]
pub fn page_url(app: &App) -> Option<String> {
    app.donatello
        .snapshot
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .filter(|snapshot| !snapshot.page.is_empty())
        .map(|snapshot| page_address(&snapshot.page))
}

/// The board as everybody sees it: hidden donors are left out of both lists.
///
/// # Errors
/// Fails when the settings cannot be read.
pub async fn board(app: &App) -> Result<Board, AppError> {
    let snapshot = app
        .donatello
        .snapshot
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let Some(snapshot) = snapshot else {
        return Ok(Board::default());
    };
    if !board_shown(app).await? {
        return Ok(Board::default());
    }
    let hidden: Vec<String> = hidden(app)
        .await?
        .iter()
        .map(|name| name_key(name))
        .collect();
    let visible = |name: &str| !hidden.contains(&name_key(name));
    Ok(build_board(&snapshot, &visible))
}

fn build_board(snapshot: &Snapshot, visible: &dyn Fn(&str) -> bool) -> Board {
    Board {
        enabled: true,
        page_url: if snapshot.page.is_empty() {
            String::new()
        } else {
            page_address(&snapshot.page)
        },
        total: hryvnias(snapshot.total_amount),
        count: snapshot.total_count,
        top: snapshot
            .top
            .iter()
            .filter(|(name, _)| visible(name))
            .take(TOP_SIZE)
            .map(|(name, amount)| Supporter {
                name: name.clone(),
                amount: hryvnias(*amount),
            })
            .collect(),
        recent: snapshot
            .recent
            .iter()
            .filter(|supporter| visible(&supporter.name))
            .take(RECENT_SIZE)
            .cloned()
            .collect(),
        updated_at: snapshot.updated_at,
    }
}

async fn latest(app: &App, token: &str, page: u32) -> Result<Vec<Donation>, DonatelloError> {
    let size = PAGE_SIZE.to_string();
    let page = page.to_string();
    let answer = get(
        app,
        token,
        "donates",
        &[("page", page.as_str()), ("size", size.as_str())],
    )
    .await?;
    let page: DonationPage = serde_json::from_value(answer)
        .map_err(|error| DonatelloError::Unexpected(format!("donates: {error}")))?;
    Ok(page.content.into_iter().map(Donation::numbered).collect())
}

/// Asks Donatello something only the panel needs, with the saved key; `None` when there is none.
pub(crate) async fn ask(app: &App, path: &str) -> Result<Option<Value>, DonatelloError> {
    let Some(stored) = app.load_secret::<StoredKey>(SECRET_KEY.into()).await? else {
        return Ok(None);
    };
    get(app, &stored.token, path, &[]).await.map(Some)
}

async fn get(
    app: &App,
    token: &str,
    path: &str,
    query: &[(&str, &str)],
) -> Result<Value, DonatelloError> {
    let response = app
        .http
        .get(format!("{}/{path}", app.endpoints.donatello_api))
        .header("X-Token", token)
        .query(query)
        .send()
        .await
        .map_err(|_| DonatelloError::Unreachable)?;
    let status = response.status();
    let answer: Value = crate::netguard::read_json(response)
        .await
        .unwrap_or_default();
    // Donatello reports a refused key as `success: false`, sometimes with status 200.
    if matches!(status.as_u16(), 401 | 403) || answer["success"] == Value::Bool(false) {
        let said = answer["message"]
            .as_str()
            .map(|text| format!(" ({})", shorten(text, 120)))
            .unwrap_or_default();
        return Err(DonatelloError::Refused(said));
    }
    if !status.is_success() {
        return Err(DonatelloError::Unexpected(format!("{path}: {status}")));
    }
    Ok(answer)
}

/// The amount as people read it: `150 ₴`, `5 €`.
fn amount_text(amount: &Value, currency: &str) -> String {
    let number = match amount {
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.trim().to_owned(),
        _ => String::new(),
    };
    if number.is_empty() {
        return String::new();
    }
    let sign = match currency.trim().to_ascii_uppercase().as_str() {
        "UAH" | "" => "₴".to_owned(),
        "USD" => "$".to_owned(),
        "EUR" => "€".to_owned(),
        "PLN" => "zł".to_owned(),
        other => shorten(other, 5),
    };
    // A no-break space keeps the number and the sign on one line.
    format!("{number}\u{a0}{sign}")
}

/// Trims, drops control and direction-changing characters, and limits the length.
pub(crate) fn shorten(text: &str, limit: usize) -> String {
    text.chars()
        .filter(|&c| !hidden_character(c))
        .collect::<String>()
        .trim()
        .chars()
        .take(limit)
        .collect()
}

/// Characters that are invisible or turn text around, so a name could pass for another one.
fn hidden_character(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_read_as_people_write_them() {
        assert_eq!(amount_text(&json!(150), "UAH"), "150\u{a0}₴");
        assert_eq!(amount_text(&json!("5.50"), "eur"), "5.50\u{a0}€");
        assert_eq!(amount_text(&json!(100), ""), "100\u{a0}₴");
        assert_eq!(amount_text(&Value::Null, "UAH"), "");
    }

    #[test]
    fn donations_parse_with_missing_optional_fields() {
        let page: DonationPage = serde_json::from_value(json!({
            "content": [{"pubId": "A1", "clientName": "Оля", "amount": 50, "currency": "UAH"}],
            "page": 0, "size": 20, "total": 1
        }))
        .unwrap();
        assert_eq!(page.content[0].pub_id, "A1");
        assert!(page.content[0].is_published);
        assert!(page.content[0].message.is_empty());
    }

    #[test]
    fn the_page_is_a_name_whether_donatello_gives_the_name_or_the_address() {
        for given in [
            "test-channel",
            " test-channel ",
            "/test-channel/",
            "donatello.to/test-channel",
            "https://donatello.to/test-channel",
            "http://www.donatello.to/test-channel/?from=api#top",
        ] {
            assert_eq!(page_name(given), "test-channel", "{given}");
        }
        assert_eq!(page_name(""), "");
        assert_eq!(page_name("https://donatello.to"), "");
        assert_eq!(page_name("https://elsewhere.example/test-channel"), "");
        assert_eq!(page_name("https://donatello.to.example/test-channel"), "");
        assert_eq!(page_name("javascript://donatello.to/x"), "");
        assert_eq!(
            page_address(&page_name("моя сторінка")),
            "https://donatello.to/%D0%BC%D0%BE%D1%8F%20%D1%81%D1%82%D0%BE%D1%80%D1%96%D0%BD%D0%BA%D0%B0"
        );
    }

    #[test]
    fn long_words_stay_whole_and_too_long_ones_end_at_a_word() {
        let long = "слово ".repeat(100);
        assert_eq!(donor_words(&long), long.trim());
        let too_long = donor_words(&format!("SC-7F3K9Q {}", "слово ".repeat(400)));
        assert!(too_long.chars().count() <= MAX_MESSAGE_CHARS);
        assert!(too_long.ends_with("слово…"), "{too_long}");
        assert!(!too_long.contains("SC-"));
    }

    #[test]
    fn donations_without_a_number_are_told_apart() {
        let read = |donations: Value| -> Vec<Donation> {
            serde_json::from_value::<DonationPage>(json!({ "content": donations }))
                .unwrap()
                .content
                .into_iter()
                .map(Donation::numbered)
                .collect()
        };
        let donation = |id: Value, name: Value, at: &str| json!({"pubId": id, "clientName": name, "message": null, "amount": 50, "currency": "UAH", "createdAt": at});
        let list = json!([
            donation(json!("D1-1"), json!("Оля"), "2026-12-01 10:00:00"),
            donation(json!(""), json!("Оля"), "2026-12-01 10:00:00"),
            donation(json!("  "), json!("Оля"), "2026-12-01 10:05:00"),
            donation(Value::Null, json!("Тарас"), "2026-12-01 10:05:00"),
            {"amount": 50, "createdAt": "2026-12-01 10:06:00"},
        ]);
        let page = read(list.clone());
        assert_eq!(page[0].pub_id, "D1-1");
        let mut ids: Vec<&str> = page.iter().map(|one| one.pub_id.as_str()).collect();
        assert!(ids[1..].iter().all(|id| id.starts_with(OWN_ID)), "{ids:?}");
        // The same list read again gives the same ids.
        assert!(
            read(list)
                .iter()
                .map(|one| one.pub_id.as_str())
                .eq(ids.iter().copied())
        );
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 5);

        // A site updated from an older version has noted them all as one empty number.
        let mut seen = VecDeque::from(["D0-1".to_owned(), String::new()]);
        assert!(adopt_unnumbered(&page, &mut seen));
        assert_eq!(seen.len(), 5);
        assert!(!seen.contains(&"D1-1".to_owned()), "a numbered one is new");
        assert!(!adopt_unnumbered(&page, &mut seen));
    }

    #[test]
    fn a_monthly_payment_is_marked_in_any_of_the_forms_donatello_may_use() {
        for yes in [json!(true), json!(1), json!("1"), json!(" true ")] {
            assert!(marked(&yes), "{yes}");
        }
        for no in [
            json!(false),
            json!(0),
            json!("0"),
            json!(""),
            json!("false"),
            json!(null),
            json!({"a": 1}),
        ] {
            assert!(!marked(&no), "{no}");
        }
    }

    #[test]
    fn names_lose_control_characters_and_extra_length() {
        assert_eq!(shorten("  Оля\u{202e}\n ", 40), "Оля");
        assert_eq!(shorten(&"я".repeat(60), MAX_NAME_CHARS).chars().count(), 40);
    }

    #[test]
    fn donors_beyond_the_ten_are_named_from_the_latest_donations() {
        let recent = |name: &str| Supporter {
            name: name.into(),
            amount: "50\u{a0}₴".into(),
        };
        let snapshot = Snapshot {
            top: vec![("Оля".into(), 1_500), ("Тарас".into(), 100)],
            recent: vec![
                recent("Марко"),
                recent("оля"),
                recent("Ірина"),
                recent("МАРКО"),
            ],
            ..Snapshot::default()
        };
        assert_eq!(others(&snapshot), ["Марко", "Ірина"]);
        assert!(others(&Snapshot::default()).is_empty());
    }

    #[test]
    fn hidden_donors_leave_both_lists_and_amounts_read_well() {
        let snapshot = Snapshot {
            page: "syrnyk".into(),
            total_amount: 12_345,
            total_count: 7,
            top: vec![
                ("Колишній".into(), 5_000),
                ("Оля".into(), 1_500),
                ("Тарас".into(), 100),
            ],
            recent: vec![
                Supporter {
                    name: "колишній ".into(),
                    amount: "50\u{a0}₴".into(),
                },
                Supporter {
                    name: "Оля".into(),
                    amount: "20\u{a0}₴".into(),
                },
            ],
            updated_at: 1,
        };
        let hidden = [name_key("КОЛИШНІЙ")];
        let board = build_board(&snapshot, &|name| !hidden.contains(&name_key(name)));
        assert_eq!(board.page_url, "https://donatello.to/syrnyk");
        assert_eq!(board.total, "12\u{a0}345\u{a0}₴");
        assert_eq!(
            board
                .top
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            ["Оля", "Тарас"]
        );
        assert_eq!(board.top[0].amount, "1\u{a0}500\u{a0}₴");
        assert_eq!(board.recent.len(), 1);
        assert_eq!(hryvnias(100), "100\u{a0}₴");
        assert_eq!(hryvnias(1_000_000), "1\u{a0}000\u{a0}000\u{a0}₴");
        assert_eq!(whole(&json!("150.6")), 151);
    }

    #[test]
    fn the_key_never_shows_in_debug_output() {
        let shown = format!(
            "{:?}",
            StoredKey {
                token: "secret-key".into()
            }
        );
        assert!(!shown.contains("secret-key"));
    }
}

/// The key Donatello sends with each callback, kept encrypted like the API key.
#[derive(Serialize, Deserialize)]
struct StoredCallback {
    key: String,
}

impl fmt::Debug for StoredCallback {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("StoredCallback(<hidden>)")
    }
}

/// What the owner pastes into Donatello's «Колбеки» page, and when the last callback came.
#[derive(Serialize)]
pub struct CallbackSetup {
    /// Callbacks are accepted.
    pub enabled: bool,
    /// The address for Donatello's URL field.
    pub url: String,
    /// The key for Donatello's «API Key» field; shown only to the owner.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The last accepted callback, Unix milliseconds; 0 when none came yet.
    pub last_at: i64,
}

/// Why a callback was not taken.
#[derive(Debug, Error)]
pub enum CallbackError {
    /// Callbacks are switched off.
    #[error("callbacks are off")]
    Off,
    /// The `X-Key` header is missing or wrong.
    #[error("wrong key")]
    WrongKey,
    /// The body is not a Donatello donation.
    #[error("not a donation")]
    Malformed,
    /// Internal failure.
    #[error(transparent)]
    App(#[from] AppError),
}

/// A donation as Donatello's callback sends it (its «Колбеки» page).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CallbackBody {
    #[serde(default, deserialize_with = "text")]
    pub_id: String,
    #[serde(default, deserialize_with = "text")]
    client_name: String,
    #[serde(default, deserialize_with = "text")]
    message: String,
    #[serde(default)]
    amount: Value,
    #[serde(default, deserialize_with = "text")]
    currency: String,
    #[serde(default)]
    created_at: Value,
    /// The donation may be shown with its name and words.
    #[serde(default = "shown")]
    show: bool,
    /// The collection the donation was made to, as in the regular check.
    #[serde(default)]
    goal: Value,
    #[serde(default)]
    goal_widget_name: Value,
    #[serde(default)]
    is_subscription: Value,
    #[serde(default)]
    interaction_media: Value,
    #[serde(default)]
    interaction_media_start_time: Value,
}

/// The callback settings for the panel; `origin` is the site's own address.
///
/// # Errors
/// Fails when the stored key cannot be read.
pub async fn callback_setup(app: &App, origin: &str) -> Result<CallbackSetup, AppError> {
    let stored = app
        .load_secret::<StoredCallback>(CALLBACK_SECRET_KEY.into())
        .await?;
    Ok(CallbackSetup {
        enabled: stored.is_some(),
        url: format!("{origin}/api/v1/donatello/callback"),
        key: stored.map(|stored| stored.key),
        last_at: app.load_setting(CALLBACK_AT_KEY).await?.unwrap_or(0),
    })
}

/// Turns callbacks on with a fresh key, which replaces any earlier one.
///
/// # Errors
/// Fails when the key cannot be made or stored.
pub async fn enable_callback(
    app: &App,
    actor: &str,
    origin: &str,
) -> Result<CallbackSetup, AppError> {
    let key = crate::crypto::random_token().map_err(AppError::from)?;
    app.save_secret(CALLBACK_SECRET_KEY.into(), &StoredCallback { key })
        .await?;
    app.audit(actor, "donatello_callback_on", "", "").await?;
    callback_setup(app, origin).await
}

/// Turns callbacks off; donations still come by the regular check when the API key is saved.
///
/// # Errors
/// Fails when the database cannot be written.
pub async fn disable_callback(app: &App, actor: &str) -> Result<(), AppError> {
    app.delete_secret(CALLBACK_SECRET_KEY.into()).await?;
    app.audit(actor, "donatello_callback_off", "", "").await
}

/// Takes one donation Donatello sent the moment it was made. It goes the same way as one found by
/// the regular check — chat line, alert, wallet top-up by code — and the same id keeps either path
/// from showing it twice.
///
/// # Errors
/// [`CallbackError::Off`], [`CallbackError::WrongKey`], [`CallbackError::Malformed`], or a
/// database failure.
pub async fn receive_callback(
    app: &Arc<App>,
    key: Option<&str>,
    body: &[u8],
) -> Result<(), CallbackError> {
    let Some(stored) = app
        .load_secret::<StoredCallback>(CALLBACK_SECRET_KEY.into())
        .await?
    else {
        return Err(CallbackError::Off);
    };
    if !key.is_some_and(|key| crate::crypto::secrets_equal(key.trim(), &stored.key)) {
        return Err(CallbackError::WrongKey);
    }
    let body: CallbackBody = serde_json::from_slice(body).map_err(|_| CallbackError::Malformed)?;
    let pub_id = body.pub_id.trim();
    if pub_id.is_empty() {
        // An empty object or another event is no donation, with a number or without.
        if whole(&body.amount) <= 0 {
            return Err(CallbackError::Malformed);
        }
        // Without a number the callback and the regular check could take one donation for two, so
        // while the check works, it alone brings such a donation, a few seconds later.
        if status(app).is_some() {
            app.save_setting(CALLBACK_AT_KEY, &now_ms()).await?;
            return Ok(());
        }
    }
    if pub_id.chars().count() > MAX_PUB_ID_CHARS
        || !pub_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(CallbackError::Malformed);
    }
    let donation = Donation {
        pub_id: pub_id.to_owned(),
        client_name: body.client_name,
        message: body.message,
        amount: body.amount,
        currency: body.currency,
        created_at: body.created_at,
        is_published: body.show,
        goal: body.goal,
        goal_widget_name: body.goal_widget_name,
        is_subscription: body.is_subscription,
        interaction_media: body.interaction_media,
        interaction_media_start_time: body.interaction_media_start_time,
    }
    .numbered();
    credit(app, &donation).await?;
    let video = donation.video();
    announce(app, donation).await?;
    app.save_setting(CALLBACK_AT_KEY, &now_ms()).await?;
    // YouTube is asked about the video after Donatello has its answer: a slow YouTube must not
    // look like a failed callback.
    let app = Arc::clone(app);
    tokio::spawn(async move {
        if let Err(error) = crate::donatello_media::take(&app, video).await {
            tracing::error!(%error, "the video of a donation could not be stored");
        }
    });
    Ok(())
}
