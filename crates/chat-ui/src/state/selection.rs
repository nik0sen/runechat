// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashSet;

use chat_state::{MessageKind, TimelineMessage, strip_bridge_suffix};
use rune::{FileDialogOptions, Tx};

use super::{ActiveModal, DownloadMediaItem, ForwardSummary, MessageSelection, UiAction, UiState};

#[derive(Debug, Clone, Default)]
pub struct SelectedMessagesStats {
    pub row_count: usize,
    pub event_count: usize,
    pub media_count: usize,
    pub all_own: bool,
    pub has_copyable: bool,
}

#[derive(Debug, Clone)]
pub struct ForwardTargetRoom {
    pub room_id: String,
    pub name: String,
    pub subtitle: String,
    pub avatar_mxc: Option<String>,
}

/// Returns whether a projected timeline row can participate in multi-message selection.
pub fn is_message_selectable(msg: &TimelineMessage) -> bool {
    if matches!(
        msg.kind,
        MessageKind::StateSummary
            | MessageKind::Redacted
            | MessageKind::DecryptionError
            | MessageKind::CallNotice
    ) {
        return false;
    }
    if matches!(msg.kind, MessageKind::MediaAlbum | MessageKind::FileBundle)
        && !msg.bundle_items.is_empty()
    {
        return msg
            .bundle_items
            .iter()
            .any(|b| !b.event_id.is_empty() && !b.event_id.starts_with('~'));
    }
    !msg.event_id.is_empty() && !msg.event_id.starts_with('~')
}

fn message_copy_text(msg: &TimelineMessage) -> Option<String> {
    if let Some(cap) = msg
        .media_caption
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(cap.to_owned());
    }
    match msg.kind {
        MessageKind::Text | MessageKind::Emote | MessageKind::Notice => {
            let trimmed = msg.body.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        }
        MessageKind::Poll => msg
            .poll
            .as_ref()
            .map(|p| p.question.trim().to_owned())
            .filter(|s| !s.is_empty()),
        MessageKind::File | MessageKind::Video | MessageKind::Audio => msg
            .media_filename
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        MessageKind::FileBundle => {
            let names: Vec<&str> = msg
                .bundle_items
                .iter()
                .filter_map(|b| b.filename.as_deref().map(str::trim))
                .filter(|s| !s.is_empty())
                .collect();
            (!names.is_empty()).then(|| names.join(", "))
        }
        MessageKind::Location => msg.location.as_ref().map(|loc| {
            if loc.description.trim().is_empty() {
                loc.geo_uri.clone()
            } else {
                format!("{} ({})", loc.description.trim(), loc.geo_uri)
            }
        }),
        _ => None,
    }
}

fn message_forward_preview(msg: &TimelineMessage) -> String {
    let raw = match msg.kind {
        MessageKind::MediaAlbum => msg
            .media_caption
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|c| format!("{} · {}", msg.body, c.trim()))
            .unwrap_or_else(|| msg.body.clone()),
        MessageKind::FileBundle => msg
            .media_caption
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|c| format!("{} · {}", msg.body, c.trim()))
            .unwrap_or_else(|| msg.body.clone()),
        MessageKind::Image => msg
            .media_caption
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|c| format!("Photo · {}", c.trim()))
            .unwrap_or_else(|| "Photo".to_owned()),
        MessageKind::Video => msg
            .media_caption
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|c| format!("Video · {}", c.trim()))
            .unwrap_or_else(|| {
                msg.media_filename
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .map(|f| format!("Video · {f}"))
                    .unwrap_or_else(|| "Video".to_owned())
            }),
        MessageKind::Audio => "Voice note".to_owned(),
        MessageKind::Sticker => "Sticker".to_owned(),
        MessageKind::File => msg
            .media_filename
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|f| format!("File · {f}"))
            .unwrap_or_else(|| "File".to_owned()),
        MessageKind::Poll => msg
            .poll
            .as_ref()
            .map(|p| format!("Poll · {}", p.question.trim()))
            .unwrap_or_else(|| "Poll".to_owned()),
        MessageKind::Location => msg
            .location
            .as_ref()
            .map(|l| {
                if l.description.trim().is_empty() {
                    "Location".to_owned()
                } else {
                    format!("Location · {}", l.description.trim())
                }
            })
            .unwrap_or_else(|| "Location".to_owned()),
        _ => msg.body.trim().to_owned(),
    };
    let clean: String = raw
        .replace('\n', " ")
        .chars()
        .take(80)
        .collect();
    if raw.chars().count() > 80 {
        format!("{clean}…")
    } else if clean.is_empty() {
        "Message".to_owned()
    } else {
        clean
    }
}

fn default_ext_for_mime(mime: Option<&str>, is_photo: bool) -> &'static str {
    match mime.map(|m| m.split(';').next().unwrap_or("").trim().to_ascii_lowercase()).as_deref() {
        Some("image/jpeg" | "image/jpg") => "jpg",
        Some("image/png") => "png",
        Some("image/webp") => "webp",
        Some("image/gif") => "gif",
        Some("image/avif") => "avif",
        Some("video/mp4") => "mp4",
        Some("video/webm") => "webm",
        Some("video/quicktime") => "mov",
        Some("audio/ogg") => "ogg",
        Some("audio/mpeg") => "mp3",
        Some("audio/mp4" | "audio/m4a") => "m4a",
        Some("application/pdf") => "pdf",
        _ if is_photo => "jpg",
        _ => "bin",
    }
}

/// Collects all downloadable media items from a grouped `MediaAlbum` or `FileBundle` row.
pub fn collect_bundle_download_items(msg: &TimelineMessage) -> Vec<DownloadMediaItem> {
    if !matches!(msg.kind, MessageKind::MediaAlbum | MessageKind::FileBundle)
        || msg.bundle_items.len() < 2
    {
        return Vec::new();
    }
    let is_album = matches!(msg.kind, MessageKind::MediaAlbum);
    msg.bundle_items
        .iter()
        .enumerate()
        .filter_map(|(idx, item)| {
            let mxc = item.mxc.as_deref()?.to_owned();
            let ext = default_ext_for_mime(item.mimetype.as_deref(), is_album);
            let filename = item
                .filename
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    if is_album {
                        format!("photo-{}.{ext}", idx + 1)
                    } else {
                        format!("attachment-{}.{ext}", idx + 1)
                    }
                });
            Some(DownloadMediaItem {
                mxc,
                encrypted: item.encrypted,
                keys: item.keys.clone(),
                filename,
            })
        })
        .collect()
}

fn collect_message_download_items(msg: &TimelineMessage, out: &mut Vec<DownloadMediaItem>) {
    if matches!(msg.kind, MessageKind::MediaAlbum | MessageKind::FileBundle)
        && msg.bundle_items.len() >= 2
    {
        out.extend(collect_bundle_download_items(msg));
        return;
    }
    let is_media = matches!(
        msg.kind,
        MessageKind::Image
            | MessageKind::Video
            | MessageKind::Audio
            | MessageKind::File
            | MessageKind::Sticker
    );
    if !is_media {
        return;
    }
    let Some(mxc) = msg.media_mxc.as_deref() else {
        return;
    };
    let is_photo = matches!(msg.kind, MessageKind::Image | MessageKind::Sticker);
    let ext = default_ext_for_mime(msg.media_mimetype.as_deref(), is_photo);
    let fallback_prefix = match msg.kind {
        MessageKind::Image | MessageKind::Sticker => "photo",
        MessageKind::Video => "video",
        MessageKind::Audio => "voice-note",
        _ => "file",
    };
    let filename = msg
        .media_filename
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{fallback_prefix}-{}.{ext}", out.len() + 1));
    out.push(DownloadMediaItem {
        mxc: mxc.to_owned(),
        encrypted: msg.media_encrypted,
        keys: msg.media_keys.clone(),
        filename,
    });
}

fn expand_row_event_ids(msg: &TimelineMessage, out: &mut Vec<String>) {
    if matches!(msg.kind, MessageKind::MediaAlbum | MessageKind::FileBundle)
        && !msg.bundle_items.is_empty()
    {
        for item in &msg.bundle_items {
            if !item.event_id.is_empty() && !item.event_id.starts_with('~') {
                out.push(item.event_id.clone());
            }
        }
    } else if !msg.event_id.is_empty() && !msg.event_id.starts_with('~') {
        out.push(msg.event_id.clone());
    }
}

pub fn build_forward_summary_for_rows(rows: &[&TimelineMessage]) -> ForwardSummary {
    let mut photos = 0usize;
    let mut files = 0usize;
    let mut videos = 0usize;
    let mut audio = 0usize;
    let mut texts = 0usize;
    let mut total_events = 0usize;

    for m in rows {
        match m.kind {
            MessageKind::MediaAlbum => {
                let n = m
                    .bundle_items
                    .iter()
                    .filter(|b| !b.event_id.is_empty() && !b.event_id.starts_with('~'))
                    .count()
                    .max(1);
                photos += n;
                total_events += n;
            }
            MessageKind::FileBundle => {
                let n = m
                    .bundle_items
                    .iter()
                    .filter(|b| !b.event_id.is_empty() && !b.event_id.starts_with('~'))
                    .count()
                    .max(1);
                files += n;
                total_events += n;
            }
            MessageKind::Image | MessageKind::Sticker => {
                photos += 1;
                total_events += 1;
            }
            MessageKind::File => {
                files += 1;
                total_events += 1;
            }
            MessageKind::Video => {
                videos += 1;
                total_events += 1;
            }
            MessageKind::Audio => {
                audio += 1;
                total_events += 1;
            }
            _ => {
                texts += 1;
                total_events += 1;
            }
        }
    }

    let title = if total_events <= 1 {
        "Forward Message".to_owned()
    } else if photos == total_events {
        format!("Forward {photos} Photos")
    } else if files == total_events {
        format!("Forward {files} Files")
    } else if videos == total_events {
        format!("Forward {videos} Videos")
    } else {
        format!("Forward {total_events} Messages")
    };

    let mut parts: Vec<String> = Vec::new();
    if texts > 0 {
        parts.push(if texts == 1 {
            "1 message".to_owned()
        } else {
            format!("{texts} messages")
        });
    }
    if photos > 0 {
        parts.push(if photos == 1 {
            "1 photo".to_owned()
        } else {
            format!("{photos} photos")
        });
    }
    if videos > 0 {
        parts.push(if videos == 1 {
            "1 video".to_owned()
        } else {
            format!("{videos} videos")
        });
    }
    if files > 0 {
        parts.push(if files == 1 {
            "1 file".to_owned()
        } else {
            format!("{files} files")
        });
    }
    if audio > 0 {
        parts.push(if audio == 1 {
            "1 voice note".to_owned()
        } else {
            format!("{audio} voice notes")
        });
    }

    let subtitle = if total_events > 1 && parts.len() > 1 {
        Some(parts.join(" · "))
    } else {
        None
    };

    let previews: Vec<String> = rows.iter().take(2).map(|m| message_forward_preview(m)).collect();
    let overflow = rows.len().saturating_sub(2);

    ForwardSummary {
        title,
        subtitle,
        previews,
        overflow,
    }
}

impl UiState {
    pub fn is_selecting_room(&self, room_id: &str) -> bool {
        self.msg_selection
            .as_ref()
            .is_some_and(|sel| sel.room_id == room_id)
    }

    pub fn is_row_selected(&self, room_id: &str, row_key: &str) -> bool {
        self.msg_selection
            .as_ref()
            .is_some_and(|sel| sel.room_id == room_id && sel.row_keys.contains(row_key))
    }

    pub fn enter_message_selection(
        &mut self,
        room_id: String,
        initial_row_key: Option<String>,
        tx: &mut Tx,
    ) {
        tx.clear_text_selection();
        self.focus_composer.open = false;
        self.composer_edit.set_return_inserts_newline(false);
        let mut row_keys = HashSet::new();
        let mut had_any = false;
        let anchor_row_key = initial_row_key.filter(|rk| {
            self.chat
                .rooms
                .get(&room_id)
                .and_then(|r| r.projected.iter().find(|m| m.row_key == *rk))
                .is_some_and(is_message_selectable)
        });
        if let Some(ref rk) = anchor_row_key {
            row_keys.insert(rk.clone());
            had_any = true;
        }
        self.msg_selection = Some(MessageSelection {
            room_id,
            row_keys,
            anchor_row_key,
            had_any,
        });
    }

    pub fn exit_message_selection(&mut self, tx: Option<&mut Tx>) -> bool {
        if self.msg_selection.take().is_some() {
            if let Some(tx) = tx {
                tx.focus("composer-input", false);
            }
            return true;
        }
        false
    }

    pub fn toggle_message_selected(&mut self, room_id: &str, row_key: &str, tx: &mut Tx) {
        let selectable = self
            .chat
            .rooms
            .get(room_id)
            .and_then(|r| r.projected.iter().find(|m| m.row_key == row_key))
            .is_some_and(is_message_selectable);
        if !selectable {
            return;
        }
        let mut should_exit = false;
        if let Some(sel) = self.msg_selection.as_mut()
            && sel.room_id == room_id
        {
            if sel.row_keys.contains(row_key) {
                sel.row_keys.remove(row_key);
                if sel.row_keys.is_empty() && sel.had_any {
                    should_exit = true;
                }
            } else {
                sel.row_keys.insert(row_key.to_owned());
                sel.anchor_row_key = Some(row_key.to_owned());
                sel.had_any = true;
            }
        }
        if should_exit {
            self.exit_message_selection(Some(tx));
        }
    }

    pub fn select_message_range(&mut self, room_id: &str, to_row_key: &str, tx: &mut Tx) {
        let Some(anchor) = self
            .msg_selection
            .as_ref()
            .filter(|s| s.room_id == room_id)
            .and_then(|s| s.anchor_row_key.clone())
        else {
            self.toggle_message_selected(room_id, to_row_key, tx);
            return;
        };
        let keys_in_range: Vec<String> = {
            let Some(room) = self.chat.rooms.get(room_id) else {
                return;
            };
            let Some(a_idx) = room.projected.iter().position(|m| m.row_key == anchor) else {
                return;
            };
            let Some(b_idx) = room.projected.iter().position(|m| m.row_key == to_row_key) else {
                return;
            };
            let (lo, hi) = if a_idx <= b_idx {
                (a_idx, b_idx)
            } else {
                (b_idx, a_idx)
            };
            room.projected[lo..=hi]
                .iter()
                .filter(|m| is_message_selectable(m))
                .map(|m| m.row_key.clone())
                .collect()
        };
        if keys_in_range.is_empty() {
            return;
        }
        if let Some(sel) = self.msg_selection.as_mut()
            && sel.room_id == room_id
        {
            for k in keys_in_range {
                sel.row_keys.insert(k);
            }
            sel.anchor_row_key = Some(to_row_key.to_owned());
            sel.had_any = true;
        }
    }

    pub fn selected_messages_stats(&self, room_id: &str) -> SelectedMessagesStats {
        let Some(sel) = self.msg_selection.as_ref().filter(|s| s.room_id == room_id) else {
            return SelectedMessagesStats::default();
        };
        let Some(room) = self.chat.rooms.get(room_id) else {
            return SelectedMessagesStats::default();
        };
        let mut stats = SelectedMessagesStats {
            all_own: true,
            ..Default::default()
        };
        let mut ev_buf = Vec::new();
        let mut dl_buf = Vec::new();
        for msg in &room.projected {
            if !sel.row_keys.contains(&msg.row_key) || !is_message_selectable(msg) {
                continue;
            }
            stats.row_count += 1;
            ev_buf.clear();
            expand_row_event_ids(msg, &mut ev_buf);
            stats.event_count += ev_buf.len();
            dl_buf.clear();
            collect_message_download_items(msg, &mut dl_buf);
            stats.media_count += dl_buf.len();
            if !msg.is_own {
                stats.all_own = false;
            }
            if !stats.has_copyable && message_copy_text(msg).is_some() {
                stats.has_copyable = true;
            }
        }
        if stats.row_count == 0 {
            stats.all_own = false;
        }
        stats
    }

    pub fn copy_selected_messages(&mut self, tx: &mut Tx) {
        let Some(sel) = self.msg_selection.as_ref() else {
            return;
        };
        let room_id = sel.room_id.clone();
        let (room_bridge, _) = self.chat.effective_bridge_for_room(&room_id);
        let Some(room) = self.chat.rooms.get(&room_id) else {
            return;
        };
        let mut items: Vec<(String, String)> = Vec::new();
        for msg in &room.projected {
            if !sel.row_keys.contains(&msg.row_key) || !is_message_selectable(msg) {
                continue;
            }
            if let Some(txt) = message_copy_text(msg) {
                let sender = strip_bridge_suffix(&msg.sender_name, room_bridge.as_ref()).to_owned();
                items.push((sender, txt));
            }
        }
        if items.is_empty() {
            return;
        }
        let multi_sender = items
            .first()
            .is_some_and(|(first, _)| items.iter().any(|(s, _)| s != first));
        let copied = if multi_sender {
            items
                .iter()
                .map(|(s, t)| format!("{s}: {t}"))
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            items
                .iter()
                .map(|(_, t)| t.as_str())
                .collect::<Vec<_>>()
                .join("\n\n")
        };
        let n = items.len();
        tx.copy(copied);
        self.exit_message_selection(Some(tx));
        let toast = if n == 1 {
            "Copied message".to_owned()
        } else {
            format!("Copied {n} messages")
        };
        self.set_toast_tx(toast, tx);
    }

    /// Opens a native folder picker to save all `items` into a chosen directory.
    pub fn prompt_download_media_batch(&mut self, items: Vec<DownloadMediaItem>, tx: &mut Tx) {
        if items.is_empty() {
            return;
        }
        let count = items.len();
        let title = if count == 1 {
            "Save item to folder".to_owned()
        } else {
            format!("Save {count} items to folder")
        };
        let opts = FileDialogOptions {
            title,
            ..Default::default()
        }
        .confirm_label("Save Here");
        tx.open_folder(opts, move |st: &mut UiState, res, tx| {
            st.active_modal = None;
            st.context_anchor = None;
            if let Ok(Some(dir)) = res {
                st.exit_message_selection(Some(tx));
                let toast = if count == 1 {
                    "Saving item…".to_owned()
                } else {
                    format!("Saving {count} items…")
                };
                st.set_toast_tx(toast, tx);
                st.emit(UiAction::SaveMediaBatchToDir { items, dir });
            }
        });
    }

    pub fn download_selected_messages(&mut self, tx: &mut Tx) {
        let Some(sel) = self.msg_selection.as_ref() else {
            return;
        };
        let room_id = sel.room_id.clone();
        let items = {
            let Some(room) = self.chat.rooms.get(&room_id) else {
                return;
            };
            let mut out = Vec::new();
            for msg in &room.projected {
                if sel.row_keys.contains(&msg.row_key) && is_message_selectable(msg) {
                    collect_message_download_items(msg, &mut out);
                }
            }
            out
        };
        if !items.is_empty() {
            self.prompt_download_media_batch(items, tx);
        }
    }

    pub fn open_forward_for_selection(&mut self, tx: &mut Tx) {
        let Some(sel) = self.msg_selection.as_ref() else {
            return;
        };
        let room_id = sel.room_id.clone();
        let (event_ids, summary) = {
            let Some(room) = self.chat.rooms.get(&room_id) else {
                return;
            };
            let rows: Vec<&TimelineMessage> = room
                .projected
                .iter()
                .filter(|m| sel.row_keys.contains(&m.row_key) && is_message_selectable(m))
                .collect();
            if rows.is_empty() {
                return;
            }
            let mut ids = Vec::new();
            for m in &rows {
                expand_row_event_ids(m, &mut ids);
            }
            (ids, build_forward_summary_for_rows(&rows))
        };
        if event_ids.is_empty() {
            return;
        }
        self.open_forward_events(room_id, event_ids, summary, tx);
    }

    pub fn open_forward_events(
        &mut self,
        from_room_id: String,
        event_ids: Vec<String>,
        summary: ForwardSummary,
        tx: &mut Tx,
    ) {
        if event_ids.is_empty() {
            return;
        }
        self.forward_filter_edit.replace_text(String::new());
        self.forward_selected_idx = 0;
        self.context_anchor = None;
        self.active_modal = Some(ActiveModal::ForwardMessages {
            from_room_id,
            event_ids,
            summary,
        });
        tx.focus("forward-filter-input", false);
    }

    pub fn request_delete_selected_messages(&mut self, tx: &mut Tx) {
        let Some(sel) = self.msg_selection.as_ref() else {
            return;
        };
        let room_id = sel.room_id.clone();
        let (row_count, event_ids, all_own) = {
            let Some(room) = self.chat.rooms.get(&room_id) else {
                return;
            };
            let mut ids = Vec::new();
            let mut rows = 0usize;
            let mut own = true;
            for msg in &room.projected {
                if !sel.row_keys.contains(&msg.row_key) || !is_message_selectable(msg) {
                    continue;
                }
                if !msg.is_own {
                    own = false;
                }
                rows += 1;
                expand_row_event_ids(msg, &mut ids);
            }
            (rows, ids, own)
        };
        if !all_own || event_ids.is_empty() {
            return;
        }
        if event_ids.len() == 1 {
            let eid = event_ids[0].clone();
            self.exit_message_selection(Some(tx));
            self.emit(UiAction::RedactEvent {
                room_id,
                event_id: eid,
            });
            return;
        }
        self.context_anchor = None;
        self.active_modal = Some(ActiveModal::ConfirmBatchDelete {
            room_id,
            event_ids,
            row_count,
        });
    }

    pub fn confirm_batch_delete(&mut self, room_id: String, event_ids: Vec<String>, tx: &mut Tx) {
        let n = event_ids.len();
        self.active_modal = None;
        self.exit_message_selection(Some(tx));
        for eid in event_ids {
            self.emit(UiAction::RedactEvent {
                room_id: room_id.clone(),
                event_id: eid,
            });
        }
        self.set_toast_tx(format!("Deleted {n} messages"), tx);
    }

    pub fn execute_forward_to_room(
        &mut self,
        from_room_id: String,
        event_ids: Vec<String>,
        to_room_id: String,
        to_room_name: String,
        tx: &mut Tx,
    ) {
        if event_ids.is_empty() {
            return;
        }
        let count = event_ids.len();
        self.active_modal = None;
        self.context_anchor = None;
        self.exit_message_selection(Some(tx));
        self.emit(UiAction::ForwardMessages {
            from_room_id,
            event_ids,
            to_room_id,
            to_room_name: to_room_name.clone(),
        });
        let toast = if count == 1 {
            format!("Forwarding to {to_room_name}…")
        } else {
            format!("Forwarding {count} items to {to_room_name}…")
        };
        self.set_toast_tx(toast, tx);
    }

    /// Searches all joined non-space rooms (independent of active Space filter),
    /// sorted by recent activity with clean bridge-stripped names.
    pub fn forward_target_rooms(&self) -> Vec<ForwardTargetRoom> {
        let q = self.forward_filter_edit.text.trim().to_ascii_lowercase();
        let mut items: Vec<(i64, ForwardTargetRoom)> = self
            .chat
            .rooms
            .values()
            .filter(|r| !r.meta.is_space())
            .filter_map(|r| {
                let (bridge, acc) = self.chat.effective_bridge_for_room(&r.meta.room_id);
                let raw = r.display_name();
                let name = strip_bridge_suffix(&raw, bridge.as_ref()).trim().to_owned();
                let name = if name.is_empty() { raw } else { name };
                if !q.is_empty()
                    && !name.to_ascii_lowercase().contains(&q)
                    && !r.meta.room_id.to_ascii_lowercase().contains(&q)
                {
                    return None;
                }
                let is_dm = r.meta.dm_partner().is_some();
                let subtitle = match bridge {
                    Some(b) => {
                        let acc_str = acc
                            .as_ref()
                            .filter(|a| a.account_count > 1)
                            .map(|a| format!(" · {}", a.label))
                            .unwrap_or_default();
                        format!("{}{}", b.label(), acc_str)
                    }
                    None => {
                        if is_dm {
                            "Direct".to_owned()
                        } else {
                            "Group".to_owned()
                        }
                    }
                };
                Some((
                    r.meta.sorting_timestamp,
                    ForwardTargetRoom {
                        room_id: r.meta.room_id.clone(),
                        name,
                        subtitle,
                        avatar_mxc: r.meta.avatar.clone(),
                    },
                ))
            })
            .collect();

        items.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.name.to_ascii_lowercase().cmp(&b.1.name.to_ascii_lowercase()))
        });
        items.truncate(30);
        items.into_iter().map(|(_, item)| item).collect()
    }
}
