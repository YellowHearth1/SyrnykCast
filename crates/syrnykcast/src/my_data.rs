//! A person's own data as one file (requirement В-638, «експорт даних людини»): everything the
//! site keeps about the signed-in person, so they can see it and take it elsewhere.
//!
//! The file holds the person's rows from each table that describes them. It leaves out what would
//! unlock an account or point at someone else: password and e-mail hashes, sign-in sessions and
//! push addresses, and the moderator who decided something about the person. Moderation notes
//! that exist to catch ban evasion stay out too, because they would show how evasion is caught.
//! Every table with a `person_id` column is either in [`TABLES`] or in [`LEFT_OUT`]; a test keeps
//! it so, so a new table cannot be forgotten.

use crate::app::{App, AppError};
use rusqlite::Connection;
use rusqlite::types::ValueRef;
use serde_json::{Map, Value, json};

/// The tables in the file, the column that holds the person's id and the columns left out.
pub const TABLES: &[(&str, &str, &[&str])] = &[
    ("people", "id", &["password_hash", "name_key"]),
    ("identities", "person_id", &["email_hash"]),
    ("person_roles", "person_id", &[]),
    ("platform_links", "person_id", &[]),
    ("name_history", "person_id", &[]),
    ("messages", "person_id", &["deleted_by"]),
    ("follows", "person_id", &[]),
    ("watch_streaks", "person_id", &[]),
    ("person_achievements", "person_id", &["granted_by"]),
    ("redemptions", "person_id", &["handled_by"]),
    ("poll_votes", "person_id", &[]),
    ("prediction_bets", "person_id", &[]),
    ("wallet_codes", "person_id", &[]),
    ("wallets", "person_id", &[]),
    ("wallet_entries", "person_id", &[]),
    ("subscriptions", "person_id", &[]),
    ("subscription_later", "person_id", &[]),
    ("fluxer_roles", "person_id", &[]),
    ("request_time", "person_id", &[]),
    ("media_requests", "person_id", &[]),
    ("donation_codes", "person_id", &[]),
    ("film_orders", "person_id", &[]),
    ("packs", "person_id", &[]),
    ("pack_library", "person_id", &[]),
    ("saved_stickers", "person_id", &[]),
    ("saved_media", "person_id", &[]),
    ("kept_clips", "person_id", &[]),
    ("menu_usage", "person_id", &[]),
    ("chat_tallies", "person_id", &[]),
    ("chat_admission", "person_id", &["decided_by"]),
    ("design_suggestions", "person_id", &[]),
    ("proofs", "person_id", &[]),
    ("streak_watch", "person_id", &[]),
    ("sanctions", "person_id", &["created_by", "lifted_by"]),
    ("filter_catches", "person_id", &["rules"]),
];

/// Tables that name the person but stay out of the file: sign-in sessions and flows and push
/// addresses would let someone holding the file act as the person, a relay mailbox id works like
/// a key, and the ban-evasion notes would show how evasion is caught.
pub const LEFT_OUT: &[&str] = &[
    "sessions",
    "login_flows",
    "push_subscriptions",
    "msg_mailboxes",
    "person_markers",
    "ban_evasion_notices",
    // Only a keyed hash of the payer's address.
    "foreign_payers",
];

/// Everything the site keeps about `person_id`, table by table.
///
/// # Errors
/// Fails when the database fails.
pub async fn export(app: &App, person_id: String) -> Result<Value, AppError> {
    let site = app.config.origin();
    let tables = app
        .db
        .run(move |db| {
            let mut tables = Map::new();
            for (table, key, hidden) in TABLES {
                tables.insert(
                    (*table).to_owned(),
                    rows(db, table, key, hidden, &person_id)?,
                );
            }
            Ok(tables)
        })
        .await?;
    Ok(json!({
        "site": site,
        "exported_at_ms": syrnyk_bridge::now_ms(),
        "about": "Усе, що сайт SyrnykCast зберігає про вас. Паролі, сеанси входу й рішення модераторів про інших людей сюди не входять.",
        "tables": tables,
    }))
}

/// The person's rows of one table as objects, without the hidden columns.
fn rows(
    db: &Connection,
    table: &str,
    key: &str,
    hidden: &[&str],
    person_id: &str,
) -> rusqlite::Result<Value> {
    // Table and column names come from the list above, never from a request.
    let mut statement = db.prepare(&format!("SELECT * FROM {table} WHERE {key} = ?1"))?;
    let names: Vec<String> = statement.column_names().map(str::to_owned).collect();
    let mut found = statement.query([person_id])?;
    let mut list = Vec::new();
    while let Some(row) = found.next()? {
        let mut object = Map::new();
        for (index, name) in names.iter().enumerate() {
            if hidden.contains(&name.as_str()) {
                continue;
            }
            let value = match row.get_ref(index)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(number) => json!(number),
                ValueRef::Real(number) => json!(number),
                ValueRef::Text(text) => {
                    let text = String::from_utf8_lossy(text);
                    // Columns that store JSON come back as JSON, not as a quoted string.
                    match serde_json::from_str::<Value>(&text) {
                        Ok(parsed @ (Value::Object(_) | Value::Array(_))) => parsed,
                        _ => Value::String(text.into_owned()),
                    }
                }
                ValueRef::Blob(bytes) => json!({ "bytes": bytes.len() }),
            };
            object.insert(name.clone(), value);
        }
        list.push(Value::Object(object));
    }
    Ok(Value::Array(list))
}
