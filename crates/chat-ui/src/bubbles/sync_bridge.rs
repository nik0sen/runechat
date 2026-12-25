// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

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
        if self.bubbles.expanded_room_id.as_deref() == Some(room_id) {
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

            let Some(room) = self.chat.rooms.get(rid) else {
                continue;
            };
            if room.is_muted {
                continue;
            }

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
        if text.is_empty() {
            self.chat.drafts.remove(room_id);
        } else {
            self.chat.drafts.insert(room_id.to_owned(), text);
        }
        // Keep typing indicator alive while typing in PiP composer
        let send_typing = self
            .last_typing_sent
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(4));
        if send_typing {
            self.last_typing_sent = Some(Instant::now());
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
                if matches!(msg.kind, MessageKind::Image | MessageKind::Sticker)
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

    /// Runs inside `UiState::poll_timers` to expire live peeks, end first-pin previews,
    /// and detect newly finished async avatar decodes so overlays repaint immediately.
    pub fn poll_bubble_timers(&mut self, tx: &mut Tx) -> bool {
        let now = Instant::now();
        let mut changed = self.bubbles.expire_peeks(now);
        if let Some(delay) = self.bubbles.next_wake_delay(now) {
            tx.wake_after_key(BUBBLE_PEEK_WAKE, delay);
        }

        // Detect newly decoded pinned-bubble avatars (ImageCache wakes main, not overlays!).
        let mask = self.compute_bubble_avatar_ready_mask();
        if mask != self.bubbles.last_avatar_ready_mask {
            self.bubbles.last_avatar_ready_mask = mask;
            changed = true;
        }

        if changed {
            self.bubbles.bump();
            self.sync_bubble_overlays(true);
        }
        changed
    }

    fn compute_bubble_avatar_ready_mask(&self) -> u64 {
        let mut mask = 0u64;
        for (idx, rid) in self.bubbles.settings.pinned_rooms.iter().take(12).enumerate() {
            if let Some(room) = self.chat.rooms.get(rid)
                && self.is_media_ready(room.meta.avatar.as_deref(), true)
            {
                mask |= 1u64 << idx;
            }
        }
        // Also track readiness of the last 24 inline media items in the expanded bubble.
        if let Some(exp_rid) = &self.bubbles.expanded_room_id
            && let Some(room) = self.chat.rooms.get(exp_rid)
        {
            let start = room.projected.len().saturating_sub(24);
            for (i, msg) in room.projected[start..].iter().enumerate() {
                if self.is_media_ready(msg.media_mxc.as_deref(), false) {
                    mask |= 1u64 << (16 + i);
                }
            }
        }
        mask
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
    /// native bubble overlays. Safe to call frequently (no-op when handles unattached).
    pub fn sync_bubble_overlays(&mut self, animated: bool) {
        let show_rail = self.bubbles.should_show_rail(self.chat.window_focused);
        let want_card = show_rail
            && (self.bubbles.expanded_room_id.is_some()
                || self.bubbles.context_menu_room_id.is_some());

        // 1. Sync Rail Overlay
        if let Some(rail) = self.bubbles.rail_handle.clone() {
            if show_rail {
                let snap = self.build_bubble_rail_snapshot();
                rail.update(move |rs, tx| {
                    rs.snap = snap;
                    if animated {
                        tx.animated();
                    }
                });
                if !self.bubbles.rail_visible {
                    rail.show();
                    self.bubbles.rail_visible = true;
                }
            } else if self.bubbles.rail_visible {
                rail.hide();
                self.bubbles.rail_visible = false;
            }
        }

        // 2. Sync Card / Context Menu Overlay
        if let Some(card) = self.bubbles.card_handle.clone() {
            if want_card {
                let is_menu = self.bubbles.context_menu_room_id.is_some();
                let mode = self.build_bubble_card_mode();
                let theme = self.theme;
                let edge = self.bubbles.settings.edge;
                let rev = self.bubbles.revision;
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
                }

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

                let rect_placement = Some(OverlayPlacement::Rect {
                    x: self.bubbles.card_left_x,
                    y: self.bubbles.card_top_y,
                    width: surf_w,
                    height: surf_h,
                });

                if !self.bubbles.card_visible {
                    card.resize((surf_w, surf_h));
                    card.set_placement(rect_placement);
                    if !self.bubbles.pinned_open {
                        card.set_outside(Some(self.current_card_outside_area()));
                        card.request_keys();
                    } else {
                        card.set_outside(None);
                    }
                    card.show();
                    self.bubbles.card_visible = true;
                    self.bubbles.last_card_is_menu = Some(is_menu);
                } else {
                    // In-place update (same size): update rect position & rail hole only.
                    card.set_placement(rect_placement);
                    if !self.bubbles.pinned_open {
                        card.set_outside(Some(self.current_card_outside_area()));
                    }
                }
            } else if self.bubbles.card_visible {
                card.set_outside(None);
                card.release_keys();
                card.hide();
                self.bubbles.card_visible = false;
                self.bubbles.last_card_is_menu = None;
            }
        }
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
        MessageKind::File => (
            BubblePeekKind::File,
            msg.media_filename
                .clone()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "File".to_owned()),
        ),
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
