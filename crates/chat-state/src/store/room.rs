// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::{HashMap, HashSet};

use gomuks_client::{AccountDataEvent, MatrixEvent, Receipt, RoomMeta};
use serde_json::Value;

use super::truncate_preview;
use crate::bridge::BridgeKind;
use crate::html::{parse_bridge_call_notice, strip_forwarded_prefix, strip_plain_reply_fallback};
use crate::model::*;

#[derive(Debug, Clone, Default)]
pub struct RoomState {
    pub meta: RoomMeta,
    pub bridge: Option<BridgeKind>,
    pub bridge_bot_user_id: Option<String>,
    pub is_favourite: bool,
    pub is_low_priority: bool,
    pub custom_tags: HashSet<String>,
    pub is_muted: bool,
    pub pinned_event_ids: Vec<String>,
    pub member_power_levels: HashMap<String, i64>,
    pub default_power_level: i64,
    pub disappearing_timer_ms: Option<i64>,
    pub fully_read_event_id: Option<String>,
    /// Snapshot of `fully_read_event_id` taken when entering the room so the
    /// "NEW MESSAGES" divider remains visible for the duration of the visit.
    pub unread_divider_event_id: Option<String>,
    /// Event ID most recently marked read locally so an in-flight stale `SyncComplete`
    /// cannot resurrect an old unread count for the same event.
    pub last_marked_read_event_id: Option<String>,
    /// Pending local override for `m.marked_unread` until echoed back by sync.
    pub pending_marked_unread: Option<bool>,
    pub members: HashMap<String, MemberProfile>,
    pub state_index: HashMap<String, HashMap<String, i64>>,
    pub account_data: HashMap<String, AccountDataEvent>,
    pub events_by_rowid: HashMap<i64, MatrixEvent>,
    pub events_by_id: HashMap<String, i64>,
    pub txn_to_rowid: HashMap<String, i64>,
    /// Stable UI row keys per `event_rowid`, preserved across local-echo -> confirmed transitions.
    pub(crate) stable_row_keys: HashMap<i64, String>,
    /// Monotonic sequence for pending local echoes so they sort strictly after server timeline_rowids.
    pub(crate) next_local_echo_seq: i64,
    /// Chronologically sorted `(timeline_rowid, event_rowid)`.
    pub timeline_order: Vec<(i64, i64)>,
    /// O(1) membership index for `timeline_order` event_rowids.
    pub timeline_rowids: HashSet<i64>,
    pub projected: Vec<TimelineMessage>,
    /// Precomputed indices into `projected` excluding `MessageKind::StateSummary`.
    pub non_state_indices: Vec<usize>,
    /// True when room events/timeline/receipts/pins/divider mutated since last `rebuild_projection`.
    pub projection_dirty: bool,
    pub timeline_revision: u64,
    /// Bumped whenever existing timeline prefix keys shrink, reorder, reset, or swap IDs
    /// (so append-only virtual row lists know to rebuild prefix keys & heights).
    pub prefix_revision: u64,
    pub typing_users: Vec<String>,
    pub receipts: HashMap<String, Vec<Receipt>>,
    /// O(1) index mapping `(user_id, receipt_type, thread_id)` -> `event_id` currently holding it.
    pub(crate) receipt_slot_index: HashMap<(String, String, String), String>,
    /// Cached sidebar reaction preview (invalidated on event/preview mutations).
    pub(crate) cached_preview_reaction: Option<Option<PreviewReaction>>,
    pub(crate) cached_preview_own_uid: String,
    pub has_more_history: bool,
    pub loading_history: bool,
    pub state_loaded: bool,
    pub initial_paginated: bool,
}

impl RoomState {
    pub fn new(meta: RoomMeta) -> Self {
        let bridge = meta.dm_partner().and_then(BridgeKind::from_mxid_heuristic);
        Self {
            meta,
            bridge,
            has_more_history: true,
            ..Default::default()
        }
    }

    pub fn display_name(&self) -> String {
        if let Some(name) = self.meta.name.as_deref().filter(|s| !s.is_empty()) {
            return name.to_owned();
        }
        if let Some(alias) = self.meta.canonical_alias.as_deref().filter(|s| !s.is_empty()) {
            return alias.to_owned();
        }
        if let Some(dm) = self.meta.dm_partner() {
            return self.resolve_member_name(dm);
        }
        self.meta.room_id.clone()
    }

    pub fn resolve_member_name(&self, mxid: &str) -> String {
        if let Some(m) = self.members.get(mxid)
            && let Some(dn) = m.displayname.as_deref().filter(|s| !s.is_empty())
        {
            return dn.to_owned();
        }
        mxid.strip_prefix('@')
            .and_then(|s| s.split(':').next())
            .filter(|s| !s.is_empty())
            .unwrap_or(mxid)
            .to_owned()
    }

    pub fn resolve_member_avatar(&self, mxid: &str) -> Option<String> {
        self.members
            .get(mxid)
            .and_then(|m| m.avatar_url.clone())
            .filter(|s| s.starts_with("mxc://"))
    }

    /// Synthetic `timeline_rowid` namespace for pending local echoes. Server-assigned
    /// `timeline_rowid`s come from gomuks's global SQLite autoincrement across all rooms,
    /// so placing local echoes strictly above this threshold guarantees they never
    /// leapfrog or reorganize when earlier items in a batch confirm with higher global IDs.
    pub const LOCAL_ECHO_TID_BASE: i64 = 1_i64 << 60;

    pub fn next_local_echo_tid(&mut self) -> i64 {
        self.next_local_echo_seq = self.next_local_echo_seq.saturating_add(1);
        Self::LOCAL_ECHO_TID_BASE.saturating_add(self.next_local_echo_seq)
    }

    pub fn stable_row_key_for(&self, ev: &MatrixEvent) -> String {
        if let Some(k) = self.stable_row_keys.get(&ev.rowid) {
            return k.clone();
        }
        if let Some(txn) = ev.transaction_id.as_deref().filter(|s| !s.is_empty()) {
            format!("txn:{txn}")
        } else if !ev.event_id.is_empty() {
            ev.event_id.clone()
        } else {
            format!("r:{}", ev.rowid)
        }
    }

    pub fn oldest_timeline_rowid(&self) -> i64 {
        self.timeline_order
            .iter()
            .find(|&&(tid, _)| tid > 0 && tid < Self::LOCAL_ECHO_TID_BASE)
            .map(|&(tid, _)| tid)
            .unwrap_or(0)
    }

    pub fn has_numeric_unread(&self) -> bool {
        self.meta.unread_messages > 0
            || self.meta.unread_notifications > 0
            || self.meta.unread_highlights > 0
    }

    pub fn has_any_unread(&self) -> bool {
        self.has_numeric_unread() || self.meta.marked_unread
    }

    /// True when this room should be highlighted as unread in badges, Unread-first sorting,
    /// and the Unread filter. Explicit `marked_unread` ALWAYS counts (even when muted).
    pub fn has_badge_unread(&self) -> bool {
        self.meta.marked_unread || (!self.is_muted && self.has_numeric_unread())
    }

    pub fn effective_badge_count(&self) -> i64 {
        let max_num = self
            .meta
            .unread_highlights
            .max(self.meta.unread_notifications)
            .max(self.meta.unread_messages)
            .max(0);
        if self.meta.marked_unread {
            max_num.max(1)
        } else if !self.is_muted {
            max_num
        } else {
            0
        }
    }

    /// Returns the newest real (non-local-echo) event ID known for this room.
    /// Compares the tail of `timeline_order` against `preview_event_rowid` and picks
    /// whichever has the higher rowid so both non-projected timeline events (like
    /// `m.room.member`) and newer preview-only deltas are always covered.
    pub fn latest_event_id(&self) -> Option<&str> {
        let mut best: Option<(i64, &str)> = None;
        for &(_, event_rowid) in self.timeline_order.iter().rev() {
            if let Some(ev) = self.events_by_rowid.get(&event_rowid)
                && !ev.event_id.is_empty()
                && !ev.event_id.starts_with('~')
            {
                best = Some((ev.rowid, ev.event_id.as_str()));
                break;
            }
        }
        if self.meta.preview_event_rowid > 0
            && let Some(ev) = self.events_by_rowid.get(&self.meta.preview_event_rowid)
            && !ev.event_id.is_empty()
            && !ev.event_id.starts_with('~')
            && best.is_none_or(|(b_rowid, _)| ev.rowid >= b_rowid)
        {
            best = Some((ev.rowid, ev.event_id.as_str()));
        }
        if let Some((_, id)) = best {
            return Some(id);
        }
        if let Some(id) = self
            .projected
            .iter()
            .rev()
            .find(|m| !m.event_id.is_empty() && !m.event_id.starts_with('~'))
            .map(|m| m.event_id.as_str())
        {
            return Some(id);
        }
        self.events_by_rowid
            .values()
            .filter(|ev| !ev.event_id.is_empty() && !ev.event_id.starts_with('~'))
            .max_by_key(|ev| ev.rowid)
            .map(|ev| ev.event_id.as_str())
    }

    pub fn is_whatsapp_bot_room(&self) -> bool {
        // Bridged WhatsApp portal rooms include @whatsappbot: as a member,
        // so they must NEVER be treated as the management bot DM room.
        if self.bridge.is_some() {
            return false;
        }
        if let Some(dm) = self.meta.dm_partner() {
            let low = dm.to_ascii_lowercase();
            if low.starts_with("@whatsappbot:") || low.contains("whatsappbot") {
                return true;
            }
        }
        let name_low = self.display_name().to_ascii_lowercase();
        if name_low.contains("whatsapp bridge bot") {
            return true;
        }
        self.members.len() <= 2
            && self
                .members
                .keys()
                .any(|u| u.to_ascii_lowercase().starts_with("@whatsappbot:"))
    }

    pub fn resolve_pinned_item(&self, event_id: &str) -> Option<PinnedItemView> {
        let &rowid = self.events_by_id.get(event_id)?;
        let ev = self.events_by_rowid.get(&rowid)?;
        let edit_ev = ev
            .last_edit_rowid
            .and_then(|r| self.events_by_rowid.get(&r));
        let disp = edit_ev.unwrap_or(ev);
        let beeper = ev.beeper_profile();
        let sender_name = beeper
            .as_ref()
            .and_then(|b| b.displayname.clone())
            .unwrap_or_else(|| self.resolve_member_name(&ev.sender));
        let sender_avatar = beeper
            .and_then(|b| b.avatar_url)
            .or_else(|| self.resolve_member_avatar(&ev.sender));
        let in_loaded_timeline = self.timeline_rowids.contains(&rowid);

        if ev.is_redacted() {
            return Some(PinnedItemView {
                event_id: event_id.to_owned(),
                sender: ev.sender.clone(),
                sender_name,
                sender_avatar,
                timestamp: ev.timestamp,
                time_label: format_time_hm(ev.timestamp),
                date_label: format_date_divider(ev.timestamp),
                kind: MessageKind::Redacted,
                body_excerpt: "Pinned message was deleted".to_owned(),
                media_label: None,
                media_mxc: None,
                media_encrypted: false,
                media_keys: None,
                is_edited: false,
                is_redacted: true,
                in_loaded_timeline,
            });
        }

        let et = disp.effective_type();
        let mt = disp.msgtype().unwrap_or("");
        let (kind, media_label) = if et == "m.sticker" {
            (MessageKind::Sticker, Some("Sticker".to_owned()))
        } else if matches!(et, "org.matrix.msc3381.poll.start" | "m.poll.start") {
            (MessageKind::Poll, Some("Poll".to_owned()))
        } else {
            match mt {
                "m.image" => (MessageKind::Image, Some("Photo".to_owned())),
                "m.video" => (MessageKind::Video, Some("Video".to_owned())),
                "m.audio" => (MessageKind::Audio, Some("Voice note".to_owned())),
                "m.file" => {
                    let fname = disp.media_filename().unwrap_or("File");
                    (MessageKind::File, Some(format!("File · {fname}")))
                }
                "m.location" => (MessageKind::Location, Some("Location".to_owned())),
                "m.emote" => (MessageKind::Emote, None),
                "m.notice" => (MessageKind::Notice, None),
                _ => (MessageKind::Text, None),
            }
        };

        let raw_body = if let Some(poll) = disp.poll_start_info() {
            poll.question
        } else if matches!(
            kind,
            MessageKind::Image | MessageKind::Video | MessageKind::Audio | MessageKind::File
        ) {
            disp.media_caption()
                .map(|c| strip_forwarded_prefix(c).to_owned())
                .unwrap_or_default()
        } else {
            let stripped = strip_plain_reply_fallback(disp.body(), ev.reply_to_event_id().is_some());
            strip_forwarded_prefix(stripped).to_owned()
        };
        let excerpt = truncate_preview(raw_body.trim(), 160);

        let (media_mxc, media_encrypted, media_keys) = match kind {
            MessageKind::Image | MessageKind::Sticker => {
                if let Some((u, enc)) = disp.media_mxc() {
                    (Some(u.to_owned()), enc, disp.media_file_keys())
                } else {
                    (None, false, None)
                }
            }
            MessageKind::Video => {
                if let Some((u, enc, keys)) = disp.media_thumbnail() {
                    (Some(u.to_owned()), enc, keys)
                } else {
                    (None, false, None)
                }
            }
            _ => (None, false, None),
        };

        Some(PinnedItemView {
            event_id: event_id.to_owned(),
            sender: ev.sender.clone(),
            sender_name,
            sender_avatar,
            timestamp: ev.timestamp,
            time_label: format_time_hm(ev.timestamp),
            date_label: format_date_divider(ev.timestamp),
            kind,
            body_excerpt: excerpt,
            media_label,
            media_mxc,
            media_encrypted,
            media_keys,
            is_edited: edit_ev.is_some(),
            is_redacted: false,
            in_loaded_timeline,
        })
    }

    pub fn is_whatsapp_room(&self) -> bool {
        self.bridge == Some(BridgeKind::WhatsApp) || self.is_whatsapp_bot_room()
    }

    pub fn member_list(&self) -> Vec<RoomMemberRow> {
        let mut out: Vec<RoomMemberRow> = self
            .members
            .iter()
            .map(|(uid, prof)| {
                let pl = self
                    .member_power_levels
                    .get(uid)
                    .copied()
                    .unwrap_or(self.default_power_level);
                let role_label = if pl >= 100 {
                    Some("Admin")
                } else if pl >= 50 {
                    Some("Mod")
                } else {
                    None
                };
                RoomMemberRow {
                    user_id: uid.clone(),
                    display_name: prof
                        .displayname
                        .clone()
                        .unwrap_or_else(|| self.resolve_member_name(uid)),
                    avatar_mxc: prof.avatar_url.clone(),
                    power_level: pl,
                    role_label,
                }
            })
            .collect();
        out.sort_by(|a, b| {
            b.power_level
                .cmp(&a.power_level)
                .then_with(|| a.display_name.to_ascii_lowercase().cmp(&b.display_name.to_ascii_lowercase()))
        });
        out
    }

    pub fn projected_row_key_for_event(&self, event_id: &str) -> Option<&str> {
        self.projected
            .iter()
            .find(|m| m.contains_event_id(event_id))
            .map(|m| m.row_key.as_str())
    }

    pub fn media_gallery_items(&self) -> Vec<MediaGalleryItem> {
        let mut out = Vec::new();
        for m in self.projected.iter().rev() {
            match m.kind {
                MessageKind::MediaAlbum | MessageKind::FileBundle => {
                    let item_kind = if matches!(m.kind, MessageKind::MediaAlbum) {
                        MessageKind::Image
                    } else {
                        MessageKind::File
                    };
                    for item in m.bundle_items.iter().rev() {
                        out.push(MediaGalleryItem {
                            event_id: item.event_id.clone(),
                            sender_name: m.sender_name.clone(),
                            time_label: item.time_label.clone(),
                            kind: item_kind.clone(),
                            body: item
                                .filename
                                .clone()
                                .unwrap_or_else(|| m.body.clone()),
                            media_mxc: item.mxc.clone(),
                            media_encrypted: item.encrypted,
                            media_keys: item.keys.clone(),
                            media_thumb_mxc: None,
                            media_thumb_encrypted: false,
                            media_thumb_keys: None,
                            media_filename: item.filename.clone(),
                            media_caption: item
                                .caption
                                .clone()
                                .or_else(|| m.media_caption.clone()),
                            media_mimetype: item.mimetype.clone(),
                            media_size: item.size,
                            media_dims: item.dims,
                            audio_duration_ms: None,
                        });
                    }
                }
                MessageKind::Image
                | MessageKind::Video
                | MessageKind::Audio
                | MessageKind::File => {
                    out.push(MediaGalleryItem {
                        event_id: m.event_id.clone(),
                        sender_name: m.sender_name.clone(),
                        time_label: m.time_label.clone(),
                        kind: m.kind.clone(),
                        body: m.body.clone(),
                        media_mxc: m.media_mxc.clone(),
                        media_encrypted: m.media_encrypted,
                        media_keys: m.media_keys.clone(),
                        media_thumb_mxc: m.media_thumb_mxc.clone(),
                        media_thumb_encrypted: m.media_thumb_encrypted,
                        media_thumb_keys: m.media_thumb_keys.clone(),
                        media_filename: m.media_filename.clone(),
                        media_caption: m.media_caption.clone(),
                        media_mimetype: m.media_mimetype.clone(),
                        media_size: m.media_size,
                        media_dims: m.media_dims,
                        audio_duration_ms: m.audio_duration_ms,
                    });
                }
                _ => {}
            }
        }
        out
    }

    pub fn edit_history_for(&self, root_event_id: &str) -> Vec<EditRevision> {
        let mut revs: Vec<EditRevision> = Vec::new();
        if let Some(&rowid) = self.events_by_id.get(root_event_id)
            && let Some(orig) = self.events_by_rowid.get(&rowid)
        {
            revs.push(EditRevision {
                event_id: orig.event_id.clone(),
                timestamp: orig.timestamp,
                time_label: format_time_hm(orig.timestamp),
                body: orig.body().to_owned(),
            });
        }
        let mut edits: Vec<&MatrixEvent> = self
            .events_by_rowid
            .values()
            .filter(|ev| {
                ev.relation_type.as_deref() == Some("m.replace")
                    && ev.relates_to.as_deref() == Some(root_event_id)
            })
            .collect();
        edits.sort_by_key(|e| (e.timestamp, e.rowid));
        for ed in edits {
            revs.push(EditRevision {
                event_id: ed.event_id.clone(),
                timestamp: ed.timestamp,
                time_label: format_time_hm(ed.timestamp),
                body: ed.body().to_owned(),
            });
        }
        revs
    }

    pub fn raw_event_json(&self, event_id: &str) -> Option<String> {
        let &rowid = self.events_by_id.get(event_id)?;
        let ev = self.events_by_rowid.get(&rowid)?;
        serde_json::to_string_pretty(ev).ok()
    }

    pub fn upsert_event(&mut self, ev: MatrixEvent) -> i64 {
        let et = ev.effective_type();
        if et == "m.room.member"
            && let Some(sk) = ev.state_key.as_deref()
        {
            let c = ev.effective_content();
            let membership = c.get("membership").and_then(Value::as_str).unwrap_or("join");
            if membership == "leave" || membership == "ban" {
                self.members.remove(sk);
            } else {
                let dn = c
                    .get("displayname")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                let av = c
                    .get("avatar_url")
                    .and_then(Value::as_str)
                    .filter(|s| s.starts_with("mxc://"))
                    .map(str::to_owned);
                if dn.is_some() || av.is_some() || !self.members.contains_key(sk) {
                    self.members.insert(
                        sk.to_owned(),
                        MemberProfile {
                            displayname: dn,
                            avatar_url: av,
                        },
                    );
                }
            }
        } else if et == "m.room.pinned_events" {
            self.pinned_event_ids = ev
                .effective_content()
                .get("pinned")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
        } else if et == "m.room.power_levels" {
            let c = ev.effective_content();
            self.default_power_level = c
                .get("users_default")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            if let Some(users) = c.get("users").and_then(Value::as_object) {
                self.member_power_levels.clear();
                for (u, lvl) in users {
                    if let Some(n) = lvl.as_i64() {
                        self.member_power_levels.insert(u.clone(), n);
                    }
                }
            }
        } else if et == "com.beeper.disappearing_timer" {
            self.disappearing_timer_ms = ev
                .effective_content()
                .get("timer")
                .and_then(Value::as_i64)
                .filter(|&t| t > 0);
        }
        if let Some(b) = BridgeKind::from_state_event(&ev) {
            self.bridge = Some(b);
        }
        if let Some(bot) = BridgeKind::bridge_bot_from_state_event(&ev) {
            self.bridge_bot_user_id = Some(bot);
        }

        let txn_opt = ev
            .transaction_id
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let txn_old = txn_opt
            .as_deref()
            .and_then(|t| self.txn_to_rowid.get(t).copied());
        let id_old = (!ev.event_id.is_empty())
            .then(|| self.events_by_id.get(&ev.event_id).copied())
            .flatten();

        // Guard against a slower `send_message` RPC local-echo response racing AFTER
        // `SendComplete` or `SyncComplete` already stored the confirmed server event.
        let incoming_is_stale_local_echo =
            (ev.event_id.starts_with('~') || ev.is_pending_send()) && ev.real_send_error().is_none();
        if incoming_is_stale_local_echo {
            for cand in [Some(ev.rowid), txn_old, id_old].into_iter().flatten() {
                if cand != 0
                    && let Some(existing) = self.events_by_rowid.get(&cand)
                    && !existing.event_id.is_empty()
                    && !existing.event_id.starts_with('~')
                    && !existing.is_pending_send()
                {
                    if let Some(txn) = txn_opt {
                        self.txn_to_rowid.insert(txn, cand);
                    }
                    return cand;
                }
            }
        }

        // Preserve a stable UI row key across local-echo -> remote-echo dedup (via txn_id OR event_id).
        let mut inherited_key: Option<String> = txn_old
            .and_then(|r| self.stable_row_keys.get(&r).cloned())
            .or_else(|| id_old.and_then(|r| self.stable_row_keys.get(&r).cloned()))
            .or_else(|| self.stable_row_keys.get(&ev.rowid).cloned());

        let mut old_rowids: [Option<i64>; 2] = [None, None];
        let mut old_len = 0usize;
        for cand in [txn_old, id_old].into_iter().flatten() {
            if cand != 0
                && cand != ev.rowid
                && !old_rowids[..old_len].contains(&Some(cand))
            {
                old_rowids[old_len] = Some(cand);
                old_len += 1;
            }
        }

        for old_rowid in old_rowids[..old_len].iter().flatten().copied() {
            if let Some(old_ev) = self.events_by_rowid.remove(&old_rowid)
                && !old_ev.event_id.is_empty()
                && old_ev.event_id != ev.event_id
            {
                self.events_by_id.remove(&old_ev.event_id);
            }
            if let Some(k) = self.stable_row_keys.remove(&old_rowid)
                && inherited_key.is_none()
            {
                inherited_key = Some(k);
            }
            for pair in &mut self.timeline_order {
                if pair.1 == old_rowid {
                    pair.1 = ev.rowid;
                }
            }
            if self.timeline_rowids.remove(&old_rowid) && ev.rowid != 0 {
                self.timeline_rowids.insert(ev.rowid);
            }
        }

        // Clean up stale `~local` -> `$real` mapping when gomuks updates an event row in place.
        if ev.rowid != 0
            && let Some(prev_same) = self.events_by_rowid.get(&ev.rowid)
            && !prev_same.event_id.is_empty()
            && prev_same.event_id != ev.event_id
        {
            self.events_by_id.remove(&prev_same.event_id);
        }

        if let Some(txn) = txn_opt {
            self.txn_to_rowid.insert(txn, ev.rowid);
        }
        if !ev.event_id.is_empty() {
            self.events_by_id.insert(ev.event_id.clone(), ev.rowid);
        }
        let rowid = ev.rowid;
        if rowid != 0 {
            let key = inherited_key.unwrap_or_else(|| self.stable_row_key_for(&ev));
            self.stable_row_keys.insert(rowid, key);
            self.events_by_rowid.insert(rowid, ev);
        }
        self.projection_dirty = true;
        self.cached_preview_reaction = None;
        rowid
    }

    pub fn upsert_receipts(&mut self, ev_id: String, recs: Vec<Receipt>) {
        if recs.is_empty() {
            return;
        }
        let mut mutated = false;
        for r in recs {
            let slot_key = (
                r.user_id.clone(),
                r.receipt_type.clone(),
                r.thread_id.clone(),
            );
            // O(1) lookup of previous event holding this user's receipt slot
            let mut is_older = false;
            if let Some(prev_ev_id) = self.receipt_slot_index.get(&slot_key).cloned()
                && prev_ev_id != ev_id
            {
                let mut remove_prev_bucket = false;
                if let Some(other_list) = self.receipts.get_mut(&prev_ev_id) {
                    other_list.retain(|existing| {
                        let same_slot = existing.user_id == r.user_id
                            && existing.receipt_type == r.receipt_type
                            && existing.thread_id == r.thread_id;
                        if !same_slot {
                            return true;
                        }
                        let incoming_newer = if r.timestamp != existing.timestamp {
                            r.timestamp > existing.timestamp
                        } else {
                            match (self.events_by_id.get(&ev_id), self.events_by_id.get(&prev_ev_id)) {
                                (Some(&new_rid), Some(&prev_rid)) => new_rid >= prev_rid,
                                _ => true,
                            }
                        };
                        if incoming_newer {
                            mutated = true;
                            false
                        } else {
                            is_older = true;
                            true
                        }
                    });
                    remove_prev_bucket = other_list.is_empty();
                }
                if remove_prev_bucket {
                    self.receipts.remove(&prev_ev_id);
                }
            }
            if is_older {
                continue;
            }
            let bucket = self.receipts.entry(ev_id.clone()).or_default();
            if let Some(existing) = bucket.iter_mut().find(|e| {
                e.user_id == r.user_id
                    && e.receipt_type == r.receipt_type
                    && e.thread_id == r.thread_id
            }) {
                if r.timestamp >= existing.timestamp {
                    *existing = r;
                    mutated = true;
                }
            } else {
                bucket.push(r);
                mutated = true;
            }
            self.receipt_slot_index.insert(slot_key, ev_id.clone());
        }
        if mutated {
            self.projection_dirty = true;
        }
    }

    pub fn insert_timeline_entry(&mut self, timeline_rowid: i64, event_rowid: i64) {
        if event_rowid == 0 {
            return;
        }
        if self.timeline_rowids.insert(event_rowid) {
            self.timeline_order.push((timeline_rowid, event_rowid));
            self.projection_dirty = true;
        } else {
            let incoming_is_synthetic = timeline_rowid >= Self::LOCAL_ECHO_TID_BASE;
            let mut changed = false;
            for pair in &mut self.timeline_order {
                if pair.1 == event_rowid && pair.0 != timeline_rowid {
                    // Never downgrade a confirmed server timeline_rowid to a synthetic local-echo ID.
                    if incoming_is_synthetic && pair.0 < Self::LOCAL_ECHO_TID_BASE {
                        continue;
                    }
                    pair.0 = timeline_rowid;
                    changed = true;
                }
            }
            if changed {
                self.projection_dirty = true;
            }
        }
    }

    pub fn sort_and_dedup_timeline(&mut self) {
        self.timeline_order.sort_by_key(|(tid, eid)| (*tid, *eid));
        let mut seen = HashSet::with_capacity(self.timeline_order.len());
        self.timeline_order.retain(|(_, eid)| seen.insert(*eid));
        self.timeline_rowids = seen;
    }

    fn format_event_preview(&self, ev: &MatrixEvent) -> String {
        let disp = ev
            .last_edit_rowid
            .and_then(|r| self.events_by_rowid.get(&r))
            .unwrap_or(ev);
        if ev.is_redacted() {
            return "Message deleted".to_owned();
        }
        if ev.decryption_err().is_some()
            || (ev.is_encrypted_envelope() && ev.decrypted.is_none())
        {
            return "Encrypted message".to_owned();
        }
        let raw = disp
            .local_content
            .as_ref()
            .and_then(|l| l.preview_text.as_deref())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| disp.body());
        let cleaned_raw = strip_forwarded_prefix(raw);
        let was_fwd = disp.is_forwarded() || cleaned_raw.len() < raw.len();
        let cleaned = cleaned_raw.trim();
        let mt = disp.msgtype().unwrap_or("");
        if cleaned.is_empty() {
            let kind_label = match mt {
                "m.image" => "Photo",
                "m.video" => "Video",
                "m.audio" => "Voice note",
                "m.file" => disp.media_filename().unwrap_or("File"),
                "m.location" => "Location",
                _ if disp.effective_type() == "m.sticker" => "Sticker",
                _ => "",
            };
            if !kind_label.is_empty() {
                return if was_fwd {
                    format!("Forwarded · {kind_label}")
                } else {
                    kind_label.to_owned()
                };
            }
        }
        if !cleaned.is_empty() {
            if let Some(call_label) = parse_bridge_call_notice(cleaned) {
                return call_label.to_owned();
            }
            return truncate_preview(cleaned, 72);
        }
        String::new()
    }

    pub fn preview_line(&self) -> String {
        if let Some(ev) = self.events_by_rowid.get(&self.meta.preview_event_rowid) {
            let line = self.format_event_preview(ev);
            if !line.is_empty() {
                return line;
            }
        }
        if let Some(last) = self.projected.last() {
            let label = match last.kind {
                MessageKind::Image => last.media_caption.as_deref().unwrap_or("Photo"),
                MessageKind::MediaAlbum => last.media_caption.as_deref().unwrap_or(last.body.as_str()),
                MessageKind::Video => last.media_caption.as_deref().unwrap_or("Video"),
                MessageKind::Audio => "Voice note",
                MessageKind::Sticker => "Sticker",
                MessageKind::File => last
                    .media_caption
                    .as_deref()
                    .or(last.media_filename.as_deref())
                    .unwrap_or("File"),
                MessageKind::FileBundle => last.media_caption.as_deref().unwrap_or(last.body.as_str()),
                _ => last.body.as_str(),
            };
            return truncate_preview(label, 72);
        }
        String::new()
    }

    /// Populates the cached reaction preview so sidebar snapshots read it in O(1).
    pub fn refresh_preview_reaction(&mut self, own_user_id: &str) {
        let computed = self.compute_latest_preview_reaction(own_user_id);
        self.cached_preview_reaction = Some(computed);
        if self.cached_preview_own_uid != own_user_id {
            self.cached_preview_own_uid.clear();
            self.cached_preview_own_uid.push_str(own_user_id);
        }
    }

    /// Returns the most recent active reaction if a reaction is the latest activity in the room:
    /// 1. Any non-redacted `m.reaction` event at or after the latest message's timestamp
    ///    (including reactions to older messages, surfacing that message's preview snippet).
    /// 2. Otherwise, any active reaction aggregated on the latest preview message itself
    ///    (works immediately on cold startup before room hydration).
    pub fn latest_preview_reaction(&self, own_user_id: &str) -> Option<PreviewReaction> {
        if let Some(ref cached) = self.cached_preview_reaction
            && self.cached_preview_own_uid == own_user_id
        {
            return cached.clone();
        }
        self.compute_latest_preview_reaction(own_user_id)
    }

    fn compute_latest_preview_reaction(&self, own_user_id: &str) -> Option<PreviewReaction> {
        let preview_ev = self
            .events_by_rowid
            .get(&self.meta.preview_event_rowid)
            .or_else(|| {
                self.projected
                    .last()
                    .and_then(|m| self.events_by_rowid.get(&m.rowid))
            });
        let latest_msg_ts = preview_ev
            .map(|e| e.timestamp)
            .or_else(|| self.projected.last().map(|m| m.timestamp))
            .unwrap_or(0);
        let preview_event_id = preview_ev.map(|e| e.event_id.as_str());
        let is_dm = self.meta.dm_partner().is_some();

        // 1. Check loaded `m.reaction` events newer than (or concurrent with) the latest message.
        let mut best_rxn: Option<(&MatrixEvent, &str, Option<&MatrixEvent>)> = None;
        for ev in self.events_by_rowid.values() {
            if ev.is_redacted() || ev.effective_type() != "m.reaction" {
                continue;
            }
            if ev.timestamp < latest_msg_ts {
                continue;
            }
            let rel = ev.effective_content().get("m.relates_to");
            let Some(key) = rel
                .and_then(|r| r.get("key"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|k| !k.is_empty())
            else {
                continue;
            };
            let target_id = ev
                .relates_to
                .as_deref()
                .or_else(|| rel.and_then(|r| r.get("event_id")).and_then(Value::as_str));
            let target_ev = target_id
                .and_then(|id| self.events_by_id.get(id))
                .and_then(|rid| self.events_by_rowid.get(rid));
            if let Some(tev) = target_ev {
                if tev.is_redacted() {
                    continue;
                }
                // If aggregated reaction counts exist on the target and dropped to 0, this reaction was removed.
                if !tev.reactions.is_empty() && tev.reactions.get(key).copied().unwrap_or(0) <= 0 {
                    continue;
                }
            }
            let replace = match best_rxn {
                None => true,
                Some((cur, _, _)) => (ev.timestamp, ev.rowid) > (cur.timestamp, cur.rowid),
            };
            if replace {
                best_rxn = Some((ev, key, target_ev));
            }
        }

        if let Some((rxn_ev, key, target_ev)) = best_rxn {
            let from_other = !own_user_id.is_empty() && rxn_ev.sender != own_user_id;
            let sender_name = if !is_dm && from_other {
                let raw = self.resolve_member_name(&rxn_ev.sender);
                let clean = strip_bridge_suffix(&raw, self.bridge.as_ref()).trim().to_owned();
                if clean.is_empty() { None } else { Some(clean) }
            } else {
                None
            };
            let target_preview = target_ev.and_then(|tev| {
                if preview_event_id == Some(tev.event_id.as_str()) {
                    None
                } else {
                    let s = self.format_event_preview(tev);
                    if s.is_empty() { None } else { Some(s) }
                }
            });
            return Some(PreviewReaction {
                emoji: key.to_owned(),
                from_other,
                target_preview,
                sender_name,
            });
        }

        // 2. Fallback to aggregated reactions on the latest preview event (unhydrated cold start).
        let pev = preview_ev?;
        if pev.is_redacted() || pev.reactions.is_empty() {
            return None;
        }
        let mut best_agg: Option<(&str, bool, i64)> = None;
        for (k, &count) in &pev.reactions {
            if count <= 0 || k.trim().is_empty() {
                continue;
            }
            let own_cnt = pev.own_reactions.get(k).map_or(0, Vec::len) as i64;
            let from_other = count > own_cnt;
            let replace = match best_agg {
                None => true,
                Some((bk, bo, bc)) => (from_other, count, bk) > (bo, bc, k.as_str()),
            };
            if replace {
                best_agg = Some((k.as_str(), from_other, count));
            }
        }
        best_agg.map(|(k, from_other, _)| PreviewReaction {
            emoji: k.to_owned(),
            from_other,
            target_preview: None,
            sender_name: None,
        })
    }

    pub fn update_tags_from_account_data(&mut self) {
        self.custom_tags.clear();
        if let Some(tag_ev) = self.account_data.get("m.tag")
            && let Some(tags) = tag_ev.content.get("tags").and_then(Value::as_object)
        {
            self.is_favourite = tags.contains_key("m.favourite");
            self.is_low_priority = tags.contains_key("m.lowpriority");
            for key in tags.keys() {
                if key != "m.favourite" && key != "m.lowpriority" && key != "m.server_notice" {
                    self.custom_tags.insert(key.clone());
                }
            }
        } else {
            self.is_favourite = false;
            self.is_low_priority = false;
        }
        if let Some(fr_ev) = self.account_data.get("m.fully_read")
            && let Some(eid) = fr_ev.content.get("event_id").and_then(Value::as_str)
            && self.fully_read_event_id.as_deref() != Some(eid)
        {
            self.fully_read_event_id = Some(eid.to_owned());
            self.projection_dirty = true;
        }
    }

    /// Builds a clean `m.tag` JSON payload preserving all existing tags plus requested changes.
    pub fn build_tags_payload(&self) -> Value {
        let mut map = serde_json::Map::new();
        if self.is_favourite {
            map.insert("m.favourite".to_owned(), serde_json::json!({ "order": 0.5 }));
        }
        if self.is_low_priority {
            map.insert("m.lowpriority".to_owned(), serde_json::json!({ "order": 0.5 }));
        }
        for t in &self.custom_tags {
            map.insert(t.clone(), serde_json::json!({}));
        }
        serde_json::json!({ "tags": map })
    }
}
