// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::path::{Path, PathBuf};
use std::time::Instant;

use chat_state::{ComposerTarget, StagedAttachment};
use gomuks_client::Mentions;
use rune::Tx;

use super::{ActiveModal, UiAction, UiState};
use crate::composer::editing::{
    LinePrefixKind, clamp_char_boundary, insert_link_edit, toggle_line_prefix_edit,
    toggle_wrap_edit,
};
use crate::composer::FocusComposerMode;

impl UiState {
    /// Returns the Rune focus key of whichever composer input is currently active.
    pub fn composer_input_key(&self) -> &'static str {
        if self.focus_composer.open {
            "focus-composer-input"
        } else {
            "composer-input"
        }
    }

    pub fn open_focus_composer(&mut self, tx: &mut Tx) {
        if self.chat.selected_room_id.is_none()
            || self.msg_selection.is_some()
            || self.voice_rec.active
            || self.voice_rec.encoding
            || self.active_modal.is_some()
            || self.chat.switcher.open
            || self.lightbox.is_some()
            || self.video_lightbox.is_some()
        {
            return;
        }
        self.focus_composer.open = true;
        self.composer_edit.set_return_inserts_newline(true);
        if self.focus_composer.mode == FocusComposerMode::Preview {
            self.focus_composer.mode = FocusComposerMode::Split;
        }
        tx.focus("focus-composer-input", false);
    }

    pub fn close_focus_composer(&mut self, tx: &mut Tx) -> bool {
        if !self.focus_composer.open {
            return false;
        }
        self.focus_composer.open = false;
        self.composer_edit.set_return_inserts_newline(false);
        if self.msg_selection.is_none() {
            tx.focus("composer-input", false);
        }
        true
    }

    pub fn toggle_focus_composer(&mut self, tx: &mut Tx) {
        if self.active_modal.is_some()
            || self.chat.switcher.open
            || self.lightbox.is_some()
            || self.video_lightbox.is_some()
        {
            return;
        }
        if self.focus_composer.open {
            self.close_focus_composer(tx);
        } else {
            self.open_focus_composer(tx);
        }
    }

    pub fn set_focus_composer_mode(&mut self, mode: FocusComposerMode, tx: &mut Tx) {
        self.focus_composer.mode = mode;
        if mode != FocusComposerMode::Preview {
            tx.focus("focus-composer-input", false);
        }
    }

    pub fn cycle_focus_composer_preview(&mut self, tx: &mut Tx) {
        let narrow = self.window_width > 0.0 && self.window_width < 760.0;
        let next = if narrow {
            match self.focus_composer.mode {
                FocusComposerMode::Preview => FocusComposerMode::Write,
                FocusComposerMode::Write | FocusComposerMode::Split => FocusComposerMode::Preview,
            }
        } else {
            self.focus_composer.mode.toggle_preview()
        };
        self.set_focus_composer_mode(next, tx);
    }

    pub fn toggle_composer_wrap(&mut self, prefix: &str, suffix: &str, tx: &mut Tx) {
        toggle_wrap_edit(&mut self.composer_edit, prefix, suffix);
        self.notify_typing_activity();
        tx.focus(self.composer_input_key(), false);
    }

    pub fn toggle_composer_line_prefix(&mut self, kind: LinePrefixKind, tx: &mut Tx) {
        toggle_line_prefix_edit(&mut self.composer_edit, kind);
        self.notify_typing_activity();
        tx.focus(self.composer_input_key(), false);
    }

    pub fn insert_composer_link(&mut self, url: Option<&str>, tx: &mut Tx) {
        insert_link_edit(&mut self.composer_edit, url);
        self.notify_typing_activity();
        tx.focus(self.composer_input_key(), false);
    }
    /// Sends composer text/attachments OR executes Element slash commands (`/topic`, `/invite`, `/kick`, `/ban`, `/join`, `/leave`, `/poll`, `/nick`, `/roomname`, `/spoiler`, etc.).
    pub fn send_current_message(&mut self, tx: &mut Tx) {
        let Some(room_id) = self.chat.selected_room_id.clone() else {
            return;
        };
        let text = self.composer_edit.text.trim().to_owned();
        let attachments = std::mem::take(&mut self.chat.staged_attachments);
        self.staged_thumbs.clear();
        if text.is_empty() && attachments.is_empty() {
            return;
        }

        // Intercept Element-compatible slash commands when sending plain text
        if attachments.is_empty()
            && self.chat.composer_target == ComposerTarget::Normal
            && text.starts_with('/')
            && !text.starts_with("//")
            && self.try_execute_slash_command(&room_id, &text, tx)
        {
            self.composer_edit.replace_text(String::new());
            self.composer_edit.set_return_inserts_newline(false);
            let was_focus_open = self.focus_composer.open;
            self.focus_composer.open = false;
            self.chat.drafts.remove(&room_id);
            if was_focus_open && self.active_modal.is_none() {
                tx.focus("composer-input", false);
            }
            return;
        }

        let (reply_to, edit_event_id) = match std::mem::replace(
            &mut self.chat.composer_target,
            ComposerTarget::Normal,
        ) {
            ComposerTarget::Normal => (None, None),
            ComposerTarget::Reply { event_id, .. } => (Some(event_id), None),
            ComposerTarget::Edit { event_id, .. } => (None, Some(event_id)),
        };

        let mentions = self.extract_mentions(&room_id, &text);

        self.composer_edit.replace_text(String::new());
        self.composer_edit.set_return_inserts_newline(false);
        let was_focus_open = self.focus_composer.open;
        self.focus_composer.open = false;
        if self.chat.drafts.remove(&room_id).is_some() {
            self.emit(UiAction::SaveDrafts {
                drafts: self.chat.drafts.clone(),
            });
        }
        self.autocomplete_idx = 0;
        self.autocomplete_dismissed_text = None;
        self.last_typing_sent = None;

        let has_attachments = !attachments.is_empty();
        self.emit(UiAction::SendMessage {
            room_id: room_id.clone(),
            text,
            reply_to,
            edit_event_id,
            thread_root: None,
            mentions,
            attachments,
        });
        self.emit(UiAction::SetTyping {
            room_id,
            active: false,
        });
        tx.scroll_to_bottom("chat-scroll");
        if !has_attachments {
            tx.grow_visible_tail("chat-rows");
        }
        if was_focus_open {
            tx.focus("composer-input", false);
        }
    }

    fn extract_mentions(&self, room_id: &str, text: &str) -> Option<Mentions> {
        if !text.contains('@') {
            return None;
        }
        let mut user_ids: Vec<String> = Vec::new();
        let room_ping = text.contains("@room");
        if let Some(room) = self.chat.rooms.get(room_id) {
            for (uid, prof) in &room.members {
                if text.contains(uid.as_str())
                    || prof
                        .displayname
                        .as_deref()
                        .is_some_and(|dn| !dn.is_empty() && text.contains(&format!("@{dn}")))
                {
                    user_ids.push(uid.clone());
                }
            }
        }
        if user_ids.is_empty() && !room_ping {
            None
        } else {
            Some(Mentions {
                user_ids,
                room: room_ping,
            })
        }
    }

    fn try_execute_slash_command(&mut self, room_id: &str, raw: &str, tx: &mut Tx) -> bool {
        let mut parts = raw.splitn(2, char::is_whitespace);
        let cmd = parts.next().unwrap_or("").to_ascii_lowercase();
        let arg = parts.next().unwrap_or("").trim();

        match cmd.as_str() {
            "/gif" => {
                let q = if arg.is_empty() {
                    None
                } else {
                    Some(arg.to_owned())
                };
                self.open_gif_picker(q, tx);
                true
            }
            "/topic" => {
                self.emit(UiAction::SetRoomTopic {
                    room_id: room_id.to_owned(),
                    topic: arg.to_owned(),
                });
                self.set_toast_tx("Updating room topic…", tx);
                true
            }
            "/roomname" => {
                if !arg.is_empty() {
                    self.emit(UiAction::SetRoomName {
                        room_id: room_id.to_owned(),
                        name: arg.to_owned(),
                    });
                    self.set_toast_tx("Updating room name…", tx);
                }
                true
            }
            "/nick" => {
                if !arg.is_empty() {
                    self.emit(UiAction::SetDisplayName {
                        name: arg.to_owned(),
                    });
                    self.set_toast_tx(format!("Updating display name to {arg}…"), tx);
                }
                true
            }
            "/invite" => {
                if !arg.is_empty() {
                    self.emit(UiAction::SetMembership {
                        action: "invite".to_owned(),
                        room_id: room_id.to_owned(),
                        user_id: arg.to_owned(),
                        reason: String::new(),
                    });
                    self.set_toast_tx(format!("Inviting {arg}…"), tx);
                }
                true
            }
            "/kick" => {
                let mut sp = arg.splitn(2, char::is_whitespace);
                let uid = sp.next().unwrap_or("").trim();
                let reason = sp.next().unwrap_or("").trim();
                if !uid.is_empty() {
                    self.emit(UiAction::SetMembership {
                        action: "kick".to_owned(),
                        room_id: room_id.to_owned(),
                        user_id: uid.to_owned(),
                        reason: reason.to_owned(),
                    });
                }
                true
            }
            "/ban" => {
                let mut sp = arg.splitn(2, char::is_whitespace);
                let uid = sp.next().unwrap_or("").trim();
                let reason = sp.next().unwrap_or("").trim();
                if !uid.is_empty() {
                    self.emit(UiAction::SetMembership {
                        action: "ban".to_owned(),
                        room_id: room_id.to_owned(),
                        user_id: uid.to_owned(),
                        reason: reason.to_owned(),
                    });
                }
                true
            }
            "/unban" => {
                if !arg.is_empty() {
                    self.emit(UiAction::SetMembership {
                        action: "unban".to_owned(),
                        room_id: room_id.to_owned(),
                        user_id: arg.to_owned(),
                        reason: String::new(),
                    });
                }
                true
            }
            "/join" => {
                if !arg.is_empty() {
                    self.emit(UiAction::JoinRoom {
                        room_id: arg.to_owned(),
                        from_invite: false,
                    });
                    self.set_toast_tx(format!("Joining {arg}…"), tx);
                }
                true
            }
            "/part" | "/leave" => {
                let name = self
                    .chat
                    .rooms
                    .get(room_id)
                    .map(|r| r.display_name())
                    .unwrap_or_else(|| room_id.to_owned());
                self.active_modal = Some(ActiveModal::ConfirmLeave {
                    room_id: room_id.to_owned(),
                    room_name: name,
                });
                true
            }
            "/poll" => {
                if arg.is_empty() {
                    self.open_create_poll(room_id.to_owned(), tx);
                } else {
                    let segs: Vec<String> = arg
                        .split('|')
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .collect();
                    if segs.len() >= 3 {
                        self.emit(UiAction::SendPoll {
                            room_id: room_id.to_owned(),
                            question: segs[0].clone(),
                            answers: segs[1..].to_vec(),
                        });
                    } else {
                        self.open_create_poll(room_id.to_owned(), tx);
                    }
                }
                true
            }
            "/spoiler" => {
                if !arg.is_empty() {
                    self.emit(UiAction::SendMessage {
                        room_id: room_id.to_owned(),
                        text: format!("/html <span data-mx-spoiler>{arg}</span>"),
                        reply_to: None,
                        edit_event_id: None,
                        thread_root: None,
                        mentions: None,
                        attachments: Vec::new(),
                    });
                }
                true
            }
            "/mute" => {
                self.emit(UiAction::ToggleMute {
                    room_id: room_id.to_owned(),
                    muted: true,
                });
                true
            }
            "/unmute" => {
                self.emit(UiAction::ToggleMute {
                    room_id: room_id.to_owned(),
                    muted: false,
                });
                true
            }
            _ => false, // Let gomuks handle /me, /notice, /plain, /html, /shrug, /tableflip, /unflip, /rainbow
        }
    }

    pub fn send_thread_message(&mut self, tx: &mut Tx) {
        if !self.chat.thread.open {
            return;
        }
        let text = self.thread_composer_edit.text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        let room_id = self.chat.thread.room_id.clone();
        let root_id = self.chat.thread.root_event_id.clone();
        let mentions = self.extract_mentions(&room_id, &text);
        self.thread_composer_edit.replace_text(String::new());
        self.emit(UiAction::SendMessage {
            room_id,
            text,
            reply_to: None,
            edit_event_id: None,
            thread_root: Some(root_id),
            mentions,
            attachments: Vec::new(),
        });
        tx.scroll_to_bottom("thread-scroll");
    }

    pub fn send_quick_bot_command(&mut self, cmd: &str, tx: &mut Tx) {
        let Some(room_id) = self.chat.selected_room_id.clone() else {
            return;
        };
        if cmd.ends_with(' ') {
            self.composer_edit.replace_text(cmd.to_owned());
            tx.focus("composer-input", false);
        } else {
            self.emit(UiAction::SendMessage {
                room_id,
                text: cmd.to_owned(),
                reply_to: None,
                edit_event_id: None,
                thread_root: None,
                mentions: None,
                attachments: Vec::new(),
            });
            tx.scroll_to_bottom("chat-scroll");
        }
    }

    pub fn insert_composer_text(&mut self, snippet: &str, tx: &mut Tx) {
        let len = self.composer_edit.text.len();
        let lo = self.composer_edit.anchor.min(self.composer_edit.focus).min(len);
        let hi = self.composer_edit.anchor.max(self.composer_edit.focus).min(len);
        let lo = clamp_char_boundary(&self.composer_edit.text, lo);
        let hi = clamp_char_boundary(&self.composer_edit.text, hi);
        let mut s = String::with_capacity(len + snippet.len());
        s.push_str(&self.composer_edit.text[..lo]);
        s.push_str(snippet);
        s.push_str(&self.composer_edit.text[hi..]);
        let next_pos = lo + snippet.len();
        self.composer_edit.replace_text_recorded(s);
        self.composer_edit.anchor = next_pos;
        self.composer_edit.focus = next_pos;
        tx.focus(self.composer_input_key(), false);
    }

    /// Wraps the current composer selection with `prefix`/`suffix`, or inserts `prefix + placeholder + suffix` at caret.
    pub fn wrap_composer_selection(
        &mut self,
        prefix: &str,
        suffix: &str,
        placeholder: &str,
        tx: &mut Tx,
    ) {
        let len = self.composer_edit.text.len();
        let lo = clamp_char_boundary(
            &self.composer_edit.text,
            self.composer_edit.anchor.min(self.composer_edit.focus).min(len),
        );
        let hi = clamp_char_boundary(
            &self.composer_edit.text,
            self.composer_edit.anchor.max(self.composer_edit.focus).min(len),
        );
        let selected = &self.composer_edit.text[lo..hi];
        let was_empty = selected.is_empty();
        let inner = if was_empty {
            placeholder
        } else {
            selected
        };
        let mut s = String::with_capacity(len + prefix.len() + inner.len() + suffix.len());
        s.push_str(&self.composer_edit.text[..lo]);
        s.push_str(prefix);
        s.push_str(inner);
        s.push_str(suffix);
        s.push_str(&self.composer_edit.text[hi..]);
        let sel_start = lo + prefix.len();
        let sel_end = sel_start + inner.len();
        self.composer_edit.replace_text_recorded(s);
        if was_empty {
            self.composer_edit.anchor = sel_start;
            self.composer_edit.focus = sel_end;
        } else {
            self.composer_edit.anchor = sel_end + suffix.len();
            self.composer_edit.focus = sel_end + suffix.len();
        }
        tx.focus(self.composer_input_key(), false);
    }

    pub fn start_reply(
        &mut self,
        event_id: String,
        sender_name: String,
        preview: String,
        tx: &mut Tx,
    ) {
        self.chat.composer_target = ComposerTarget::Reply {
            event_id,
            sender_name,
            preview,
        };
        tx.focus(self.composer_input_key(), false);
    }

    pub fn start_edit(&mut self, event_id: String, current_text: String, tx: &mut Tx) {
        self.clear_staged_attachments();
        let preview: String = current_text.chars().take(72).collect();
        self.chat.composer_target = ComposerTarget::Edit {
            event_id,
            original_preview: preview,
        };
        self.composer_edit.replace_text(current_text);
        tx.focus(self.composer_input_key(), false);
    }

    pub fn start_edit_last_own_message(&mut self, tx: &mut Tx) -> bool {
        let Some(room) = self.chat.selected_room() else {
            return false;
        };
        let last_own = room.projected.iter().rev().find(|m| {
            m.is_own
                && !m.event_id.starts_with('~')
                && matches!(
                    m.kind,
                    chat_state::MessageKind::Text
                        | chat_state::MessageKind::Emote
                        | chat_state::MessageKind::Notice
                )
        });
        if let Some(m) = last_own {
            let eid = m.event_id.clone();
            let src = m.edit_source.clone();
            self.start_edit(eid, src, tx);
            true
        } else {
            false
        }
    }

    pub fn cancel_composer_target(&mut self) -> bool {
        if self.chat.composer_target != ComposerTarget::Normal {
            let was_edit = matches!(self.chat.composer_target, ComposerTarget::Edit { .. });
            self.chat.composer_target = ComposerTarget::Normal;
            if was_edit {
                let restored = self
                    .chat
                    .selected_room_id
                    .as_deref()
                    .and_then(|rid| self.chat.drafts.get(rid))
                    .cloned()
                    .unwrap_or_default();
                self.composer_edit.replace_text(restored);
            }
            return true;
        }
        false
    }

    pub fn notify_typing_activity(&mut self) {
        let Some(room_id) = self.chat.selected_room_id.clone() else {
            return;
        };
        let non_empty = !self.composer_edit.text.trim().is_empty();
        if !non_empty {
            if self
                .last_typing_sent
                .as_ref()
                .is_some_and(|(rid, _)| rid == &room_id)
            {
                self.last_typing_sent = None;
                self.emit(UiAction::SetTyping {
                    room_id,
                    active: false,
                });
            }
            return;
        }
        let now = Instant::now();
        let should_send = self.last_typing_sent.as_ref().is_none_or(|(rid, prev)| {
            rid != &room_id || now.duration_since(*prev).as_secs() >= 8
        });
        if should_send {
            self.last_typing_sent = Some((room_id.clone(), now));
            self.emit(UiAction::SetTyping {
                room_id,
                active: true,
            });
        }
    }

    pub fn stage_pasted_image(&mut self, png_bytes: Vec<u8>, w: u32, h: u32) {
        if matches!(self.chat.composer_target, ComposerTarget::Edit { .. }) {
            self.chat.composer_target = ComposerTarget::Normal;
        }
        let id = self.chat.next_attachment_id;
        self.chat.next_attachment_id += 1;
        if let Some(cache) = self.images.as_ref() {
            let thumb = cache.load_scaled(png_bytes.clone(), 64.0, 2.0);
            self.staged_thumbs.insert(id, thumb);
        }
        self.chat.staged_attachments.push(StagedAttachment {
            id,
            filename: format!("clipboard-{id}.png"),
            mime: "image/png".to_owned(),
            bytes: png_bytes,
            source_path: None,
            dims: Some((w, h)),
        });
        self.set_toast(format!("Attached clipboard image ({w}×{h})"));
    }

    /// Offloads filesystem reads to the async backend worker (zero UI-thread blocking).
    pub fn stage_attachment_paths(&mut self, paths: &[PathBuf]) {
        if paths.is_empty() {
            return;
        }
        if self.action_sink.is_some() {
            self.emit(UiAction::StageAttachmentPaths {
                paths: paths.to_vec(),
            });
        } else {
            for path in paths {
                self.stage_single_path(path);
            }
        }
    }

    /// Receives pre-read attachment bytes back from the async worker thread.
    pub fn push_staged_file(
        &mut self,
        filename: String,
        mime: String,
        bytes: Vec<u8>,
        source_path: Option<PathBuf>,
    ) {
        if bytes.is_empty() {
            return;
        }
        if matches!(self.chat.composer_target, ComposerTarget::Edit { .. }) {
            self.chat.composer_target = ComposerTarget::Normal;
        }
        let id = self.chat.next_attachment_id;
        self.chat.next_attachment_id += 1;
        if mime.starts_with("image/")
            && let Some(cache) = self.images.as_ref()
        {
            let clean_bytes = super::sanitize_jpeg_empty_dht(bytes.clone());
            let thumb = cache.load_scaled(clean_bytes, 64.0, 2.0);
            self.staged_thumbs.insert(id, thumb);
        }
        self.chat.staged_attachments.push(StagedAttachment {
            id,
            filename,
            mime,
            bytes,
            source_path,
            dims: None,
        });
    }

    fn stage_single_path(&mut self, path: &Path) {
        let Ok(bytes) = std::fs::read(path) else {
            self.set_toast(format!("Could not read {}", path.display()));
            return;
        };
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("attachment.bin")
            .to_owned();
        let mime = mime_guess::from_path(path)
            .first_or_octet_stream()
            .essence_str()
            .to_owned();
        self.push_staged_file(filename, mime, bytes, Some(path.to_path_buf()));
    }

    pub fn remove_staged_attachment(&mut self, id: u64) {
        self.chat.staged_attachments.retain(|a| a.id != id);
        if let Some(img) = self.staged_thumbs.remove(&id)
            && let Some(cache) = self.images.as_ref()
        {
            cache.evict(img.id());
        }
    }

    pub fn clear_staged_attachments(&mut self) {
        self.chat.staged_attachments.clear();
        if let Some(cache) = self.images.as_ref() {
            for img in self.staged_thumbs.values() {
                cache.evict(img.id());
            }
        }
        self.staged_thumbs.clear();
    }
}
