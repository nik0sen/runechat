// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{de_null_default, de_null_map_values};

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
    #[serde(default, deserialize_with = "de_null_map_values")]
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
                        | "vcf" | "csv" | "doc" | "xls" | "ppt" | "pptx"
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
