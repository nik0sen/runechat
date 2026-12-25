// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{MatrixEvent, Receipt, de_null_default};

// ---------------------------------------------------------------------------
// RPC Request / Response types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct PingParams {
    pub last_received_id: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoginParams {
    pub homeserver_url: String,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct VerifyParams {
    pub recovery_key: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GetRoomStateParams {
    pub room_id: String,
    pub refetch: bool,
    pub fetch_members: bool,
    pub include_members: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RoomStateKey {
    pub room_id: String,
    #[serde(rename = "type")]
    pub event_type: String,
    pub state_key: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GetSpecificRoomStateParams {
    pub keys: Vec<RoomStateKey>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PaginateParams {
    pub room_id: String,
    pub max_timeline_id: i64,
    pub limit: i32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reset: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PaginateResponse {
    #[serde(default, deserialize_with = "de_null_default")]
    pub events: Vec<MatrixEvent>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub receipts: HashMap<String, Vec<Receipt>>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub related_events: Vec<MatrixEvent>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub has_more: bool,
    #[serde(default, deserialize_with = "de_null_default")]
    pub from_server: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PaginateManualParams {
    pub room_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_root: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub since: String,
    pub direction: String,
    pub limit: i32,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ManualPaginationResponse {
    #[serde(default, deserialize_with = "de_null_default")]
    pub events: Vec<MatrixEvent>,
    #[serde(default)]
    pub next_batch: Option<String>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub related_events: Vec<MatrixEvent>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SendMessageParams {
    pub room_id: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_content: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relates_to: Option<RelatesTo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentions: Option<Mentions>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub url_previews: Vec<Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RelatesTo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rel_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_falling_back: Option<bool>,
    #[serde(rename = "m.in_reply_to", skip_serializing_if = "Option::is_none")]
    pub in_reply_to: Option<InReplyTo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InReplyTo {
    pub event_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Mentions {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub room: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SendEventParams {
    pub room_id: String,
    #[serde(rename = "type")]
    pub event_type: String,
    pub content: Value,
    #[serde(default)]
    pub disable_encryption: bool,
    #[serde(default)]
    pub synchronous: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RedactEventParams {
    pub room_id: String,
    pub event_id: String,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RedactEventResponse {
    #[serde(default)]
    pub event_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MarkReadParams {
    pub room_id: String,
    pub event_id: String,
    pub receipt_type: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub thread_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SetTypingParams {
    pub room_id: String,
    pub timeout: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct EnsureGroupSessionParams {
    pub room_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchLocalParams {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub search_term: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub raw_like: String,
    pub limit: i32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub room_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub senders: Vec<String>,
    pub sort_by_time: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub next_batch: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GetRelatedEventsParams {
    pub room_id: String,
    pub event_id: String,
    pub relation_type: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub event_type: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GetEventParams {
    pub room_id: String,
    pub event_id: String,
    pub unredact: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct JoinRoomParams {
    pub room_id_or_alias: String,
    #[serde(default)]
    pub via: Vec<String>,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub from_invite: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct JoinRoomResponse {
    #[serde(default)]
    pub room_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LeaveRoomParams {
    pub room_id: String,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MuteRoomParams {
    pub room_id: String,
    pub muted: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResendEventParams {
    pub transaction_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RerequestSessionParams {
    pub room_id: String,
    pub session_id: String,
    pub sender: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogoutParams {}

#[derive(Debug, Clone, Serialize)]
pub struct SendStateEventParams {
    pub room_id: String,
    #[serde(rename = "type")]
    pub event_type: String,
    pub state_key: String,
    pub content: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct SetMembershipParams {
    pub action: String,
    pub room_id: String,
    pub user_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SetAccountDataParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room_id: Option<String>,
    #[serde(rename = "type")]
    pub event_type: String,
    pub content: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct CreateRoomParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub invite: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub is_direct: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creation_content: Option<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub initial_state: Vec<Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CreateRoomResponse {
    #[serde(default)]
    pub room_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GetRoomSummaryParams {
    pub room_id_or_alias: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub via: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RoomSummaryResponse {
    #[serde(default)]
    pub room_id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub topic: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub canonical_alias: Option<String>,
    #[serde(default)]
    pub num_joined_members: i64,
    #[serde(default)]
    pub join_rule: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GetProfileParams {
    pub user_id: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct UserProfileFields {
    #[serde(default)]
    pub displayname: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct GetProfileResponse {
    #[serde(default)]
    pub profile: Option<UserProfileFields>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SetProfileFieldParams {
    pub field: String,
    pub value: Value,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProfileDevice {
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub identity_key: String,
    #[serde(default)]
    pub signing_key: String,
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default)]
    pub trust_state: Value,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProfileEncryptionInfo {
    #[serde(default)]
    pub devices_tracked: bool,
    #[serde(default, deserialize_with = "de_null_default")]
    pub devices: Vec<ProfileDevice>,
    #[serde(default)]
    pub master_key: String,
    #[serde(default)]
    pub user_trusted: bool,
    #[serde(default, deserialize_with = "de_null_default")]
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OwnDeviceInfo {
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub last_seen_ip: Option<String>,
    #[serde(default)]
    pub last_seen_ts: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct GetOwnDevicesResponse {
    #[serde(default)]
    pub encryption: Option<ProfileEncryptionInfo>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub devices: Vec<OwnDeviceInfo>,
    #[serde(default)]
    pub current_device: Option<ProfileDevice>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GetMentionsParams {
    pub max_timestamp: i64,
    #[serde(rename = "type")]
    pub unread_type: i32,
    pub limit: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room_id: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct GetMentionsResponse {
    #[serde(default, deserialize_with = "de_null_default")]
    pub events: Vec<MatrixEvent>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub related_events: Vec<MatrixEvent>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchServerParams {
    pub search_term: String,
    pub limit: i32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub room_ids: Vec<String>,
    pub sort_by_time: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub next_batch: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GetEventContextParams {
    pub room_id: String,
    pub event_id: String,
    pub limit: i32,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct EventContextResponse {
    #[serde(default)]
    pub start: String,
    #[serde(default)]
    pub end: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub before: Vec<MatrixEvent>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub after: Vec<MatrixEvent>,
    #[serde(default)]
    pub event: Option<MatrixEvent>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub related_events: Vec<MatrixEvent>,
}
