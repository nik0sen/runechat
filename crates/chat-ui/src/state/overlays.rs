// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::time::{Duration, Instant};

use chat_state::ComposerTarget;
use gomuks_client::EncryptedFileKeys;
use rune::{ImageLimits, SurfaceFit, Tx};

use super::{
    ActiveModal, EmojiPickerTarget, GIF_DEBOUNCE_WAKE, GifItem, GifTab,
    LightboxState, MemberInspectState, NewChatTab, OrganizeTab, RightDrawerTab, RoomInfoSection,
    SettingsTab, UiAction, UiState, save_gif_favorites,
};

impl UiState {
    pub fn open_thread(&mut self, room_id: String, root_event_id: String, tx: &mut Tx) {
        self.chat.search.open = false;
        self.chat.mentions.open = false;
        self.chat.thread.open = true;
        self.right_drawer = RightDrawerTab::Thread;
        self.chat.thread.room_id = room_id.clone();
        self.chat.thread.root_event_id = root_event_id.clone();
        self.chat.thread.loading = true;
        self.chat.thread.next_batch = None;
        self.chat.refresh_open_thread_from_room();
        self.emit(UiAction::OpenThread {
            room_id,
            root_event_id,
        });
        tx.focus("thread-composer", false);
    }

    pub fn close_thread(&mut self) {
        self.chat.thread.open = false;
        if self.right_drawer == RightDrawerTab::Thread {
            self.right_drawer = RightDrawerTab::None;
        }
    }

    pub fn open_search(&mut self, tx: &mut Tx) {
        self.chat.thread.open = false;
        self.chat.mentions.open = false;
        self.chat.search.open = true;
        self.right_drawer = RightDrawerTab::Search;
        tx.focus("search-input", false);
    }

    pub fn close_search(&mut self) {
        self.chat.search.open = false;
        if self.right_drawer == RightDrawerTab::Search {
            self.right_drawer = RightDrawerTab::None;
        }
    }

    pub fn open_room_info(&mut self, section: RoomInfoSection) {
        self.chat.thread.open = false;
        self.chat.search.open = false;
        self.chat.mentions.open = false;
        self.right_drawer = RightDrawerTab::RoomInfo;
        self.room_info_section = section;
        if let Some(room) = self.chat.selected_room() {
            let topic = room.meta.topic.clone().unwrap_or_default();
            self.room_topic_edit.replace_text(topic);
        }
        if matches!(section, RoomInfoSection::Pinned | RoomInfoSection::Media) {
            self.queue_visible_media();
        }
    }

    pub fn toggle_room_info(&mut self, section: RoomInfoSection) {
        if self.right_drawer == RightDrawerTab::RoomInfo && self.room_info_section == section {
            self.right_drawer = RightDrawerTab::None;
            return;
        }
        self.open_room_info(section);
    }

    pub fn open_mentions(&mut self) {
        if self.right_drawer == RightDrawerTab::Mentions {
            self.right_drawer = RightDrawerTab::None;
            self.chat.mentions.open = false;
            return;
        }
        self.chat.thread.open = false;
        self.chat.search.open = false;
        self.chat.mentions.open = true;
        self.chat.mentions.loading = true;
        self.right_drawer = RightDrawerTab::Mentions;
        self.emit(UiAction::LoadMentions);
    }

    pub fn close_right_drawer(&mut self) -> bool {
        if self.right_drawer != RightDrawerTab::None {
            self.right_drawer = RightDrawerTab::None;
            self.chat.thread.open = false;
            self.chat.search.open = false;
            self.chat.mentions.open = false;
            return true;
        }
        false
    }

    pub fn open_emoji_picker(&mut self, target: EmojiPickerTarget, tx: &mut Tx) {
        self.emoji_search_edit.replace_text(String::new());
        self.emoji_picker.category = crate::modals::emoji_catalog::EmojiCategory::Frequent;
        self.emoji_picker.selected_idx = 0;
        self.emoji_picker.hovered_glyph = None;
        self.active_modal = Some(ActiveModal::EmojiPicker { target });
        tx.focus("emoji-search-input", false);
    }

    /// Boosts an emoji's frecency score (with gentle exponential decay on prior scores)
    /// and persists updated preferences to disk.
    pub fn record_emoji_use(&mut self, glyph: &str) {
        let base = crate::modals::emoji_catalog::normalize_emoji_base(glyph);
        if base.is_empty() {
            return;
        }
        for score in self.emoji_picker.frecency.values_mut() {
            *score *= 0.97;
        }
        *self.emoji_picker.frecency.entry(base).or_insert(0.0) += 10.0;
        if self.emoji_picker.frecency.len() > 120 {
            let mut entries: Vec<(String, f64)> = self.emoji_picker.frecency.drain().collect();
            entries.sort_by(|a, b| b.1.total_cmp(&a.1));
            entries.truncate(100);
            self.emoji_picker.frecency = entries.into_iter().collect();
        }
        self.emit(UiAction::SaveEmojiPrefs {
            skin_tone: self.emoji_picker.skin_tone,
            frecency: self.emoji_picker.frecency.clone(),
        });
    }

    pub fn set_emoji_skin_tone(&mut self, tone: u8) {
        let clamped = tone.min(5);
        if self.emoji_picker.skin_tone == clamped {
            return;
        }
        self.emoji_picker.skin_tone = clamped;
        self.emit(UiAction::SaveEmojiPrefs {
            skin_tone: clamped,
            frecency: self.emoji_picker.frecency.clone(),
        });
    }

    pub fn pick_emoji_for_target(
        &mut self,
        target: &EmojiPickerTarget,
        glyph: String,
        keep_open: bool,
        tx: &mut Tx,
    ) {
        self.record_emoji_use(&glyph);
        match target {
            EmojiPickerTarget::Reaction { room_id, event_id } => {
                self.active_modal = None;
                let own_ev = self
                    .chat
                    .rooms
                    .get(room_id)
                    .and_then(|r| r.projected.iter().find(|m| m.event_id == *event_id))
                    .and_then(|m| {
                        m.reactions
                            .iter()
                            .find(|p| p.key == glyph)
                            .and_then(|p| p.own_event_id.clone())
                    });
                self.emit(UiAction::ToggleReaction {
                    room_id: room_id.clone(),
                    target_event_id: event_id.clone(),
                    emoji: glyph,
                    own_reaction_event_id: own_ev,
                });
                tx.focus("composer-input", false);
            }
            EmojiPickerTarget::Composer => {
                if !keep_open {
                    self.active_modal = None;
                }
                self.insert_composer_text(&glyph, tx);
                if keep_open {
                    tx.focus("emoji-search-input", false);
                }
            }
        }
    }

    pub fn close_active_modal(&mut self, tx: &mut Tx) {
        let was_gif = matches!(self.active_modal, Some(ActiveModal::GifPicker));
        self.active_modal = None;
        self.context_anchor = None;
        if was_gif {
            self.gif_picker.debounce_deadline = None;
            self.gif_picker.pending_debounce_query = None;
            self.clear_gif_previews();
        }
        if self.msg_selection.is_none() {
            tx.focus(self.composer_input_key(), false);
        }
    }

    pub fn schedule_gif_search_debounce(&mut self, query: String, tx: &mut Tx) {
        self.gif_picker.pending_debounce_query = Some(query);
        self.gif_picker.debounce_deadline = Some(Instant::now() + Duration::from_millis(320));
        tx.wake_after_key(GIF_DEBOUNCE_WAKE, Duration::from_millis(330));
    }

    pub fn open_gif_picker(&mut self, initial_query: Option<String>, tx: &mut Tx) {
        let q = initial_query.unwrap_or_default();
        self.gif_search_edit.replace_text(q.clone());
        self.gif_picker.selected_idx = 0;
        self.gif_picker.debounce_deadline = None;
        self.gif_picker.pending_debounce_query = None;
        self.context_anchor = None;
        self.active_modal = Some(ActiveModal::GifPicker);
        if q.trim().is_empty() {
            self.gif_picker.tab = GifTab::Trending;
            if self.gif_picker.results.is_empty() || !self.gif_picker.query.is_empty() {
                self.search_gifs(String::new());
            } else {
                self.queue_gif_previews();
            }
        } else {
            self.search_gifs(q);
        }
        tx.focus("gif-search-input", false);
    }

    pub fn search_gifs(&mut self, query: String) {
        let trimmed = query.trim().to_owned();
        self.gif_picker.search_seq = self.gif_picker.search_seq.wrapping_add(1);
        let seq = self.gif_picker.search_seq;
        self.gif_picker.query = trimmed.clone();
        self.gif_picker.selected_idx = 0;
        self.gif_picker.tab = if trimmed.is_empty() {
            GifTab::Trending
        } else {
            GifTab::Search
        };
        self.gif_picker.loading = true;
        self.gif_picker.error = None;
        self.clear_gif_previews();
        self.emit(UiAction::SearchGifs {
            query: trimmed,
            seq,
        });
    }

    pub fn toggle_gif_favorite(&mut self, gif: GifItem) {
        if let Some(pos) = self.gif_picker.favorites.iter().position(|f| f.id == gif.id) {
            self.gif_picker.favorites.remove(pos);
            self.set_toast("Removed GIF from favorites");
        } else {
            self.gif_picker.favorites.insert(0, gif);
            if self.gif_picker.favorites.len() > 80 {
                self.gif_picker.favorites.truncate(80);
            }
            self.set_toast("Saved GIF to favorites");
        }
        if self.action_sink.is_some() {
            self.emit(UiAction::SaveGifFavorites {
                items: self.gif_picker.favorites.clone(),
            });
        } else {
            save_gif_favorites(&self.gif_picker.favorites);
        }
    }

    pub fn queue_gif_previews(&mut self) {
        let items: Vec<(String, String)> = match self.gif_picker.tab {
            GifTab::Favorites => self
                .gif_picker
                .favorites
                .iter()
                .map(|g| (g.id.clone(), g.preview_url.clone()))
                .collect(),
            GifTab::Trending | GifTab::Search => self
                .gif_picker
                .results
                .iter()
                .map(|g| (g.id.clone(), g.preview_url.clone()))
                .collect(),
        };
        for (id, url) in items.into_iter().take(24) {
            if !self.gif_previews.contains_key(&id)
                && self.pending_gif_previews.insert(id.clone())
            {
                self.emit(UiAction::FetchGifPreview { gif_id: id, url });
            }
        }
    }

    pub fn store_gif_preview(&mut self, gif_id: String, bytes: Vec<u8>) {
        self.pending_gif_previews.remove(&gif_id);
        // Ignore previews arriving after the GIF picker has been closed
        if !matches!(self.active_modal, Some(ActiveModal::GifPicker)) {
            return;
        }
        let Some(cache) = self.images.as_ref() else {
            return;
        };
        // Decode at tile size and stream frames over 512 KiB to eliminate multi-hundred-MB RAM spikes!
        let limits = ImageLimits::new().with_stream_animations_over(512 * 1024);
        let img = cache.load_resized_with_limits(bytes, [170.0, 114.0], 2.0, SurfaceFit::Fill, limits);
        self.gif_previews.insert(gif_id, img);
        self.media_ver = self.media_ver.wrapping_add(1);
    }

    pub fn send_gif(&mut self, gif: GifItem, tx: &mut Tx) {
        let Some(room_id) = self.chat.selected_room_id.clone() else {
            return;
        };
        let reply_to = match std::mem::replace(&mut self.chat.composer_target, ComposerTarget::Normal) {
            ComposerTarget::Reply { event_id, .. } => Some(event_id),
            other => {
                self.chat.composer_target = other;
                None
            }
        };
        self.gif_picker.sending_id = Some(gif.id.clone());
        self.close_active_modal(tx);
        self.set_toast_tx("Sending GIF…", tx);
        self.emit(UiAction::SendGif {
            room_id,
            gif,
            reply_to,
            thread_root: None,
        });
        tx.scroll_to_bottom("chat-scroll");
        if self.msg_selection.is_none() {
            tx.focus(self.composer_input_key(), false);
        }
    }

    pub fn open_forward_modal(
        &mut self,
        from_room_id: String,
        event_id: String,
        preview: String,
        tx: &mut Tx,
    ) {
        let summary = super::ForwardSummary {
            title: "Forward Message".to_owned(),
            subtitle: None,
            previews: vec![preview],
            overflow: 0,
        };
        self.open_forward_events(from_room_id, vec![event_id], summary, tx);
    }

    pub fn open_create_poll(&mut self, room_id: String, tx: &mut Tx) {
        self.poll_question_edit.replace_text(String::new());
        self.poll_opt1_edit.replace_text(String::new());
        self.poll_opt2_edit.replace_text(String::new());
        self.poll_opt3_edit.replace_text(String::new());
        self.poll_opt4_edit.replace_text(String::new());
        self.active_modal = Some(ActiveModal::CreatePoll { room_id });
        tx.focus("poll-question-input", false);
    }

    pub fn open_new_chat(&mut self, tab: NewChatTab, tx: &mut Tx) {
        self.new_chat_target_edit.replace_text(String::new());
        self.new_room_name_edit.replace_text(String::new());
        self.new_room_topic_edit.replace_text(String::new());
        self.new_room_encrypted = true;
        self.active_modal = Some(ActiveModal::NewChat {
            tab,
            preview: None,
            preview_error: None,
            busy: false,
        });
        tx.focus("new-chat-input", false);
    }

    pub fn open_settings(&mut self) {
        self.profile_name_edit
            .replace_text(self.chat.client_state.displayname.clone());
        self.active_modal = Some(ActiveModal::Settings {
            tab: SettingsTab::Account,
            devices: None,
            loading_devices: true,
        });
        self.emit(UiAction::FetchOwnDevices);
    }

    pub fn open_member_profile(
        &mut self,
        room_id: String,
        user_id: String,
        display_name: String,
        avatar_mxc: Option<String>,
    ) {
        self.active_modal = Some(ActiveModal::MemberProfile(MemberInspectState {
            user_id: user_id.clone(),
            display_name,
            avatar_mxc,
            room_id,
            loading: true,
            encryption: None,
        }));
        self.emit(UiAction::FetchMemberDetails { user_id });
    }

    pub fn run_search(&mut self) {
        let query = self.search_edit.text.trim().to_owned();
        self.chat.search.query = query.clone();
        if query.is_empty() {
            self.chat.search.results.clear();
            self.chat.search.loading = false;
            return;
        }
        self.chat.search.loading = true;
        let room_id = if self.chat.search.scope_current_room {
            self.chat.selected_room_id.clone()
        } else {
            None
        };
        self.emit(UiAction::SearchMessages {
            query,
            room_id,
            use_server: self.chat.search.use_server,
            next_batch: None,
        });
    }

    pub fn open_quick_switcher(&mut self, tx: &mut Tx) {
        self.chat.switcher.open = true;
        self.chat.switcher.selected = 0;
        self.chat.switcher.query.clear();
        self.switcher_edit.replace_text(String::new());
        tx.focus("switcher-input", false);
    }

    pub fn close_quick_switcher(&mut self, tx: &mut Tx) {
        self.chat.switcher.open = false;
        if self.msg_selection.is_none() {
            tx.focus(self.composer_input_key(), false);
        }
    }

    pub fn confirm_quick_switcher(&mut self, tx: &mut Tx) {
        let matches = self.chat.quick_switcher_matches();
        if let Some(item) = matches.get(self.chat.switcher.selected) {
            let rid = item.room_id.clone();
            let is_space = item.is_space;
            self.chat.switcher.open = false;
            if is_space {
                self.chat.active_space = chat_state::SpaceFilter::Space(rid);
                self.sidebar_collapsed = false;
                self.chat.bump();
                self.queue_visible_media();
                tx.focus(self.composer_input_key(), false);
            } else {
                self.select_room(&rid, tx);
            }
        } else {
            self.chat.switcher.open = false;
        }
    }

    pub fn step_quick_switcher(&mut self, delta: isize, tx: &mut Tx) {
        let matches = self.chat.quick_switcher_matches();
        let count = matches.len();
        if count == 0 {
            self.chat.switcher.selected = 0;
            return;
        }
        let next = (self.chat.switcher.selected as isize + delta).rem_euclid(count as isize);
        self.chat.switcher.selected = next as usize;
        if let Some(item) = matches.get(self.chat.switcher.selected) {
            tx.scroll_into_view(format!("sw-{}", item.room_id));
        }
    }

    pub fn open_lightbox(
        &mut self,
        mxc: String,
        encrypted: bool,
        keys: Option<EncryptedFileKeys>,
        filename: String,
        caption: Option<String>,
        dims: Option<(u32, u32)>,
    ) {
        self.open_lightbox_event(None, mxc, encrypted, keys, filename, caption, dims);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open_lightbox_event(
        &mut self,
        event_id: Option<String>,
        mxc: String,
        encrypted: bool,
        keys: Option<EncryptedFileKeys>,
        filename: String,
        caption: Option<String>,
        dims: Option<(u32, u32)>,
    ) {
        let mut album_counter = None;
        let mut resolved_event_id = event_id.clone();
        let mut neighbors: Vec<(String, bool, Option<EncryptedFileKeys>)> = Vec::new();
        if let Some(room) = self.chat.selected_room() {
            let flat = collect_room_lightbox_photos(room);
            let pos = event_id
                .as_deref()
                .and_then(|eid| flat.iter().position(|p| p.event_id == eid))
                .or_else(|| flat.iter().position(|p| p.mxc == mxc));
            if let Some(pos) = pos {
                album_counter = flat[pos].album_counter;
                if resolved_event_id.is_none() {
                    resolved_event_id = Some(flat[pos].event_id.clone());
                }
                if flat.len() > 1 {
                    let prev = &flat[(pos + flat.len() - 1) % flat.len()];
                    let next = &flat[(pos + 1) % flat.len()];
                    neighbors.push((prev.mxc.clone(), prev.encrypted, prev.keys.clone()));
                    if next.mxc != prev.mxc {
                        neighbors.push((next.mxc.clone(), next.encrypted, next.keys.clone()));
                    }
                }
            }
        }
        let cache_key = Self::media_cache_key(&mxc, false);
        self.ensure_media_requested(&mxc, encrypted, false, keys.clone());
        for (nmxc, nenc, nkeys) in neighbors {
            self.ensure_media_requested(&nmxc, nenc, false, nkeys);
        }
        self.lightbox_zoom.reset();
        self.lightbox = Some(LightboxState {
            event_id: resolved_event_id,
            mxc,
            cache_key,
            encrypted,
            keys,
            filename,
            caption,
            dims,
            album_counter,
        });
    }

    pub fn close_lightbox(&mut self, tx: &mut Tx) {
        self.lightbox = None;
        self.lightbox_zoom.reset();
        if self.msg_selection.is_none() {
            tx.focus(self.composer_input_key(), false);
        }
    }

    /// Steps through photos in the active room gallery (including all items inside grouped
    /// `MediaAlbum` collages) while the lightbox is open (`Left` / `Right`).
    pub fn step_lightbox(&mut self, delta: isize) -> bool {
        let Some((cur_eid, cur_mxc)) = self
            .lightbox
            .as_ref()
            .map(|lb| (lb.event_id.clone(), lb.mxc.clone()))
        else {
            return false;
        };
        let Some(room) = self.chat.selected_room() else {
            return false;
        };
        let photos = collect_room_lightbox_photos(room);
        if photos.len() < 2 {
            return false;
        }
        let Some(idx) = cur_eid
            .as_deref()
            .and_then(|eid| photos.iter().position(|p| p.event_id == eid))
            .or_else(|| photos.iter().position(|p| p.mxc == cur_mxc))
        else {
            return false;
        };
        let next_idx = (idx as isize + delta).rem_euclid(photos.len() as isize) as usize;
        let next = photos[next_idx].clone();
        self.open_lightbox_event(
            Some(next.event_id),
            next.mxc,
            next.encrypted,
            next.keys,
            next.filename,
            next.caption,
            next.dims,
        );
        true
    }

    pub fn toggle_folder_collapsed(&mut self, folder_id: &str) {
        if self.chat.collapsed_folders.contains(folder_id) {
            self.chat.collapsed_folders.remove(folder_id);
        } else {
            self.chat.collapsed_folders.insert(folder_id.to_owned());
        }
        let payload = self.chat.build_runechat_preferences_payload();
        self.emit(UiAction::SaveRunechatPrefs { payload });
        self.chat.bump();
    }

    pub fn open_organize_modal(&mut self, tab: OrganizeTab, tx: &mut Tx) {
        self.folder_name_edit.replace_text(String::new());
        self.new_space_name_edit.replace_text(String::new());
        self.active_modal = Some(ActiveModal::ManageFolders { tab });
        if tab == OrganizeTab::Folders {
            tx.focus("new-folder-name-input", false);
        } else {
            tx.focus("new-space-name-input", false);
        }
    }

    pub fn create_custom_folder(&mut self, name: String) {
        let trimmed = name.trim().to_owned();
        if trimmed.is_empty() {
            return;
        }
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(1);
        let slug: String = trimmed
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(12)
            .collect::<String>()
            .to_ascii_lowercase();
        let tag = format!("element.io.section.{slug}-{:x}", ts & 0xFFFF_FFFF_FFFF);
        self.chat.custom_folders.push(chat_state::CustomFolder {
            tag,
            name: trimmed.clone(),
            space_id: "home-space".to_owned(),
        });
        let payload = self.chat.build_element_web_settings_payload();
        self.chat.element_web_settings = payload.clone();
        self.emit(UiAction::SaveElementFolders { payload });
        self.set_toast(format!("Created folder \"{trimmed}\""));
        self.chat.bump();
    }

    pub fn rename_custom_folder(&mut self, tag: &str, new_name: String) {
        let trimmed = new_name.trim().to_owned();
        if trimmed.is_empty() {
            return;
        }
        if let Some(f) = self.chat.custom_folders.iter_mut().find(|f| f.tag == tag) {
            f.name = trimmed;
            let payload = self.chat.build_element_web_settings_payload();
            self.chat.element_web_settings = payload.clone();
            self.emit(UiAction::SaveElementFolders { payload });
            self.chat.bump();
        }
    }

    pub fn move_custom_folder(&mut self, tag: &str, delta: isize) {
        let Some(idx) = self.chat.custom_folders.iter().position(|f| f.tag == tag) else {
            return;
        };
        let target = idx as isize + delta;
        if target < 0 || target >= self.chat.custom_folders.len() as isize {
            return;
        }
        self.chat.custom_folders.swap(idx, target as usize);
        let payload = self.chat.build_element_web_settings_payload();
        self.chat.element_web_settings = payload.clone();
        self.emit(UiAction::SaveElementFolders { payload });
        self.chat.bump();
    }

    pub fn delete_custom_folder(&mut self, tag: &str) {
        let affected_rooms: Vec<String> = self
            .chat
            .rooms
            .values()
            .filter(|r| r.custom_tags.contains(tag))
            .map(|r| r.meta.room_id.clone())
            .collect();
        self.chat.custom_folders.retain(|f| f.tag != tag);
        self.chat.collapsed_folders.remove(tag);
        for rid in affected_rooms {
            if let Some(r) = self.chat.rooms.get_mut(&rid) {
                r.custom_tags.remove(tag);
            }
            self.emit(UiAction::ToggleRoomCustomTag {
                room_id: rid,
                tag: tag.to_owned(),
                enabled: false,
            });
        }
        let payload = self.chat.build_element_web_settings_payload();
        self.chat.element_web_settings = payload.clone();
        self.emit(UiAction::SaveElementFolders { payload });
        self.set_toast("Deleted folder");
        self.chat.bump();
    }

    pub fn toggle_room_in_folder(&mut self, room_id: &str, tag: &str) {
        let Some(r) = self.chat.rooms.get_mut(room_id) else {
            return;
        };
        let enabled = if r.custom_tags.contains(tag) {
            r.custom_tags.remove(tag);
            false
        } else {
            r.custom_tags.insert(tag.to_owned());
            true
        };
        self.emit(UiAction::ToggleRoomCustomTag {
            room_id: room_id.to_owned(),
            tag: tag.to_owned(),
            enabled,
        });
        self.chat.bump();
    }

    pub fn toggle_space_hidden(&mut self, space_id: &str) {
        if self.chat.hidden_spaces.contains(space_id) {
            self.chat.hidden_spaces.remove(space_id);
        } else {
            self.chat.hidden_spaces.insert(space_id.to_owned());
            if self.chat.active_space == chat_state::SpaceFilter::Space(space_id.to_owned()) {
                self.chat.active_space = chat_state::SpaceFilter::Home;
            }
        }
        let payload = self.chat.build_runechat_preferences_payload();
        self.emit(UiAction::SaveRunechatPrefs { payload });
        self.chat.bump();
    }
}

#[derive(Clone)]
struct LightboxPhotoEntry {
    event_id: String,
    mxc: String,
    encrypted: bool,
    keys: Option<EncryptedFileKeys>,
    filename: String,
    caption: Option<String>,
    dims: Option<(u32, u32)>,
    album_counter: Option<(usize, usize)>,
}

fn collect_room_lightbox_photos(room: &chat_state::RoomState) -> Vec<LightboxPhotoEntry> {
    let mut photos = Vec::new();
    for m in &room.projected {
        match m.kind {
            chat_state::MessageKind::Image => {
                if let Some(mxc) = &m.media_mxc {
                    photos.push(LightboxPhotoEntry {
                        event_id: m.event_id.clone(),
                        mxc: mxc.clone(),
                        encrypted: m.media_encrypted,
                        keys: m.media_keys.clone(),
                        filename: m
                            .media_filename
                            .clone()
                            .unwrap_or_else(|| "image.png".to_owned()),
                        caption: m.media_caption.clone(),
                        dims: m.media_dims,
                        album_counter: None,
                    });
                }
            }
            chat_state::MessageKind::MediaAlbum => {
                let total = m.bundle_items.len();
                for (i, item) in m.bundle_items.iter().enumerate() {
                    if let Some(mxc) = &item.mxc {
                        photos.push(LightboxPhotoEntry {
                            event_id: item.event_id.clone(),
                            mxc: mxc.clone(),
                            encrypted: item.encrypted,
                            keys: item.keys.clone(),
                            filename: item
                                .filename
                                .clone()
                                .unwrap_or_else(|| format!("photo-{}.png", i + 1)),
                            caption: item.caption.clone().or_else(|| m.media_caption.clone()),
                            dims: item.dims,
                            album_counter: (total > 1).then_some((i + 1, total)),
                        });
                    }
                }
            }
            _ => {}
        }
    }
    photos
}
