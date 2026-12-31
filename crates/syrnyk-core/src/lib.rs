//! Pure domain logic shared by every SyrnykCast component.
//!
//! Nothing in this crate touches the network, the disk or the clock: time is always passed in
//! as milliseconds. That keeps the rules that protect streamers' accounts fully testable.

pub mod ai_report;
pub mod alerts;
pub mod amount;
pub mod auto_replies;
pub mod blocked_sites;
pub mod channel_goals;
pub mod chat;
pub mod chat_admission;
pub mod chat_guard;
pub mod chat_overlay;
pub mod chat_shield;
pub mod commands;
pub mod donation_codes;
pub mod filter;
pub mod follow_thanks;
pub mod font_check;
pub mod friends;
pub mod fund_goal;
pub mod http_range;
pub mod identity;
pub mod image_clean;
pub mod interface_language;
pub mod kyiv_time;
pub mod language;
pub mod link_safety;
pub mod links;
pub mod look;
pub mod mailbox;
pub mod media_requests;
pub mod muscovy_flag;
pub mod name_font;
pub mod name_plate;
pub mod name_style;
pub mod own_look;
pub mod pacing;
pub mod packs;
pub mod quotes;
pub mod relay;
pub mod rewards;
pub mod roles;
pub mod scene;
pub mod sticker_access;
pub mod streaks;
pub mod subscriptions;
pub mod timers;
pub mod viewer_look;
pub mod votes;
pub mod wallet;
pub mod zip;

pub use chat::{ChatAuthor, ChatMessage, Platform};
