// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use chat_state::{MessageKind, StagedAttachment, strip_bridge_suffix};
use gomuks_client::EncryptedFileKeys;
use rune::{OverlayPlacement, Tx};

use super::types::{
    BUBBLE_PEEK_WAKE, BubbleCardMode, BubblePeekKind, BubblePeekSnapshot, MAX_CARD_MESSAGES,
};
use super::{
    CARD_SURFACE_H, CARD_SURFACE_W, MENU_SURFACE_H, MENU_SURFACE_W, compute_card_outside_area,
    compute_rail_pos, rail_stack_height,
};
use crate::state::{UiAction, UiState};

impl UiState {
    pub fn should_suppress_os_notification(&self, room_id: &str) -> bool {
        if self.bubbles.overlays_unsupported() {
            return false;
        }
        if self.bubbles.expanded_room_id.as_deref() == Some(room_id) && self.bubbles.card_visible {
            return true;
        }
        self.bubbles.settings.suppress_os_notifications
            && self.bubbles.is_pinned(room_id)
            && self.bubbles.should_show_rail(self.chat.window_focused)
    }

    /// Inspects newly arrived live-sync room updates to trigger live peek pills,
    /// promote overflowed bubbles, and keep the expanded PiP card scrolled/marked read.
    /// Returns an optional `(room_id, event_id, clear_mu, clear_famedly)` if the expanded
    /// PiP card is actively reading at the bottom and should send a read receipt.
    pub fn handle_live_sync_for_bubbles(
        &mut self,
        updated_rooms: &[String],
        tx: &mut Tx,
    ) -> Option<(String, String, bool, bool)> {
        if self.bubbles.settings.pinned_rooms.is_empty() || updated_rooms.is_empty() {
            return None;
        }
        let now = Instant::now();
        let rail_visible = self.bubbles.should_show_rail(self.chat.window_focused);
        let any_card_open = self.bubbles.expanded_room_id.is_some()
            || self.bubbles.context_menu_room_id.is_some();
        let own_uid = self.chat.client_state.user_id.clone();

        let mut auto_mark: Option<(String, String, bool, bool)> = None;
        let mut promoted = false;
        let mut peek_added = false;

        for rid in updated_rooms {
            if !self.bubbles.is_pinned(rid) {
                continue;
            }
            // Keep expanded room's projected timeline fresh even if not selected in main window.
            let is_expanded = self.bubbles.expanded_room_id.as_deref() == Some(rid.as_str());
            if is_expanded {
                self.chat.ensure_room_projected(rid);
                if !self.bubbles.card_scrolled_up {
                    self.bubbles.scroll_bottom_gen =
                        self.bubbles.scroll_bottom_gen.wrapping_add(1);
                    if self.bubbles.card_focused
                        && let Some(ev_id) = self
                            .chat
                            .rooms
                            .get(rid)
                            .filter(|r| r.has_numeric_unread())
                            .and_then(|r| r.latest_event_id().map(str::to_owned))
                    {
                        let (clear_mu, clear_famedly) =
                            self.chat.mark_room_read_local(rid, Some(&ev_id));
                        self.sync_window_title(tx);
                        auto_mark = Some((rid.clone(), ev_id, clear_mu, clear_famedly));
                    }
                }
                continue;
            }

            // Skip peeks when main window is focused on this exact room, or rail hidden,
            // or a PiP card is already open (unread badge still pops cleanly on the rail!).
            let focused_same_room =
                self.chat.window_focused && self.chat.selected_room_id.as_deref() == Some(rid.as_str());
            if !rail_visible || any_card_open || focused_same_room {
                continue;
            }

            if self.chat.rooms.get(rid).is_none_or(|r| r.is_muted) {
                continue;
            }
            // Background rooms are projected lazily -> ensure projection before peeking.
            self.chat.ensure_room_projected(rid);
            let Some(room) = self.chat.rooms.get(rid) else {
                continue;
            };

            // Find the newest non-own, non-redacted timeline message/reaction.
            let Some(last_msg) = room.projected.iter().rev().find(|m| {
                !m.is_own
                    && !matches!(m.kind, MessageKind::Redacted | MessageKind::StateSummary)
                    && m.sender != own_uid
            }) else {
                continue;
            };

            let (kind, preview_body) = build_peek_preview(last_msg);
            let is_group = room.meta.dm_partner().is_none();
            let sender_name = strip_bridge_suffix(&last_msg.sender_name, room.bridge.as_ref()).to_owned();
            let sender_seed = last_msg.sender.clone();
            let time_label = last_msg.time_label.clone();
            let event_id = last_msg.event_id.clone();
            let highlight = room.meta.unread_highlights > 0;

            if self.bubbles.promote_if_overflowed(rid) {
                promoted = true;
            }
            self.bubbles.push_peek(
                BubblePeekSnapshot {
                    room_id: rid.clone(),
                    event_id,
                    sender_name,
                    sender_seed,
                    is_group,
                    body: preview_body,
                    kind,
                    time_label,
                    highlight,
                    burst_count: 1,
                },
                now,
            );
            peek_added = true;
        }

        if promoted {
            self.persist_bubble_settings(true);
        }
        if peek_added && let Some(delay) = self.bubbles.next_wake_delay(now) {
            tx.wake_after_key(BUBBLE_PEEK_WAKE, delay);
        }
        if peek_added || auto_mark.is_some() {
            self.bubbles.bump();
        }
        auto_mark
    }

    pub fn send_bubble_message(&mut self, room_id: &str, text_raw: String) {
        let trimmed = text_raw.trim().to_owned();
        if trimmed.is_empty() {
            return;
        }
        let reply_to = self.bubbles.reply_to.take().map(|(eid, _, _)| eid);
        self.bubbles.quick_emoji_open = false;
        self.chat.drafts.remove(room_id);
        self.emit(UiAction::SaveDrafts {
            drafts: self.chat.drafts.clone(),
        });
        self.bubbles.composer_reset_gen = self.bubbles.composer_reset_gen.wrapping_add(1);
        self.bubbles.scroll_bottom_gen = self.bubbles.scroll_bottom_gen.wrapping_add(1);
        self.bubbles.card_scrolled_up = false;

        // Replying in the PiP card naturally marks the room read!
        if self
            .chat
            .rooms
            .get(room_id)
            .is_some_and(|r| r.has_any_unread())
        {
            self.mark_room_read(room_id, None);
        }

        self.emit(UiAction::SendMessage {
            room_id: room_id.to_owned(),
            text: trimmed,
            reply_to,
            edit_event_id: None,
            thread_root: None,
            mentions: None,
            attachments: Vec::new(),
        });
        if self
            .last_typing_sent
            .as_ref()
            .is_some_and(|(rid, _)| rid == room_id)
        {
            self.last_typing_sent = None;
        }
        self.emit(UiAction::SetTyping {
            room_id: room_id.to_owned(),
            active: false,
        });
        self.bubbles.bump();
        self.sync_bubble_overlays(true);
    }

    pub fn send_bubble_pasted_image(&mut self, room_id: &str, png_bytes: Vec<u8>, w: u32, h: u32) {
        let id = self.chat.next_attachment_id;
        self.chat.next_attachment_id = self.chat.next_attachment_id.wrapping_add(1);
        let attachment = StagedAttachment {
            id,
            filename: format!("pasted-{id}.png"),
            mime: "image/png".to_owned(),
            bytes: png_bytes,
            source_path: None,
            dims: Some((w, h)),
        };
        let reply_to = self.bubbles.reply_to.take().map(|(eid, _, _)| eid);
        self.bubbles.scroll_bottom_gen = self.bubbles.scroll_bottom_gen.wrapping_add(1);
        self.emit(UiAction::SendMessage {
            room_id: room_id.to_owned(),
            text: String::new(),
            reply_to,
            edit_event_id: None,
            thread_root: None,
            mentions: None,
            attachments: vec![attachment],
        });
        self.bubbles.bump();
        self.sync_bubble_overlays(true);
    }

    pub fn update_bubble_draft(&mut self, room_id: &str, text: String) {
        let non_empty = !text.trim().is_empty();
        if text.is_empty() {
            self.chat.drafts.remove(room_id);
        } else {
            self.chat.drafts.insert(room_id.to_owned(), text);
        }
        if !non_empty {
            if self
                .last_typing_sent
                .as_ref()
                .is_some_and(|(rid, _)| rid == room_id)
            {
                self.last_typing_sent = None;
                self.emit(UiAction::SetTyping {
                    room_id: room_id.to_owned(),
                    active: false,
                });
            }
            return;
        }
        // Keep typing indicator alive while typing in PiP composer
        let send_typing = self.last_typing_sent.as_ref().is_none_or(|(rid, t)| {
            rid != room_id || t.elapsed() >= Duration::from_secs(8)
        });
        if send_typing {
            self.last_typing_sent = Some((room_id.to_owned(), Instant::now()));
            self.emit(UiAction::SetTyping {
                room_id: room_id.to_owned(),
                active: true,
            });
        }
    }

    /// Requests avatars for all pinned bubbles plus inline images/avatars for the
    /// expanded PiP room's latest messages.
    pub fn queue_bubble_media(&mut self) {
        let mut to_fetch: Vec<(String, bool, bool, Option<EncryptedFileKeys>)> = Vec::new();
        for rid in &self.bubbles.settings.pinned_rooms {
            if let Some(room) = self.chat.rooms.get(rid)
                && let Some(av) = &room.meta.avatar
            {
                to_fetch.push((av.clone(), false, true, None));
            }
        }
        if let Some(exp_rid) = self.bubbles.expanded_room_id.clone()
            && let Some(room) = self.chat.rooms.get(&exp_rid)
        {
            let start = room.projected.len().saturating_sub(MAX_CARD_MESSAGES);
            for msg in &room.projected[start..] {
                if let Some(av) = &msg.sender_avatar {
                    to_fetch.push((av.clone(), false, true, None));
                }
                if matches!(msg.kind, MessageKind::MediaAlbum) {
                    if let Some(first) = msg.bundle_items.first()
                        && let Some(mxc) = &first.mxc
                    {
                        to_fetch.push((
                            mxc.clone(),
                            first.encrypted,
                            false,
                            first.keys.clone(),
                        ));
                    } else if let Some(mxc) = &msg.media_mxc {
                        to_fetch.push((
                            mxc.clone(),
                            msg.media_encrypted,
                            false,
                            msg.media_keys.clone(),
                        ));
                    }
                } else if matches!(msg.kind, MessageKind::Image | MessageKind::Sticker)
                    && let Some(mxc) = &msg.media_mxc
                {
                    to_fetch.push((
                        mxc.clone(),
                        msg.media_encrypted,
                        false,
                        msg.media_keys.clone(),
                    ));
                }
            }
        }
        for (mxc, encrypted, avatar_thumb, keys) in to_fetch {
            self.ensure_media_requested(&mxc, encrypted, avatar_thumb, keys);
        }
    }

    /// Returns true if a decoded media `cache_key` belongs to any pinned bubble avatar or
    /// the expanded PiP card's visible messages/sender avatars.
    pub fn is_media_relevant_to_bubbles(&self, cache_key: &str) -> bool {
        if self.bubbles.settings.pinned_rooms.is_empty() {
            return false;
        }
        if let Some(mxc) = cache_key.strip_prefix("a:") {
            for rid in &self.bubbles.settings.pinned_rooms {
                if self
                    .chat
                    .rooms
                    .get(rid)
                    .and_then(|r| r.meta.avatar.as_deref())
                    == Some(mxc)
                {
                    return true;
                }
            }
            if let Some(exp_rid) = &self.bubbles.expanded_room_id
                && let Some(room) = self.chat.rooms.get(exp_rid)
            {
                let start = room.projected.len().saturating_sub(MAX_CARD_MESSAGES);
                for msg in &room.projected[start..] {
                    if msg.sender_avatar.as_deref() == Some(mxc) {
                        return true;
                    }
                }
            }
            return false;
        }
        if let Some(mxc) = cache_key.strip_prefix("m:")
            && let Some(exp_rid) = &self.bubbles.expanded_room_id
            && let Some(room) = self.chat.rooms.get(exp_rid)
        {
            let start = room.projected.len().saturating_sub(MAX_CARD_MESSAGES);
            for msg in &room.projected[start..] {
                if bubble_primary_media_mxc(msg) == Some(mxc) {
                    return true;
                }
            }
        }
        false
    }

    /// Runs inside `UiState::poll_timers` to expire live peeks, end first-pin previews,
    /// and detect newly finished async avatar/media decodes so overlays repaint immediately.
    pub fn poll_bubble_timers(&mut self, tx: &mut Tx) -> bool {
        let now = Instant::now();
        let mut changed = self.bubbles.expire_peeks(now);
        if let Some(delay) = self.bubbles.next_wake_delay(now) {
            tx.wake_after_key(BUBBLE_PEEK_WAKE, delay);
        }

        // Detect newly decoded pinned-bubble avatars & expanded card media (ImageCache wakes main, not overlays!).
        let ready_hash = self.compute_bubble_media_ready_hash();
        if ready_hash != self.bubbles.last_media_ready_hash {
            self.bubbles.last_media_ready_hash = ready_hash;
            changed = true;
        }

        if changed {
            self.bubbles.bump();
            self.sync_bubble_overlays(true);
        }
        changed
    }

    fn compute_bubble_media_ready_hash(&self) -> u64 {
        let mut h = DefaultHasher::new();
        for rid in &self.bubbles.settings.pinned_rooms {
            rid.hash(&mut h);
            let ready = self
                .chat
                .rooms
                .get(rid)
                .is_some_and(|r| self.is_media_ready(r.meta.avatar.as_deref(), true));
            ready.hash(&mut h);
        }
        if let Some(exp_rid) = &self.bubbles.expanded_room_id
            && let Some(room) = self.chat.rooms.get(exp_rid)
        {
            exp_rid.hash(&mut h);
            let start = room.projected.len().saturating_sub(MAX_CARD_MESSAGES);
            for msg in &room.projected[start..] {
                self.is_media_ready(bubble_primary_media_mxc(msg), false)
                    .hash(&mut h);
                self.is_media_ready(msg.sender_avatar.as_deref(), true).hash(&mut h);
            }
        }
        h.finish()
    }

    fn compute_rail_fingerprint(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.theme_ver.hash(&mut h);
        std::mem::discriminant(&self.bubbles.settings.edge).hash(&mut h);
        self.bubbles.settings.effective_x_ratio().to_bits().hash(&mut h);
        self.bubbles.settings.rail_y_ratio.to_bits().hash(&mut h);
        self.bubbles.viewport_w.to_bits().hash(&mut h);
        self.bubbles.viewport_h.to_bits().hash(&mut h);
        self.bubbles.overflow_open.hash(&mut h);
        self.bubbles.expanded_room_id.hash(&mut h);
        self.bubbles.context_menu_room_id.hash(&mut h);
        for rid in &self.bubbles.settings.pinned_rooms {
            rid.hash(&mut h);
            if let Some(room) = self.chat.rooms.get(rid) {
                room.display_name().hash(&mut h);
                room.meta.avatar.hash(&mut h);
                self.is_media_ready(room.meta.avatar.as_deref(), true).hash(&mut h);
                room.bridge.hash(&mut h);
                room.meta.unread_highlights.hash(&mut h);
                room.meta.unread_notifications.hash(&mut h);
                room.meta.unread_messages.hash(&mut h);
                room.meta.marked_unread.hash(&mut h);
                room.is_muted.hash(&mut h);
                (!room.typing_users.is_empty()).hash(&mut h);
            }
            if let Some(p) = self.bubbles.peeks.iter().find(|p| &p.room_id == rid) {
                true.hash(&mut h);
                p.event_id.hash(&mut h);
                p.body.hash(&mut h);
                p.burst_count.hash(&mut h);
                p.highlight.hash(&mut h);
            } else {
                false.hash(&mut h);
            }
        }
        h.finish()
    }

    fn compute_card_fingerprint(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.theme_ver.hash(&mut h);
        std::mem::discriminant(&self.bubbles.settings.edge).hash(&mut h);
        self.bubbles.pinned_open.hash(&mut h);
        self.bubbles.reply_to.hash(&mut h);
        self.bubbles.quick_emoji_open.hash(&mut h);
        self.bubbles.composer_reset_gen.hash(&mut h);
        self.bubbles.scroll_bottom_gen.hash(&mut h);
        self.bubbles.focus_composer_gen.hash(&mut h);
        self.bubbles.card_scrolled_up.hash(&mut h);
        if let Some(ref rid) = self.bubbles.context_menu_room_id {
            1u8.hash(&mut h);
            rid.hash(&mut h);
            if let Some(room) = self.chat.rooms.get(rid) {
                room.display_name().hash(&mut h);
                room.meta.avatar.hash(&mut h);
                self.is_media_ready(room.meta.avatar.as_deref(), true).hash(&mut h);
                room.has_any_unread().hash(&mut h);
                room.is_muted.hash(&mut h);
            }
        } else if let Some(ref rid) = self.bubbles.expanded_room_id {
            2u8.hash(&mut h);
            rid.hash(&mut h);
            if let Some(room) = self.chat.rooms.get(rid) {
                room.display_name().hash(&mut h);
                room.meta.avatar.hash(&mut h);
                self.is_media_ready(room.meta.avatar.as_deref(), true).hash(&mut h);
                room.typing_users.hash(&mut h);
                room.is_muted.hash(&mut h);
                room.loading_history.hash(&mut h);
                room.has_more_history.hash(&mut h);
                room.meta.unread_highlights.hash(&mut h);
                room.meta.unread_notifications.hash(&mut h);
                room.meta.unread_messages.hash(&mut h);
                room.projected.len().hash(&mut h);
                room.max_other_read_projected_index(&self.chat.client_state.user_id)
                    .hash(&mut h);
                let start = room.projected.len().saturating_sub(MAX_CARD_MESSAGES);
                for msg in &room.projected[start..] {
                    msg.revision.hash(&mut h);
                    self.is_media_ready(bubble_primary_media_mxc(msg), false)
                        .hash(&mut h);
                    self.is_media_ready(msg.sender_avatar.as_deref(), true).hash(&mut h);
                    if self.audio.active_event_id.as_deref() == Some(msg.event_id.as_str()) {
                        true.hash(&mut h);
                        self.audio.playing.hash(&mut h);
                    }
                }
            }
        } else {
            0u8.hash(&mut h);
        }
        h.finish()
    }

    pub(crate) fn current_card_outside_area(&self) -> rune::OutsideArea {
        let is_menu = self.bubbles.context_menu_room_id.is_some();
        let (surf_w, surf_h) = if is_menu {
            (MENU_SURFACE_W, MENU_SURFACE_H)
        } else {
            (CARD_SURFACE_W, CARD_SURFACE_H)
        };
        let (rail_left, rail_top) = compute_rail_pos(
            self.bubbles.viewport_w,
            self.bubbles.viewport_h,
            self.bubbles.settings.effective_x_ratio(),
            self.bubbles.settings.rail_y_ratio,
            self.bubbles.settings.pinned_rooms.len(),
        );
        let stack_h = rail_stack_height(self.bubbles.settings.pinned_rooms.len());
        compute_card_outside_area(
            self.bubbles.card_left_x,
            self.bubbles.card_top_y,
            surf_w,
            surf_h,
            rail_left,
            rail_top,
            stack_h,
        )
    }

    /// Pushes current immutable snapshots and visibility/placement updates to both
    /// native bubble overlays. Deduplicates redraws and Wayland surface commits via
    /// scoped fingerprints & cached placement/outside values.
    pub fn sync_bubble_overlays(&mut self, animated: bool) {
        if let Some(ref rail) = self.bubbles.rail_handle {
            self.bubbles.rail_caps = rail.capabilities();
        }
        let show_rail = self.bubbles.should_show_rail(self.chat.window_focused);
        let want_card = show_rail
            && (self.bubbles.expanded_room_id.is_some()
                || self.bubbles.context_menu_room_id.is_some());

        // 1. Sync Rail Overlay
        if let Some(rail) = self.bubbles.rail_handle.clone() {
            if show_rail {
                let rail_fp = self.compute_rail_fingerprint();
                let need_update =
                    !self.bubbles.rail_visible || rail_fp != self.bubbles.last_rail_fingerprint;

                if need_update {
                    let snap = self.build_bubble_rail_snapshot();
                    rail.update(move |rs, tx| {
                        let prev_xr = rs.snap.rail_x_ratio;
                        let prev_yr = rs.snap.rail_y_ratio;
                        let prev_edge = rs.snap.edge;
                        rs.snap = snap;
                        // Never snap a live drag back to stale main-thread coordinates on
                        // incoming Matrix sync / typing / peek updates.
                        if rs.dragging {
                            rs.snap.rail_x_ratio = prev_xr;
                            rs.snap.rail_y_ratio = prev_yr;
                            rs.snap.edge = prev_edge;
                        } else if animated {
                            tx.animated();
                        }
                    });
                    self.bubbles.last_rail_fingerprint = rail_fp;
                }
                if !self.bubbles.rail_visible {
                    rail.show();
                    self.bubbles.rail_visible = true;
                }
            } else if self.bubbles.rail_visible {
                rail.hide();
                self.bubbles.rail_visible = false;
                self.bubbles.last_rail_fingerprint = 0;
            }
        }

        // 2. Sync Card / Context Menu Overlay
        if let Some(card) = self.bubbles.card_handle.clone() {
            if want_card {
                let is_menu = self.bubbles.context_menu_room_id.is_some();
                let (surf_w, surf_h) = if is_menu {
                    (MENU_SURFACE_W, MENU_SURFACE_H)
                } else {
                    (CARD_SURFACE_W, CARD_SURFACE_H)
                };

                // If switching between Chat and Menu (different surface dimensions), hide
                // first so resize applies while hidden with zero mid-life swapchain churn.
                let mode_size_changed = self.bubbles.card_visible
                    && self.bubbles.last_card_is_menu != Some(is_menu);
                if mode_size_changed {
                    card.set_outside(None);
                    card.release_keys();
                    card.hide();
                    self.bubbles.card_visible = false;
                    self.bubbles.last_card_fingerprint = 0;
                    self.bubbles.last_card_rect = None;
                    self.bubbles.last_card_outside = None;
                }

                let card_fp = self.compute_card_fingerprint();
                if !self.bubbles.card_visible || card_fp != self.bubbles.last_card_fingerprint {
                    let mode = self.build_bubble_card_mode();
                    let theme = self.theme;
                    let edge = self.bubbles.settings.edge;
                    let rev = card_fp;
                    card.update(move |cs, tx| {
                        cs.revision = rev;
                        cs.theme = theme;
                        cs.edge = edge;
                        if let BubbleCardMode::Chat(ref chat) = mode {
                            if chat.composer_reset_gen != cs.last_composer_reset_gen {
                                cs.last_composer_reset_gen = chat.composer_reset_gen;
                                cs.composer_edit.replace_text(chat.initial_draft.clone());
                            }
                            if chat.scroll_bottom_gen != cs.last_scroll_bottom_gen {
                                cs.last_scroll_bottom_gen = chat.scroll_bottom_gen;
                                cs.scrolled_up = false;
                                tx.scroll_to_bottom("bubble-chat-scroll");
                            }
                            if chat.focus_composer_gen != cs.last_focus_composer_gen {
                                cs.last_focus_composer_gen = chat.focus_composer_gen;
                                tx.focus("bubble-composer", false);
                            }
                        }
                        cs.mode = mode;
                        if animated {
                            tx.animated();
                        }
                    });
                    self.bubbles.last_card_fingerprint = card_fp;
                }

                let next_rect = [
                    self.bubbles.card_left_x,
                    self.bubbles.card_top_y,
                    surf_w,
                    surf_h,
                ];
                let rect_placement = Some(OverlayPlacement::Rect {
                    x: next_rect[0],
                    y: next_rect[1],
                    width: next_rect[2],
                    height: next_rect[3],
                });

                if !self.bubbles.card_visible {
                    card.resize((surf_w, surf_h));
                    card.set_placement(rect_placement);
                    self.bubbles.last_card_rect = Some(next_rect);
                    if !self.bubbles.pinned_open {
                        let area = self.current_card_outside_area();
                        card.set_outside(Some(area.clone()));
                        self.bubbles.last_card_outside = Some(area);
                        card.request_keys();
                    } else {
                        card.set_outside(None);
                        self.bubbles.last_card_outside = None;
                    }
                    card.show();
                    self.bubbles.card_visible = true;
                    self.bubbles.last_card_is_menu = Some(is_menu);
                } else {
                    if self.bubbles.last_card_rect != Some(next_rect) {
                        card.set_placement(rect_placement);
                        self.bubbles.last_card_rect = Some(next_rect);
                    }
                    if !self.bubbles.pinned_open {
                        let area = self.current_card_outside_area();
                        if self.bubbles.last_card_outside.as_ref() != Some(&area) {
                            card.set_outside(Some(area.clone()));
                            self.bubbles.last_card_outside = Some(area);
                        }
                    } else if self.bubbles.last_card_outside.is_some() {
                        card.set_outside(None);
                        self.bubbles.last_card_outside = None;
                    }
                }
            } else if self.bubbles.card_visible {
                card.set_outside(None);
                card.release_keys();
                card.hide();
                self.bubbles.card_visible = false;
                self.bubbles.last_card_is_menu = None;
                self.bubbles.last_card_fingerprint = 0;
                self.bubbles.last_card_rect = None;
                self.bubbles.last_card_outside = None;
            }
        }
    }

}

fn bubble_primary_media_mxc(msg: &chat_state::TimelineMessage) -> Option<&str> {
    if matches!(msg.kind, MessageKind::MediaAlbum) {
        msg.bundle_items
            .first()
            .and_then(|b| b.mxc.as_deref())
            .or(msg.media_mxc.as_deref())
    } else {
        msg.media_mxc.as_deref()
    }
}

fn build_peek_preview(msg: &chat_state::TimelineMessage) -> (BubblePeekKind, String) {
    let cap = msg
        .media_caption
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match msg.kind {
        MessageKind::Image => (
            BubblePeekKind::Image,
            match cap {
                Some(c) => format!("Photo · {c}"),
                None => "Photo".to_owned(),
            },
        ),
        MessageKind::MediaAlbum => {
            let count = msg.bundle_items.len().max(2);
            (
                BubblePeekKind::Image,
                match cap {
                    Some(c) => format!("{count} photos · {c}"),
                    None => format!("{count} photos"),
                },
            )
        }
        MessageKind::Video => (
            BubblePeekKind::Video,
            match cap {
                Some(c) => format!("Video · {c}"),
                None => "Video".to_owned(),
            },
        ),
        MessageKind::Audio => {
            let dur = msg
                .audio_duration_ms
                .map(chat_state::format_duration_ms);
            let label = match &dur {
                Some(d) => format!("Voice note ({d})"),
                None => "Voice note".to_owned(),
            };
            (BubblePeekKind::Audio { duration_label: dur }, label)
        }
        MessageKind::File => {
            let fname = msg
                .media_filename
                .clone()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "File".to_owned());
            (
                BubblePeekKind::File,
                match cap {
                    Some(c) => format!("{fname} · {c}"),
                    None => fname,
                },
            )
        }
        MessageKind::FileBundle => {
            let count = msg.bundle_items.len().max(2);
            (
                BubblePeekKind::File,
                match cap {
                    Some(c) => format!("{count} files · {c}"),
                    None => format!("{count} files"),
                },
            )
        }
        MessageKind::Location => (BubblePeekKind::Location, "Shared location".to_owned()),
        MessageKind::Poll => (
            BubblePeekKind::Poll,
            msg.poll
                .as_ref()
                .map(|p| p.question.clone())
                .unwrap_or_else(|| "Poll".to_owned()),
        ),
        MessageKind::Sticker => (BubblePeekKind::Sticker, "Sticker".to_owned()),
        _ => (BubblePeekKind::Text, msg.body.clone()),
    }
}
