//! The shared list of everyone who streams with SyrnykCast, without a server of our own.
//!
//! Each SyrnykCast site publishes one signed note about its channel to public Nostr relays: a
//! NIP-53 live activity (kind 30311) tagged `syrnykcast`. Relays keep only the newest note per
//! site, so the list stays small. Apps read the notes, check each signature and then ask the site
//! itself whether the key is really its own, so nobody can publish a note in someone else's name.
//!
//! Formats: NIP-01 (event id and signature) and NIP-53 (live activities), read on 2026-11-19 at
//! <https://github.com/nostr-protocol/nips>.

use k256::FieldBytes;
use k256::schnorr::signature::hazmat::PrehashVerifier;
use k256::schnorr::{Signature, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use syrnyk_core::blocked_sites::BlockedSites;
use thiserror::Error;

/// NIP-53 live streaming event.
pub const KIND: u32 = 30_311;
/// Hashtag every SyrnykCast note carries; apps ask relays for it.
pub const TAG: &str = "syrnykcast";
/// One note per site: relays replace older ones with the same `d`.
pub const IDENTIFIER: &str = "syrnykcast-channel";
/// A note saying «live» that was not renewed for this long is treated as ended (NIP-53).
pub const STALE_LIVE_SECONDS: i64 = 60 * 60;
/// Notes older than this are left out: the site has probably gone.
pub const FORGET_AFTER_SECONDS: i64 = 30 * 24 * 60 * 60;
/// How far ahead of this clock a note's time may be: clocks differ a little. A note from further in
/// the future is refused, or it would stay «live» and first in the list for as long as it claims.
pub const AHEAD_SECONDS: i64 = 60 * 60;
/// Streamers who joined within this time are shown as new.
pub const NEW_FOR_SECONDS: i64 = 30 * 24 * 60 * 60;
/// Public relays run by others. Chosen for wide use; none is run from muscovy.
pub const DEFAULT_RELAYS: [&str; 3] = [
    "wss://relay.damus.io",
    "wss://nos.lol",
    "wss://relay.primal.net",
];
/// Longest text kept from a note.
const MAX_TEXT_CHARS: usize = 200;
/// Custom tag with the time the site first joined the list.
const JOINED_TAG: &str = "syrnykcast_joined";
/// Custom tag with the current game.
const GAME_TAG: &str = "game";
/// Custom tag with the streamer's language.
const LANGUAGE_TAG: &str = "language";
/// Topics a channel may give.
pub const MAX_TOPICS: usize = 5;
/// Longest topic, in characters.
pub const MAX_TOPIC_CHARS: usize = 24;

/// A language code as the list keeps it: two or three lowercase Latin letters, never the
/// muscovite language («Region policy» in AGENTS.md); anything else is no language.
#[must_use]
pub fn clean_language(code: &str) -> String {
    let code = code.trim().to_ascii_lowercase();
    let usable = (2..=3).contains(&code.len())
        && code.bytes().all(|byte| byte.is_ascii_lowercase())
        && !matches!(code.as_str(), "ru" | "rus");
    if usable { code } else { String::new() }
}

/// Topics as the list keeps them: lowercase words of letters, digits, `-` and `_`, without a
/// leading `#`, each once, at most [`MAX_TOPICS`] of at most [`MAX_TOPIC_CHARS`] characters.
#[must_use]
pub fn clean_topics<'a>(topics: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for topic in topics {
        let topic = topic.trim().trim_start_matches('#').to_lowercase();
        let usable = !topic.is_empty()
            && topic.chars().count() <= MAX_TOPIC_CHARS
            && topic
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
            && topic != TAG;
        if usable && !kept.contains(&topic) && kept.len() < MAX_TOPICS {
            kept.push(topic);
        }
    }
    kept
}

/// What a site says about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Listing {
    /// Origin of the site, `https://…`.
    pub site: String,
    /// Channel name.
    pub name: String,
    /// Stream title or the channel's short description.
    pub title: String,
    /// Game or category.
    pub game: String,
    /// Banner or picture address on the site.
    pub image: Option<String>,
    /// Broadcasting now.
    pub live: bool,
    /// People watching on the site.
    pub viewers: u32,
    /// When the stream started, Unix seconds.
    pub starts: Option<i64>,
    /// When the site first joined the list, Unix seconds.
    pub joined: i64,
    /// Public key of the site, lowercase hex.
    pub pubkey: String,
    /// When the note was written, Unix seconds.
    pub updated: i64,
    /// The language the streamer speaks, a lowercase ISO 639 code such as `uk`; empty when not
    /// given (В-353).
    pub language: String,
    /// The channel's own topics for the shared list's filter and search, at most
    /// [`MAX_TOPICS`] (В-353).
    pub topics: Vec<String>,
}

/// A signed Nostr event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// Hash of the serialized event, lowercase hex.
    pub id: String,
    /// Author's x-only public key, lowercase hex.
    pub pubkey: String,
    /// Unix seconds.
    pub created_at: i64,
    /// Event kind.
    pub kind: u32,
    /// Tags.
    pub tags: Vec<Vec<String>>,
    /// Text.
    pub content: String,
    /// BIP-340 signature of the id, lowercase hex.
    pub sig: String,
}

/// A note could not be made.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum DirectoryError {
    /// The secret is not a valid key.
    #[error("ключ стрічки пошкоджено")]
    BadKey,
}

fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEXT_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// The x-only public key of a secret, lowercase hex.
///
/// # Errors
/// Fails for a secret that is not a valid key.
pub fn public_key(secret: &[u8; 32]) -> Result<String, DirectoryError> {
    let key =
        SigningKey::from_bytes(&FieldBytes::from(*secret)).map_err(|_| DirectoryError::BadKey)?;
    Ok(hex::encode(key.verifying_key().to_bytes()))
}

/// NIP-01 id: SHA-256 of `[0, pubkey, created_at, kind, tags, content]` as compact JSON.
#[must_use]
pub fn event_id(
    pubkey: &str,
    created_at: i64,
    kind: u32,
    tags: &[Vec<String>],
    content: &str,
) -> [u8; 32] {
    let serialized = json!([0, pubkey, created_at, kind, tags, content]).to_string();
    Sha256::digest(serialized.as_bytes()).into()
}

fn tags_for(listing: &Listing) -> Vec<Vec<String>> {
    let tag = |name: &str, value: String| vec![name.to_owned(), value];
    let mut tags = vec![
        tag("d", IDENTIFIER.to_owned()),
        tag("t", TAG.to_owned()),
        tag("title", clean(&listing.name)),
        tag("summary", clean(&listing.title)),
        tag("r", listing.site.clone()),
        tag(
            "status",
            if listing.live { "live" } else { "ended" }.to_owned(),
        ),
        tag("current_participants", listing.viewers.to_string()),
        tag(JOINED_TAG, listing.joined.to_string()),
    ];
    if !listing.game.is_empty() {
        tags.push(tag(GAME_TAG, clean(&listing.game)));
    }
    if let Some(image) = &listing.image {
        tags.push(tag("image", image.clone()));
    }
    if let Some(starts) = listing.starts.filter(|_| listing.live) {
        tags.push(tag("starts", starts.to_string()));
    }
    let language = clean_language(&listing.language);
    if !language.is_empty() {
        tags.push(tag(LANGUAGE_TAG, language));
    }
    for topic in clean_topics(listing.topics.iter().map(String::as_str)) {
        tags.push(tag("t", topic));
    }
    tags
}

/// Writes and signs the note about a site.
///
/// `aux` is fresh randomness, as BIP-340 recommends; it hides nothing and only hardens signing.
///
/// # Errors
/// Fails for a secret that is not a valid key.
pub fn sign_listing(
    secret: &[u8; 32],
    listing: &Listing,
    created_at: i64,
    aux: &[u8; 32],
) -> Result<Event, DirectoryError> {
    let key =
        SigningKey::from_bytes(&FieldBytes::from(*secret)).map_err(|_| DirectoryError::BadKey)?;
    let pubkey = hex::encode(key.verifying_key().to_bytes());
    let tags = tags_for(listing);
    let content = String::new();
    let id = event_id(&pubkey, created_at, KIND, &tags, &content);
    let signature = key.sign_raw(&id, aux).map_err(|_| DirectoryError::BadKey)?;
    Ok(Event {
        id: hex::encode(id),
        pubkey,
        created_at,
        kind: KIND,
        tags,
        content,
        sig: hex::encode(signature.to_bytes()),
    })
}

/// True when the id matches the content and the signature matches the author.
#[must_use]
pub fn verify(event: &Event) -> bool {
    let id = event_id(
        &event.pubkey,
        event.created_at,
        event.kind,
        &event.tags,
        &event.content,
    );
    if hex::encode(id) != event.id {
        return false;
    }
    let (Ok(key), Ok(signature)) = (hex::decode(&event.pubkey), hex::decode(&event.sig)) else {
        return false;
    };
    let Ok(key) = FieldBytes::try_from(key.as_slice()) else {
        return false;
    };
    let (Ok(key), Ok(signature)) = (
        VerifyingKey::from_bytes(&key),
        Signature::try_from(signature.as_slice()),
    ) else {
        return false;
    };
    key.verify_prehash(&id, &signature).is_ok()
}

fn first<'a>(event: &'a Event, name: &str) -> Option<&'a str> {
    event
        .tags
        .iter()
        .find(|tag| tag.first().is_some_and(|first| first == name))
        .and_then(|tag| tag.get(1))
        .map(String::as_str)
}

/// The site a note claims, only if it is a plain `https://` origin.
fn site_of(event: &Event) -> Option<String> {
    let site = first(event, "r")?;
    let url = url::Url::parse(site).ok()?;
    (url.scheme() == "https"
        && url.host().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| url.origin().ascii_serialization())
    .filter(|origin| origin == site.trim_end_matches('/'))
}

/// Reads a verified note. `now` is Unix seconds.
#[must_use]
pub fn listing_from(event: &Event, now: i64) -> Option<Listing> {
    let tagged = event
        .tags
        .iter()
        .any(|tag| tag.len() >= 2 && tag[0] == "t" && tag[1] == TAG);
    if event.kind != KIND
        || !tagged
        || first(event, "d") != Some(IDENTIFIER)
        // Anybody may sign a note with any time in it, so no plain subtraction here.
        || !(now - FORGET_AFTER_SECONDS..=now + AHEAD_SECONDS).contains(&event.created_at)
    {
        return None;
    }
    let site = site_of(event)?;
    let fresh = now - event.created_at <= STALE_LIVE_SECONDS;
    let live = first(event, "status") == Some("live") && fresh;
    let image = first(event, "image")
        .filter(|image| image.starts_with(&format!("{site}/")))
        .map(str::to_owned);
    Some(Listing {
        name: clean(first(event, "title").unwrap_or(&site)),
        title: clean(first(event, "summary").unwrap_or_default()),
        game: clean(first(event, GAME_TAG).unwrap_or_default()),
        image,
        live,
        viewers: first(event, "current_participants")
            .and_then(|count| count.parse().ok())
            .unwrap_or(0),
        starts: first(event, "starts")
            .and_then(|time| time.parse().ok())
            .filter(|start| live && (1..=now + AHEAD_SECONDS).contains(start)),
        joined: first(event, JOINED_TAG)
            .and_then(|time| time.parse().ok())
            .filter(|joined| (1..=event.created_at).contains(joined))
            .unwrap_or(event.created_at),
        pubkey: event.pubkey.clone(),
        updated: event.created_at,
        language: clean_language(first(event, LANGUAGE_TAG).unwrap_or_default()),
        topics: clean_topics(
            event
                .tags
                .iter()
                .filter(|tag| tag.len() >= 2 && tag[0] == "t")
                .map(|tag| tag[1].as_str()),
        ),
        site,
    })
}

/// The relay request for every SyrnykCast note written since `since`.
#[must_use]
pub fn request(subscription: &str, since: i64) -> Value {
    json!(["REQ", subscription, {"kinds": [KIND], "#t": [TAG], "since": since, "limit": 500}])
}

/// Keeps only the newest verified note per site and per key, without the sites on the list of
/// blocked sites this version of the program carries (В-736).
#[must_use]
pub fn merge(listings: impl IntoIterator<Item = Listing>) -> Vec<Listing> {
    merge_without(listings, BlockedSites::built_in())
}

/// [`merge`] with another list of blocked sites. A site is left out by its domain or by its key,
/// so a listed site that moves to a new domain stays out.
#[must_use]
pub fn merge_without(
    listings: impl IntoIterator<Item = Listing>,
    blocked: &BlockedSites,
) -> Vec<Listing> {
    let mut newest: std::collections::HashMap<String, Listing> = std::collections::HashMap::new();
    for listing in listings
        .into_iter()
        .filter(|listing| blocked.for_site(&listing.site, &listing.pubkey).is_none())
    {
        let key = format!("{}|{}", listing.site, listing.pubkey);
        match newest.get(&key) {
            Some(known) if known.updated >= listing.updated => {}
            _ => {
                newest.insert(key, listing);
            }
        }
    }
    let mut list: Vec<Listing> = newest.into_values().collect();
    list.sort_by(|a, b| {
        b.live
            .cmp(&a.live)
            .then(b.viewers.cmp(&a.viewers))
            .then(b.updated.cmp(&a.updated))
    });
    list
}

/// True for streamers who joined recently: the list promotes them.
#[must_use]
pub const fn is_new(listing: &Listing, now: i64) -> bool {
    now.saturating_sub(listing.joined) <= NEW_FOR_SECONDS
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn bytes(text: &str) -> [u8; 32] {
        hex::decode(text).unwrap().try_into().unwrap()
    }

    const NOW: i64 = 1_795_000_000;

    fn listing() -> Listing {
        Listing {
            site: "https://stream.example.ua".into(),
            name: "Канал Олени".into(),
            title: "Вечірнє проходження".into(),
            game: "Hitman".into(),
            image: Some("https://stream.example.ua/avatars/ab12".into()),
            live: true,
            viewers: 42,
            starts: Some(NOW - 600),
            joined: NOW - 3_600,
            pubkey: String::new(),
            updated: 0,
            language: "uk".into(),
            topics: vec!["ігри".into(), "hitman".into()],
        }
    }

    #[test]
    fn languages_and_topics_are_kept_plain_and_never_muscovite() {
        assert_eq!(clean_language(" UK "), "uk");
        assert_eq!(clean_language("crh"), "crh");
        assert_eq!(clean_language("ru"), "");
        assert_eq!(clean_language("RUS"), "");
        assert_eq!(clean_language("українська"), "");
        assert_eq!(clean_language("en-GB"), "");
        assert_eq!(
            clean_topics([
                "#Ігри",
                "ігри",
                "speedrun",
                "два слова",
                "syrnykcast",
                "",
                "a",
                "b",
                "c",
                "d"
            ]),
            ["ігри", "speedrun", "a", "b", "c"]
        );
        assert!(clean_topics(["дуже-довга-тема-на-багато-літер"]).is_empty());
    }

    #[test]
    fn signatures_match_the_bip340_test_vectors() {
        // Vector 0 and 1 from bitcoin/bips bip-0340/test-vectors.csv.
        let key = SigningKey::from_bytes(&FieldBytes::from(bytes(
            "0000000000000000000000000000000000000000000000000000000000000003",
        )))
        .unwrap();
        assert_eq!(
            hex::encode(key.verifying_key().to_bytes()),
            "f9308a019258c31049344f85f89d5229b531c845836f99b08601f113bce036f9"
        );
        let signature = key.sign_raw(&[0; 32], &[0; 32]).unwrap();
        assert_eq!(
            hex::encode(signature.to_bytes()),
            "e907831f80848d1069a5371b402410364bdf1c5f8307b0084c55f1ce2dca821525f66a4a85ea8b71e482a74f382d2ce5ebeee8fdb2172f477df4900d310536c0"
        );
        let key = SigningKey::from_bytes(&FieldBytes::from(bytes(
            "b7e151628aed2a6abf7158809cf4f3c762e7160f38b4da56a784d9045190cfef",
        )))
        .unwrap();
        let message = bytes("243f6a8885a308d313198a2e03707344a4093822299f31d0082efa98ec4e6c89");
        let mut aux = [0; 32];
        aux[31] = 1;
        assert_eq!(
            hex::encode(key.sign_raw(&message, &aux).unwrap().to_bytes()),
            "6896bd60eeae296db48a229ff71dfe071bde413e6d43f917dc8dcf8c78de33418906d11ac976abccb20b091292bff4ea897efcb639ea871cfa95f6de339e4b0a"
        );
    }

    #[test]
    fn the_id_follows_nip01() {
        // Expected value computed separately with Python:
        // hashlib.sha256(json.dumps([0,"ab",1,30311,[["t","x"]],"Ї \"q\""], separators=(",",":"), ensure_ascii=False).encode()).hexdigest()
        let tags = vec![vec!["t".to_owned(), "x".to_owned()]];
        assert_eq!(
            hex::encode(event_id("ab", 1, KIND, &tags, "Ї \"q\"")),
            "7f289c75adb34c0c36edb2595e532a5f046d7f56312934186b79325ddb07af37"
        );
    }

    #[test]
    fn a_signed_listing_reads_back_the_same() {
        let secret = [7; 32];
        let event = sign_listing(&secret, &listing(), NOW, &[1; 32]).unwrap();
        assert!(verify(&event));
        assert_eq!(event.pubkey, public_key(&secret).unwrap());
        let read = listing_from(&event, NOW + 60).unwrap();
        assert_eq!(
            (
                read.name.as_str(),
                read.game.as_str(),
                read.viewers,
                read.live
            ),
            ("Канал Олени", "Hitman", 42, true)
        );
        assert_eq!(read.starts, Some(NOW - 600));
        assert_eq!(
            (read.language.as_str(), read.topics.clone()),
            ("uk", vec!["ігри".to_owned(), "hitman".to_owned()])
        );
        assert!(is_new(&read, NOW));
    }

    #[test]
    fn any_change_breaks_the_signature() {
        let event = sign_listing(&[7; 32], &listing(), NOW, &[1; 32]).unwrap();
        let mut changed = event.clone();
        changed.tags[4][1] = "https://evil.example".into();
        assert!(!verify(&changed), "a changed site");
        let mut changed = event.clone();
        changed.pubkey = public_key(&[8; 32]).unwrap();
        assert!(!verify(&changed), "someone else's key");
        let mut changed = event;
        changed.sig.replace_range(0..2, "00");
        assert!(!verify(&changed), "a damaged signature");
    }

    #[test]
    fn stale_foreign_and_unsafe_notes_are_left_out() {
        let event = sign_listing(&[7; 32], &listing(), NOW, &[1; 32]).unwrap();
        let later = listing_from(&event, NOW + STALE_LIVE_SECONDS + 1).unwrap();
        assert!(
            !later.live,
            "a live note that was not renewed counts as ended"
        );
        assert_eq!(later.starts, None);
        assert_eq!(listing_from(&event, NOW + FORGET_AFTER_SECONDS + 1), None);
        for site in [
            "http://stream.example.ua",
            "https://stream.example.ua/page",
            "javascript:alert(1)",
        ] {
            let mut odd = listing();
            odd.site = site.into();
            let event = sign_listing(&[7; 32], &odd, NOW, &[1; 32]).unwrap();
            assert_eq!(listing_from(&event, NOW), None, "{site}");
        }
        let mut other = listing();
        other.image = Some("https://tracker.example/pixel.png".into());
        let event = sign_listing(&[7; 32], &other, NOW, &[1; 32]).unwrap();
        assert_eq!(
            listing_from(&event, NOW).unwrap().image,
            None,
            "pictures come only from the site itself"
        );
    }

    #[test]
    fn a_note_with_an_impossible_time_neither_stops_the_app_nor_stays_live() {
        let signed = |change: &dyn Fn(&mut Listing), created_at| {
            let mut odd = listing();
            change(&mut odd);
            sign_listing(&[7; 32], &odd, created_at, &[1; 32]).unwrap()
        };
        for created_at in [i64::MIN, -1, 0, NOW + AHEAD_SECONDS + 1, i64::MAX] {
            let event = signed(&|_| {}, created_at);
            assert!(verify(&event));
            assert_eq!(listing_from(&event, NOW), None, "{created_at}");
        }
        let ahead = signed(&|_| {}, NOW + 60);
        assert!(
            listing_from(&ahead, NOW).unwrap().live,
            "clocks differ a little"
        );
        for time in [i64::MIN, -5, NOW + FORGET_AFTER_SECONDS, i64::MAX] {
            let event = signed(
                &|odd| {
                    odd.joined = time;
                    odd.starts = Some(time);
                },
                NOW,
            );
            let read = listing_from(&event, NOW).unwrap();
            assert_eq!((read.joined, read.starts), (NOW, None), "{time}");
            assert!(is_new(&read, NOW));
        }
        let far = Listing {
            joined: i64::MIN,
            ..listing()
        };
        assert!(!is_new(&far, NOW));
    }

    #[test]
    fn the_newest_note_wins_and_live_channels_come_first() {
        let mut old = listing();
        old.live = false;
        old.pubkey = "a".into();
        old.updated = 1;
        let mut new = old.clone();
        new.live = true;
        new.updated = 2;
        let mut other = listing();
        other.site = "https://b.example.ua".into();
        other.live = false;
        other.pubkey = "b".into();
        let merged = merge([other, old, new.clone()]);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0], new);
    }

    #[test]
    fn the_request_asks_only_for_syrnykcast_notes() {
        assert_eq!(
            request("s", 5).to_string(),
            r##"["REQ","s",{"#t":["syrnykcast"],"kinds":[30311],"limit":500,"since":5}]"##
        );
    }

    #[test]
    fn listed_sites_are_left_out_by_domain_and_by_key() {
        let blocked = BlockedSites::parse(&format!(
            "[[site]]\ndomain = \"spam.example\"\nadded = \"2026-12-12\"\nreason_uk = \"а\"\nreason_en = \"a\"\n\
             [[site]]\nkey = \"{}\"\nadded = \"2026-12-12\"\nreason_uk = \"б\"\nreason_en = \"b\"\n",
            "ab".repeat(32)
        ))
        .unwrap();
        let by_domain = Listing {
            site: "https://live.spam.example".into(),
            pubkey: "cd".repeat(32),
            ..listing()
        };
        let by_key = Listing {
            site: "https://new-name.example.org".into(),
            pubkey: "ab".repeat(32),
            ..listing()
        };
        let kept = listing();
        let merged = merge_without([by_domain, by_key, kept.clone()], &blocked);
        assert_eq!(merged, vec![kept.clone()]);
        assert_eq!(merge([kept.clone()]), vec![kept]);
    }
}
