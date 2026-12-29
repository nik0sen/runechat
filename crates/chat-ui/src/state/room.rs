// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::time::{Duration, Instant};

use chat_state::ComposerTarget;
use rune::Tx;

use super::{HIGHLIGHT_WAKE, UiAction, UiState};

impl UiState {
    /// Jumps cleanly to `event_id` within `room_id`, centering it in `chat-scroll`, flashing
    /// a 2s highlight (with timer wake), or paginating/fetching older history if unloaded.
    pub fn jump_to_event_in_room(&mut self, room_id: &str, event_id: &str, tx: &mut Tx) {
        let switched = self.chat.selected_room_id.as_deref() != Some(room_id);
        if switched {
            self.select_room(room_id, tx);
        }
        let row_key = self
            .chat
            .rooms
            .get(room_id)
            .and_then(|r| r.projected_row_key_for_event(event_id))
            .map(str::to_owned);
        if let Some(key) = row_key {
            self.pending_jump_event_id = None;
            self.highlight_event_id = Some((key.clone(), Instant::now()));
            tx.scroll_center_in("chat-scroll", key);
            tx.wake_after_key(HIGHLIGHT_WAKE, Duration::from_secs(2));
        } else {
            self.pending_jump_event_id = Some((room_id.to_owned(), event_id.to_owned()));
            let requested_older = self.request_older_messages();
            if self.fetched_reply_ids.insert(event_id.to_owned()) {
                self.emit(UiAction::FetchEvent {
                    room_id: room_id.to_owned(),
                    event_id: event_id.to_owned(),
                });
            }
            if requested_older {
                self.set_toast_tx("Loading earlier message…", tx);
            }
        }
    }

    /// Selects `room_id` and scrolls to `event_id` without fighting `scroll_to_bottom` or hydration.
    pub fn select_room_and_jump(&mut self, room_id: &str, event_id: &str, tx: &mut Tx) {
        self.jump_to_event_in_room(room_id, event_id, tx);
    }

    /// Completes any pending jump-to-event once room hydration/pagination brings the event into view.
    pub fn flush_pending_jump(&mut self, tx: &mut Tx) {
        let Some((rid, eid)) = self.pending_jump_event_id.clone() else {
            return;
        };
        if self.chat.selected_room_id.as_deref() != Some(rid.as_str()) {
            self.pending_jump_event_id = None;
            return;
        }
        if let Some(key) = self
            .chat
            .rooms
            .get(&rid)
            .and_then(|r| r.projected_row_key_for_event(&eid))
            .map(str::to_owned)
        {
            self.pending_jump_event_id = None;
            self.highlight_event_id = Some((key.clone(), Instant::now()));
            tx.scroll_center_in("chat-scroll", key);
            tx.wake_after_key(HIGHLIGHT_WAKE, Duration::from_secs(2));
        }
    }

    /// Optimistically marks a room as read in local state and sends the read receipt
    /// (plus clears `m.marked_unread` / `com.famedly.marked_unread` if set) to `gomuks`.
    pub fn mark_room_read(&mut self, room_id: &str, tx: Option<&mut Tx>) {
        let (event_id, prev_fully_read, was_unread) = self
            .chat
            .rooms
            .get(room_id)
            .map(|r| {
                (
                    r.latest_event_id().map(str::to_owned),
                    r.fully_read_event_id.clone(),
                    r.has_any_unread(),
                )
            })
            .unwrap_or((None, None, false));
        let (had_marked_unread, had_famedly) = self
            .chat
            .mark_room_read_local(room_id, event_id.as_deref());
        if let Some(tx) = tx {
            self.sync_window_title(tx);
        }
        let needs_server_sync = was_unread
            || had_marked_unread
            || had_famedly
            || (event_id.is_some() && prev_fully_read != event_id);
        if needs_server_sync {
            self.emit(UiAction::MarkRead {
                room_id: room_id.to_owned(),
                event_id,
                clear_marked_unread: had_marked_unread,
                clear_famedly_marked_unread: had_famedly,
            });
        }
        if self.bubbles.is_pinned(room_id) {
            self.bubbles.bump();
            self.sync_bubble_overlays(false);
        }
    }

    pub fn set_room_marked_unread(&mut self, room_id: &str, unread: bool, tx: Option<&mut Tx>) {
        let clear_famedly = !unread
            && self
                .chat
                .rooms
                .get(room_id)
                .is_some_and(|r| r.account_data.contains_key("com.famedly.marked_unread"));
        self.chat.set_room_marked_unread_local(room_id, unread);
        if let Some(tx) = tx {
            self.sync_window_title(tx);
        }
        self.emit(UiAction::SetMarkedUnread {
            room_id: room_id.to_owned(),
            unread,
            clear_famedly,
        });
        if self.bubbles.is_pinned(room_id) {
            self.bubbles.bump();
            self.sync_bubble_overlays(false);
        }
    }

    pub fn select_room(&mut self, room_id: &str, tx: &mut Tx) {
        if self.chat.selected_room_id.as_deref() == Some(room_id) {
            if self
                .chat
                .rooms
                .get(room_id)
                .is_some_and(|r| r.has_any_unread())
            {
                self.scrolled_up = false;
                self.mark_room_read(room_id, Some(tx));
                tx.scroll_to_bottom("chat-scroll");
            }
            tx.focus(self.composer_input_key(), false);
            return;
        }
        self.focus_composer.open = false;
        self.composer_edit.set_return_inserts_newline(false);
        // Save current room's text draft AND staged attachments (prevents cross-room leaks!)
        let mut drafts_changed = false;
        if let Some(prev_id) = self.chat.selected_room_id.clone() {
            if self.composer_edit.text.trim().is_empty() {
                drafts_changed |= self.chat.drafts.remove(&prev_id).is_some();
            } else {
                let prev = self
                    .chat
                    .drafts
                    .insert(prev_id.clone(), self.composer_edit.text.clone());
                drafts_changed |= prev.as_deref() != Some(self.composer_edit.text.as_str());
            }
            let prev_staged = std::mem::take(&mut self.chat.staged_attachments);
            if prev_staged.is_empty() {
                self.chat.staged_attachments_by_room.remove(&prev_id);
            } else {
                self.chat
                    .staged_attachments_by_room
                    .insert(prev_id.clone(), prev_staged);
            }
            // Stop typing indicator in previous room if active
            if self
                .last_typing_sent
                .as_ref()
                .is_some_and(|(rid, _)| rid == &prev_id)
            {
                self.last_typing_sent = None;
                self.emit(UiAction::SetTyping {
                    room_id: prev_id.clone(),
                    active: false,
                });
            }
            // Clear the previous room's visit-scoped unread divider snapshot
            if let Some(prev_room) = self.chat.rooms.get_mut(&prev_id)
                && prev_room.unread_divider_event_id.take().is_some()
            {
                prev_room.projection_dirty = true;
            }
        }
        if drafts_changed {
            self.emit(UiAction::SaveDrafts {
                drafts: self.chat.drafts.clone(),
            });
        }
        let keep_lb = self.video_lightbox.as_ref().map(|v| v.event_id.clone());
        self.pause_all_videos(keep_lb.as_deref());

        self.chat.selected_room_id = Some(room_id.to_owned());
        self.chat.composer_target = ComposerTarget::Normal;
        self.msg_selection = None;
        self.autocomplete_idx = 0;
        self.autocomplete_dismissed_text = None;
        self.scrolled_up = false;
        self.room_mount_ver = self.room_mount_ver.wrapping_add(1);
        self.timeline_prefix_ver = self.timeline_prefix_ver.wrapping_add(1);

        // Restore draft & staged attachments for newly selected room
        let next_draft = self.chat.drafts.get(room_id).cloned().unwrap_or_default();
        self.composer_edit.replace_text(next_draft);
        self.staged_thumbs.clear();
        self.chat.staged_attachments = self
            .chat
            .staged_attachments_by_room
            .remove(room_id)
            .unwrap_or_default();
        if let Some(cache) = self.images.as_ref() {
            for att in &self.chat.staged_attachments {
                if att.mime.starts_with("image/") {
                    let clean_bytes = super::sanitize_jpeg_empty_dht(att.bytes.clone());
                    let thumb = cache.load_scaled(clean_bytes, 64.0, 2.0);
                    self.staged_thumbs.insert(att.id, thumb);
                }
            }
        }

        // Snapshot unread divider anchor BEFORE marking read so "NEW MESSAGES" stays visible
        let own_uid = self.chat.client_state.user_id.clone();
        let needs_hydrate = if let Some(room) = self.chat.rooms.get_mut(room_id) {
            let has_unread = room.meta.unread_messages > 0
                || room.meta.unread_notifications > 0
                || room.meta.unread_highlights > 0;
            room.unread_divider_event_id = if has_unread {
                room.fully_read_event_id.clone()
            } else {
                None
            };
            if room.projection_dirty || room.unread_divider_event_id.is_some() {
                room.rebuild_projection(&own_uid);
            }
            !room.state_loaded || !room.initial_paginated
        } else {
            true
        };

        // Sync RoomInfo topic edit box
        let topic = self
            .chat
            .rooms
            .get(room_id)
            .and_then(|r| r.meta.topic.clone())
            .unwrap_or_default();
        self.room_topic_edit.replace_text(topic);

        // Auto-collapse sidebar on narrow scratchpad width after picking a room
        if self.window_width > 0.0 && self.window_width < 820.0 {
            self.sidebar_collapsed = true;
        }

        self.emit(UiAction::SelectRoom {
            room_id: room_id.to_owned(),
            needs_hydrate,
        });

        self.mark_room_read(room_id, None);

        self.queue_visible_media();
        self.chat.bump();
        self.sync_window_title(tx);
        tx.scroll_to_bottom("chat-scroll");
        tx.focus("composer-input", false);
    }

    /// Navigate to previous/next room in the current sidebar list (`Alt+Up` / `Alt+Down`).
    pub fn step_room(&mut self, delta: isize, unread_only: bool, tx: &mut Tx) {
        let rows = self.chat.visible_sidebar_rooms();
        let filtered: Vec<_> = if unread_only {
            rows.into_iter().filter(|r| r.has_badge_unread()).collect()
        } else {
            rows
        };
        if filtered.is_empty() {
            return;
        }
        let cur_idx = self
            .chat
            .selected_room_id
            .as_deref()
            .and_then(|id| filtered.iter().position(|r| r.room_id == id));
        let next_idx = match cur_idx {
            Some(i) => (i as isize + delta).rem_euclid(filtered.len() as isize) as usize,
            None => 0,
        };
        let next_id = filtered[next_idx].room_id.clone();
        self.select_room(&next_id, tx);
    }

    pub fn request_older_messages(&mut self) -> bool {
        let Some(room_id) = self.chat.selected_room_id.clone() else {
            return false;
        };
        let Some(room) = self.chat.rooms.get_mut(&room_id) else {
            return false;
        };
        if room.loading_history || !room.has_more_history {
            return false;
        }
        let max_tid = room.oldest_timeline_rowid();
        room.loading_history = true;
        self.emit(UiAction::LoadOlder {
            room_id,
            max_timeline_id: max_tid,
        });
        true
    }

    pub fn submit_login(&mut self) {
        if self.login_busy {
            return;
        }
        let hs = self.login_homeserver.text.trim().to_owned();
        let user = self.login_username.text.trim().to_owned();
        let pass = self.login_password.expose_secret(str::to_owned);
        if hs.is_empty() || user.is_empty() || pass.is_empty() {
            self.login_error = Some("Please enter homeserver, username, and password.".to_owned());
            return;
        }
        self.login_error = None;
        self.login_busy = true;
        self.emit(UiAction::Login {
            homeserver: hs,
            username: user,
            password: pass,
        });
    }

    pub fn submit_verify(&mut self) {
        if self.verify_busy {
            return;
        }
        let key = self.verify_key.text.trim().to_owned();
        if key.is_empty() {
            self.verify_error =
                Some("Please paste your Matrix recovery key or passphrase.".to_owned());
            return;
        }
        self.verify_error = None;
        self.verify_busy = true;
        self.emit(UiAction::Verify { recovery_key: key });
    }
}
