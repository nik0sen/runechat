// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashSet;
use std::path::PathBuf;

use chat_state::SidebarListEntry;
use gomuks_client::{EncryptedFileKeys, GomuksClient};
use rune::ImageLimits;

use super::{ActiveModal, RightDrawerTab, RoomInfoSection, UiAction, UiState};

/// Executes `f` with the formatted media cache key (`a:<mxc>` or `m:<mxc>`) using a
/// stack buffer for normal-length MXC URLs (zero heap allocation on hot render lookups).
fn with_media_key<R>(mxc: &str, avatar_thumb: bool, f: impl FnOnce(&str) -> R) -> R {
    let prefix = if avatar_thumb { b"a:" } else { b"m:" };
    let total = 2 + mxc.len();
    if total <= 192 {
        let mut buf = [0u8; 192];
        buf[0..2].copy_from_slice(prefix);
        buf[2..total].copy_from_slice(mxc.as_bytes());
        // SAFETY-FREE: `prefix` is ASCII and `mxc` is valid UTF-8, so `buf[..total]` is valid UTF-8.
        if let Ok(key) = std::str::from_utf8(&buf[..total]) {
            return f(key);
        }
    }
    let owned = UiState::media_cache_key(mxc, avatar_thumb);
    f(&owned)
}

impl UiState {
    pub fn media_cache_key(mxc: &str, avatar_thumb: bool) -> String {
        if avatar_thumb {
            format!("a:{mxc}")
        } else {
            format!("m:{mxc}")
        }
    }

    /// Returns whether a cached image has an entry in `loaded_images` (mounted/decoding/ready).
    pub fn is_media_loaded(&self, mxc: Option<&str>, avatar_thumb: bool) -> bool {
        let Some(m) = mxc else {
            return false;
        };
        with_media_key(m, avatar_thumb, |k| self.loaded_images.contains_key(k))
    }

    /// Returns whether a cached image has finished background decoding and has ready GPU pixels.
    pub fn is_media_ready(&self, mxc: Option<&str>, avatar_thumb: bool) -> bool {
        let Some(m) = mxc else {
            return false;
        };
        with_media_key(m, avatar_thumb, |k| {
            self.loaded_images.get(k).is_some_and(|im| im.size().is_some())
        })
    }

    /// Returns whether a cached image failed decoding or downloading.
    pub fn is_media_failed(&self, mxc: Option<&str>, avatar_thumb: bool) -> bool {
        let Some(m) = mxc else {
            return false;
        };
        with_media_key(m, avatar_thumb, |k| {
            self.failed_media.contains(k)
                || self
                    .loaded_images
                    .get(k)
                    .is_some_and(|im| im.error().is_some())
        })
    }

    pub fn ensure_media_requested(
        &mut self,
        mxc: &str,
        encrypted: bool,
        avatar_thumb: bool,
        keys: Option<EncryptedFileKeys>,
    ) {
        if !mxc.starts_with("mxc://") {
            return;
        }
        let key = Self::media_cache_key(mxc, avatar_thumb);
        if self.loaded_images.contains_key(&key)
            || self.pending_media.contains(&key)
            || self.failed_media.contains(&key)
        {
            return;
        }
        self.pending_media.insert(key.clone());
        self.emit(UiAction::RequestMedia {
            cache_key: key,
            mxc: mxc.to_owned(),
            encrypted,
            avatar_thumb,
            keys,
        });
    }

    pub fn retry_media(
        &mut self,
        mxc: &str,
        encrypted: bool,
        avatar_thumb: bool,
        keys: Option<EncryptedFileKeys>,
    ) {
        let key = Self::media_cache_key(mxc, avatar_thumb);
        self.failed_media.remove(&key);
        self.loaded_images.remove(&key);
        self.ensure_media_requested(mxc, encrypted, avatar_thumb, keys);
    }

    pub fn store_decoded_image(&mut self, cache_key: String, bytes: Vec<u8>, avatar_thumb: bool) {
        self.store_decoded_image_with_path(cache_key, bytes, avatar_thumb, None);
    }

    pub fn store_decoded_image_with_path(
        &mut self,
        cache_key: String,
        bytes: Vec<u8>,
        avatar_thumb: bool,
        disk_path: Option<PathBuf>,
    ) {
        self.pending_media.remove(&cache_key);
        if let Some(p) = disk_path {
            self.media_disk_paths.insert(cache_key.clone(), p);
        }
        let Some(cache) = self.images.as_ref() else {
            return;
        };
        let is_gif = bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a");
        let bytes = sanitize_jpeg_empty_dht(bytes);
        let img = if avatar_thumb {
            cache.load_scaled(bytes, 48.0, 2.0)
        } else if is_gif {
            // Stream larger animated GIFs so RAM stays bounded while still animating inline!
            let limits = ImageLimits::new().with_stream_animations_over(2 * 1024 * 1024);
            cache.load_with_limits(bytes, limits)
        } else {
            cache.load_scaled(bytes, 1080.0, 2.0)
        };
        img.warm();
        self.loaded_images.insert(cache_key.clone(), img);
        if avatar_thumb {
            self.loaded_avatar_lru.push_back(cache_key.clone());
            self.avatar_media_ver = self.avatar_media_ver.wrapping_add(1);
        } else {
            self.loaded_image_lru.push_back(cache_key.clone());
        }
        self.enforce_image_cache_cap();
        self.media_ver = self.media_ver.wrapping_add(1);
        if self.bubbles.rail_visible && self.is_media_relevant_to_bubbles(&cache_key) {
            self.sync_bubble_overlays(false);
        }
    }

    /// Keeps decoded avatar and full-res media handles separately bounded so large inline
    /// media never evicts sidebar/bubble avatars and long sessions stay lean.
    fn enforce_image_cache_cap(&mut self) {
        const MAX_MEDIA_IMAGES: usize = 160;
        const MAX_AVATAR_IMAGES: usize = 512;

        let lightbox_key = self.lightbox.as_ref().map(|lb| lb.cache_key.clone());
        let mut scanned = 0usize;
        let max_scan = self.loaded_image_lru.len();
        while self.loaded_image_lru.len() > MAX_MEDIA_IMAGES && scanned < max_scan {
            scanned += 1;
            let Some(oldest) = self.loaded_image_lru.pop_front() else {
                break;
            };
            if lightbox_key.as_deref() == Some(oldest.as_str()) {
                self.loaded_image_lru.push_back(oldest);
                continue;
            }
            self.media_disk_paths.remove(&oldest);
            if let Some(img) = self.loaded_images.remove(&oldest)
                && let Some(cache) = self.images.as_ref()
            {
                cache.evict(img.id());
            }
        }

        let mut av_scanned = 0usize;
        let av_max = self.loaded_avatar_lru.len();
        while self.loaded_avatar_lru.len() > MAX_AVATAR_IMAGES && av_scanned < av_max {
            av_scanned += 1;
            let Some(oldest) = self.loaded_avatar_lru.pop_front() else {
                break;
            };
            // Keep pinned floating-bubble avatars resident
            let is_bubble_av = oldest.strip_prefix("a:").is_some_and(|mxc| {
                self.bubbles.settings.pinned_rooms.iter().any(|rid| {
                    self.chat
                        .rooms
                        .get(rid)
                        .and_then(|r| r.meta.avatar.as_deref())
                        == Some(mxc)
                })
            });
            if is_bubble_av {
                self.loaded_avatar_lru.push_back(oldest);
                continue;
            }
            self.media_disk_paths.remove(&oldest);
            if let Some(img) = self.loaded_images.remove(&oldest)
                && let Some(cache) = self.images.as_ref()
            {
                cache.evict(img.id());
            }
        }
    }

    /// Called by `App::on_rest` and `App::on_memory_warning` to trim off-screen decoded media.
    pub fn trim_caches_at_rest(&mut self, aggressive: bool) -> bool {
        // Evict GIF picker previews whenever the picker is not open
        if !matches!(self.active_modal, Some(ActiveModal::GifPicker)) && !self.gif_previews.is_empty()
        {
            self.clear_gif_previews();
        }
        // Keep bounded failed/fetched tracking sets
        if self.failed_media.len() > 256 {
            self.failed_media.clear();
        }
        if self.fetched_reply_ids.len() > 512 {
            self.fetched_reply_ids.clear();
        }
        if self.failed_event_ids.len() > 256 {
            self.failed_event_ids.clear();
        }
        if aggressive {
            // Drop paused off-screen video players under memory pressure
            let lb_id = self.video_lightbox.as_ref().map(|v| v.event_id.clone());
            self.video_players.retain(|id, vp| {
                vp.player.is_playing() || lb_id.as_deref() == Some(id.as_str())
            });
            self.video_player_lru
                .retain(|id| self.video_players.contains_key(id));

            let keep_lightbox = self.lightbox.as_ref().map(|lb| lb.cache_key.clone());
            let mut keep_keys: HashSet<String> = HashSet::new();
            if let Some(k) = keep_lightbox {
                keep_keys.insert(k);
            }
            // Keep active room's recent media + avatars
            if let Some(room) = self.chat.selected_room() {
                if let Some(av) = room.meta.avatar.as_deref() {
                    keep_keys.insert(Self::media_cache_key(av, true));
                }
                let start = room.projected.len().saturating_sub(40);
                for msg in &room.projected[start..] {
                    if let Some(av) = msg.sender_avatar.as_deref() {
                        keep_keys.insert(Self::media_cache_key(av, true));
                    }
                    if let Some(mxc) = msg.media_mxc.as_deref() {
                        keep_keys.insert(Self::media_cache_key(mxc, false));
                    }
                    for item in &msg.bundle_items {
                        if let Some(mxc) = item.mxc.as_deref() {
                            keep_keys.insert(Self::media_cache_key(mxc, false));
                        }
                    }
                    if let Some(tmxc) = msg.media_thumb_mxc.as_deref() {
                        keep_keys.insert(Self::media_cache_key(tmxc, false));
                    }
                }
            }
            let to_drop: Vec<String> = self
                .loaded_images
                .keys()
                .filter(|k| !k.starts_with("a:") && !keep_keys.contains(*k))
                .cloned()
                .collect();
            for k in to_drop {
                self.media_disk_paths.remove(&k);
                if let Some(img) = self.loaded_images.remove(&k)
                    && let Some(cache) = self.images.as_ref()
                {
                    cache.evict(img.id());
                }
            }
            self.loaded_image_lru
                .retain(|k| self.loaded_images.contains_key(k));
            self.loaded_avatar_lru
                .retain(|k| self.loaded_images.contains_key(k));
        }
        false
    }

    pub fn clear_gif_previews(&mut self) {
        if let Some(cache) = self.images.as_ref() {
            for img in self.gif_previews.values() {
                cache.evict(img.id());
            }
        }
        self.gif_previews.clear();
        self.pending_gif_previews.clear();
    }

    /// Bookkeeping hook for `El::on_visible_rows` on `room-list-virtual`: loads avatars for scrolled rooms.
    pub fn queue_media_for_visible_sidebar(&mut self, range: std::ops::Range<usize>) {
        let snap = self.sidebar_snapshot();
        let start = range.start.saturating_sub(8);
        let end = (range.end + 12).min(snap.entries.len());
        let mut to_fetch = Vec::new();
        for entry in &snap.entries[start..end] {
            if let SidebarListEntry::Room(r) = entry
                && let Some(mxc) = &r.avatar_mxc
            {
                to_fetch.push(mxc.clone());
            }
        }
        for mxc in to_fetch {
            self.ensure_media_requested(&mxc, false, true, None);
        }
    }

    /// Bookkeeping hook for `El::on_visible_rows` on `chat-rows`: loads media/avatars for scrolled history!
    pub fn queue_media_for_visible_messages(&mut self, range: std::ops::Range<usize>) {
        let Some(room) = self.chat.selected_room() else {
            return;
        };
        let show_state = self.chat.show_state_events;
        let total = if show_state {
            room.projected.len()
        } else {
            room.non_state_indices.len()
        };
        if total == 0 {
            return;
        }
        let start = range.start.saturating_sub(12);
        let end = (range.end + 12).min(total);
        let rid = room.meta.room_id.clone();
        let mut to_fetch: Vec<(String, bool, bool, Option<EncryptedFileKeys>)> = Vec::new();
        let mut missing_replies: Vec<(String, String)> = Vec::new();
        for pos in start..end {
            let idx = if show_state {
                pos
            } else {
                room.non_state_indices[pos]
            };
            let msg = &room.projected[idx];
            if let Some(av) = &msg.sender_avatar {
                to_fetch.push((av.clone(), false, true, None));
            }
            for rr in msg.read_by.iter().take(5) {
                if let Some(av) = &rr.avatar_mxc {
                    to_fetch.push((av.clone(), false, true, None));
                }
            }
            if matches!(msg.kind, chat_state::MessageKind::MediaAlbum) {
                for item in msg.bundle_items.iter().take(5) {
                    if let Some(mxc) = &item.mxc {
                        to_fetch.push((
                            mxc.clone(),
                            item.encrypted,
                            false,
                            item.keys.clone(),
                        ));
                    }
                }
            } else if matches!(
                msg.kind,
                chat_state::MessageKind::Image | chat_state::MessageKind::Sticker
            ) && let Some(mxc) = &msg.media_mxc
            {
                to_fetch.push((
                    mxc.clone(),
                    msg.media_encrypted,
                    false,
                    msg.media_keys.clone(),
                ));
            }
            if matches!(msg.kind, chat_state::MessageKind::Video)
                && let Some(tmxc) = &msg.media_thumb_mxc
            {
                to_fetch.push((
                    tmxc.clone(),
                    msg.media_thumb_encrypted,
                    false,
                    msg.media_thumb_keys.clone(),
                ));
            }
            for lp in &msg.link_previews {
                if let Some(mxc) = &lp.image_mxc {
                    to_fetch.push((mxc.clone(), lp.image_encrypted, false, None));
                }
            }
            if let Some(rep) = &msg.reply_to
                && !room.events_by_id.contains_key(&rep.event_id)
            {
                missing_replies.push((rid.clone(), rep.event_id.clone()));
            }
        }
        for (mxc, encrypted, avatar_thumb, keys) in to_fetch {
            self.ensure_media_requested(&mxc, encrypted, avatar_thumb, keys);
        }
        for (rid, eid) in missing_replies.into_iter().take(12) {
            if self.fetched_reply_ids.insert(eid.clone()) {
                self.emit(UiAction::FetchEvent {
                    room_id: rid,
                    event_id: eid,
                });
            }
        }
    }

    pub fn mark_media_failed(&mut self, cache_key: &str) {
        self.pending_media.remove(cache_key);
        self.failed_media.insert(cache_key.to_owned());
        self.media_ver = self.media_ver.wrapping_add(1);
        if cache_key.starts_with("a:") {
            self.avatar_media_ver = self.avatar_media_ver.wrapping_add(1);
        }
    }

    /// Collects visible avatars, inline images, video thumbnails, and missing reply targets.
    pub fn queue_visible_media(&mut self) {
        let mut to_fetch: Vec<(String, bool, bool, Option<EncryptedFileKeys>)> = Vec::new();
        let mut missing_replies: Vec<(String, String)> = Vec::new();

        let snap = self.sidebar_snapshot();
        for sp in snap.spaces.iter() {
            if let Some(mxc) = &sp.avatar_mxc {
                to_fetch.push((mxc.clone(), false, true, None));
            }
        }
        let mut room_av_count = 0usize;
        for entry in snap.entries.iter() {
            if let SidebarListEntry::Room(row) = entry {
                if let Some(mxc) = &row.avatar_mxc {
                    to_fetch.push((mxc.clone(), false, true, None));
                }
                room_av_count += 1;
                if room_av_count >= 50 {
                    break;
                }
            }
        }
        if let Some(room) = self.chat.selected_room() {
            let rid = room.meta.room_id.clone();
            if let Some(av) = room.meta.avatar.as_deref() {
                to_fetch.push((av.to_owned(), false, true, None));
            }
            let len = room.projected.len();
            let start = len.saturating_sub(80);
            for msg in &room.projected[start..] {
                if let Some(av) = &msg.sender_avatar {
                    to_fetch.push((av.clone(), false, true, None));
                }
                for rr in &msg.read_by {
                    if let Some(av) = &rr.avatar_mxc {
                        to_fetch.push((av.clone(), false, true, None));
                    }
                }
                if matches!(msg.kind, chat_state::MessageKind::MediaAlbum) {
                    for item in msg.bundle_items.iter().take(5) {
                        if let Some(mxc) = &item.mxc {
                            to_fetch.push((
                                mxc.clone(),
                                item.encrypted,
                                false,
                                item.keys.clone(),
                            ));
                        }
                    }
                } else if matches!(
                    msg.kind,
                    chat_state::MessageKind::Image | chat_state::MessageKind::Sticker
                ) && let Some(mxc) = &msg.media_mxc
                {
                    to_fetch.push((
                        mxc.clone(),
                        msg.media_encrypted,
                        false,
                        msg.media_keys.clone(),
                    ));
                }
                if matches!(msg.kind, chat_state::MessageKind::Video)
                    && let Some(tmxc) = &msg.media_thumb_mxc
                {
                    to_fetch.push((
                        tmxc.clone(),
                        msg.media_thumb_encrypted,
                        false,
                        msg.media_thumb_keys.clone(),
                    ));
                }
                for lp in &msg.link_previews {
                    if let Some(mxc) = &lp.image_mxc {
                        to_fetch.push((mxc.clone(), lp.image_encrypted, false, None));
                    }
                }
                if let Some(rep) = &msg.reply_to
                    && !room.events_by_id.contains_key(&rep.event_id)
                {
                    missing_replies.push((rid.clone(), rep.event_id.clone()));
                }
            }
            // Fetch missing pinned events & queue avatars/thumbnails of resolved pins
            for eid in room.pinned_event_ids.iter().rev().take(20) {
                if let Some(pin) = room.resolve_pinned_item(eid) {
                    if let Some(av) = pin.sender_avatar {
                        to_fetch.push((av, false, true, None));
                    }
                    if let Some(mxc) = pin.media_mxc {
                        to_fetch.push((mxc, pin.media_encrypted, false, pin.media_keys));
                    }
                } else {
                    missing_replies.push((rid.clone(), eid.clone()));
                }
            }
            // When Room Info -> Media tab is open, also queue older photos/video thumbs in the gallery
            if self.right_drawer == RightDrawerTab::RoomInfo
                && self.room_info_section == RoomInfoSection::Media
            {
                for item in room.media_gallery_items().into_iter().take(60) {
                    if matches!(item.kind, chat_state::MessageKind::Image)
                        && let Some(mxc) = &item.media_mxc
                    {
                        to_fetch.push((
                            mxc.clone(),
                            item.media_encrypted,
                            false,
                            item.media_keys.clone(),
                        ));
                    } else if matches!(item.kind, chat_state::MessageKind::Video)
                        && let Some(tmxc) = &item.media_thumb_mxc
                    {
                        to_fetch.push((
                            tmxc.clone(),
                            item.media_thumb_encrypted,
                            false,
                            item.media_thumb_keys.clone(),
                        ));
                    }
                }
            }
        }
        if self.chat.thread.open {
            for msg in &self.chat.thread.messages {
                if let Some(av) = &msg.sender_avatar {
                    to_fetch.push((av.clone(), false, true, None));
                }
                if matches!(msg.kind, chat_state::MessageKind::MediaAlbum) {
                    for item in msg.bundle_items.iter().take(5) {
                        if let Some(mxc) = &item.mxc {
                            to_fetch.push((
                                mxc.clone(),
                                item.encrypted,
                                false,
                                item.keys.clone(),
                            ));
                        }
                    }
                } else if matches!(
                    msg.kind,
                    chat_state::MessageKind::Image | chat_state::MessageKind::Sticker
                ) && let Some(mxc) = &msg.media_mxc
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
        for (rid, eid) in missing_replies.into_iter().take(24) {
            if self.fetched_reply_ids.insert(eid.clone()) {
                self.emit(UiAction::FetchEvent {
                    room_id: rid,
                    event_id: eid,
                });
            }
        }
        self.queue_bubble_media();
    }
}

/// Strips empty JPEG DHT (`0xFF 0xC4`) segments (length == 2) that some WhatsApp/phone encoders emit,
/// delegating to the canonical implementation in `gomuks-client`.
pub fn sanitize_jpeg_empty_dht(bytes: Vec<u8>) -> Vec<u8> {
    GomuksClient::sanitize_jpeg_empty_dht_bytes(bytes)
}
