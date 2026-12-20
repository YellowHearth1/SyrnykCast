//! Who may use a streamer's stickers and emoji, and a subscriber's own packs, in which chat
//! (requirements В-745…В-747).
//!
//! A streamer may keep their sets for subscribers. That limit lives only in the chats of
//! SyrnykCast streams: on the streamer's own channel and wherever their sets are shown on other
//! channels. In Lystuvalka and Lystuvalka Lite every set is free for everybody (the owner's
//! decision of 13 December 2026, В-730), so every set carries [`SetTerms`] with both answers and
//! a future Lystuvalka client can hand it out freely without asking the site again.
//!
//! A site without subscriptions has no limits at all, and a reached fundraising goal
//! ([`crate::fund_goal`]) opens the streamer's sets to everybody. Chats by language between sites
//! (В-729) carry small emoji only, never big stickers or GIFs.
//!
//! Only the rules live here; the server feeds them facts. Links between sites (В-740) are not
//! built yet and are off by default (В-748), so [`PortablePack`] is the data a site will send
//! about a subscriber's pack once they are.

use serde::{Deserialize, Serialize};

/// Who may use a set in SyrnykCast chats.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    /// Every viewer. Stickers may still cost a little of the channel's currency per send.
    #[default]
    Everyone,
    /// Only the streamer's subscribers whose tier includes this kind of picture.
    Subscribers,
}

impl Access {
    /// The stored name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Everyone => "everyone",
            Self::Subscribers => "subscribers",
        }
    }
}

/// What a set holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetKind {
    /// Small pictures used inside a message as `:name:`.
    Emoji,
    /// Big pictures and GIFs sent on their own.
    Stickers,
}

/// The author's marks on a set or on one picture of it (requirements В-768, В-769). The author
/// sets them; the site never guesses them. A picture shows a mark when it or its set carries it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Marks {
    /// «Вільне до завантаження»: anybody may download the file and use it freely. Without it the
    /// file is protected from downloading (В-767).
    pub free_download: bool,
    /// «Зроблено за допомогою ШІ»: the picture was generated with artificial intelligence.
    pub ai_made: bool,
}

impl Marks {
    /// The marks a picture of a set shows: its own and the set's.
    #[must_use]
    pub const fn with(self, set: Self) -> Self {
        Self {
            free_download: self.free_download || set.free_download,
            ai_made: self.ai_made || set.ai_made,
        }
    }

    /// Neither mark is set.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        !self.free_download && !self.ai_made
    }
}

/// The terms a set carries wherever it travels: in SyrnykCast chats and in Lystuvalka.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetTerms {
    /// Who uses it in the chats of SyrnykCast streams.
    pub syrnykcast: Access,
    /// Who uses it in Lystuvalka and Lystuvalka Lite: always everybody.
    pub lystuvalka: Access,
    /// The author's marks for the whole set; sets written before the marks existed carry none.
    #[serde(default)]
    pub marks: Marks,
}

impl SetTerms {
    /// The terms of a set with this access on SyrnykCast and no marks; Lystuvalka gives every set
    /// to everybody.
    #[must_use]
    pub const fn new(syrnykcast: Access) -> Self {
        Self {
            syrnykcast,
            lystuvalka: Access::Everyone,
            marks: Marks {
                free_download: false,
                ai_made: false,
            },
        }
    }
}

/// Where a picture is about to be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The chat of the set owner's own channel.
    OwnChannel,
    /// The chat of another streamer's channel on SyrnykCast (needs links between sites, В-740).
    OtherChannel,
    /// A chat by language between site owners (В-729): small emoji only.
    LanguageChat,
    /// Lystuvalka or Lystuvalka Lite.
    Lystuvalka,
}

/// What is known about the person and the set owner's site at the moment of use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Facts {
    /// The set owner's site is completely free (В-588): nothing there is limited.
    pub free_site: bool,
    /// The set owner's fundraising goal is reached: their sets are open to everybody.
    pub goal_reached: bool,
    /// The person holds a running subscription on the set owner's site whose tier includes this
    /// kind of picture. For a subscriber's own pack: the pack's author does.
    pub subscribed: bool,
}

/// The answer of the rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The picture may be used.
    Allowed,
    /// Only the set owner's subscribers may use it here.
    SubscribersOnly,
    /// This kind of picture is never used in this place: big stickers in chats by language.
    NotHere,
}

/// Whether a person may use a streamer's set of this kind and with these terms here.
#[must_use]
pub const fn streamer_set(kind: SetKind, terms: SetTerms, place: Place, facts: Facts) -> Verdict {
    if let Some(verdict) = place_rule(kind, place) {
        return verdict;
    }
    let access = match place {
        Place::Lystuvalka => terms.lystuvalka,
        Place::OwnChannel | Place::OtherChannel | Place::LanguageChat => terms.syrnykcast,
    };
    open_or_subscribers(access, facts)
}

/// Whether a subscriber's own pack may be used here (В-747): in the chats of every SyrnykCast
/// streamer while its author's subscription on the site where the pack was made runs, and freely
/// in Lystuvalka. `facts` describe that site and the pack's author, not the person sending.
#[must_use]
pub const fn own_pack(kind: SetKind, place: Place, facts: Facts) -> Verdict {
    if let Some(verdict) = place_rule(kind, place) {
        return verdict;
    }
    match place {
        Place::Lystuvalka => Verdict::Allowed,
        Place::OwnChannel | Place::OtherChannel | Place::LanguageChat => {
            open_or_subscribers(Access::Subscribers, facts)
        }
    }
}

/// What the place alone decides: big stickers never go to chats by language (В-729), and nothing
/// limits anything in Lystuvalka.
const fn place_rule(kind: SetKind, place: Place) -> Option<Verdict> {
    match (kind, place) {
        (SetKind::Stickers, Place::LanguageChat) => Some(Verdict::NotHere),
        _ => None,
    }
}

const fn open_or_subscribers(access: Access, facts: Facts) -> Verdict {
    match access {
        Access::Everyone => Verdict::Allowed,
        Access::Subscribers if facts.free_site || facts.goal_reached || facts.subscribed => {
            Verdict::Allowed
        }
        Access::Subscribers => Verdict::SubscribersOnly,
    }
}

/// One picture of a pack as another site or Lystuvalka receives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortableItem {
    /// Name inside the pack, as in `:name:`.
    pub name: String,
    /// SHA-256 of the picture, hex: the receiver fetches the file once and checks it.
    pub hash: String,
    /// The picture moves.
    pub animated: bool,
    /// The author's marks for this picture alone; the pack's own marks are in its terms.
    #[serde(default)]
    pub marks: Marks,
}

/// A subscriber's own pack as one site describes it to another (В-747) or to Lystuvalka. Only
/// the data: sending it needs links between sites (В-740), which are not built yet and are off by
/// default (В-748).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortablePack {
    /// Domain of the site where the pack was made, such as `stream.example.ua`.
    pub origin: String,
    /// The author's stable id on that site; never a display name (AGENTS.md).
    pub author: String,
    /// The pack's id on that site.
    pub id: String,
    /// The pack's name.
    pub name: String,
    /// What the pack holds.
    pub kind: SetKind,
    /// Who uses it: subscribers of `origin` on SyrnykCast, everybody in Lystuvalka.
    pub terms: SetTerms,
    /// Its pictures.
    pub items: Vec<PortableItem>,
}

impl PortablePack {
    /// Describes a subscriber's pack for other sites and Lystuvalka.
    #[must_use]
    pub fn new(
        origin: String,
        author: String,
        id: String,
        name: String,
        kind: SetKind,
        items: Vec<PortableItem>,
    ) -> Self {
        Self {
            origin,
            author,
            id,
            name,
            kind,
            terms: SetTerms::new(Access::Subscribers),
            items,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOBODY: Facts = Facts {
        free_site: false,
        goal_reached: false,
        subscribed: false,
    };
    const SUBSCRIBER: Facts = Facts {
        subscribed: true,
        ..NOBODY
    };
    const ALL_PLACES: [Place; 4] = [
        Place::OwnChannel,
        Place::OtherChannel,
        Place::LanguageChat,
        Place::Lystuvalka,
    ];

    #[test]
    fn open_sets_are_open_everywhere_but_stickers_skip_language_chats() {
        let terms = SetTerms::new(Access::Everyone);
        for place in ALL_PLACES {
            assert_eq!(
                streamer_set(SetKind::Emoji, terms, place, NOBODY),
                Verdict::Allowed
            );
        }
        assert_eq!(
            streamer_set(SetKind::Stickers, terms, Place::LanguageChat, SUBSCRIBER),
            Verdict::NotHere
        );
        assert_eq!(
            streamer_set(SetKind::Stickers, terms, Place::OtherChannel, NOBODY),
            Verdict::Allowed
        );
    }

    #[test]
    fn paid_sets_are_for_subscribers_in_syrnykcast_chats_only() {
        let terms = SetTerms::new(Access::Subscribers);
        for kind in [SetKind::Emoji, SetKind::Stickers] {
            for place in [Place::OwnChannel, Place::OtherChannel] {
                assert_eq!(
                    streamer_set(kind, terms, place, NOBODY),
                    Verdict::SubscribersOnly
                );
                assert_eq!(
                    streamer_set(kind, terms, place, SUBSCRIBER),
                    Verdict::Allowed
                );
            }
            // Lystuvalka gives every set to everybody (В-745, В-730).
            assert_eq!(
                streamer_set(kind, terms, Place::Lystuvalka, NOBODY),
                Verdict::Allowed
            );
        }
        assert_eq!(
            streamer_set(SetKind::Emoji, terms, Place::LanguageChat, NOBODY),
            Verdict::SubscribersOnly
        );
    }

    #[test]
    fn a_free_site_or_a_reached_goal_opens_paid_sets_to_everybody() {
        let terms = SetTerms::new(Access::Subscribers);
        for facts in [
            Facts {
                free_site: true,
                ..NOBODY
            },
            Facts {
                goal_reached: true,
                ..NOBODY
            },
        ] {
            assert_eq!(
                streamer_set(SetKind::Stickers, terms, Place::OwnChannel, facts),
                Verdict::Allowed
            );
            assert_eq!(
                streamer_set(SetKind::Emoji, terms, Place::OtherChannel, facts),
                Verdict::Allowed
            );
            // Still no big stickers between sites by language.
            assert_eq!(
                streamer_set(SetKind::Stickers, terms, Place::LanguageChat, facts),
                Verdict::NotHere
            );
        }
    }

    #[test]
    fn own_packs_follow_their_author_to_every_channel_and_are_free_in_lystuvalka() {
        for place in [Place::OwnChannel, Place::OtherChannel] {
            assert_eq!(
                own_pack(SetKind::Stickers, place, SUBSCRIBER),
                Verdict::Allowed
            );
            assert_eq!(
                own_pack(SetKind::Stickers, place, NOBODY),
                Verdict::SubscribersOnly
            );
        }
        assert_eq!(
            own_pack(SetKind::Emoji, Place::Lystuvalka, NOBODY),
            Verdict::Allowed
        );
        assert_eq!(
            own_pack(SetKind::Stickers, Place::LanguageChat, SUBSCRIBER),
            Verdict::NotHere
        );
        assert_eq!(
            own_pack(SetKind::Emoji, Place::LanguageChat, SUBSCRIBER),
            Verdict::Allowed
        );
    }

    #[test]
    fn a_picture_shows_its_own_marks_and_its_sets() {
        let set = Marks {
            free_download: false,
            ai_made: true,
        };
        let item = Marks {
            free_download: true,
            ai_made: false,
        };
        assert_eq!(
            item.with(set),
            Marks {
                free_download: true,
                ai_made: true
            }
        );
        assert_eq!(Marks::default().with(Marks::default()), Marks::default());
        assert!(Marks::default().is_empty());
        assert!(!set.is_empty());
        // A picture never loses a mark of its set, and the set never borrows one from a picture.
        assert_eq!(Marks::default().with(set), set);
    }

    #[test]
    fn terms_always_give_lystuvalka_everybody_and_read_back_as_stored() {
        let terms = SetTerms::new(Access::Subscribers);
        assert_eq!(terms.lystuvalka, Access::Everyone);
        let text = serde_json::to_string(&terms).unwrap();
        assert_eq!(
            text,
            r#"{"syrnykcast":"subscribers","lystuvalka":"everyone","marks":{"free_download":false,"ai_made":false}}"#
        );
        // Terms written before the marks existed read back without marks.
        let old: SetTerms =
            serde_json::from_str(r#"{"syrnykcast":"subscribers","lystuvalka":"everyone"}"#)
                .unwrap();
        assert_eq!(old, terms);
        let pack = PortablePack::new(
            "stream.example.ua".into(),
            "person-1".into(),
            "pack-1".into(),
            "Котики".into(),
            SetKind::Stickers,
            vec![PortableItem {
                name: "kit".into(),
                hash: "ab".repeat(32),
                animated: false,
                marks: Marks::default(),
            }],
        );
        assert_eq!(pack.terms, terms);
        let back: PortablePack =
            serde_json::from_str(&serde_json::to_string(&pack).unwrap()).unwrap();
        assert_eq!(back, pack);
    }
}
