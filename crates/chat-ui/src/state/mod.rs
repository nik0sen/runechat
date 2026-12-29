// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

mod actions;
mod composer;
mod media;
mod overlays;
mod persistence;
mod room;
mod selection;
mod video;

pub use actions::*;
pub use media::sanitize_jpeg_empty_dht;
pub use persistence::*;
pub use selection::{
    ForwardTargetRoom, SelectedMessagesStats, build_forward_summary_for_rows,
    collect_bundle_download_items, is_message_selectable,
};

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use chat_state::{
    ChatState, SidebarInviteRow, SidebarListEntry, SidebarSpaceRow,
};
use rune::{Image, ImageCache, Live, LiveText, SecretInput, TextEdit, Tx, WakeKey, Waker};
use rune_kit::ImageZoom;

use crate::theme::{Palette, ThemeConfig};
use persistence::{load_drafts, load_emoji_prefs, load_gif_favorites, load_layout_prefs};

pub const TOAST_WAKE: WakeKey = WakeKey::new(1);
pub const GIF_DEBOUNCE_WAKE: WakeKey = WakeKey::new(2);
pub const VIDEO_TICK_WAKE: WakeKey = WakeKey::new(3);
pub const HIGHLIGHT_WAKE: WakeKey = WakeKey::new(4);

pub const SPACES_RAIL_WIDTH: f32 = 52.0;
pub const DRAWER_WIDTH: f32 = 340.0;
pub const SIDEBAR_WIDTH_DEFAULT: f32 = 264.0;
pub const SIDEBAR_WIDTH_MIN: f32 = 176.0;
pub const SIDEBAR_WIDTH_MAX: f32 = 460.0;
pub const SIDEBAR_COMPACT_THRESHOLD: f32 = 212.0;
pub const SIDEBAR_COLLAPSE_DRAG_THRESHOLD: f32 = 112.0;

/// Cached derived sidebar snapshots invalidated only when `(state_revision, minute_bucket)` changes.
#[derive(Clone)]
pub struct SidebarDerivedCache {
    pub revision: u64,
    pub minute_bucket: u64,
    pub entries: Rc<Vec<SidebarListEntry>>,
    pub spaces: Rc<Vec<SidebarSpaceRow>>,
    pub invites: Rc<Vec<SidebarInviteRow>>,
    pub total_highlights: i64,
    pub total_notifications: i64,
}

#[derive(Debug, Clone)]
pub struct ActiveUploadBatch {
    pub id: u64,
    pub room_id: String,
    pub done: usize,
    pub total: usize,
    pub sending: bool,
}

pub struct UiState {
    pub chat: ChatState,
    pub theme: ThemeConfig,
    pub theme_ver: u64,
    pub action_sink: Option<ActionSink>,

    // Media & image decoding cache (LRU-bounded to prevent RAM/VRAM growth)
    pub waker: Option<Waker>,
    pub images: Option<ImageCache>,
    pub loaded_images: HashMap<String, Image>,
    pub loaded_image_lru: VecDeque<String>,
    pub loaded_avatar_lru: VecDeque<String>,
    pub media_disk_paths: HashMap<String, PathBuf>,
    pub staged_thumbs: HashMap<u64, Image>,
    pub pending_media: HashSet<String>,
    pub failed_media: HashSet<String>,
    pub media_ver: u64,
    pub avatar_media_ver: u64,

    // Native GPU-accelerated inline video players (GStreamer DMABuf via `rune::Player`)
    pub video_players: HashMap<String, InlineVideoPlayer>,
    pub video_player_lru: VecDeque<String>,
    pub loading_videos: HashSet<String>,
    pub failed_videos: HashMap<String, String>,
    pub video_lightbox: Option<VideoLightboxState>,
    pub video_ver: u64,

    // Inline audio playback & PipeWire voice recording state + zero-rebuild Live tracks
    pub audio: AudioPlaybackUi,
    pub voice_rec: VoiceRecordingUi,
    pub audio_progress_live: Live<f32>,
    pub audio_level_live: Live<f32>,
    pub audio_hover_x_live: Live<f32>,
    pub audio_hover_event_id: Option<String>,
    pub audio_waveforms: HashMap<String, [f32; crate::shaders::WAVEFORM_BARS]>,
    pub audio_time_live: LiveText,
    pub voice_rec_time_live: LiveText,

    // Login & E2EE verification form inputs
    pub login_homeserver: TextEdit,
    pub login_username: TextEdit,
    pub login_password: SecretInput,
    pub login_error: Option<String>,
    pub login_busy: bool,

    pub verify_key: TextEdit,
    pub verify_error: Option<String>,
    pub verify_busy: bool,

    // Main UI inputs
    pub sidebar_filter_edit: TextEdit,
    pub composer_edit: TextEdit,
    pub thread_composer_edit: TextEdit,
    pub search_edit: TextEdit,
    pub switcher_edit: TextEdit,

    // Modal & drawer inputs
    pub emoji_search_edit: TextEdit,
    pub emoji_picker: EmojiPickerState,
    pub gif_search_edit: TextEdit,
    pub gif_picker: GifPickerState,
    pub gif_previews: HashMap<String, Image>,
    pub pending_gif_previews: HashSet<String>,
    pub forward_filter_edit: TextEdit,
    pub forward_selected_idx: usize,
    pub msg_selection: Option<MessageSelection>,
    pub member_filter_edit: TextEdit,
    pub invite_user_edit: TextEdit,
    pub room_topic_edit: TextEdit,
    pub new_chat_target_edit: TextEdit,
    pub new_room_name_edit: TextEdit,
    pub new_room_topic_edit: TextEdit,
    pub new_room_encrypted: bool,
    pub poll_question_edit: TextEdit,
    pub poll_opt1_edit: TextEdit,
    pub poll_opt2_edit: TextEdit,
    pub poll_opt3_edit: TextEdit,
    pub poll_opt4_edit: TextEdit,
    pub profile_name_edit: TextEdit,
    pub folder_name_edit: TextEdit,
    pub folder_room_filter_edit: TextEdit,
    pub new_space_name_edit: TextEdit,
    pub space_rename_edit: TextEdit,

    // Chrome, drawers & modals
    pub spaces_rail_collapsed: bool,
    pub sidebar_collapsed: bool,
    pub sidebar_width: f32,
    pub sidebar_resizing: bool,
    pub sidebar_drag_will_collapse: bool,
    pub right_drawer: RightDrawerTab,
    pub room_info_section: RoomInfoSection,
    pub media_filter: MediaFilter,
    pub active_modal: Option<ActiveModal>,
    pub context_anchor: Option<[f32; 2]>,
    pub revealed_spoilers: HashSet<String>,
    pub fetched_reply_ids: HashSet<String>,
    pub failed_event_ids: HashSet<String>,
    pub dismissed_pin_rooms: HashSet<String>,
    pub autocomplete_idx: usize,
    pub autocomplete_dismissed_text: Option<String>,
    pub show_format_bar: bool,
    pub focus_composer: crate::composer::FocusComposerState,
    composer_md_cache: RefCell<crate::composer::MarkdownSpanCache>,
    thread_md_cache: RefCell<crate::composer::MarkdownSpanCache>,
    pub scrolled_up: bool,
    pub drop_overlay_active: bool,
    pub lightbox: Option<LightboxState>,
    pub lightbox_zoom: ImageZoom,
    pub pending_jump_event_id: Option<(String, String)>,
    pub highlight_event_id: Option<(String, Instant)>,
    /// Bumped only when switching rooms (remounts `timeline-stack` cleanly at bottom).
    pub room_mount_ver: u64,
    /// Bumped when timeline prefix/order mutates (prepend, reset, send-confirm) without remounting scroll!
    pub timeline_prefix_ver: u64,
    pub last_typing_sent: Option<(String, Instant)>,
    pub copied_key: Option<String>,
    /// In-flight attachment/video upload batches per room (drives subtle composer status bar).
    pub active_uploads: Vec<ActiveUploadBatch>,
    pub next_upload_batch_id: u64,
    toast: Option<String>,
    toast_set_at: Option<Instant>,
    pub window_width: f32,
    pub bubbles: crate::bubbles::BubbleManager,
    sidebar_cache: RefCell<Option<SidebarDerivedCache>>,
}

impl UiState {
    pub fn new(default_homeserver: &str) -> Self {
        let mut login_homeserver = TextEdit::default();
        login_homeserver.replace_text(default_homeserver.to_owned());
        let layout_prefs = load_layout_prefs();
        let (emoji_skin_tone, emoji_frecency) = load_emoji_prefs();
        let mut chat = ChatState::default();
        chat.drafts = load_drafts();
        chat.sidebar_sort = layout_prefs.sidebar_sort;
        let initial_sidebar_width = layout_prefs
            .sidebar_width
            .unwrap_or(SIDEBAR_WIDTH_DEFAULT)
            .clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX);
        Self {
            chat,
            theme: ThemeConfig::load(),
            theme_ver: 1,
            action_sink: None,
            waker: None,
            images: None,
            loaded_images: HashMap::new(),
            loaded_image_lru: VecDeque::new(),
            loaded_avatar_lru: VecDeque::new(),
            media_disk_paths: HashMap::new(),
            staged_thumbs: HashMap::new(),
            pending_media: HashSet::new(),
            failed_media: HashSet::new(),
            media_ver: 1,
            avatar_media_ver: 1,
            video_players: HashMap::new(),
            video_player_lru: VecDeque::new(),
            loading_videos: HashSet::new(),
            failed_videos: HashMap::new(),
            video_lightbox: None,
            video_ver: 1,
            audio: AudioPlaybackUi::default(),
            voice_rec: VoiceRecordingUi::default(),
            audio_progress_live: Live::new(0.0),
            audio_level_live: Live::new(0.0),
            audio_hover_x_live: Live::new(-1.0),
            audio_hover_event_id: None,
            audio_waveforms: HashMap::new(),
            audio_time_live: LiveText::new("0:00 / 0:00"),
            voice_rec_time_live: LiveText::new("0:00"),
            login_homeserver,
            login_username: TextEdit::default(),
            login_password: SecretInput::new(""),
            login_error: None,
            login_busy: false,
            verify_key: TextEdit::default(),
            verify_error: None,
            verify_busy: false,
            sidebar_filter_edit: TextEdit::default(),
            composer_edit: TextEdit::default(),
            thread_composer_edit: TextEdit::default(),
            search_edit: TextEdit::default(),
            switcher_edit: TextEdit::default(),
            emoji_search_edit: TextEdit::default(),
            emoji_picker: EmojiPickerState {
                skin_tone: emoji_skin_tone,
                frecency: emoji_frecency,
                ..Default::default()
            },
            gif_search_edit: TextEdit::default(),
            gif_picker: GifPickerState {
                favorites: load_gif_favorites(),
                ..Default::default()
            },
            gif_previews: HashMap::new(),
            pending_gif_previews: HashSet::new(),
            forward_filter_edit: TextEdit::default(),
            forward_selected_idx: 0,
            msg_selection: None,
            member_filter_edit: TextEdit::default(),
            invite_user_edit: TextEdit::default(),
            room_topic_edit: TextEdit::default(),
            new_chat_target_edit: TextEdit::default(),
            new_room_name_edit: TextEdit::default(),
            new_room_topic_edit: TextEdit::default(),
            new_room_encrypted: true,
            poll_question_edit: TextEdit::default(),
            poll_opt1_edit: TextEdit::default(),
            poll_opt2_edit: TextEdit::default(),
            poll_opt3_edit: TextEdit::default(),
            poll_opt4_edit: TextEdit::default(),
            profile_name_edit: TextEdit::default(),
            folder_name_edit: TextEdit::default(),
            folder_room_filter_edit: TextEdit::default(),
            new_space_name_edit: TextEdit::default(),
            space_rename_edit: TextEdit::default(),
            spaces_rail_collapsed: layout_prefs.spaces_rail_collapsed,
            sidebar_collapsed: false,
            sidebar_width: initial_sidebar_width,
            sidebar_resizing: false,
            sidebar_drag_will_collapse: false,
            right_drawer: RightDrawerTab::None,
            room_info_section: RoomInfoSection::Overview,
            media_filter: MediaFilter::Photos,
            active_modal: None,
            context_anchor: None,
            revealed_spoilers: HashSet::new(),
            fetched_reply_ids: HashSet::new(),
            failed_event_ids: HashSet::new(),
            dismissed_pin_rooms: HashSet::new(),
            autocomplete_idx: 0,
            autocomplete_dismissed_text: None,
            show_format_bar: false,
            focus_composer: crate::composer::FocusComposerState::default(),
            composer_md_cache: RefCell::new(crate::composer::MarkdownSpanCache::default()),
            thread_md_cache: RefCell::new(crate::composer::MarkdownSpanCache::default()),
            scrolled_up: false,
            drop_overlay_active: false,
            lightbox: None,
            lightbox_zoom: ImageZoom::new(),
            pending_jump_event_id: None,
            highlight_event_id: None,
            room_mount_ver: 1,
            timeline_prefix_ver: 1,
            last_typing_sent: None,
            copied_key: None,
            active_uploads: Vec::new(),
            next_upload_batch_id: 1,
            toast: None,
            toast_set_at: None,
            window_width: 1280.0,
            bubbles: crate::bubbles::BubbleManager::default(),
            sidebar_cache: RefCell::new(None),
        }
    }

    pub fn composer_markdown_spans(
        &self,
        pal: &Palette,
    ) -> crate::composer::ComposerMarkdownSpans {
        self.composer_md_cache
            .borrow_mut()
            .get_or_parse(&self.composer_edit.text, self.theme_ver, pal)
    }

    pub fn thread_markdown_spans(
        &self,
        pal: &Palette,
    ) -> crate::composer::ComposerMarkdownSpans {
        self.thread_md_cache
            .borrow_mut()
            .get_or_parse(&self.thread_composer_edit.text, self.theme_ver, pal)
    }

    pub fn start_upload_batch(&mut self, room_id: String, total: usize) -> u64 {
        let id = self.next_upload_batch_id;
        self.next_upload_batch_id = self.next_upload_batch_id.wrapping_add(1).max(1);
        self.active_uploads.push(ActiveUploadBatch {
            id,
            room_id,
            done: 0,
            total,
            sending: false,
        });
        id
    }

    pub fn advance_upload_batch(&mut self, batch_id: u64) {
        if let Some(b) = self.active_uploads.iter_mut().find(|b| b.id == batch_id) {
            b.done = (b.done + 1).min(b.total);
        }
    }

    pub fn mark_upload_batch_sending(&mut self, batch_id: u64) {
        if let Some(b) = self.active_uploads.iter_mut().find(|b| b.id == batch_id) {
            b.sending = true;
        }
    }

    pub fn finish_upload_batch(&mut self, batch_id: u64) {
        self.active_uploads.retain(|b| b.id != batch_id);
    }

    pub fn room_upload_label(&self, room_id: &str) -> Option<String> {
        let mut total = 0usize;
        let mut done = 0usize;
        let mut all_sending = true;
        for b in &self.active_uploads {
            if b.room_id == room_id {
                total += b.total;
                done += b.done;
                if !b.sending {
                    all_sending = false;
                }
            }
        }
        if total == 0 {
            return None;
        }
        if all_sending {
            if total == 1 {
                Some("Sending attachment…".to_owned())
            } else {
                Some(format!("Sending {total} attachments…"))
            }
        } else if total == 1 {
            Some("Uploading attachment…".to_owned())
        } else {
            let current = (done + 1).min(total);
            Some(format!("Uploading {current} of {total} attachments…"))
        }
    }

    pub fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some(msg.into());
        self.toast_set_at = Some(Instant::now());
    }

    pub fn set_toast_tx(&mut self, msg: impl Into<String>, tx: &mut Tx) {
        self.set_toast(msg);
        tx.wake_after_key(TOAST_WAKE, Duration::from_secs(4));
    }

    pub fn clear_toast(&mut self) {
        self.toast = None;
        self.toast_set_at = None;
    }

    pub fn expire_toast_if_needed(&mut self) -> bool {
        if let Some(at) = self.toast_set_at
            && at.elapsed() >= Duration::from_secs(4)
        {
            self.toast = None;
            self.toast_set_at = None;
            return true;
        }
        false
    }

    pub fn poll_timers(&mut self, t: f64, tx: &mut Tx) -> bool {
        let mut changed = self.expire_toast_if_needed();
        if self.lightbox.is_some() {
            self.lightbox_zoom.poll(t, tx);
        }
        if let Some(deadline) = self.gif_picker.debounce_deadline
            && Instant::now() >= deadline
        {
            self.gif_picker.debounce_deadline = None;
            if let Some(q) = self.gif_picker.pending_debounce_query.take() {
                self.search_gifs(q);
                changed = true;
            }
        }
        if let Some((_, at)) = &self.highlight_event_id
            && at.elapsed() >= Duration::from_secs(2)
        {
            self.highlight_event_id = None;
            changed = true;
        }
        if self.poll_video_players(tx) {
            changed = true;
        }
        if self.poll_bubble_timers(tx) {
            changed = true;
        }
        changed
    }

    /// Clamps and updates the live sidebar width during drag (snaps cleanly to default ±6px).
    pub fn set_sidebar_width_live(&mut self, raw_width: f32, max_allowed: f32) {
        let cap = max_allowed.clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX);
        let mut w = raw_width.round().clamp(SIDEBAR_WIDTH_MIN, cap);
        if (w - SIDEBAR_WIDTH_DEFAULT).abs() <= 6.0 {
            w = SIDEBAR_WIDTH_DEFAULT;
        }
        self.sidebar_width = w;
    }

    #[inline]
    pub fn spaces_rail_width(&self) -> f32 {
        if self.spaces_rail_collapsed {
            0.0
        } else {
            SPACES_RAIL_WIDTH
        }
    }

    pub fn set_spaces_rail_collapsed(&mut self, collapsed: bool, tx: Option<&mut Tx>) {
        if self.spaces_rail_collapsed == collapsed {
            return;
        }
        self.spaces_rail_collapsed = collapsed;
        self.chat.spaces_rail_collapsed = Some(collapsed);
        self.emit(UiAction::SaveLayoutPrefs {
            sidebar_width: self.sidebar_width,
            sidebar_sort: self.chat.sidebar_sort,
            spaces_rail_collapsed: collapsed,
        });
        self.emit(UiAction::SaveRunechatPrefs {
            payload: self.chat.build_runechat_preferences_payload(),
        });
        if let Some(tx) = tx {
            self.set_toast_tx(
                if collapsed {
                    "Spaces rail hidden · Ctrl+Alt+B to restore"
                } else {
                    "Spaces rail shown"
                },
                tx,
            );
        }
    }

    pub fn toggle_spaces_rail(&mut self, tx: Option<&mut Tx>) {
        let next = !self.spaces_rail_collapsed;
        self.set_spaces_rail_collapsed(next, tx);
    }

    /// Persists the chosen sidebar width locally (instant next-launch restore) and in Matrix account data.
    pub fn persist_sidebar_width(&mut self) {
        let w = self
            .sidebar_width
            .round()
            .clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX);
        self.sidebar_width = w;
        self.chat.sidebar_width = Some(w);
        self.emit(UiAction::SaveLayoutPrefs {
            sidebar_width: w,
            sidebar_sort: self.chat.sidebar_sort,
            spaces_rail_collapsed: self.spaces_rail_collapsed,
        });
        self.emit(UiAction::SaveRunechatPrefs {
            payload: self.chat.build_runechat_preferences_payload(),
        });
    }

    pub fn set_sidebar_sort(&mut self, sort: chat_state::SidebarSortOrder, tx: Option<&mut Tx>) {
        if self.chat.sidebar_sort == sort {
            return;
        }
        self.chat.sidebar_sort = sort;
        self.chat.bump();
        self.emit(UiAction::SaveLayoutPrefs {
            sidebar_width: self.sidebar_width,
            sidebar_sort: sort,
            spaces_rail_collapsed: self.spaces_rail_collapsed,
        });
        self.emit(UiAction::SaveRunechatPrefs {
            payload: self.chat.build_runechat_preferences_payload(),
        });
        if let Some(tx) = tx {
            self.set_toast_tx(format!("Sorted by {}", sort.label()), tx);
        }
    }

    pub fn cycle_sidebar_sort(&mut self, tx: &mut Tx) {
        let next = self.chat.sidebar_sort.next();
        self.set_sidebar_sort(next, Some(tx));
    }

    /// Resets sidebar width back to the default (264px) and persists.
    pub fn reset_sidebar_width(&mut self, tx: &mut Tx) {
        self.sidebar_width = SIDEBAR_WIDTH_DEFAULT;
        self.sidebar_resizing = false;
        self.sidebar_drag_will_collapse = false;
        self.persist_sidebar_width();
        self.set_toast_tx("Sidebar width reset", tx);
    }

    /// Applies Matrix-synced layout preferences (`sidebar_width`, `spaces_rail_collapsed`)
    /// if the user isn't actively dragging.
    pub fn sync_sidebar_width_from_prefs(&mut self) {
        if !self.sidebar_resizing
            && let Some(w) = self.chat.sidebar_width
        {
            self.sidebar_width = w.round().clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX);
        }
        if let Some(collapsed) = self.chat.spaces_rail_collapsed {
            self.spaces_rail_collapsed = collapsed;
        }
    }


    /// Returns cached derived sidebar lists, recomputing only when `state_revision` or minute changes.
    pub fn sidebar_snapshot(&self) -> SidebarDerivedCache {
        let rev = self.chat.state_revision;
        let minute_bucket = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() / 60)
            .unwrap_or(0);
        if let Some(cached) = self.sidebar_cache.borrow().as_ref()
            && cached.revision == rev
            && cached.minute_bucket == minute_bucket
        {
            return cached.clone();
        }
        let entries = Rc::new(self.chat.visible_sidebar_entries());
        let spaces = Rc::new(self.chat.sidebar_spaces());
        let invites = Rc::new(self.chat.sidebar_invites());
        let total_highlights = self.chat.total_unread_highlights();
        let total_notifications = self.chat.total_unread_notifications();
        let snap = SidebarDerivedCache {
            revision: rev,
            minute_bucket,
            entries,
            spaces,
            invites,
            total_highlights,
            total_notifications,
        };
        *self.sidebar_cache.borrow_mut() = Some(snap.clone());
        snap
    }

    pub fn window_title_text(&self) -> String {
        let total_unread = self.chat.total_unread_notifications();
        let room_part = self
            .chat
            .selected_room()
            .map(|r| r.display_name())
            .filter(|n| !n.is_empty());
        match (total_unread > 0, room_part) {
            (true, Some(name)) => format!("({total_unread}) {name} — RuneChat"),
            (true, None) => format!("({total_unread}) RuneChat"),
            (false, Some(name)) => format!("{name} — RuneChat"),
            (false, None) => "RuneChat".to_owned(),
        }
    }

    pub fn sync_window_title(&self, tx: &mut Tx) {
        tx.set_title(self.window_title_text());
    }

    pub fn active_toast(&self) -> Option<&str> {
        let msg = self.toast.as_deref()?;
        if let Some(at) = self.toast_set_at
            && at.elapsed() >= Duration::from_secs(4)
        {
            return None;
        }
        Some(msg)
    }

    pub fn palette(&self) -> Palette {
        self.theme.palette()
    }

    pub fn emit(&self, action: UiAction) {
        if let Some(sink) = &self.action_sink {
            sink(action);
        }
    }
}
