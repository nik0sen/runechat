// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::path::PathBuf;

use chrono::{Local, TimeZone};
use gomuks_client::{EncryptedFileKeys, LinkPreviewData, LocationInfo};

use crate::bridge::BridgeKind;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SpaceFilter {
    #[default]
    Home,
    DirectMessages,
    Unread,
    Space(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SidebarSortOrder {
    /// Unread chats pinned at the top of each section (sorted by latest activity),
    /// followed by read chats by latest activity.
    #[default]
    UnreadFirst,
    /// Pure chronological order by latest activity.
    RecentActivity,
    /// Alphabetical A → Z within each section.
    Alphabetical,
}

impl SidebarSortOrder {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnreadFirst => "unread_first",
            Self::RecentActivity => "recent_activity",
            Self::Alphabetical => "alphabetical",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "unread_first" | "unread" => Some(Self::UnreadFirst),
            "recent_activity" | "recent" | "activity" => Some(Self::RecentActivity),
            "alphabetical" | "alpha" | "name" => Some(Self::Alphabetical),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::UnreadFirst => "Unread First",
            Self::RecentActivity => "Recent Activity",
            Self::Alphabetical => "A → Z",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::UnreadFirst => Self::RecentActivity,
            Self::RecentActivity => Self::Alphabetical,
            Self::Alphabetical => Self::UnreadFirst,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct MemberProfile {
    pub displayname: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageKind {
    Text,
    Emote,
    Notice,
    Image,
    MediaAlbum,
    Video,
    Audio,
    File,
    FileBundle,
    Sticker,
    Location,
    Poll,
    CallNotice,
    Redacted,
    DecryptionError,
    StateSummary,
}

#[derive(Debug, Clone)]
pub struct BundleItem {
    pub event_id: String,
    pub row_key: String,
    pub rowid: i64,
    pub timeline_rowid: i64,
    pub timestamp: i64,
    pub time_label: String,
    pub mxc: Option<String>,
    pub encrypted: bool,
    pub keys: Option<EncryptedFileKeys>,
    pub filename: Option<String>,
    pub mimetype: Option<String>,
    pub size: Option<u64>,
    pub dims: Option<(u32, u32)>,
    pub caption: Option<String>,
    pub is_pending: bool,
}

#[derive(Debug, Clone)]
pub struct MediaGalleryItem {
    pub event_id: String,
    pub sender_name: String,
    pub time_label: String,
    pub kind: MessageKind,
    pub body: String,
    pub media_mxc: Option<String>,
    pub media_encrypted: bool,
    pub media_keys: Option<EncryptedFileKeys>,
    pub media_thumb_mxc: Option<String>,
    pub media_thumb_encrypted: bool,
    pub media_thumb_keys: Option<EncryptedFileKeys>,
    pub media_filename: Option<String>,
    pub media_caption: Option<String>,
    pub media_mimetype: Option<String>,
    pub media_size: Option<u64>,
    pub media_dims: Option<(u32, u32)>,
    pub audio_duration_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollAnswerProjection {
    pub id: String,
    pub text: String,
    pub votes: usize,
    pub own_voted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollProjection {
    pub question: String,
    pub answers: Vec<PollAnswerProjection>,
    pub total_votes: usize,
    pub max_selections: usize,
    pub ended: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadReceiptBadge {
    pub user_id: String,
    pub display_name: String,
    pub avatar_mxc: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RoomMemberRow {
    pub user_id: String,
    pub display_name: String,
    pub avatar_mxc: Option<String>,
    pub power_level: i64,
    pub role_label: Option<&'static str>,
}

#[derive(Debug, Clone)]
pub struct EditRevision {
    pub event_id: String,
    pub timestamp: i64,
    pub time_label: String,
    pub body: String,
}

#[derive(Debug, Clone)]
pub struct MentionHit {
    pub room_id: String,
    pub room_name: String,
    pub event_id: String,
    pub sender_name: String,
    pub body: String,
    pub time_label: String,
    pub timestamp: i64,
}

#[derive(Debug, Clone)]
pub struct ReplyQuote {
    pub event_id: String,
    pub sender_name: String,
    pub preview: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReactionPill {
    pub key: String,
    pub count: i64,
    pub own_event_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TimelineMessage {
    pub event_id: String,
    /// Stable UI identity key that survives local-echo (`~...`) -> confirmed (`$...`) upgrades
    /// so virtualized rows never unmount/remount or reset the list prefix on send confirmation.
    pub row_key: String,
    pub rowid: i64,
    pub timeline_rowid: i64,
    pub transaction_id: Option<String>,
    pub sender: String,
    pub sender_name: String,
    pub sender_avatar: Option<String>,
    pub timestamp: i64,
    pub time_label: String,
    pub date_label: String,
    pub kind: MessageKind,
    pub body: String,
    pub markdown_body: String,
    pub edit_source: String,
    pub is_edited: bool,
    pub is_own: bool,
    pub media_mxc: Option<String>,
    pub media_encrypted: bool,
    pub media_keys: Option<EncryptedFileKeys>,
    pub media_thumb_mxc: Option<String>,
    pub media_thumb_encrypted: bool,
    pub media_thumb_keys: Option<EncryptedFileKeys>,
    pub media_filename: Option<String>,
    pub media_caption: Option<String>,
    pub media_caption_markdown: Option<String>,
    pub media_mimetype: Option<String>,
    pub media_size: Option<u64>,
    pub media_dims: Option<(u32, u32)>,
    /// Grouped media items for `MessageKind::MediaAlbum` / `MessageKind::FileBundle` (len >= 2).
    pub bundle_items: Vec<BundleItem>,
    pub audio_duration_ms: Option<u64>,
    pub audio_waveform: Vec<u16>,
    pub is_forwarded: bool,
    pub is_big_emoji: bool,
    pub has_spoiler: bool,
    pub is_pinned: bool,
    pub location: Option<LocationInfo>,
    pub poll: Option<PollProjection>,
    pub link_previews: Vec<LinkPreviewData>,
    pub read_by: Vec<ReadReceiptBadge>,
    /// Display names of other human participants who have read up to or past this own message
    /// (sorted deterministically; empty on non-own messages).
    pub seen_by_others: Vec<String>,
    /// True on the trailing own message of a burst (or right before delivery/read state changes)
    /// so the timeline renders a single calm `✓`/`✓✓` at the bottom-right without per-line spam.
    pub show_own_receipt: bool,
    pub unread_marker_above: bool,
    pub reply_to: Option<ReplyQuote>,
    pub thread_root: Option<String>,
    pub thread_reply_count: usize,
    pub reactions: Vec<ReactionPill>,
    pub is_pending: bool,
    pub send_error: Option<String>,
    pub decryption_error: Option<String>,
    pub decryption_session_id: Option<String>,
    pub grouped_with_prev: bool,
    pub show_date_divider: bool,
    pub revision: u64,
}

impl TimelineMessage {
    pub fn contains_event_id(&self, eid: &str) -> bool {
        self.event_id == eid || self.bundle_items.iter().any(|b| b.event_id == eid)
    }

    pub fn bundle_item_by_event_id(&self, eid: &str) -> Option<&BundleItem> {
        self.bundle_items.iter().find(|b| b.event_id == eid)
    }
}

#[derive(Debug, Clone)]
pub struct CustomFolder {
    pub tag: String,
    pub name: String,
    pub space_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FolderIcon {
    Favourites,
    Custom,
    Chats,
    LowPriority,
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum SidebarListEntry {
    FolderHeader {
        id: String,
        name: String,
        count: usize,
        unread_notifications: i64,
        unread_highlights: i64,
        collapsed: bool,
        is_custom: bool,
        icon: FolderIcon,
    },
    Room(SidebarRoomRow),
}

#[derive(Debug, Clone)]
pub struct PinnedItemView {
    pub event_id: String,
    pub sender: String,
    pub sender_name: String,
    pub sender_avatar: Option<String>,
    pub timestamp: i64,
    pub time_label: String,
    pub date_label: String,
    pub kind: MessageKind,
    pub body_excerpt: String,
    pub media_label: Option<String>,
    pub media_mxc: Option<String>,
    pub media_encrypted: bool,
    pub media_keys: Option<EncryptedFileKeys>,
    pub is_edited: bool,
    pub is_redacted: bool,
    pub in_loaded_timeline: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BridgeAccount {
    pub space_id: String,
    pub label: String,
    pub account_index: usize,
    pub account_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PreviewReaction {
    pub emoji: String,
    pub from_other: bool,
    pub target_preview: Option<String>,
    pub sender_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SidebarRoomRow {
    pub room_id: String,
    pub name: String,
    pub avatar_mxc: Option<String>,
    pub is_dm: bool,
    pub is_favourite: bool,
    pub is_low_priority: bool,
    pub custom_tags: Vec<String>,
    pub is_encrypted: bool,
    pub is_muted: bool,
    pub bridge: Option<BridgeKind>,
    pub bridge_account: Option<BridgeAccount>,
    pub preview: String,
    pub preview_reaction: Option<PreviewReaction>,
    pub time_label: String,
    pub sorting_timestamp: i64,
    pub unread_messages: i64,
    pub unread_notifications: i64,
    pub unread_highlights: i64,
    pub marked_unread: bool,
    pub typing_text: Option<String>,
    pub has_draft: bool,
    pub draft_preview: Option<String>,
}

impl SidebarRoomRow {
    /// True when this room should be treated as unread for badges, Unread-first sorting,
    /// and the Unread filter: explicit `marked_unread` ALWAYS counts (even on muted chats),
    /// while automatic unread counters count on non-muted chats.
    pub fn has_badge_unread(&self) -> bool {
        self.marked_unread
            || (!self.is_muted
                && (self.unread_highlights > 0
                    || self.unread_notifications > 0
                    || self.unread_messages > 0))
    }

    pub fn effective_badge_count(&self) -> i64 {
        let max_num = self
            .unread_highlights
            .max(self.unread_notifications)
            .max(self.unread_messages)
            .max(0);
        if self.marked_unread {
            max_num.max(1)
        } else if !self.is_muted {
            max_num
        } else {
            0
        }
    }
}

#[derive(Debug, Clone)]
pub struct SidebarSpaceRow {
    pub room_id: String,
    pub name: String,
    pub avatar_mxc: Option<String>,
    pub initials: String,
    pub unread_notifications: i64,
    pub unread_highlights: i64,
    pub bridge_account: Option<(BridgeKind, BridgeAccount)>,
}

#[derive(Debug, Clone)]
pub struct SidebarInviteRow {
    pub room_id: String,
    pub name: String,
    pub inviter: String,
    pub is_direct: bool,
}

#[derive(Debug, Clone)]
pub struct SearchHit {
    pub room_id: String,
    pub room_name: String,
    pub event_id: String,
    pub sender_name: String,
    pub body: String,
    pub time_label: String,
    pub timestamp: i64,
}

#[derive(Debug, Clone)]
pub struct StagedAttachment {
    pub id: u64,
    pub filename: String,
    pub mime: String,
    pub bytes: Vec<u8>,
    pub source_path: Option<PathBuf>,
    pub dims: Option<(u32, u32)>,
}

#[derive(Debug, Clone)]
pub struct NotificationAlert {
    pub event_id: String,
    pub room_id: String,
    pub room_name: String,
    pub sender_name: String,
    pub body: String,
    pub highlight: bool,
    pub sound: bool,
}

#[derive(Debug, Clone)]
pub struct QuickSwitchItem {
    pub room_id: String,
    pub name: String,
    pub subtitle: String,
    pub is_dm: bool,
    pub is_space: bool,
    pub bridge: Option<BridgeKind>,
    pub unread: i64,
    pub highlights: i64,
    pub score: i64,
}

pub fn format_time_hm(ts_ms: i64) -> String {
    if ts_ms <= 0 {
        return String::new();
    }
    let Some(dt) = Local.timestamp_millis_opt(ts_ms).single() else {
        return String::new();
    };
    dt.format("%H:%M").to_string()
}

pub fn format_date_divider_with_today(ts_ms: i64, today: chrono::NaiveDate) -> String {
    if ts_ms <= 0 {
        return String::new();
    }
    let Some(dt) = Local.timestamp_millis_opt(ts_ms).single() else {
        return String::new();
    };
    let date = dt.date_naive();
    if date == today {
        "Today".to_owned()
    } else if Some(date) == today.pred_opt() {
        "Yesterday".to_owned()
    } else if date.year() == today.year() {
        dt.format("%b %d").to_string()
    } else {
        dt.format("%b %d, %Y").to_string()
    }
}

pub fn format_date_divider(ts_ms: i64) -> String {
    format_date_divider_with_today(ts_ms, Local::now().date_naive())
}

pub fn format_sidebar_time_with_today(ts_ms: i64, today: chrono::NaiveDate) -> String {
    if ts_ms <= 0 {
        return String::new();
    }
    let Some(dt) = Local.timestamp_millis_opt(ts_ms).single() else {
        return String::new();
    };
    let date = dt.date_naive();
    if date == today {
        dt.format("%H:%M").to_string()
    } else if Some(date) == today.pred_opt() {
        "Yest".to_owned()
    } else if (today - date).num_days() < 7 {
        dt.format("%a").to_string()
    } else {
        dt.format("%d %b").to_string()
    }
}

pub fn format_sidebar_time(ts_ms: i64) -> String {
    format_sidebar_time_with_today(ts_ms, Local::now().date_naive())
}

pub fn format_bytes(size: u64) -> String {
    if size < 1024 {
        format!("{size} B")
    } else if size < 1024 * 1024 {
        format!("{:.1} KB", size as f64 / 1024.0)
    } else {
        format!("{:.1} MB", size as f64 / (1024.0 * 1024.0))
    }
}

pub fn format_duration_ms(ms: u64) -> String {
    let total_secs = ms / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins}:{secs:02}")
}

/// Strips redundant bridge suffixes like ` (WA)` / ` (WhatsApp)` when a bridge badge is already shown.
pub fn strip_bridge_suffix<'a>(name: &'a str, bridge: Option<&BridgeKind>) -> &'a str {
    let trimmed = name.trim();
    let Some(b) = bridge else {
        return trimmed;
    };
    let suffixes: &[&str] = match b {
        BridgeKind::WhatsApp => &[" (WA)", " (WhatsApp)", " [WA]"],
        BridgeKind::Telegram => &[" (TG)", " (Telegram)", " [TG]"],
        BridgeKind::Signal => &[" (Signal)", " [Signal]"],
        BridgeKind::Discord => &[" (Discord)", " [Discord]"],
        BridgeKind::Slack => &[" (Slack)", " [Slack]"],
        BridgeKind::Instagram => &[" (IG)", " (Instagram)"],
        BridgeKind::Messenger => &[" (FB)", " (Messenger)"],
        BridgeKind::Other(_) => &[],
    };
    for suf in suffixes {
        if let Some(base) = trimmed.strip_suffix(suf)
            && !base.trim().is_empty()
        {
            return base.trim();
        }
    }
    trimmed
}

pub fn initials_for(name: &str) -> String {
    let mut trimmed = name.trim().trim_start_matches('@');
    for suf in [
        " (WA)",
        " (WhatsApp)",
        " (TG)",
        " (Telegram)",
        " (Signal)",
        " (Discord)",
        " (Slack)",
        " (IG)",
        " (FB)",
    ] {
        if let Some(base) = trimmed.strip_suffix(suf)
            && !base.trim().is_empty()
        {
            trimmed = base.trim();
            break;
        }
    }
    let words: Vec<&str> = trimmed
        .split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .collect();
    if words.is_empty() {
        return "?".to_owned();
    }
    if words.len() == 1 {
        let chars: String = words[0]
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(2)
            .collect();
        if chars.is_empty() {
            "?".to_owned()
        } else {
            chars.to_uppercase()
        }
    } else {
        let a = words[0]
            .chars()
            .find(|c| c.is_alphanumeric())
            .unwrap_or('?');
        let b = words[1]
            .chars()
            .find(|c| c.is_alphanumeric())
            .unwrap_or('?');
        format!("{a}{b}").to_uppercase()
    }
}

use chrono::Datelike;
