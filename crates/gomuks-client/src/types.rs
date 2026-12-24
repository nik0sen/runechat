// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

fn de_null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

// ---------------------------------------------------------------------------
// Wire framing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct WsOutgoing<T: Serialize> {
    pub command: String,
    pub request_id: i64,
    pub data: T,
}

#[derive(Debug, Deserialize)]
pub struct WsIncoming {
    pub command: String,
    #[serde(default)]
    pub request_id: i64,
    #[serde(default)]
    pub data: Option<Box<serde_json::value::RawValue>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionStatus {
    Connecting,
    Connected,
    Reconnecting(String),
}

/// High-level events pushed from `GomuksClient` to `chat-state`.
#[derive(Debug, Clone)]
pub enum ServerEvent {
    Connection(ConnectionStatus),
    RunId(RunIdData),
    ClientState(ClientState),
    SyncStatus(SyncStatusData),
    ImageAuthToken(String),
    InitComplete,
    SyncComplete(Box<SyncComplete>),
    EventsDecrypted(EventsDecrypted),
    Typing(TypingData),
    SendComplete(Box<SendComplete>),
}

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
    #[serde(default, deserialize_with = "de_null_default")]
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
    #[serde(default, deserialize_with = "de_null_default")]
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
    #[serde(default)]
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
pub struct LocalContent {
    #[serde(default)]
    pub sanitized_html: Option<String>,
    #[serde(default)]
    pub preview_text: Option<String>,
    #[serde(default)]
    pub html_version: i32,
    #[serde(default)]
    pub was_plaintext: bool,
    #[serde(default)]
    pub big_emoji: bool,
    #[serde(default)]
    pub has_math: bool,
    #[serde(default)]
    pub edit_source: Option<String>,
    #[serde(default)]
    pub push_rule_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MatrixEvent {
    #[serde(default)]
    pub rowid: i64,
    #[serde(default = "default_neg_one")]
    pub timeline_rowid: i64,
    #[serde(default)]
    pub room_id: String,
    #[serde(default)]
    pub event_id: String,
    #[serde(default)]
    pub sender: String,
    #[serde(rename = "type", default)]
    pub event_type: String,
    #[serde(default)]
    pub state_key: Option<String>,
    #[serde(default)]
    pub timestamp: i64,
    #[serde(default)]
    pub content: Value,
    #[serde(default)]
    pub decrypted: Option<Value>,
    #[serde(default)]
    pub decrypted_type: Option<String>,
    #[serde(default)]
    pub unsigned: Option<Value>,
    #[serde(default)]
    pub local_content: Option<LocalContent>,
    #[serde(default)]
    pub transaction_id: Option<String>,
    #[serde(default)]
    pub redacted_by: Option<String>,
    #[serde(default)]
    pub relates_to: Option<String>,
    #[serde(default)]
    pub relation_type: Option<String>,
    #[serde(default)]
    pub decryption_error: Option<String>,
    #[serde(default)]
    pub send_error: Option<String>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub reactions: HashMap<String, i64>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub own_reactions: HashMap<String, Vec<String>>,
    #[serde(default)]
    pub last_edit_rowid: Option<i64>,
    #[serde(default)]
    pub unread_type: i32,
}

fn default_neg_one() -> i64 {
    -1
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptedFileKeys {
    pub key: String,
    pub iv: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollAnswerDef {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollStartInfo {
    pub question: String,
    pub kind: String,
    pub max_selections: usize,
    pub answers: Vec<PollAnswerDef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocationInfo {
    pub geo_uri: String,
    pub lat: String,
    pub lon: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkPreviewData {
    pub url: String,
    pub title: String,
    pub description: String,
    pub site_name: String,
    pub image_mxc: Option<String>,
    pub image_encrypted: bool,
}

fn extract_encrypted_keys(file_obj: &Value) -> Option<EncryptedFileKeys> {
    let v = file_obj.get("v").and_then(Value::as_str)?;
    if v != "v2" {
        return None;
    }
    let key = file_obj
        .get("key")
        .and_then(|k| k.get("k"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?
        .to_owned();
    let iv = file_obj
        .get("iv")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?
        .to_owned();
    let sha256 = file_obj
        .get("hashes")
        .and_then(|h| h.get("sha256"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?
        .to_owned();
    Some(EncryptedFileKeys { key, iv, sha256 })
}

#[derive(Debug, Clone)]
pub struct BeeperProfile {
    pub displayname: Option<String>,
    pub avatar_url: Option<String>,
}

impl MatrixEvent {
    pub fn is_encrypted_envelope(&self) -> bool {
        self.event_type == "m.room.encrypted"
    }

    pub fn effective_type(&self) -> &str {
        if self.is_encrypted_envelope()
            && let Some(dt) = self.decrypted_type.as_deref()
            && !dt.is_empty()
        {
            return dt;
        }
        &self.event_type
    }

    pub fn effective_content(&self) -> &Value {
        if self.is_encrypted_envelope()
            && let Some(dec) = self.decrypted.as_ref()
            && !dec.is_null()
        {
            return dec;
        }
        &self.content
    }

    pub fn is_redacted(&self) -> bool {
        self.redacted_by.as_deref().is_some_and(|s| !s.is_empty())
    }

    pub fn is_pending_send(&self) -> bool {
        self.send_error.as_deref() == Some("not sent")
    }

    pub fn real_send_error(&self) -> Option<&str> {
        self.send_error
            .as_deref()
            .filter(|s| !s.is_empty() && *s != "not sent")
    }

    pub fn decryption_err(&self) -> Option<&str> {
        self.decryption_error.as_deref().filter(|s| !s.is_empty())
    }

    /// Returns the content object to display (unwrapping `m.new_content` if this is an edit event).
    pub fn display_content(&self) -> &Value {
        let c = self.effective_content();
        if let Some(new_c) = c.get("m.new_content")
            && new_c.is_object()
        {
            return new_c;
        }
        c
    }

    pub fn msgtype(&self) -> Option<&str> {
        self.display_content().get("msgtype").and_then(Value::as_str)
    }

    pub fn body(&self) -> &str {
        self.display_content()
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or("")
    }

    pub fn formatted_body(&self) -> Option<&str> {
        self.display_content()
            .get("formatted_body")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    }

    pub fn edit_source(&self) -> String {
        self.local_content
            .as_ref()
            .and_then(|l| l.edit_source.as_deref())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| self.body().to_owned())
    }

    pub fn thread_root(&self) -> Option<&str> {
        if self.relation_type.as_deref() == Some("m.thread") {
            return self.relates_to.as_deref().filter(|s| !s.is_empty());
        }
        let rel = self.effective_content().get("m.relates_to")?;
        if rel.get("rel_type").and_then(Value::as_str) == Some("m.thread") {
            return rel.get("event_id").and_then(Value::as_str).filter(|s| !s.is_empty());
        }
        None
    }

    pub fn reply_to_event_id(&self) -> Option<&str> {
        let rel = self.effective_content().get("m.relates_to")?;
        // For thread fallback replies, don't show a redundant reply quote to the thread root
        if rel.get("rel_type").and_then(Value::as_str) == Some("m.thread")
            && rel.get("is_falling_back").and_then(Value::as_bool) == Some(true)
        {
            return None;
        }
        rel.get("m.in_reply_to")
            .and_then(|r| r.get("event_id"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    }

    /// Returns `(mxc_uri, is_encrypted)` for image/video/audio/file/sticker messages.
    pub fn media_mxc(&self) -> Option<(&str, bool)> {
        let c = self.display_content();
        if let Some(url) = c
            .get("file")
            .and_then(|f| f.get("url"))
            .and_then(Value::as_str)
            .filter(|s| s.starts_with("mxc://"))
        {
            return Some((url, true));
        }
        if let Some(url) = c
            .get("url")
            .and_then(Value::as_str)
            .filter(|s| s.starts_with("mxc://"))
        {
            return Some((url, false));
        }
        None
    }

    pub fn media_file_keys(&self) -> Option<EncryptedFileKeys> {
        let file_obj = self.display_content().get("file")?;
        extract_encrypted_keys(file_obj)
    }

    /// Returns `(mxc_uri, is_encrypted, optional_keys)` for `info.thumbnail_file` or `info.thumbnail_url`.
    pub fn media_thumbnail(&self) -> Option<(&str, bool, Option<EncryptedFileKeys>)> {
        let info = self.display_content().get("info")?;
        if let Some(tf) = info.get("thumbnail_file")
            && let Some(url) = tf
                .get("url")
                .and_then(Value::as_str)
                .filter(|s| s.starts_with("mxc://"))
        {
            return Some((url, true, extract_encrypted_keys(tf)));
        }
        if let Some(url) = info
            .get("thumbnail_url")
            .and_then(Value::as_str)
            .filter(|s| s.starts_with("mxc://"))
        {
            return Some((url, false, None));
        }
        None
    }

    /// Returns explicit `filename` field if present on media events (distinct from `body` caption).
    pub fn explicit_filename(&self) -> Option<&str> {
        self.display_content()
            .get("filename")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    }

    /// Returns the human-written caption for a media event (Element MSC2530 + mautrix-whatsapp).
    /// When `filename` is present and differs from `body`, `body` is the caption!
    pub fn media_caption(&self) -> Option<&str> {
        let body = self.body().trim();
        if body.is_empty() {
            return None;
        }
        if let Some(fname) = self.explicit_filename() {
            if body != fname.trim() {
                return Some(body);
            }
            return None;
        }
        // Heuristic: if no explicit `filename`, treat `body` as a caption only if it doesn't look
        // like a bare auto-generated filename (e.g. "image.png", "photo_123.jpg", "voice.ogg").
        let looks_like_bare_filename = !body.contains(' ')
            && body.len() <= 80
            && body.rsplit_once('.').is_some_and(|(_, ext)| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "bmp" | "svg"
                        | "mp4" | "mov" | "webm" | "mkv" | "ogg" | "opus" | "mp3" | "m4a" | "wav"
                        | "pdf" | "zip" | "tar" | "gz" | "txt" | "docx" | "xlsx"
                )
            });
        if looks_like_bare_filename {
            None
        } else {
            Some(body)
        }
    }

    pub fn media_filename(&self) -> Option<&str> {
        let c = self.display_content();
        c.get("filename")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| c.get("body").and_then(Value::as_str).filter(|s| !s.is_empty()))
    }

    pub fn location_info(&self) -> Option<LocationInfo> {
        let c = self.display_content();
        let geo = c
            .get("geo_uri")
            .and_then(Value::as_str)
            .or_else(|| {
                c.get("org.matrix.msc3488.location")
                    .and_then(|l| l.get("uri"))
                    .and_then(Value::as_str)
            })?;
        let coords = geo
            .strip_prefix("geo:")
            .unwrap_or(geo)
            .split(';')
            .next()
            .unwrap_or("");
        let (lat, lon) = coords.split_once(',').unwrap_or(("", ""));
        let desc = c
            .get("org.matrix.msc3488.location")
            .and_then(|l| l.get("description"))
            .and_then(Value::as_str)
            .or_else(|| c.get("body").and_then(Value::as_str))
            .unwrap_or("Shared location")
            .to_owned();
        Some(LocationInfo {
            geo_uri: geo.to_owned(),
            lat: lat.trim().to_owned(),
            lon: lon.trim().to_owned(),
            description: desc,
        })
    }

    pub fn poll_start_info(&self) -> Option<PollStartInfo> {
        let c = self.display_content();
        let poll = c
            .get("org.matrix.msc3381.poll.start")
            .or_else(|| c.get("m.poll.start"))?;
        let question = poll
            .get("question")
            .and_then(|q| {
                q.get("org.matrix.msc1767.text")
                    .or_else(|| q.get("m.text"))
                    .or_else(|| q.get("body"))
                    .and_then(Value::as_str)
            })
            .unwrap_or_else(|| self.body())
            .to_owned();
        let kind = poll
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("org.matrix.msc3381.poll.disclosed")
            .to_owned();
        let max_selections = poll
            .get("max_selections")
            .and_then(Value::as_u64)
            .unwrap_or(1) as usize;
        let answers = poll
            .get("answers")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| {
                        let id = a.get("id").and_then(Value::as_str)?.to_owned();
                        let text = a
                            .get("org.matrix.msc1767.text")
                            .or_else(|| a.get("m.text"))
                            .or_else(|| a.get("body"))
                            .and_then(Value::as_str)
                            .unwrap_or(&id)
                            .to_owned();
                        Some(PollAnswerDef { id, text })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(PollStartInfo {
            question,
            kind,
            max_selections: max_selections.max(1),
            answers,
        })
    }

    /// Returns `(poll_start_event_id, selected_answer_ids)` for `poll.response` events.
    pub fn poll_response_info(&self) -> Option<(&str, Vec<String>)> {
        let c = self.effective_content();
        let rel_ev = c
            .get("m.relates_to")
            .and_then(|r| r.get("event_id"))
            .and_then(Value::as_str)
            .or(self.relates_to.as_deref())?;
        let resp = c
            .get("org.matrix.msc3381.poll.response")
            .or_else(|| c.get("m.poll.response"))?;
        let answers = resp
            .get("answers")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        Some((rel_ev, answers))
    }

    pub fn is_forwarded(&self) -> bool {
        for content in [self.display_content(), self.effective_content()] {
            for key in [
                "m.forwarded",
                "org.matrix.msc4553.forwarded",
                "fi.mau.whatsapp.forwarded",
                "com.beeper.forwarded",
            ] {
                if let Some(v) = content.get(key)
                    && (v.as_bool() == Some(true) || v.is_object())
                {
                    return true;
                }
            }
        }
        if let Some(fb) = self.formatted_body()
            && fb.contains("data-mx-forwarded-notice")
        {
            return true;
        }
        self.body().trim_start().starts_with("↷ Forwarded")
    }

    pub fn link_previews(&self) -> Vec<LinkPreviewData> {
        let Some(arr) = self
            .display_content()
            .get("com.beeper.linkpreviews")
            .and_then(Value::as_array)
        else {
            return Vec::new();
        };
        arr.iter()
            .filter_map(|v| {
                let url = v
                    .get("matched_url")
                    .or_else(|| v.get("og:url"))
                    .and_then(Value::as_str)?
                    .to_owned();
                let title = v
                    .get("og:title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let description = v
                    .get("og:description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let site_name = v
                    .get("og:site_name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let (image_mxc, image_encrypted) = if let Some(u) = v
                    .get("matrix:image:file")
                    .and_then(|f| f.get("url"))
                    .and_then(Value::as_str)
                    .filter(|s| s.starts_with("mxc://"))
                {
                    (Some(u.to_owned()), true)
                } else if let Some(u) = v
                    .get("og:image")
                    .and_then(Value::as_str)
                    .filter(|s| s.starts_with("mxc://"))
                {
                    (Some(u.to_owned()), false)
                } else {
                    (None, false)
                };
                if title.is_empty() && description.is_empty() {
                    return None;
                }
                Some(LinkPreviewData {
                    url,
                    title,
                    description,
                    site_name,
                    image_mxc,
                    image_encrypted,
                })
            })
            .collect()
    }

    pub fn media_mimetype(&self) -> Option<&str> {
        self.display_content()
            .get("info")
            .and_then(|i| i.get("mimetype"))
            .and_then(Value::as_str)
    }

    pub fn media_size(&self) -> Option<u64> {
        self.display_content()
            .get("info")
            .and_then(|i| i.get("size"))
            .and_then(Value::as_u64)
    }

    pub fn media_dimensions(&self) -> Option<(u32, u32)> {
        let info = self.display_content().get("info")?;
        let w = info.get("w").and_then(Value::as_u64)? as u32;
        let h = info.get("h").and_then(Value::as_u64)? as u32;
        (w > 0 && h > 0).then_some((w, h))
    }

    pub fn audio_duration_ms(&self) -> Option<u64> {
        let c = self.display_content();
        c.get("org.matrix.msc1767.audio")
            .and_then(|a| a.get("duration"))
            .and_then(Value::as_u64)
            .or_else(|| {
                c.get("info")
                    .and_then(|i| i.get("duration"))
                    .and_then(Value::as_u64)
            })
    }

    pub fn audio_waveform(&self) -> Vec<u16> {
        self.display_content()
            .get("org.matrix.msc1767.audio")
            .and_then(|a| a.get("waveform"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_u64().map(|n| n.min(1024) as u16))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn is_voice_message(&self) -> bool {
        let c = self.display_content();
        c.get("org.matrix.msc3245.voice").is_some()
            || self.msgtype() == Some("m.audio")
    }

    pub fn beeper_profile(&self) -> Option<BeeperProfile> {
        let p = self.effective_content().get("com.beeper.per_message_profile")?;
        if !p.is_object() {
            return None;
        }
        Some(BeeperProfile {
            displayname: p
                .get("displayname")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            avatar_url: p
                .get("avatar_url")
                .and_then(Value::as_str)
                .filter(|s| s.starts_with("mxc://"))
                .map(str::to_owned),
        })
    }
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
