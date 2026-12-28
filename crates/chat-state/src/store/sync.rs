// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::{HashMap, HashSet};

use gomuks_client::{
    EventsDecrypted, GetMentionsResponse, ManualPaginationResponse, MatrixEvent, PaginateResponse,
    RoomMeta, SendComplete, SyncComplete, SyncRoom, TypingData,
};
use serde_json::Value;

use super::{ChatState, RoomState, truncate_preview};
use crate::bridge::BridgeKind;
use crate::model::*;

impl ChatState {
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
        let clear_state = sync.clear_state;
        let catchup = sync.catchup;
        let mut alerts = Vec::new();

        for (room_id, sroom) in sync.rooms {
            self.invites.remove(&room_id);
            let room_alerts =
                self.merge_sync_room(&room_id, sroom, &own_uid, clear_state, catchup);
            alerts.extend(room_alerts);
        }

        for (rid, r) in &mut self.rooms {
            r.is_muted = self.muted_rooms.contains(rid);
        }

        self.recompute_bridge_space_caches();

        // Clear dangling selection if `clear_state` dropped the previously selected room
        if clear_state
            && self
                .selected_room_id
                .as_ref()
                .is_some_and(|id| !self.rooms.contains_key(id))
        {
            self.selected_room_id = None;
        }

        // Auto-select most recent room on first load if nothing selected
        if self.selected_room_id.is_none()
            && let Some(first) = self.visible_sidebar_rooms().first()
        {
            let first_id = first.room_id.clone();
            self.selected_room_id = Some(first_id.clone());
            self.ensure_room_projected(&first_id);
        }

        self.bump();
        alerts
    }

    fn merge_sync_room(
        &mut self,
        room_id: &str,
        sroom: SyncRoom,
        own_uid: &str,
        clear_state: bool,
        catchup: bool,
    ) -> Vec<NotificationAlert> {
        let live_sync = !clear_state && !catchup;
        let is_selected = self.selected_room_id.as_deref() == Some(room_id);
        let notify_allowed = !clear_state && self.initialized && (!self.window_focused || !is_selected);

        let room = self.rooms.entry(room_id.to_owned()).or_insert_with(|| {
            RoomState::new(RoomMeta {
                room_id: room_id.to_owned(),
                ..Default::default()
            })
        });

        let prev_latest = room.latest_event_id().map(str::to_owned);
        let prev_sorting_ts = room.meta.sorting_timestamp;
        let prev_preview_rowid = room.meta.preview_event_rowid;
        let has_meta = sroom.meta.is_some();
        let incoming_meta_marked_unread = sroom.meta.as_ref().map(|m| m.marked_unread);
        let dismiss_notifs = sroom.dismiss_notifications;
        if let Some(meta) = sroom.meta {
            let prev_dm = meta.dm_partner().and_then(BridgeKind::from_mxid_heuristic);
            if room.meta.preview_event_rowid != meta.preview_event_rowid {
                room.cached_preview_reaction = None;
            }
            room.meta = meta;
            if room.bridge.is_none() {
                room.bridge = prev_dm;
            }
        }

        if sroom.reset {
            room.timeline_order.clear();
            room.timeline_rowids.clear();
            room.has_more_history = true;
            if sroom.timeline.len() < 20 {
                room.initial_paginated = false;
            }
            room.prefix_revision = room.prefix_revision.wrapping_add(1);
            room.projection_dirty = true;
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
                        && matches!(r.receipt_type.as_str(), "" | "m.read" | "m.read.private")
                })
            {
                own_read_receipt_events.push(ev_id.clone());
            }
            room.upsert_receipts(ev_id, recs);
        }

        if is_selected && room.projection_dirty {
            room.rebuild_projection(own_uid);
        }
        room.refresh_preview_reaction(own_uid);

        // Reconcile unread state robustly across delta syncs, own receipts, and in-flight races:
        let new_latest = room.latest_event_id().map(str::to_owned);
        let advanced_to_new_event = (new_latest.is_some()
            && new_latest != prev_latest
            && new_latest != room.last_marked_read_event_id)
            || (room.meta.preview_event_rowid > prev_preview_rowid && room.has_numeric_unread())
            || (room.meta.sorting_timestamp > prev_sorting_ts && room.has_numeric_unread());
        if advanced_to_new_event {
            room.last_marked_read_event_id = None;
        }

        let own_receipt_hit_latest = new_latest.as_deref().is_some_and(|lat| {
            own_read_receipt_events.iter().any(|e| e == lat)
                || incoming_fully_read.as_deref() == Some(lat)
        });
        let latest_covers_preview = room.meta.preview_event_rowid == 0
            || room.events_by_rowid.contains_key(&room.meta.preview_event_rowid);
        let stale_after_local_mark = room.last_marked_read_event_id.is_some()
            && room.last_marked_read_event_id == new_latest;

        if (dismiss_notifs && !advanced_to_new_event)
            || (own_receipt_hit_latest && (!has_meta || !timeline_changed || latest_covers_preview))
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
                let mut room_notifs = Vec::new();
                for n in sroom.notifications {
                    if let Some(ev) = room.events_by_rowid.get(&n.event_rowid)
                        && ev.sender != own_uid
                        && !ev.is_redacted()
                    {
                        let sender_name = room.resolve_member_name(&ev.sender);
                        let body = if ev.decryption_err().is_some()
                            || (ev.is_encrypted_envelope() && ev.decrypted.is_none())
                        {
                            "Encrypted message"
                        } else {
                            ev.local_content
                                .as_ref()
                                .and_then(|l| l.preview_text.as_deref())
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| ev.body())
                        };
                        room_notifs.push(NotificationAlert {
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
                if catchup {
                    // During catchup after an outage, emit at most the latest notification
                    // per room so reconnecting doesn't burst dozens of popups for one chat.
                    if let Some(latest) = room_notifs.pop() {
                        alerts.push(latest);
                    }
                } else {
                    alerts.extend(room_notifs);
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
                room.upsert_receipts(ev_id, recs);
            }
            room.has_more_history = resp.has_more;
            room.loading_history = false;
            room.initial_paginated = true;
            room.rebuild_projection(&own_uid);
            room.refresh_preview_reaction(&own_uid);
        }
        self.bump();
    }

    pub fn apply_room_state(&mut self, room_id: &str, events: Vec<MatrixEvent>) {
        let own_uid = self.client_state.user_id.clone();
        let mut bridge_changed = false;
        if let Some(room) = self.rooms.get_mut(room_id) {
            let prev_bridge = room.bridge.clone();
            for ev in events {
                room.upsert_event(ev);
            }
            bridge_changed = room.bridge != prev_bridge;
            room.state_loaded = true;
            room.rebuild_projection(&own_uid);
            room.refresh_preview_reaction(&own_uid);
        }
        if bridge_changed {
            self.recompute_bridge_space_caches();
        }
        self.bump();
    }

    pub fn apply_events_decrypted(&mut self, dec: EventsDecrypted) {
        let own_uid = self.client_state.user_id.clone();
        let is_selected = self.selected_room_id.as_deref() == Some(dec.room_id.as_str());
        if let Some(room) = self.rooms.get_mut(&dec.room_id) {
            if dec.preview_event_rowid > 0 {
                room.meta.preview_event_rowid = dec.preview_event_rowid;
                room.cached_preview_reaction = None;
            }
            if dec.sorting_timestamp > 0 {
                room.meta.sorting_timestamp = dec.sorting_timestamp;
            }
            for ev in dec.events {
                room.upsert_event(ev);
            }
            if is_selected {
                room.rebuild_projection(&own_uid);
            }
            room.refresh_preview_reaction(&own_uid);
        }
        if self.thread.open && self.thread.room_id == dec.room_id {
            self.refresh_open_thread_from_room();
        }
        self.bump();
    }

    pub fn apply_typing(&mut self, typing: TypingData) -> bool {
        let own_uid = self.client_state.user_id.as_str();
        if let Some(room) = self.rooms.get_mut(&typing.room_id) {
            let next: Vec<String> = typing
                .user_ids
                .into_iter()
                .filter(|u| u != own_uid)
                .collect();
            if room.typing_users == next {
                return false;
            }
            room.typing_users = next;
            self.bump();
            return true;
        }
        false
    }

    pub fn apply_local_echo(&mut self, ev: MatrixEvent) {
        self.apply_local_echo_batch(vec![ev]);
    }

    /// Inserts one or more local-echo events atomically into their room timelines so
    /// multi-attachment / photo-album / file-bundle batches render in their final layout
    /// on the very first frame without intermediate 1-up -> 2-up -> N-up jumps.
    pub fn apply_local_echo_batch(&mut self, events: Vec<MatrixEvent>) {
        if events.is_empty() {
            return;
        }
        let own_uid = self.client_state.user_id.clone();
        let mut touched_rooms: Vec<String> = Vec::new();
        for ev in events {
            let room_id = ev.room_id.clone();
            if let Some(room) = self.rooms.get_mut(&room_id) {
                let canonical_rowid = room.upsert_event(ev);
                if canonical_rowid != 0 && !room.timeline_rowids.contains(&canonical_rowid) {
                    let next_tid = room.next_local_echo_tid();
                    room.insert_timeline_entry(next_tid, canonical_rowid);
                }
                if !touched_rooms.iter().any(|r| r == &room_id) {
                    touched_rooms.push(room_id);
                }
            }
        }
        let mut refresh_thread = false;
        for room_id in &touched_rooms {
            if let Some(room) = self.rooms.get_mut(room_id) {
                room.rebuild_projection(&own_uid);
            }
            if self.thread.open && self.thread.room_id == *room_id {
                refresh_thread = true;
            }
        }
        if refresh_thread {
            self.refresh_open_thread_from_room();
        }
        if !touched_rooms.is_empty() {
            self.bump();
        }
    }

    pub fn apply_send_complete(&mut self, sc: SendComplete) {
        let room_id = sc.event.room_id.clone();
        let sc_tid = sc.event.timeline_rowid;
        let own_uid = self.client_state.user_id.clone();
        if let Some(room) = self.rooms.get_mut(&room_id) {
            let canonical_rowid = room.upsert_event(sc.event);
            if canonical_rowid != 0 && sc_tid > 0 {
                room.insert_timeline_entry(sc_tid, canonical_rowid);
            }
            room.rebuild_projection(&own_uid);
        }
        if self.thread.open && self.thread.room_id == room_id {
            self.refresh_open_thread_from_room();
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
        for (idx, ev) in thread_events.into_iter().enumerate() {
            let msg = room.project_single_event(
                ev,
                ev.timeline_rowid,
                own_uid,
                &empty_counts,
                &empty_polls,
                &empty_ended,
                &empty_receipts,
                &empty_pinned,
                if idx <= 1 { None } else { prev_sender.as_deref() },
                prev_ts,
                &prev_date,
                today,
            );
            prev_date = msg.date_label.clone();
            if idx == 0 || matches!(msg.kind, MessageKind::StateSummary | MessageKind::CallNotice) {
                prev_sender = None;
            } else {
                prev_sender = Some(msg.sender.clone());
                prev_ts = msg.timestamp;
            }
            out.push(msg);
        }
        if out.len() > 2 {
            let mut replies = out.split_off(1);
            super::projection::collapse_media_bundles(&mut replies);
            out.extend(replies);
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
}
