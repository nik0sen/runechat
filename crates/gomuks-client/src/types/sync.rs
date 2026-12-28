// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{MatrixEvent, de_null_default, de_null_map_values};

// ---------------------------------------------------------------------------
// Push event payloads (verified against gomuks pkg/hicli/jsoncmd/events.go)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RunIdData {
    #[serde(default)]
    pub run_id: String,
    #[serde(default)]
    pub etag: String,
    #[serde(default)]
    pub vapid_key: String,
    #[serde(default)]
    pub listener_id: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VerificationState {
    #[serde(default)]
    pub is_verified: bool,
    #[serde(default)]
    pub state_checked: bool,
    #[serde(default)]
    pub has_cross_signing: bool,
    #[serde(default)]
    pub has_ssss: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClientState {
    #[serde(default)]
    pub is_initialized: bool,
    #[serde(default)]
    pub is_logged_in: bool,
    #[serde(default)]
    pub is_verified: bool,
    #[serde(default)]
    pub verification_state: VerificationState,
    #[serde(default)]
    pub user_id: String,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub homeserver_url: String,
    #[serde(default)]
    pub displayname: String,
    #[serde(default)]
    pub avatar_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncStatusData {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub error_count: i64,
    #[serde(default)]
    pub last_sync: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncComplete {
    #[serde(default)]
    pub since: Option<String>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub server_timestamp: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub catchup: bool,
    #[serde(default, deserialize_with = "de_null_default")]
    pub clear_state: bool,
    #[serde(default, deserialize_with = "de_null_default")]
    pub account_data: HashMap<String, AccountDataEvent>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub rooms: HashMap<String, SyncRoom>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub left_rooms: Vec<String>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub invited_rooms: Vec<InvitedRoom>,
    #[serde(default, deserialize_with = "de_null_map_values")]
    pub space_edges: HashMap<String, Vec<SpaceEdge>>,
    #[serde(default)]
    pub top_level_spaces: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncRoom {
    #[serde(default)]
    pub meta: Option<RoomMeta>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub timeline: Vec<TimelineTuple>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub reset: bool,
    #[serde(default, deserialize_with = "de_null_default")]
    pub state: HashMap<String, HashMap<String, i64>>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub account_data: HashMap<String, AccountDataEvent>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub events: Vec<MatrixEvent>,
    #[serde(default, deserialize_with = "de_null_map_values")]
    pub receipts: HashMap<String, Vec<Receipt>>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub sticky: Vec<i64>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub dismiss_notifications: bool,
    #[serde(default, deserialize_with = "de_null_default")]
    pub notifications: Vec<SyncNotification>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TimelineTuple {
    pub timeline_rowid: i64,
    pub event_rowid: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RoomMeta {
    pub room_id: String,
    #[serde(default)]
    pub creation_content: Option<CreationContent>,
    #[serde(default)]
    pub tombstone: Option<TombstoneContent>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub name_quality: i32,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub explicit_avatar: bool,
    #[serde(default)]
    pub dm_user_id: Option<String>,
    #[serde(default)]
    pub topic: Option<String>,
    #[serde(default)]
    pub canonical_alias: Option<String>,
    #[serde(default)]
    pub lazy_load_summary: Option<LazyLoadSummary>,
    #[serde(default)]
    pub encryption_event: Option<Value>,
    #[serde(default)]
    pub has_member_list: bool,
    #[serde(default)]
    pub preview_event_rowid: i64,
    #[serde(default)]
    pub sorting_timestamp: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub unread_highlights: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub unread_notifications: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub unread_messages: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub marked_unread: bool,
}

impl RoomMeta {
    pub fn is_space(&self) -> bool {
        self.creation_content
            .as_ref()
            .and_then(|c| c.room_type.as_deref())
            == Some("m.space")
    }

    pub fn is_encrypted(&self) -> bool {
        self.encryption_event.is_some()
    }

    pub fn dm_partner(&self) -> Option<&str> {
        self.dm_user_id
            .as_deref()
            .filter(|s| !s.is_empty())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreationContent {
    #[serde(rename = "type", default)]
    pub room_type: Option<String>,
    #[serde(default)]
    pub room_version: Option<String>,
    #[serde(default)]
    pub predecessor: Option<Predecessor>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Predecessor {
    #[serde(default)]
    pub room_id: String,
    #[serde(default)]
    pub event_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TombstoneContent {
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub replacement_room: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LazyLoadSummary {
    #[serde(rename = "m.heroes", default, deserialize_with = "de_null_default")]
    pub heroes: Vec<String>,
    #[serde(rename = "m.joined_member_count", default)]
    pub joined_member_count: Option<i64>,
    #[serde(rename = "m.invited_member_count", default)]
    pub invited_member_count: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AccountDataEvent {
    #[serde(default)]
    pub user_id: String,
    #[serde(default)]
    pub room_id: Option<String>,
    #[serde(rename = "type", default)]
    pub event_type: String,
    #[serde(default)]
    pub content: Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InvitedRoom {
    pub room_id: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub invite_state: Vec<InviteStateEvent>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InviteStateEvent {
    #[serde(rename = "type", default)]
    pub event_type: String,
    #[serde(default)]
    pub sender: String,
    #[serde(default)]
    pub state_key: Option<String>,
    #[serde(default)]
    pub content: Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SpaceEdge {
    pub child_id: String,
    #[serde(default)]
    pub child_event_rowid: i64,
    #[serde(default)]
    pub order: String,
    #[serde(default)]
    pub suggested: bool,
    #[serde(default)]
    pub parent_event_rowid: i64,
    #[serde(default)]
    pub canonical: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Receipt {
    pub user_id: String,
    #[serde(default)]
    pub receipt_type: String,
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub event_id: String,
    #[serde(default)]
    pub timestamp: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncNotification {
    pub event_rowid: i64,
    #[serde(default)]
    pub sound: bool,
    #[serde(default)]
    pub highlight: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EventsDecrypted {
    pub room_id: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub preview_event_rowid: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub sorting_timestamp: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub events: Vec<MatrixEvent>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TypingData {
    pub room_id: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub user_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SendComplete {
    pub event: MatrixEvent,
    /// In gomuks Go backend, `error` may serialize as `{}` when non-nil; always read `event.send_error`.
    #[serde(default)]
    pub error: Option<Value>,
}
