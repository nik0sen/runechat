// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::{HashMap, HashSet};

use gomuks_client::{
    AccountDataEvent, ClientState, ConnectionStatus, EventsDecrypted, GetMentionsResponse,
    InvitedRoom, LocationInfo, ManualPaginationResponse, MatrixEvent, PaginateResponse, Receipt,
    RoomMeta, SendComplete, SpaceEdge, SyncComplete, SyncRoom, SyncStatusData, TypingData,
};
use serde_json::Value;

use crate::bridge::BridgeKind;
use crate::html::{
    is_big_emoji_text, matrix_html_to_markdown, strip_forwarded_prefix, strip_plain_reply_fallback,
};
use crate::model::*;

#[derive(Debug, Clone, Default)]
pub struct RoomState {
    pub meta: RoomMeta,
    pub bridge: Option<BridgeKind>,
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
    /// Chronologically sorted `(timeline_rowid, event_rowid)`.
    pub timeline_order: Vec<(i64, i64)>,
    /// O(1) membership index for `timeline_order` event_rowids.
    pub timeline_rowids: HashSet<i64>,
    pub projected: Vec<TimelineMessage>,
    pub timeline_revision: u64,
    pub typing_users: Vec<String>,
    pub receipts: HashMap<String, Vec<Receipt>>,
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

    pub fn oldest_timeline_rowid(&self) -> i64 {
        self.timeline_order.first().map(|(tid, _)| *tid).unwrap_or(0)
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

    pub fn media_gallery_items(&self) -> Vec<&TimelineMessage> {
        self.projected
            .iter()
            .rev()
            .filter(|m| {
                matches!(
                    m.kind,
                    MessageKind::Image
                        | MessageKind::Video
                        | MessageKind::Audio
                        | MessageKind::File
                )
            })
            .collect()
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

    pub fn upsert_event(&mut self, ev: MatrixEvent) {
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

        // Handle local-echo -> remote-echo dedup via transaction_id
        if let Some(txn) = ev.transaction_id.as_deref().filter(|s| !s.is_empty()) {
            if let Some(&old_rowid) = self.txn_to_rowid.get(txn)
                && old_rowid != ev.rowid
            {
                if let Some(old_ev) = self.events_by_rowid.remove(&old_rowid) {
                    self.events_by_id.remove(&old_ev.event_id);
                }
                for pair in &mut self.timeline_order {
                    if pair.1 == old_rowid {
                        pair.1 = ev.rowid;
                    }
                }
                if self.timeline_rowids.remove(&old_rowid) {
                    self.timeline_rowids.insert(ev.rowid);
                }
            }
            self.txn_to_rowid.insert(txn.to_owned(), ev.rowid);
        }

        if !ev.event_id.is_empty() {
            self.events_by_id.insert(ev.event_id.clone(), ev.rowid);
        }
        if ev.rowid != 0 {
            self.events_by_rowid.insert(ev.rowid, ev);
        }
    }

    pub fn insert_timeline_entry(&mut self, timeline_rowid: i64, event_rowid: i64) {
        if event_rowid == 0 {
            return;
        }
        if self.timeline_rowids.insert(event_rowid) {
            self.timeline_order.push((timeline_rowid, event_rowid));
        } else if let Some(pos) = self.timeline_order.iter().position(|(_, eid)| *eid == event_rowid) {
            self.timeline_order[pos].0 = timeline_rowid;
        }
    }

    pub fn sort_and_dedup_timeline(&mut self) {
        self.timeline_order.sort_by_key(|(tid, eid)| (*tid, *eid));
        let mut seen = HashSet::with_capacity(self.timeline_order.len());
        self.timeline_order.retain(|(_, eid)| seen.insert(*eid));
        self.timeline_rowids = seen;
    }

    pub fn rebuild_projection(&mut self, own_user_id: &str) {
        self.sort_and_dedup_timeline();

        // Precompute thread reply counts & poll responses across all known events in the room
        let mut thread_counts: HashMap<String, usize> = HashMap::new();
        // poll_id -> (sender_user_id -> (timestamp, Vec<answer_id>))
        let mut poll_votes: HashMap<String, HashMap<String, (i64, Vec<String>)>> = HashMap::new();
        let mut poll_ended: HashSet<String> = HashSet::new();

        for ev in self.events_by_rowid.values() {
            if ev.is_redacted() {
                continue;
            }
            let et = ev.effective_type();
            if ev.relation_type.as_deref() != Some("m.replace")
                && et == "m.room.message"
                && let Some(root_id) = ev.thread_root()
            {
                *thread_counts.entry(root_id.to_owned()).or_insert(0) += 1;
            }
            if et == "org.matrix.msc3381.poll.response" || et == "m.poll.response" {
                if let Some((poll_id, answers)) = ev.poll_response_info() {
                    let entry = poll_votes
                        .entry(poll_id.to_owned())
                        .or_default()
                        .entry(ev.sender.clone())
                        .or_insert((i64::MIN, Vec::new()));
                    if ev.timestamp >= entry.0 {
                        *entry = (ev.timestamp, answers);
                    }
                }
            } else if (et == "org.matrix.msc3381.poll.end" || et == "m.poll.end")
                && let Some(poll_id) = ev.relates_to.as_deref().or_else(|| {
                    ev.effective_content()
                        .get("m.relates_to")
                        .and_then(|r| r.get("event_id"))
                        .and_then(Value::as_str)
                })
            {
                poll_ended.insert(poll_id.to_owned());
            }
        }

        // Compute latest read receipt event_id per other user
        let mut latest_receipt_per_user: HashMap<String, (i64, String)> = HashMap::new();
        for (ev_id, recs) in &self.receipts {
            for r in recs {
                if r.user_id == own_user_id {
                    continue;
                }
                let entry = latest_receipt_per_user
                    .entry(r.user_id.clone())
                    .or_insert((i64::MIN, String::new()));
                if r.timestamp >= entry.0 {
                    *entry = (r.timestamp, ev_id.clone());
                }
            }
        }
        let mut receipts_by_event: HashMap<String, Vec<ReadReceiptBadge>> = HashMap::new();
        for (uid, (_, ev_id)) in latest_receipt_per_user {
            receipts_by_event
                .entry(ev_id)
                .or_default()
                .push(ReadReceiptBadge {
                    display_name: self.resolve_member_name(&uid),
                    avatar_mxc: self.resolve_member_avatar(&uid),
                    user_id: uid,
                });
        }

        let pinned_set: HashSet<&str> = self.pinned_event_ids.iter().map(String::as_str).collect();
        let fully_read = self
            .unread_divider_event_id
            .as_deref()
            .or(self.fully_read_event_id.as_deref());
        let today = chrono::Local::now().date_naive();

        let mut out = Vec::with_capacity(self.timeline_order.len());
        let mut prev_sender: Option<String> = None;
        let mut prev_ts: i64 = 0;
        let mut prev_date = String::new();
        let mut prev_was_fully_read = false;

        for &(tid, eid) in &self.timeline_order {
            let Some(ev) = self.events_by_rowid.get(&eid) else {
                continue;
            };
            // Skip pure relation events (edits, reactions, redactions, poll votes)
            let et = ev.effective_type();
            if matches!(
                et,
                "m.reaction"
                    | "m.room.redaction"
                    | "org.matrix.msc3381.poll.response"
                    | "m.poll.response"
                    | "org.matrix.msc3381.poll.end"
                    | "m.poll.end"
            ) {
                continue;
            }
            if ev.relation_type.as_deref() == Some("m.replace") {
                continue;
            }
            // Display messages, stickers, polls, undecryptable events, and notable state events
            let is_displayable = matches!(
                et,
                "m.room.message"
                    | "m.sticker"
                    | "org.matrix.msc3381.poll.start"
                    | "m.poll.start"
                    | "m.room.encrypted"
                    | "m.room.name"
                    | "m.room.topic"
                    | "m.room.tombstone"
            );
            if !is_displayable {
                continue;
            }

            let mut msg = self.project_single_event(
                ev,
                tid,
                own_user_id,
                &thread_counts,
                &poll_votes,
                &poll_ended,
                &receipts_by_event,
                &pinned_set,
                prev_sender.as_deref(),
                prev_ts,
                &prev_date,
                today,
            );
            if prev_was_fully_read && !msg.is_own {
                msg.unread_marker_above = true;
                msg.grouped_with_prev = false;
                // Re-mix revision so timeline memo invalidates when divider state flips
                msg.revision = msg.revision.wrapping_mul(0x100000001b3) ^ 0x9e37_79b9_7f4a_7c15;
                prev_was_fully_read = false;
            }
            if fully_read == Some(msg.event_id.as_str()) {
                prev_was_fully_read = true;
            }
            prev_date = msg.date_label.clone();
            if matches!(msg.kind, MessageKind::StateSummary) {
                prev_sender = None;
            } else {
                prev_sender = Some(msg.sender.clone());
                prev_ts = msg.timestamp;
            }
            out.push(msg);
        }

        self.projected = out;
        self.timeline_revision = self.timeline_revision.wrapping_add(1);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn project_single_event(
        &self,
        ev: &MatrixEvent,
        tid: i64,
        own_user_id: &str,
        thread_counts: &HashMap<String, usize>,
        poll_votes: &HashMap<String, HashMap<String, (i64, Vec<String>)>>,
        poll_ended: &HashSet<String>,
        receipts_by_event: &HashMap<String, Vec<ReadReceiptBadge>>,
        pinned_set: &HashSet<&str>,
        prev_sender: Option<&str>,
        prev_ts: i64,
        prev_date: &str,
        today: chrono::NaiveDate,
    ) -> TimelineMessage {
        let edit_ev = ev
            .last_edit_rowid
            .and_then(|r| self.events_by_rowid.get(&r));
        let display_ev = edit_ev.unwrap_or(ev);
        let is_edited = edit_ev.is_some();

        let beeper = ev.beeper_profile();
        let sender_name = beeper
            .as_ref()
            .and_then(|b| b.displayname.clone())
            .unwrap_or_else(|| self.resolve_member_name(&ev.sender));
        let sender_avatar = beeper
            .and_then(|b| b.avatar_url)
            .or_else(|| self.resolve_member_avatar(&ev.sender));

        let has_reply_rel = ev.reply_to_event_id().is_some();
        let mut is_forwarded = ev.is_forwarded() || display_ev.is_forwarded();
        let mut has_spoiler = false;
        let mut location: Option<LocationInfo> = None;
        let mut poll: Option<PollProjection> = None;

        let et = display_ev.effective_type();
        let (kind, body, markdown_body) = if ev.is_redacted() {
            (
                MessageKind::Redacted,
                "Message deleted".to_owned(),
                "*Message deleted*".to_owned(),
            )
        } else if ev.decryption_err().is_some()
            || (ev.is_encrypted_envelope() && ev.decrypted.is_none())
        {
            (
                MessageKind::DecryptionError,
                "Unable to decrypt message".to_owned(),
                "*Unable to decrypt message*".to_owned(),
            )
        } else if et == "m.sticker" {
            let b = display_ev.body().to_owned();
            (MessageKind::Sticker, b.clone(), b)
        } else if et == "org.matrix.msc3381.poll.start" || et == "m.poll.start" {
            if let Some(pinfo) = display_ev.poll_start_info() {
                let votes_map = poll_votes.get(&ev.event_id);
                let mut total_votes = 0usize;
                let answers: Vec<PollAnswerProjection> = pinfo
                    .answers
                    .iter()
                    .map(|a| {
                        let mut count = 0usize;
                        let mut own_voted = false;
                        if let Some(vm) = votes_map {
                            for (voter, (_, chosen)) in vm {
                                if chosen.iter().any(|c| c == &a.id) {
                                    count += 1;
                                    if voter == own_user_id {
                                        own_voted = true;
                                    }
                                }
                            }
                        }
                        total_votes += count;
                        PollAnswerProjection {
                            id: a.id.clone(),
                            text: a.text.clone(),
                            votes: count,
                            own_voted,
                        }
                    })
                    .collect();
                let q = pinfo.question.clone();
                poll = Some(PollProjection {
                    question: pinfo.question,
                    answers,
                    total_votes,
                    max_selections: pinfo.max_selections,
                    ended: poll_ended.contains(&ev.event_id),
                });
                (MessageKind::Poll, q.clone(), q)
            } else {
                let b = display_ev.body().to_owned();
                (MessageKind::Poll, b.clone(), b)
            }
        } else if et == "m.room.name" {
            let name = ev
                .effective_content()
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("");
            let s = format!("{sender_name} changed the room name to \"{name}\"");
            (MessageKind::StateSummary, s.clone(), s)
        } else if et == "m.room.topic" {
            let topic = ev
                .effective_content()
                .get("topic")
                .and_then(Value::as_str)
                .unwrap_or("");
            let s = format!("{sender_name} updated the topic: {topic}");
            (MessageKind::StateSummary, s.clone(), s)
        } else if et == "m.room.tombstone" {
            let b = ev
                .effective_content()
                .get("body")
                .and_then(Value::as_str)
                .unwrap_or("This room has been upgraded.");
            (MessageKind::StateSummary, b.to_owned(), b.to_owned())
        } else {
            let mt = display_ev.msgtype().unwrap_or("m.text");
            let raw_body_stripped = strip_plain_reply_fallback(display_ev.body(), has_reply_rel);
            let raw_body = if is_forwarded {
                strip_forwarded_prefix(raw_body_stripped).to_owned()
            } else {
                raw_body_stripped.to_owned()
            };

            let is_media_mt = matches!(mt, "m.image" | "m.video" | "m.audio" | "m.file");
            let md = if is_media_mt {
                // Media captions parse formatted_body once below; skip redundant conversion here.
                raw_body.clone()
            } else if let Some(edit_src) = display_ev
                .local_content
                .as_ref()
                .and_then(|l| l.edit_source.as_deref())
                .filter(|s| !s.is_empty())
            {
                edit_src.to_owned()
            } else if let Some(fhtml) = display_ev.formatted_body() {
                let conv = matrix_html_to_markdown(fhtml);
                if conv.is_forwarded {
                    is_forwarded = true;
                }
                if conv.has_spoiler {
                    has_spoiler = true;
                }
                if conv.markdown.is_empty() {
                    raw_body.clone()
                } else {
                    conv.markdown
                }
            } else {
                raw_body.clone()
            };

            let k = match mt {
                "m.emote" => MessageKind::Emote,
                "m.notice" => MessageKind::Notice,
                "m.image" => MessageKind::Image,
                "m.video" => MessageKind::Video,
                "m.audio" => MessageKind::Audio,
                "m.file" => MessageKind::File,
                "m.location" => {
                    location = display_ev.location_info();
                    MessageKind::Location
                }
                _ => {
                    if let Some(loc) = display_ev.location_info() {
                        location = Some(loc);
                        MessageKind::Location
                    } else {
                        MessageKind::Text
                    }
                }
            };
            (k, raw_body, md)
        };

        // Compute caption for media events (Element MSC2530 + mautrix-whatsapp)
        let (media_caption, media_caption_markdown) = if matches!(
            kind,
            MessageKind::Image | MessageKind::Video | MessageKind::Audio | MessageKind::File
        ) {
            if let Some(cap) = display_ev.media_caption() {
                let cap_clean = if is_forwarded {
                    strip_forwarded_prefix(strip_plain_reply_fallback(cap, has_reply_rel))
                } else {
                    strip_plain_reply_fallback(cap, has_reply_rel)
                };
                if cap_clean.is_empty() {
                    (None, None)
                } else {
                    let cap_md = if let Some(fhtml) = display_ev.formatted_body() {
                        let conv = matrix_html_to_markdown(fhtml);
                        if conv.is_forwarded {
                            is_forwarded = true;
                        }
                        if conv.has_spoiler {
                            has_spoiler = true;
                        }
                        if conv.markdown.is_empty() {
                            cap_clean.to_owned()
                        } else {
                            conv.markdown
                        }
                    } else {
                        cap_clean.to_owned()
                    };
                    (Some(cap_clean.to_owned()), Some(cap_md))
                }
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };

        let is_big_emoji = matches!(kind, MessageKind::Text)
            && (display_ev
                .local_content
                .as_ref()
                .is_some_and(|l| l.big_emoji)
                || is_big_emoji_text(&body));

        let reply_to = ev.reply_to_event_id().map(|target_id| {
            if let Some(&target_rowid) = self.events_by_id.get(target_id)
                && let Some(target_ev) = self.events_by_rowid.get(&target_rowid)
            {
                let t_display = target_ev
                    .last_edit_rowid
                    .and_then(|r| self.events_by_rowid.get(&r))
                    .unwrap_or(target_ev);
                let t_sender = self.resolve_member_name(&target_ev.sender);
                let t_preview = if target_ev.is_redacted() {
                    "Message deleted".to_owned()
                } else {
                    truncate_preview(t_display.body(), 90)
                };
                ReplyQuote {
                    event_id: target_id.to_owned(),
                    sender_name: t_sender,
                    preview: t_preview,
                }
            } else {
                ReplyQuote {
                    event_id: target_id.to_owned(),
                    sender_name: "Message".to_owned(),
                    preview: "Click to view replied message".to_owned(),
                }
            }
        });

        let mut reactions: Vec<ReactionPill> = ev
            .reactions
            .iter()
            .filter(|(_, count)| **count > 0)
            .map(|(k, count)| ReactionPill {
                key: k.clone(),
                count: *count,
                own_event_id: ev
                    .own_reactions
                    .get(k)
                    .and_then(|v| v.first())
                    .cloned(),
            })
            .collect();
        reactions.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));

        let (media_mxc, media_encrypted) = display_ev
            .media_mxc()
            .map(|(u, enc)| (Some(u.to_owned()), enc))
            .unwrap_or((None, false));
        let media_keys = display_ev.media_file_keys();
        let (media_thumb_mxc, media_thumb_encrypted, media_thumb_keys) = display_ev
            .media_thumbnail()
            .map(|(u, enc, k)| (Some(u.to_owned()), enc, k))
            .unwrap_or((None, false, None));

        let date_label = format_date_divider_with_today(ev.timestamp, today);
        let show_date_divider = !date_label.is_empty() && date_label != prev_date;
        let grouped_with_prev = !show_date_divider
            && !matches!(kind, MessageKind::StateSummary)
            && prev_sender == Some(ev.sender.as_str())
            && (ev.timestamp - prev_ts).abs() < 5 * 60 * 1000
            && reply_to.is_none();

        let decryption_session_id = ev
            .content
            .get("session_id")
            .and_then(Value::as_str)
            .map(str::to_owned);

        let read_by = receipts_by_event
            .get(&ev.event_id)
            .cloned()
            .unwrap_or_default();
        let is_pinned = pinned_set.contains(ev.event_id.as_str());
        let poll_votes_hash = poll.as_ref().map(|p| p.total_votes as u64).unwrap_or(0);

        let rev_hash = (ev.rowid as u64)
            ^ (ev.last_edit_rowid.unwrap_or(0) as u64).rotate_left(13)
            ^ (reactions.len() as u64).rotate_left(29)
            ^ (read_by.len() as u64).rotate_left(7)
            ^ (poll_votes_hash).rotate_left(19)
            ^ (if ev.is_redacted() { 1 } else { 0 })
            ^ (if ev.is_pending_send() { 2 } else { 0 })
            ^ (if is_pinned { 4 } else { 0 })
            ^ (thread_counts.get(&ev.event_id).copied().unwrap_or(0) as u64).rotate_left(41);

        TimelineMessage {
            event_id: ev.event_id.clone(),
            rowid: ev.rowid,
            timeline_rowid: tid,
            transaction_id: ev.transaction_id.clone(),
            sender: ev.sender.clone(),
            sender_name,
            sender_avatar,
            timestamp: ev.timestamp,
            time_label: format_time_hm(ev.timestamp),
            date_label,
            kind,
            body,
            markdown_body,
            edit_source: display_ev.edit_source(),
            is_edited,
            is_own: !own_user_id.is_empty() && ev.sender == own_user_id,
            media_mxc,
            media_encrypted,
            media_keys,
            media_thumb_mxc,
            media_thumb_encrypted,
            media_thumb_keys,
            media_filename: display_ev.media_filename().map(str::to_owned),
            media_caption,
            media_caption_markdown,
            media_mimetype: display_ev.media_mimetype().map(str::to_owned),
            media_size: display_ev.media_size(),
            media_dims: display_ev.media_dimensions(),
            audio_duration_ms: display_ev.audio_duration_ms(),
            audio_waveform: display_ev.audio_waveform(),
            is_forwarded,
            is_big_emoji,
            has_spoiler,
            is_pinned,
            location,
            poll,
            link_previews: display_ev.link_previews(),
            read_by,
            unread_marker_above: false,
            reply_to,
            thread_root: ev.thread_root().map(str::to_owned),
            thread_reply_count: thread_counts.get(&ev.event_id).copied().unwrap_or(0),
            reactions,
            is_pending: ev.is_pending_send(),
            send_error: ev.real_send_error().map(str::to_owned),
            decryption_error: ev.decryption_err().map(str::to_owned),
            decryption_session_id,
            grouped_with_prev,
            show_date_divider,
            revision: rev_hash,
        }
    }

    fn format_event_preview(&self, ev: &MatrixEvent) -> String {
        let disp = ev
            .last_edit_rowid
            .and_then(|r| self.events_by_rowid.get(&r))
            .unwrap_or(ev);
        if ev.is_redacted() {
            return "Message deleted".to_owned();
        }
        if ev.decryption_err().is_some() {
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
                MessageKind::Video => last.media_caption.as_deref().unwrap_or("Video"),
                MessageKind::Audio => "Voice note",
                MessageKind::Sticker => "Sticker",
                MessageKind::File => last.media_filename.as_deref().unwrap_or("File"),
                _ => last.body.as_str(),
            };
            return truncate_preview(label, 72);
        }
        String::new()
    }

    /// Returns the most recent active reaction if a reaction is the latest activity in the room:
    /// 1. Any non-redacted `m.reaction` event at or after the latest message's timestamp
    ///    (including reactions to older messages, surfacing that message's preview snippet).
    /// 2. Otherwise, any active reaction aggregated on the latest preview message itself
    ///    (works immediately on cold startup before room hydration).
    pub fn latest_preview_reaction(&self, own_user_id: &str) -> Option<PreviewReaction> {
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
        {
            self.fully_read_event_id = Some(eid.to_owned());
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

#[derive(Debug, Clone, Default)]
pub struct MentionsInboxState {
    pub open: bool,
    pub loading: bool,
    pub hits: Vec<MentionHit>,
}

#[derive(Debug, Clone, Default)]
pub struct ThreadPanelState {
    pub open: bool,
    pub room_id: String,
    pub root_event_id: String,
    pub messages: Vec<TimelineMessage>,
    pub next_batch: Option<String>,
    pub loading: bool,
    pub revision: u64,
}

#[derive(Debug, Clone, Default)]
pub struct SearchPanelState {
    pub open: bool,
    pub query: String,
    pub scope_current_room: bool,
    pub use_server: bool,
    pub loading: bool,
    pub results: Vec<SearchHit>,
    pub next_batch: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct QuickSwitcherState {
    pub open: bool,
    pub query: String,
    pub selected: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComposerTarget {
    Normal,
    Reply {
        event_id: String,
        sender_name: String,
        preview: String,
    },
    Edit {
        event_id: String,
        original_preview: String,
    },
}

/// Complete normalized Matrix client state.
#[derive(Debug, Clone)]
pub struct ChatState {
    pub connection: ConnectionStatus,
    pub client_state: ClientState,
    pub sync_status: SyncStatusData,
    pub initialized: bool,
    pub rooms: HashMap<String, RoomState>,
    pub invites: HashMap<String, InvitedRoom>,
    pub space_edges: HashMap<String, Vec<SpaceEdge>>,
    pub top_level_spaces: Vec<String>,
    pub hidden_spaces: HashSet<String>,
    pub custom_folders: Vec<CustomFolder>,
    pub collapsed_folders: HashSet<String>,
    pub element_web_settings: Value,
    pub muted_rooms: HashSet<String>,
    pub active_space: SpaceFilter,
    pub selected_room_id: Option<String>,
    pub sidebar_filter: String,
    pub thread: ThreadPanelState,
    pub search: SearchPanelState,
    pub mentions: MentionsInboxState,
    pub switcher: QuickSwitcherState,
    pub composer_target: ComposerTarget,
    pub drafts: HashMap<String, String>,
    pub staged_attachments: Vec<StagedAttachment>,
    pub staged_attachments_by_room: HashMap<String, Vec<StagedAttachment>>,
    pub next_attachment_id: u64,
    pub window_focused: bool,
    pub notifications_enabled: bool,
    pub compact_mode: bool,
    pub show_state_events: bool,
    pub sidebar_width: Option<f32>,
    pub sidebar_sort: SidebarSortOrder,
    pub status_banner: Option<String>,
    pub state_revision: u64,
}

impl Default for ChatState {
    fn default() -> Self {
        Self {
            connection: ConnectionStatus::Connecting,
            client_state: ClientState::default(),
            sync_status: SyncStatusData::default(),
            initialized: false,
            rooms: HashMap::new(),
            invites: HashMap::new(),
            space_edges: HashMap::new(),
            top_level_spaces: Vec::new(),
            hidden_spaces: HashSet::new(),
            custom_folders: Vec::new(),
            collapsed_folders: HashSet::new(),
            element_web_settings: Value::Object(serde_json::Map::new()),
            muted_rooms: HashSet::new(),
            active_space: SpaceFilter::Home,
            selected_room_id: None,
            sidebar_filter: String::new(),
            thread: ThreadPanelState::default(),
            search: SearchPanelState::default(),
            mentions: MentionsInboxState::default(),
            switcher: QuickSwitcherState::default(),
            composer_target: ComposerTarget::Normal,
            drafts: HashMap::new(),
            staged_attachments: Vec::new(),
            staged_attachments_by_room: HashMap::new(),
            next_attachment_id: 1,
            window_focused: true,
            notifications_enabled: true,
            compact_mode: false,
            show_state_events: true,
            sidebar_width: None,
            sidebar_sort: SidebarSortOrder::UnreadFirst,
            status_banner: None,
            state_revision: 0,
        }
    }
}

impl ChatState {
    pub fn bump(&mut self) {
        self.state_revision = self.state_revision.wrapping_add(1);
    }

    pub fn set_connection(&mut self, status: ConnectionStatus) {
        if matches!(status, ConnectionStatus::Reconnecting(_) | ConnectionStatus::Connecting) {
            for r in self.rooms.values_mut() {
                r.typing_users.clear();
            }
        }
        self.connection = status;
        self.bump();
    }

    pub fn set_client_state(&mut self, cs: ClientState) {
        self.client_state = cs;
        self.bump();
    }

    pub fn apply_sync_complete(&mut self, sync: SyncComplete) -> Vec<NotificationAlert> {
        if sync.clear_state {
            self.rooms.clear();
            self.invites.clear();
            self.space_edges.clear();
            self.top_level_spaces.clear();
            self.muted_rooms.clear();
        }

        if let Some(push_rules) = sync.account_data.get("m.push_rules") {
            self.parse_muted_rooms_from_push_rules(&push_rules.content);
        }
        if let Some(el_settings) = sync.account_data.get("im.vector.web.settings") {
            self.parse_element_web_settings(&el_settings.content);
        }
        if let Some(rc_prefs) = sync.account_data.get("org.runechat.preferences") {
            self.parse_runechat_preferences(&rc_prefs.content);
        }

        if let Some(top) = sync.top_level_spaces {
            self.top_level_spaces = top;
        }
        for (space_id, edges) in sync.space_edges {
            self.space_edges.insert(space_id, edges);
        }

        for left_id in sync.left_rooms {
            self.rooms.remove(&left_id);
            self.invites.remove(&left_id);
            if self.selected_room_id.as_deref() == Some(left_id.as_str()) {
                self.selected_room_id = None;
            }
        }

        for inv in sync.invited_rooms {
            self.invites.insert(inv.room_id.clone(), inv);
        }

        let own_uid = self.client_state.user_id.clone();
        let live_sync = !sync.clear_state && !sync.catchup;
        let mut alerts = Vec::new();

        for (room_id, sroom) in sync.rooms {
            self.invites.remove(&room_id);
            let room_alerts = self.merge_sync_room(&room_id, sroom, &own_uid, live_sync);
            alerts.extend(room_alerts);
        }

        for (rid, r) in &mut self.rooms {
            r.is_muted = self.muted_rooms.contains(rid);
        }

        // Auto-select most recent room on first load if nothing selected
        if self.selected_room_id.is_none()
            && let Some(first) = self.visible_sidebar_rooms().first()
        {
            self.selected_room_id = Some(first.room_id.clone());
        }

        self.bump();
        alerts
    }

    /// Optimistically clears unread counters & flags for a room in local state.
    /// Returns `(had_marked_unread, had_famedly_marked_unread)` so the worker can clear
    /// the corresponding server account_data flags too.
    pub fn mark_room_read_local(&mut self, room_id: &str, event_id: Option<&str>) -> (bool, bool) {
        let Some(room) = self.rooms.get_mut(room_id) else {
            return (false, false);
        };
        let had_famedly = room
            .account_data
            .get("com.famedly.marked_unread")
            .and_then(|e| e.content.get("unread"))
            .and_then(Value::as_bool)
            == Some(true);
        let had_marked_unread = room.meta.marked_unread
            || room
                .account_data
                .get("m.marked_unread")
                .and_then(|e| e.content.get("unread"))
                .and_then(Value::as_bool)
                == Some(true);
        let changed = room.has_any_unread()
            || had_marked_unread
            || had_famedly
            || event_id.is_some_and(|e| room.fully_read_event_id.as_deref() != Some(e));
        room.meta.unread_messages = 0;
        room.meta.unread_notifications = 0;
        room.meta.unread_highlights = 0;
        room.meta.marked_unread = false;
        // Only hold a pending `marked_unread = false` override when we actually sent a
        // server clear — otherwise a later remote "Mark as Unread" would be swallowed!
        room.pending_marked_unread = if had_marked_unread || had_famedly {
            Some(false)
        } else {
            None
        };
        // Keep room.account_data in sync so subsequent delta syncs don't restore stale flags
        if room.account_data.contains_key("m.marked_unread") || had_marked_unread {
            room.account_data.insert(
                "m.marked_unread".to_owned(),
                AccountDataEvent {
                    user_id: self.client_state.user_id.clone(),
                    room_id: Some(room_id.to_owned()),
                    event_type: "m.marked_unread".to_owned(),
                    content: serde_json::json!({ "unread": false }),
                },
            );
        }
        if had_famedly {
            room.account_data.insert(
                "com.famedly.marked_unread".to_owned(),
                AccountDataEvent {
                    user_id: self.client_state.user_id.clone(),
                    room_id: Some(room_id.to_owned()),
                    event_type: "com.famedly.marked_unread".to_owned(),
                    content: serde_json::json!({ "unread": false }),
                },
            );
        }
        if let Some(eid) = event_id.filter(|s| !s.is_empty() && !s.starts_with('~')) {
            room.fully_read_event_id = Some(eid.to_owned());
            room.last_marked_read_event_id = Some(eid.to_owned());
            room.account_data.insert(
                "m.fully_read".to_owned(),
                AccountDataEvent {
                    user_id: self.client_state.user_id.clone(),
                    room_id: Some(room_id.to_owned()),
                    event_type: "m.fully_read".to_owned(),
                    content: serde_json::json!({ "event_id": eid }),
                },
            );
        }
        if changed {
            self.bump();
        }
        (had_marked_unread, had_famedly)
    }

    pub fn set_room_marked_unread_local(&mut self, room_id: &str, unread: bool) {
        let uid = self.client_state.user_id.clone();
        if let Some(room) = self.rooms.get_mut(room_id) {
            room.meta.marked_unread = unread;
            room.pending_marked_unread = Some(unread);
            room.account_data.insert(
                "m.marked_unread".to_owned(),
                AccountDataEvent {
                    user_id: uid.clone(),
                    room_id: Some(room_id.to_owned()),
                    event_type: "m.marked_unread".to_owned(),
                    content: serde_json::json!({ "unread": unread }),
                },
            );
            if room.account_data.contains_key("com.famedly.marked_unread") {
                room.account_data.insert(
                    "com.famedly.marked_unread".to_owned(),
                    AccountDataEvent {
                        user_id: uid,
                        room_id: Some(room_id.to_owned()),
                        event_type: "com.famedly.marked_unread".to_owned(),
                        content: serde_json::json!({ "unread": unread }),
                    },
                );
            }
            if unread {
                room.last_marked_read_event_id = None;
            }
            self.bump();
        }
    }

    pub fn record_marked_read_event_id(&mut self, room_id: &str, event_id: &str) {
        if let Some(room) = self.rooms.get_mut(room_id)
            && !event_id.is_empty()
            && !event_id.starts_with('~')
        {
            room.last_marked_read_event_id = Some(event_id.to_owned());
            room.fully_read_event_id = Some(event_id.to_owned());
        }
    }

    fn merge_sync_room(
        &mut self,
        room_id: &str,
        sroom: SyncRoom,
        own_uid: &str,
        live_sync: bool,
    ) -> Vec<NotificationAlert> {
        let is_selected = self.selected_room_id.as_deref() == Some(room_id);
        let notify_allowed = self.initialized && (!self.window_focused || !is_selected);

        let room = self.rooms.entry(room_id.to_owned()).or_insert_with(|| {
            RoomState::new(RoomMeta {
                room_id: room_id.to_owned(),
                ..Default::default()
            })
        });

        let prev_latest = room.latest_event_id().map(str::to_owned);
        let prev_sorting_ts = room.meta.sorting_timestamp;
        let has_meta = sroom.meta.is_some();
        let incoming_meta_marked_unread = sroom.meta.as_ref().map(|m| m.marked_unread);
        let dismiss_notifs = sroom.dismiss_notifications;
        if let Some(meta) = sroom.meta {
            let prev_dm = meta.dm_partner().and_then(BridgeKind::from_mxid_heuristic);
            room.meta = meta;
            if room.bridge.is_none() {
                room.bridge = prev_dm;
            }
        }

        if sroom.reset {
            room.timeline_order.clear();
            room.timeline_rowids.clear();
        }

        for (ev_type, by_sk) in sroom.state {
            let map = room.state_index.entry(ev_type).or_default();
            for (sk, rowid) in by_sk {
                map.insert(sk, rowid);
            }
        }

        let incoming_fully_read = sroom
            .account_data
            .get("m.fully_read")
            .and_then(|ev| ev.content.get("event_id"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let incoming_marked_unread = sroom
            .account_data
            .get("m.marked_unread")
            .or_else(|| sroom.account_data.get("com.famedly.marked_unread"))
            .and_then(|ev| ev.content.get("unread"))
            .and_then(Value::as_bool);
        for (ad_type, ad_ev) in sroom.account_data {
            room.account_data.insert(ad_type, ad_ev);
        }
        room.update_tags_from_account_data();
        if let Some(v) = incoming_marked_unread {
            room.meta.marked_unread = v;
        }

        // Reconcile pending local `marked_unread` toggle against actual incoming server
        // fields so stale syncs cannot flip it back before the server echoes our change.
        if let Some(pending) = room.pending_marked_unread {
            if incoming_marked_unread == Some(pending)
                || incoming_meta_marked_unread == Some(pending)
            {
                room.pending_marked_unread = None;
            } else {
                room.meta.marked_unread = pending;
            }
        }

        for ev in sroom.events {
            room.upsert_event(ev);
        }

        let timeline_changed = sroom.reset || !sroom.timeline.is_empty();
        let mut new_timeline_rowids: Vec<i64> = Vec::new();
        for tuple in sroom.timeline {
            if !room.timeline_rowids.contains(&tuple.event_rowid) {
                new_timeline_rowids.push(tuple.event_rowid);
            }
            room.insert_timeline_entry(tuple.timeline_rowid, tuple.event_rowid);
        }

        let mut own_read_receipt_events: Vec<String> = Vec::new();
        for (ev_id, recs) in sroom.receipts {
            if !own_uid.is_empty()
                && recs.iter().any(|r| {
                    r.user_id == own_uid
                        && matches!(r.receipt_type.as_str(), "m.read" | "m.read.private")
                })
            {
                own_read_receipt_events.push(ev_id.clone());
            }
            room.receipts.insert(ev_id, recs);
        }

        if timeline_changed || is_selected {
            room.rebuild_projection(own_uid);
        }

        // Reconcile unread state robustly across delta syncs, own receipts, and in-flight races:
        let new_latest = room.latest_event_id().map(str::to_owned);
        let advanced_to_new_event = (new_latest.is_some()
            && new_latest != prev_latest
            && new_latest != room.last_marked_read_event_id)
            || (room.meta.sorting_timestamp > prev_sorting_ts && room.has_numeric_unread());
        if advanced_to_new_event {
            room.last_marked_read_event_id = None;
        }

        let own_receipt_hit_latest = new_latest.as_deref().is_some_and(|lat| {
            own_read_receipt_events.iter().any(|e| e == lat)
                || incoming_fully_read.as_deref() == Some(lat)
        });
        let stale_after_local_mark = room.last_marked_read_event_id.is_some()
            && room.last_marked_read_event_id == new_latest;

        if (dismiss_notifs && !advanced_to_new_event)
            || (own_receipt_hit_latest && (!has_meta || !timeline_changed))
            || stale_after_local_mark
        {
            room.meta.unread_messages = 0;
            room.meta.unread_notifications = 0;
            room.meta.unread_highlights = 0;
            if own_receipt_hit_latest {
                room.last_marked_read_event_id = new_latest;
            }
        }

        // Collect desktop notifications if room isn't focused and isn't truly muted
        let is_truly_muted = self.muted_rooms.contains(room_id);
        let mut alerts = Vec::new();
        if self.notifications_enabled && notify_allowed && !is_truly_muted {
            let room_name = room.display_name();
            if !sroom.notifications.is_empty() {
                for n in sroom.notifications {
                    if let Some(ev) = room.events_by_rowid.get(&n.event_rowid)
                        && ev.sender != own_uid
                        && !ev.is_redacted()
                    {
                        let sender_name = room.resolve_member_name(&ev.sender);
                        let body = ev
                            .local_content
                            .as_ref()
                            .and_then(|l| l.preview_text.as_deref())
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| ev.body());
                        alerts.push(NotificationAlert {
                            event_id: ev.event_id.clone(),
                            room_id: room_id.to_owned(),
                            room_name: room_name.clone(),
                            sender_name,
                            body: truncate_preview(body, 140),
                            highlight: n.highlight,
                            sound: n.sound,
                        });
                    }
                }
            } else if live_sync
                && !sroom.reset
                && !dismiss_notifs
                && !own_receipt_hit_latest
                && room.has_numeric_unread()
                && room.meta.dm_partner().is_some()
                && !new_timeline_rowids.is_empty()
            {
                // Live-sync fallback for non-muted 1:1 DMs whose homeserver has a stale
                // `global.room` mentions-only rule (so `sroom.notifications` was empty).
                if let Some(ev) = new_timeline_rowids
                    .iter()
                    .rev()
                    .filter_map(|rid| room.events_by_rowid.get(rid))
                    .find(|ev| {
                        ev.sender != own_uid
                            && !ev.is_redacted()
                            && ev.relation_type.as_deref() != Some("m.replace")
                            && matches!(ev.effective_type(), "m.room.message" | "m.sticker")
                    })
                {
                    let sender_name = room.resolve_member_name(&ev.sender);
                    let body = ev
                        .local_content
                        .as_ref()
                        .and_then(|l| l.preview_text.as_deref())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| ev.body());
                    alerts.push(NotificationAlert {
                        event_id: ev.event_id.clone(),
                        room_id: room_id.to_owned(),
                        room_name,
                        sender_name,
                        body: truncate_preview(body, 140),
                        highlight: false,
                        sound: true,
                    });
                }
            }
        }

        // Also update open thread panel if new events belong to active thread
        if self.thread.open && self.thread.room_id == room_id && timeline_changed {
            self.refresh_open_thread_from_room();
        }

        alerts
    }

    pub fn apply_paginate(&mut self, room_id: &str, resp: PaginateResponse) {
        let own_uid = self.client_state.user_id.clone();
        if let Some(room) = self.rooms.get_mut(room_id) {
            for rel in resp.related_events {
                room.upsert_event(rel);
            }
            // `paginate` returns events newest-to-oldest; insert all with their timeline_rowid
            for ev in resp.events {
                let tid = ev.timeline_rowid;
                let eid = ev.rowid;
                room.upsert_event(ev);
                if tid != -1 && eid != 0 {
                    room.insert_timeline_entry(tid, eid);
                }
            }
            for (ev_id, recs) in resp.receipts {
                room.receipts.insert(ev_id, recs);
            }
            room.has_more_history = resp.has_more;
            room.loading_history = false;
            room.initial_paginated = true;
            room.rebuild_projection(&own_uid);
        }
        self.bump();
    }

    pub fn apply_room_state(&mut self, room_id: &str, events: Vec<MatrixEvent>) {
        let own_uid = self.client_state.user_id.clone();
        if let Some(room) = self.rooms.get_mut(room_id) {
            for ev in events {
                room.upsert_event(ev);
            }
            room.state_loaded = true;
            room.rebuild_projection(&own_uid);
        }
        self.bump();
    }

    pub fn apply_events_decrypted(&mut self, dec: EventsDecrypted) {
        let own_uid = self.client_state.user_id.clone();
        if let Some(room) = self.rooms.get_mut(&dec.room_id) {
            if dec.preview_event_rowid > 0 {
                room.meta.preview_event_rowid = dec.preview_event_rowid;
            }
            if dec.sorting_timestamp > 0 {
                room.meta.sorting_timestamp = dec.sorting_timestamp;
            }
            for ev in dec.events {
                room.upsert_event(ev);
            }
            room.rebuild_projection(&own_uid);
        }
        self.bump();
    }

    pub fn apply_typing(&mut self, typing: TypingData) {
        let own_uid = self.client_state.user_id.as_str();
        if let Some(room) = self.rooms.get_mut(&typing.room_id) {
            room.typing_users = typing
                .user_ids
                .into_iter()
                .filter(|u| u != own_uid)
                .collect();
        }
        self.bump();
    }

    pub fn apply_local_echo(&mut self, ev: MatrixEvent) {
        let room_id = ev.room_id.clone();
        let own_uid = self.client_state.user_id.clone();
        if let Some(room) = self.rooms.get_mut(&room_id) {
            let next_tid = room
                .timeline_order
                .last()
                .map(|(t, _)| t + 1)
                .unwrap_or(1);
            let rowid = ev.rowid;
            room.upsert_event(ev);
            if rowid != 0 {
                room.insert_timeline_entry(next_tid, rowid);
            }
            room.rebuild_projection(&own_uid);
        }
        self.bump();
    }

    pub fn apply_send_complete(&mut self, sc: SendComplete) {
        let room_id = sc.event.room_id.clone();
        let own_uid = self.client_state.user_id.clone();
        if let Some(room) = self.rooms.get_mut(&room_id) {
            room.upsert_event(sc.event);
            room.rebuild_projection(&own_uid);
        }
        self.bump();
    }

    pub fn apply_thread_pagination(
        &mut self,
        room_id: &str,
        root_event_id: &str,
        resp: ManualPaginationResponse,
    ) {
        if let Some(room) = self.rooms.get_mut(room_id) {
            for rel in resp.related_events {
                room.upsert_event(rel);
            }
            for ev in resp.events {
                room.upsert_event(ev);
            }
        }
        if self.thread.open
            && self.thread.room_id == room_id
            && self.thread.root_event_id == root_event_id
        {
            self.thread.next_batch = resp.next_batch.filter(|s| !s.is_empty());
            self.thread.loading = false;
            self.refresh_open_thread_from_room();
        }
        self.bump();
    }

    pub fn refresh_open_thread_from_room(&mut self) {
        if !self.thread.open {
            return;
        }
        let Some(room) = self.rooms.get(&self.thread.room_id) else {
            return;
        };
        let root_id = self.thread.root_event_id.as_str();
        let own_uid = self.client_state.user_id.as_str();
        let empty_counts = HashMap::new();
        let empty_polls = HashMap::new();
        let empty_ended = HashSet::new();
        let empty_receipts = HashMap::new();
        let empty_pinned = HashSet::new();

        let mut thread_events: Vec<&MatrixEvent> = room
            .events_by_rowid
            .values()
            .filter(|ev| {
                ev.event_id == root_id
                    || (ev.thread_root() == Some(root_id)
                        && ev.relation_type.as_deref() != Some("m.replace")
                        && ev.effective_type() != "m.reaction"
                        && ev.effective_type() != "m.room.redaction")
            })
            .collect();
        thread_events.sort_by_key(|ev| (ev.timestamp, ev.rowid));

        let today = chrono::Local::now().date_naive();
        let mut out = Vec::with_capacity(thread_events.len());
        let mut prev_sender: Option<String> = None;
        let mut prev_ts = 0;
        let mut prev_date = String::new();
        for ev in thread_events {
            let msg = room.project_single_event(
                ev,
                ev.timeline_rowid,
                own_uid,
                &empty_counts,
                &empty_polls,
                &empty_ended,
                &empty_receipts,
                &empty_pinned,
                prev_sender.as_deref(),
                prev_ts,
                &prev_date,
                today,
            );
            prev_date = msg.date_label.clone();
            prev_sender = Some(msg.sender.clone());
            prev_ts = msg.timestamp;
            out.push(msg);
        }
        self.thread.messages = out;
        self.thread.revision = self.thread.revision.wrapping_add(1);
    }

    pub fn apply_mentions_response(&mut self, resp: GetMentionsResponse) {
        let mut hits = Vec::with_capacity(resp.events.len());
        for ev in resp.events {
            let room_name = self
                .rooms
                .get(&ev.room_id)
                .map(RoomState::display_name)
                .unwrap_or_else(|| ev.room_id.clone());
            let sender_name = self
                .rooms
                .get(&ev.room_id)
                .map(|r| r.resolve_member_name(&ev.sender))
                .unwrap_or_else(|| ev.sender.clone());
            hits.push(MentionHit {
                room_id: ev.room_id.clone(),
                room_name,
                event_id: ev.event_id.clone(),
                sender_name,
                body: truncate_preview(ev.body(), 140),
                time_label: format_sidebar_time(ev.timestamp),
                timestamp: ev.timestamp,
            });
        }
        self.mentions.hits = hits;
        self.mentions.loading = false;
        self.bump();
    }

    pub fn apply_single_fetched_event(&mut self, ev: MatrixEvent) {
        let room_id = ev.room_id.clone();
        let own_uid = self.client_state.user_id.clone();
        if let Some(room) = self.rooms.get_mut(&room_id) {
            room.upsert_event(ev);
            room.rebuild_projection(&own_uid);
        }
        self.bump();
    }

    pub fn apply_search_results(&mut self, resp: ManualPaginationResponse, append: bool) {
        let mut hits = Vec::with_capacity(resp.events.len());
        for ev in resp.events {
            let room_name = self
                .rooms
                .get(&ev.room_id)
                .map(RoomState::display_name)
                .unwrap_or_else(|| ev.room_id.clone());
            let sender_name = self
                .rooms
                .get(&ev.room_id)
                .map(|r| r.resolve_member_name(&ev.sender))
                .unwrap_or_else(|| ev.sender.clone());
            hits.push(SearchHit {
                room_id: ev.room_id.clone(),
                room_name,
                event_id: ev.event_id.clone(),
                sender_name,
                body: truncate_preview(ev.body(), 140),
                time_label: format_sidebar_time(ev.timestamp),
                timestamp: ev.timestamp,
            });
        }
        if append {
            self.search.results.extend(hits);
        } else {
            self.search.results = hits;
        }
        self.search.next_batch = resp.next_batch.filter(|s| !s.is_empty());
        self.search.loading = false;
        self.bump();
    }

    /// Parses truly muted rooms from Matrix `m.push_rules`:
    /// Per Matrix spec (Element / gomuks), true room mutes live in `global.override`
    /// (`actions: []` or `"dont_notify"` matching `room_id`), whereas `global.room`
    /// rules with empty actions mean "Mentions & Keywords only" — NOT muted!
    fn parse_muted_rooms_from_push_rules(&mut self, content: &Value) {
        let mut muted = HashSet::new();
        if let Some(rules) = content
            .get("global")
            .and_then(|g| g.get("override"))
            .and_then(Value::as_array)
        {
            for rule in rules {
                if rule.get("enabled").and_then(Value::as_bool) != Some(true) {
                    continue;
                }
                let actions = rule.get("actions").and_then(Value::as_array);
                let is_dont_notify = actions.is_some_and(|a| {
                    !a.iter().any(|x| x.as_str() == Some("notify"))
                        && (a.is_empty() || a.iter().any(|x| x.as_str() == Some("dont_notify")))
                });
                if !is_dont_notify {
                    continue;
                }
                // Match ONLY whole-room mute rules: either a single room_id condition
                // (`event_match` without globs or Matrix 1.7+ `event_property_is`) or
                // no conditions with a `!room_id` rule_id. Compound rules (e.g. muting
                // one sender inside a room) must NOT mute the whole room!
                let conds = rule.get("conditions").and_then(Value::as_array);
                let matched_room = match conds {
                    Some(cs) if cs.len() == 1 => {
                        let c = &cs[0];
                        let kind = c.get("kind").and_then(Value::as_str);
                        let key = c.get("key").and_then(Value::as_str);
                        if kind == Some("event_match") && key == Some("room_id") {
                            c.get("pattern")
                                .and_then(Value::as_str)
                                .filter(|p| p.starts_with('!') && !p.contains('*') && !p.contains('?'))
                        } else if kind == Some("event_property_is") && key == Some("room_id") {
                            c.get("value")
                                .and_then(Value::as_str)
                                .filter(|v| v.starts_with('!'))
                        } else {
                            None
                        }
                    }
                    Some(cs) if !cs.is_empty() => None,
                    _ => rule
                        .get("rule_id")
                        .and_then(Value::as_str)
                        .filter(|id| id.starts_with('!')),
                };
                if let Some(rid) = matched_room {
                    muted.insert(rid.to_owned());
                }
            }
        }
        self.muted_rooms = muted;
    }

    fn is_tombstoned_hidden(&self, room: &RoomState) -> bool {
        let Some(tomb) = room.meta.tombstone.as_ref() else {
            return false;
        };
        if tomb.replacement_room.is_empty() {
            return false;
        }
        self.rooms.get(&tomb.replacement_room).is_some_and(|rep| {
            rep.meta
                .creation_content
                .as_ref()
                .and_then(|c| c.predecessor.as_ref())
                .is_some_and(|p| p.room_id == room.meta.room_id)
        })
    }

    /// Recursively collects all descendant room IDs belonging to a space.
    pub fn space_descendants(&self, space_id: &str) -> HashSet<String> {
        let mut out = HashSet::new();
        let mut stack = vec![space_id.to_owned()];
        let mut visited_spaces = HashSet::new();
        while let Some(sid) = stack.pop() {
            if !visited_spaces.insert(sid.clone()) {
                continue;
            }
            if let Some(edges) = self.space_edges.get(&sid) {
                for edge in edges {
                    out.insert(edge.child_id.clone());
                    if self.space_edges.contains_key(&edge.child_id) {
                        stack.push(edge.child_id.clone());
                    }
                }
            }
        }
        out
    }

    fn parse_element_web_settings(&mut self, content: &Value) {
        if content.is_object() {
            self.element_web_settings = content.clone();
        }
        let Some(section_map) = content
            .get("RoomList.CustomSectionData")
            .and_then(Value::as_object)
        else {
            return;
        };
        let ordered_tags: Vec<String> = content
            .get("RoomList.OrderedCustomSections")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();

        let mut folders: Vec<CustomFolder> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        for tag in ordered_tags {
            if let Some(obj) = section_map.get(&tag).and_then(Value::as_object) {
                let name = obj
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&tag)
                    .to_owned();
                let space_id = obj
                    .get("spaceId")
                    .and_then(Value::as_str)
                    .unwrap_or("home-space")
                    .to_owned();
                folders.push(CustomFolder {
                    tag: tag.clone(),
                    name,
                    space_id,
                });
                seen.insert(tag);
            }
        }
        for (tag, val) in section_map {
            if seen.contains(tag) {
                continue;
            }
            if let Some(obj) = val.as_object() {
                let name = obj
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(tag)
                    .to_owned();
                let space_id = obj
                    .get("spaceId")
                    .and_then(Value::as_str)
                    .unwrap_or("home-space")
                    .to_owned();
                folders.push(CustomFolder {
                    tag: tag.clone(),
                    name,
                    space_id,
                });
            }
        }
        self.custom_folders = folders;
    }

    fn parse_runechat_preferences(&mut self, content: &Value) {
        if let Some(arr) = content.get("hidden_spaces").and_then(Value::as_array) {
            self.hidden_spaces = arr
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
        }
        if let Some(arr) = content.get("collapsed_folders").and_then(Value::as_array) {
            self.collapsed_folders = arr
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
        }
        if let Some(v) = content.get("compact_mode").and_then(Value::as_bool) {
            self.compact_mode = v;
        }
        if let Some(v) = content.get("show_state_events").and_then(Value::as_bool) {
            self.show_state_events = v;
        }
        if let Some(v) = content.get("notifications_enabled").and_then(Value::as_bool) {
            self.notifications_enabled = v;
        }
        if let Some(v) = content.get("sidebar_width").and_then(Value::as_f64) {
            let w = v as f32;
            if w.is_finite() && (160.0..=520.0).contains(&w) {
                self.sidebar_width = Some(w.round());
            }
        }
        if let Some(s) = content.get("sidebar_sort").and_then(Value::as_str)
            && let Some(ord) = SidebarSortOrder::parse(s)
        {
            self.sidebar_sort = ord;
        }
    }

    /// Serializes updated `im.vector.web.settings` preserving all existing Element settings.
    pub fn build_element_web_settings_payload(&self) -> Value {
        let mut root = self
            .element_web_settings
            .as_object()
            .cloned()
            .unwrap_or_default();

        let mut section_data = serde_json::Map::new();
        let mut ordered: Vec<Value> = Vec::new();
        for f in &self.custom_folders {
            section_data.insert(
                f.tag.clone(),
                serde_json::json!({
                    "tag": f.tag,
                    "name": f.name,
                    "spaceId": f.space_id,
                }),
            );
            ordered.push(Value::String(f.tag.clone()));
        }
        ordered.push(Value::String("chats".to_owned()));

        root.insert(
            "RoomList.CustomSectionData".to_owned(),
            Value::Object(section_data),
        );
        root.insert(
            "RoomList.OrderedCustomSections".to_owned(),
            Value::Array(ordered),
        );
        Value::Object(root)
    }

    pub fn build_runechat_preferences_payload(&self) -> Value {
        let hidden: Vec<String> = self.hidden_spaces.iter().cloned().collect();
        let collapsed: Vec<String> = self.collapsed_folders.iter().cloned().collect();
        let mut obj = serde_json::json!({
            "hidden_spaces": hidden,
            "collapsed_folders": collapsed,
            "compact_mode": self.compact_mode,
            "show_state_events": self.show_state_events,
            "notifications_enabled": self.notifications_enabled,
            "sidebar_sort": self.sidebar_sort.as_str(),
        });
        if let Some(w) = self.sidebar_width
            && let Some(map) = obj.as_object_mut()
        {
            map.insert("sidebar_width".to_owned(), serde_json::json!(w.round()));
        }
        obj
    }

    /// Detects personal bridge filtering spaces (e.g. multiple WhatsApp accounts like `Personal` and `Work`)
    /// by checking spaces whose non-space children predominantly belong to a single `BridgeKind`.
    pub fn detect_bridge_spaces(&self) -> HashMap<String, (BridgeKind, BridgeAccount)> {
        let mut candidates_by_bridge: HashMap<BridgeKind, Vec<(String, String)>> = HashMap::new();
        for (space_id, edges) in &self.space_edges {
            let Some(space_room) = self.rooms.get(space_id) else {
                continue;
            };
            if !space_room.meta.is_space() {
                continue;
            }
            let mut total_children = 0usize;
            let mut counts: HashMap<BridgeKind, usize> = HashMap::new();
            for edge in edges {
                if let Some(child) = self.rooms.get(&edge.child_id)
                    && !child.meta.is_space()
                {
                    total_children += 1;
                    if let Some(b) = child.bridge.as_ref() {
                        *counts.entry(b.clone()).or_insert(0) += 1;
                    }
                }
            }
            if total_children == 0 {
                continue;
            }
            if let Some((dominant, dom_count)) = counts.into_iter().max_by_key(|(_, c)| *c)
                && dom_count > 0
                && dom_count * 2 >= total_children
            {
                let label = space_room.display_name();
                candidates_by_bridge
                    .entry(dominant)
                    .or_default()
                    .push((space_id.clone(), label));
            }
        }

        let mut out = HashMap::new();
        for (bridge, mut spaces) in candidates_by_bridge {
            spaces.sort_by(|a, b| {
                a.1.to_ascii_lowercase()
                    .cmp(&b.1.to_ascii_lowercase())
                    .then_with(|| a.0.cmp(&b.0))
            });
            let account_count = spaces.len();
            for (account_index, (space_id, label)) in spaces.into_iter().enumerate() {
                out.insert(
                    space_id.clone(),
                    (
                        bridge.clone(),
                        BridgeAccount {
                            space_id,
                            label,
                            account_index,
                            account_count,
                        },
                    ),
                );
            }
        }
        out
    }

    /// Maps each child `room_id` to its detected `(BridgeKind, BridgeAccount)` when it belongs
    /// to a bridge personal filtering space.
    pub fn room_bridge_accounts(&self) -> HashMap<String, (BridgeKind, BridgeAccount)> {
        let bridge_spaces = self.detect_bridge_spaces();
        if bridge_spaces.is_empty() {
            return HashMap::new();
        }
        // Sort space iteration deterministically so a room in multiple spaces picks stably
        let mut ordered: Vec<(&String, &(BridgeKind, BridgeAccount))> =
            bridge_spaces.iter().collect();
        ordered.sort_by(|a, b| {
            a.1.1
                .account_index
                .cmp(&b.1.1.account_index)
                .then_with(|| a.0.cmp(b.0))
        });
        let mut out = HashMap::new();
        for (sid, info) in ordered {
            if let Some(edges) = self.space_edges.get(sid) {
                for edge in edges {
                    out.entry(edge.child_id.clone())
                        .or_insert_with(|| info.clone());
                }
            }
        }
        out
    }

    pub fn bridge_account_for_room(&self, room_id: &str) -> Option<(BridgeKind, BridgeAccount)> {
        let bridge_spaces = self.detect_bridge_spaces();
        if bridge_spaces.is_empty() {
            return None;
        }
        let mut best: Option<(BridgeKind, BridgeAccount)> = None;
        for (sid, info) in bridge_spaces {
            if self
                .space_edges
                .get(&sid)
                .is_some_and(|edges| edges.iter().any(|e| e.child_id == room_id))
            {
                let replace = best
                    .as_ref()
                    .is_none_or(|cur| info.1.account_index < cur.1.account_index);
                if replace {
                    best = Some(info);
                }
            }
        }
        best
    }

    pub fn all_spaces(&self) -> Vec<SidebarSpaceRow> {
        let bridge_spaces = self.detect_bridge_spaces();
        let mut ids: Vec<String> = self.top_level_spaces.clone();
        for (rid, r) in &self.rooms {
            if r.meta.is_space() && !ids.contains(rid) {
                ids.push(rid.clone());
            }
        }
        ids.into_iter()
            .filter_map(|sid| {
                let r = self.rooms.get(&sid)?;
                let name = r.display_name();
                let desc = self.space_descendants(&sid);
                let mut notifs = 0;
                let mut highlights = 0;
                for cid in &desc {
                    if let Some(child) = self.rooms.get(cid)
                        && !self.is_tombstoned_hidden(child)
                    {
                        notifs += child.effective_badge_count();
                        if !child.is_muted {
                            highlights += child.meta.unread_highlights;
                        }
                    }
                }
                let bridge_account = bridge_spaces.get(&sid).cloned();
                Some(SidebarSpaceRow {
                    room_id: sid,
                    initials: initials_for(&name),
                    name,
                    avatar_mxc: r.meta.avatar.clone().filter(|s| s.starts_with("mxc://")),
                    unread_notifications: notifs,
                    unread_highlights: highlights,
                    bridge_account,
                })
            })
            .collect()
    }

    pub fn sidebar_spaces(&self) -> Vec<SidebarSpaceRow> {
        self.all_spaces()
            .into_iter()
            .filter(|sp| !self.hidden_spaces.contains(&sp.room_id))
            .collect()
    }

    pub fn sidebar_invites(&self) -> Vec<SidebarInviteRow> {
        let own_uid = self.client_state.user_id.as_str();
        let mut rows: Vec<SidebarInviteRow> = self
            .invites
            .values()
            .map(|inv| {
                let mut name = String::new();
                let mut inviter = String::new();
                let mut is_direct = false;
                for st in &inv.invite_state {
                    if st.event_type == "m.room.name"
                        && let Some(n) = st.content.get("name").and_then(Value::as_str)
                    {
                        name = n.to_owned();
                    }
                    if st.event_type == "m.room.member"
                        && st.state_key.as_deref() == Some(own_uid)
                    {
                        inviter = st.sender.clone();
                        if st.content.get("is_direct").and_then(Value::as_bool) == Some(true) {
                            is_direct = true;
                        }
                    }
                }
                if name.is_empty() {
                    name = if !inviter.is_empty() {
                        inviter.clone()
                    } else {
                        inv.room_id.clone()
                    };
                }
                SidebarInviteRow {
                    room_id: inv.room_id.clone(),
                    name,
                    inviter,
                    is_direct,
                }
            })
            .collect();
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        rows
    }

    pub fn visible_sidebar_rooms(&self) -> Vec<SidebarRoomRow> {
        let space_members = match &self.active_space {
            SpaceFilter::Space(sid) => Some(self.space_descendants(sid)),
            _ => None,
        };
        let filter_low = self.sidebar_filter.trim().to_ascii_lowercase();
        let today = chrono::Local::now().date_naive();
        let bridge_accounts = self.room_bridge_accounts();

        let mut rows: Vec<SidebarRoomRow> = self
            .rooms
            .values()
            .filter(|r| !r.meta.is_space() && !self.is_tombstoned_hidden(r))
            .filter(|r| match &self.active_space {
                SpaceFilter::Home => true,
                SpaceFilter::DirectMessages => r.meta.dm_partner().is_some(),
                SpaceFilter::Unread => r.has_badge_unread(),
                SpaceFilter::Space(_) => space_members
                    .as_ref()
                    .is_some_and(|set| set.contains(&r.meta.room_id)),
            })
            .filter_map(|r| {
                let name = r.display_name();
                if !filter_low.is_empty() && !name.to_ascii_lowercase().contains(&filter_low) {
                    return None;
                }
                let typing_text = if r.typing_users.is_empty() {
                    None
                } else if r.typing_users.len() == 1 {
                    Some(format!("{} is typing…", r.resolve_member_name(&r.typing_users[0])))
                } else {
                    Some(format!("{} people typing…", r.typing_users.len()))
                };
                let draft_preview = self
                    .drafts
                    .get(&r.meta.room_id)
                    .map(|d| d.trim())
                    .filter(|d| !d.is_empty())
                    .map(|d| truncate_preview(d, 56));
                let has_draft = draft_preview.is_some();
                let space_bridge = bridge_accounts.get(&r.meta.room_id);
                let effective_bridge = r
                    .bridge
                    .clone()
                    .or_else(|| space_bridge.map(|(b, _)| b.clone()));
                let bridge_account = space_bridge
                    .filter(|(b, _)| effective_bridge.as_ref() == Some(b))
                    .map(|(_, acc)| acc.clone());
                Some(SidebarRoomRow {
                    room_id: r.meta.room_id.clone(),
                    name,
                    avatar_mxc: r.meta.avatar.clone().filter(|s| s.starts_with("mxc://")),
                    is_dm: r.meta.dm_partner().is_some(),
                    is_favourite: r.is_favourite,
                    is_low_priority: r.is_low_priority,
                    custom_tags: r.custom_tags.iter().cloned().collect(),
                    is_encrypted: r.meta.is_encrypted(),
                    is_muted: r.is_muted,
                    bridge: effective_bridge,
                    bridge_account,
                    preview: r.preview_line(),
                    preview_reaction: r.latest_preview_reaction(&self.client_state.user_id),
                    time_label: format_sidebar_time_with_today(r.meta.sorting_timestamp, today),
                    sorting_timestamp: r.meta.sorting_timestamp,
                    unread_messages: r.meta.unread_messages,
                    unread_notifications: r.meta.unread_notifications,
                    unread_highlights: r.meta.unread_highlights,
                    marked_unread: r.meta.marked_unread,
                    typing_text,
                    has_draft,
                    draft_preview,
                })
            })
            .collect();

        let sort = self.sidebar_sort;
        rows.sort_by(|a, b| {
            b.is_favourite
                .cmp(&a.is_favourite)
                .then_with(|| a.is_low_priority.cmp(&b.is_low_priority))
                .then_with(|| compare_sidebar_rows(a, b, sort))
        });
        rows
    }

    /// Builds the structured, collapsible folder-grouped sidebar list (Element-compatible!).
    /// When filtering by text, returns flat room rows for instant search clarity.
    pub fn visible_sidebar_entries(&self) -> Vec<SidebarListEntry> {
        let mut all_rooms = self.visible_sidebar_rooms();
        if !self.sidebar_filter.trim().is_empty()
            || matches!(self.active_space, SpaceFilter::Unread)
        {
            let sort = self.sidebar_sort;
            all_rooms.sort_by(|a, b| compare_sidebar_rows(a, b, sort));
            return all_rooms.into_iter().map(SidebarListEntry::Room).collect();
        }

        let mut entries: Vec<SidebarListEntry> = Vec::with_capacity(all_rooms.len() + 10);
        let mut placed: HashSet<String> = HashSet::new();

        // 1. Favourites folder (if any)
        let sort = self.sidebar_sort;
        let mut favs: Vec<SidebarRoomRow> = all_rooms
            .iter()
            .filter(|r| r.is_favourite)
            .cloned()
            .collect();
        favs.sort_by(|a, b| compare_sidebar_rows(a, b, sort));
        if !favs.is_empty() {
            let folder_id = "builtin:favourites".to_owned();
            let collapsed = self.collapsed_folders.contains(&folder_id);
            let (notifs, hls) = sum_unreads(&favs);
            entries.push(SidebarListEntry::FolderHeader {
                id: folder_id,
                name: "Favourites".to_owned(),
                count: favs.len(),
                unread_notifications: notifs,
                unread_highlights: hls,
                collapsed,
                is_custom: false,
                icon: FolderIcon::Favourites,
            });
            for r in favs {
                placed.insert(r.room_id.clone());
                if !collapsed {
                    entries.push(SidebarListEntry::Room(r));
                }
            }
        }

        // 2. Custom Element folders (e.g., Work, Family, etc.)
        let active_space_key = match &self.active_space {
            SpaceFilter::Space(sid) => sid.as_str(),
            _ => "home-space",
        };
        for folder in &self.custom_folders {
            // Show home-space folders in Home/DM, or space-specific folders inside that space
            let matches_space = folder.space_id == "home-space"
                || folder.space_id.is_empty()
                || folder.space_id == active_space_key;
            if !matches_space {
                continue;
            }
            let mut members: Vec<SidebarRoomRow> = all_rooms
                .iter()
                .filter(|r| r.custom_tags.iter().any(|t| t == &folder.tag))
                .cloned()
                .collect();
            members.sort_by(|a, b| compare_sidebar_rows(a, b, sort));
            let collapsed = self.collapsed_folders.contains(&folder.tag);
            let (notifs, hls) = sum_unreads(&members);
            entries.push(SidebarListEntry::FolderHeader {
                id: folder.tag.clone(),
                name: folder.name.clone(),
                count: members.len(),
                unread_notifications: notifs,
                unread_highlights: hls,
                collapsed,
                is_custom: true,
                icon: FolderIcon::Custom,
            });
            for r in members {
                placed.insert(r.room_id.clone());
                if !collapsed {
                    entries.push(SidebarListEntry::Room(r));
                }
            }
        }

        // 3. Remaining normal chats
        let mut normal: Vec<SidebarRoomRow> = all_rooms
            .iter()
            .filter(|r| !placed.contains(&r.room_id) && !r.is_low_priority)
            .cloned()
            .collect();
        normal.sort_by(|a, b| compare_sidebar_rows(a, b, sort));

        let show_chats_header = !self.custom_folders.is_empty() || !placed.is_empty();
        if !normal.is_empty() {
            let folder_id = "builtin:chats".to_owned();
            let collapsed = show_chats_header && self.collapsed_folders.contains(&folder_id);
            if show_chats_header {
                let (notifs, hls) = sum_unreads(&normal);
                entries.push(SidebarListEntry::FolderHeader {
                    id: folder_id,
                    name: "Chats".to_owned(),
                    count: normal.len(),
                    unread_notifications: notifs,
                    unread_highlights: hls,
                    collapsed,
                    is_custom: false,
                    icon: FolderIcon::Chats,
                });
            }
            if !collapsed {
                for r in normal {
                    entries.push(SidebarListEntry::Room(r));
                }
            }
        }

        // 4. Low priority folder (if any)
        let mut low: Vec<SidebarRoomRow> = all_rooms
            .iter()
            .filter(|r| !placed.contains(&r.room_id) && r.is_low_priority)
            .cloned()
            .collect();
        low.sort_by(|a, b| compare_sidebar_rows(a, b, sort));
        if !low.is_empty() {
            let folder_id = "builtin:lowpriority".to_owned();
            let collapsed = self.collapsed_folders.contains(&folder_id);
            let (notifs, hls) = sum_unreads(&low);
            entries.push(SidebarListEntry::FolderHeader {
                id: folder_id,
                name: "Low Priority".to_owned(),
                count: low.len(),
                unread_notifications: notifs,
                unread_highlights: hls,
                collapsed,
                is_custom: false,
                icon: FolderIcon::LowPriority,
            });
            if !collapsed {
                for r in low {
                    entries.push(SidebarListEntry::Room(r));
                }
            }
        }

        entries
    }

    pub fn quick_switcher_matches(&self) -> Vec<QuickSwitchItem> {
        let q = self.switcher.query.trim().to_ascii_lowercase();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let mut items: Vec<QuickSwitchItem> = self
            .rooms
            .values()
            .filter(|r| !self.is_tombstoned_hidden(r))
            .filter_map(|r| {
                let name = r.display_name();
                let name_low = name.to_ascii_lowercase();
                let alias_low = r
                    .meta
                    .canonical_alias
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                // Compact recency bonus (0..=40_000) decaying over ~30 days
                let age_hours = ((now_ms - r.meta.sorting_timestamp).max(0) / 3_600_000).min(720);
                let recency = ((720 - age_hours) * 55).clamp(0, 40_000);
                let unread_tier = if r.meta.unread_highlights > 0 && !r.is_muted {
                    300_000
                } else if r.meta.unread_notifications > 0 && !r.is_muted {
                    200_000
                } else if r.meta.marked_unread || (r.meta.unread_messages > 0 && !r.is_muted) {
                    100_000
                } else {
                    0
                };
                let score = if q.is_empty() {
                    unread_tier + recency + if r.is_favourite { 20_000 } else { 0 }
                } else if name_low == q {
                    2_000_000 + unread_tier / 4 + recency
                } else if name_low.starts_with(&q) {
                    1_200_000 + unread_tier / 4 + recency
                } else if word_prefix_match(&q, &name_low) {
                    900_000 + unread_tier / 4 + recency
                } else if name_low.contains(&q) || alias_low.contains(&q) {
                    600_000 + unread_tier / 4 + recency
                } else if fuzzy_subsequence(&q, &name_low) {
                    300_000 + unread_tier / 4 + recency
                } else {
                    return None;
                };
                let subtitle = if r.meta.is_space() {
                    "Space".to_owned()
                } else if let Some(b) = &r.bridge {
                    format!("{} · {}", b.label(), if r.meta.dm_partner().is_some() { "DM" } else { "Room" })
                } else if r.meta.dm_partner().is_some() {
                    "Direct Message".to_owned()
                } else {
                    r.meta
                        .canonical_alias
                        .clone()
                        .unwrap_or_else(|| "Room".to_owned())
                };
                Some(QuickSwitchItem {
                    room_id: r.meta.room_id.clone(),
                    name,
                    subtitle,
                    is_dm: r.meta.dm_partner().is_some(),
                    is_space: r.meta.is_space(),
                    bridge: r.bridge.clone(),
                    unread: r.effective_badge_count(),
                    highlights: if r.is_muted { 0 } else { r.meta.unread_highlights },
                    score,
                })
            })
            .collect();
        items.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.name.cmp(&b.name)));
        items.truncate(24);
        items
    }

    pub fn selected_room(&self) -> Option<&RoomState> {
        self.selected_room_id
            .as_deref()
            .and_then(|id| self.rooms.get(id))
    }

    pub fn selected_room_mut(&mut self) -> Option<&mut RoomState> {
        let id = self.selected_room_id.clone()?;
        self.rooms.get_mut(&id)
    }

    pub fn total_unread_highlights(&self) -> i64 {
        self.rooms
            .values()
            .filter(|r| !r.meta.is_space() && !r.is_muted && !self.is_tombstoned_hidden(r))
            .map(|r| r.meta.unread_highlights)
            .sum()
    }

    pub fn find_existing_dm_room(&self, user_id: &str) -> Option<String> {
        self.rooms
            .values()
            .filter(|r| !r.meta.is_space() && !self.is_tombstoned_hidden(r))
            .filter(|r| r.meta.dm_partner() == Some(user_id))
            .max_by_key(|r| r.meta.sorting_timestamp)
            .map(|r| r.meta.room_id.clone())
    }

    pub fn total_unread_notifications(&self) -> i64 {
        self.rooms
            .values()
            .filter(|r| !r.meta.is_space() && !self.is_tombstoned_hidden(r))
            .map(RoomState::effective_badge_count)
            .sum()
    }
}

fn compare_sidebar_rows(
    a: &SidebarRoomRow,
    b: &SidebarRoomRow,
    sort: SidebarSortOrder,
) -> std::cmp::Ordering {
    match sort {
        SidebarSortOrder::UnreadFirst => b
            .has_badge_unread()
            .cmp(&a.has_badge_unread())
            .then_with(|| b.sorting_timestamp.cmp(&a.sorting_timestamp))
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            }),
        SidebarSortOrder::RecentActivity => b
            .sorting_timestamp
            .cmp(&a.sorting_timestamp)
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            }),
        SidebarSortOrder::Alphabetical => a
            .name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| b.sorting_timestamp.cmp(&a.sorting_timestamp)),
    }
}

fn sum_unreads(rows: &[SidebarRoomRow]) -> (i64, i64) {
    let mut notifs = 0;
    let mut hls = 0;
    for r in rows {
        notifs += r.effective_badge_count();
        if !r.is_muted {
            hls += r.unread_highlights;
        }
    }
    (notifs, hls)
}

fn truncate_preview(s: &str, max_chars: usize) -> String {
    let one_line: String = s
        .chars()
        .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
        .collect();
    let trimmed = one_line.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_owned()
    } else {
        let cut: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}

fn word_prefix_match(needle: &str, haystack: &str) -> bool {
    haystack
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w.starts_with(needle))
}

fn fuzzy_subsequence(needle: &str, haystack: &str) -> bool {
    let mut n_iter = needle.chars();
    let mut current = match n_iter.next() {
        Some(c) => c,
        None => return true,
    };
    for hc in haystack.chars() {
        if hc == current {
            match n_iter.next() {
                Some(next) => current = next,
                None => return true,
            }
        }
    }
    false
}
