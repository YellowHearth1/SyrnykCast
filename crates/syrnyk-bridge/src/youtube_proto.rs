//! Hand-written subset of YouTube's `stream_list.proto`.
//!
//! Field numbers come from the official file
//! (<https://developers.google.com/youtube/v3/live/streaming-live-chat>, checked 2026-11-18).
//! Writing them out avoids requiring `protoc` at build time; unknown fields are skipped.

#![allow(missing_docs)]

#[derive(Clone, PartialEq, ::prost::Message)]
pub struct LiveChatMessageListRequest {
    #[prost(string, optional, tag = "1")]
    pub live_chat_id: Option<String>,
    #[prost(string, optional, tag = "99")]
    pub page_token: Option<String>,
    #[prost(string, repeated, tag = "100")]
    pub part: Vec<String>,
}

#[derive(Clone, PartialEq, ::prost::Message)]
pub struct LiveChatMessageListResponse {
    #[prost(string, optional, tag = "2")]
    pub offline_at: Option<String>,
    #[prost(string, optional, tag = "100602")]
    pub next_page_token: Option<String>,
    #[prost(message, repeated, tag = "1007")]
    pub items: Vec<LiveChatMessage>,
}

#[derive(Clone, PartialEq, ::prost::Message)]
pub struct LiveChatMessage {
    #[prost(string, optional, tag = "101")]
    pub id: Option<String>,
    #[prost(message, optional, tag = "2")]
    pub snippet: Option<LiveChatMessageSnippet>,
    #[prost(message, optional, tag = "3")]
    pub author_details: Option<LiveChatMessageAuthorDetails>,
}

/// `TEXT_MESSAGE_EVENT` in the official enum.
pub const TYPE_TEXT_MESSAGE: i32 = 1;
/// `TOMBSTONE` in the official enum: a message was deleted.
pub const TYPE_TOMBSTONE: i32 = 2;
/// `NEW_SPONSOR_EVENT` in the official enum.
pub const TYPE_NEW_SPONSOR: i32 = 7;
/// `USER_BANNED_EVENT` in the official enum.
pub const TYPE_USER_BANNED: i32 = 10;
/// `SUPER_CHAT_EVENT` in the official enum.
pub const TYPE_SUPER_CHAT: i32 = 15;
/// `SUPER_STICKER_EVENT` in the official enum.
pub const TYPE_SUPER_STICKER: i32 = 16;
/// `MEMBER_MILESTONE_CHAT_EVENT` in the official enum.
pub const TYPE_MEMBER_MILESTONE: i32 = 17;
/// `MEMBERSHIP_GIFTING_EVENT` in the official enum.
pub const TYPE_MEMBERSHIP_GIFTING: i32 = 18;
/// `GIFT_EVENT` in the official enum.
pub const TYPE_GIFT: i32 = 21;

#[derive(Clone, PartialEq, ::prost::Message)]
pub struct LiveChatMessageSnippet {
    #[prost(int32, optional, tag = "1")]
    pub r#type: Option<i32>,
    #[prost(string, optional, tag = "4")]
    pub published_at: Option<String>,
    #[prost(string, optional, tag = "16")]
    pub display_message: Option<String>,
    #[prost(message, optional, tag = "19")]
    pub text_message_details: Option<LiveChatTextMessageDetails>,
    #[prost(message, optional, tag = "22")]
    pub user_banned_details: Option<LiveChatUserBannedMessageDetails>,
    #[prost(message, optional, tag = "27")]
    pub super_chat_details: Option<LiveChatSuperChatDetails>,
    #[prost(message, optional, tag = "28")]
    pub super_sticker_details: Option<LiveChatSuperStickerDetails>,
    #[prost(message, optional, tag = "29")]
    pub new_sponsor_details: Option<LiveChatNewSponsorDetails>,
    #[prost(message, optional, tag = "30")]
    pub member_milestone_chat_details: Option<LiveChatMemberMilestoneChatDetails>,
    #[prost(message, optional, tag = "31")]
    pub membership_gifting_details: Option<LiveChatMembershipGiftingDetails>,
}

#[derive(Clone, PartialEq, ::prost::Message)]
pub struct LiveChatSuperChatDetails {
    #[prost(string, optional, tag = "3")]
    pub amount_display_string: Option<String>,
    #[prost(string, optional, tag = "4")]
    pub user_comment: Option<String>,
}

#[derive(Clone, PartialEq, ::prost::Message)]
pub struct LiveChatSuperStickerDetails {
    #[prost(string, optional, tag = "3")]
    pub amount_display_string: Option<String>,
}

#[derive(Clone, PartialEq, ::prost::Message)]
pub struct LiveChatNewSponsorDetails {
    #[prost(string, optional, tag = "1")]
    pub member_level_name: Option<String>,
}

#[derive(Clone, PartialEq, ::prost::Message)]
pub struct LiveChatMemberMilestoneChatDetails {
    #[prost(string, optional, tag = "1")]
    pub member_level_name: Option<String>,
    #[prost(uint32, optional, tag = "2")]
    pub member_month: Option<u32>,
    #[prost(string, optional, tag = "3")]
    pub user_comment: Option<String>,
}

#[derive(Clone, PartialEq, ::prost::Message)]
pub struct LiveChatMembershipGiftingDetails {
    #[prost(int32, optional, tag = "1")]
    pub gift_memberships_count: Option<i32>,
    #[prost(string, optional, tag = "2")]
    pub gift_memberships_level_name: Option<String>,
}

#[derive(Clone, PartialEq, ::prost::Message)]
pub struct LiveChatTextMessageDetails {
    #[prost(string, optional, tag = "1")]
    pub message_text: Option<String>,
}

#[derive(Clone, PartialEq, ::prost::Message)]
pub struct LiveChatUserBannedMessageDetails {
    #[prost(message, optional, tag = "1")]
    pub banned_user_details: Option<ChannelProfileDetails>,
    #[prost(int32, optional, tag = "2")]
    pub ban_type: Option<i32>,
    #[prost(uint64, optional, tag = "4")]
    pub ban_duration_seconds: Option<u64>,
}

#[derive(Clone, PartialEq, ::prost::Message)]
pub struct ChannelProfileDetails {
    #[prost(string, optional, tag = "101")]
    pub channel_id: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub display_name: Option<String>,
}

#[derive(Clone, PartialEq, ::prost::Message)]
pub struct LiveChatMessageAuthorDetails {
    #[prost(string, optional, tag = "10101")]
    pub channel_id: Option<String>,
    #[prost(string, optional, tag = "103")]
    pub display_name: Option<String>,
    #[prost(bool, optional, tag = "4")]
    pub is_verified: Option<bool>,
    #[prost(bool, optional, tag = "5")]
    pub is_chat_owner: Option<bool>,
    #[prost(bool, optional, tag = "6")]
    pub is_chat_sponsor: Option<bool>,
    #[prost(bool, optional, tag = "7")]
    pub is_chat_moderator: Option<bool>,
}
