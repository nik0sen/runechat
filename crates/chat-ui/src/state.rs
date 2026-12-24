// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chat_state::{
    ChatState, ComposerTarget, SidebarInviteRow, SidebarListEntry, SidebarSpaceRow,
    StagedAttachment,
};
use gomuks_client::{
    EncryptedFileKeys, GetOwnDevicesResponse, Mentions, ProfileEncryptionInfo, RoomSummaryResponse,
};
use rune::{
    Image, ImageCache, ImageLimits, Live, LiveText, Player, PlayerState, SecretInput, SurfaceFit,
    TextEdit, Tx, WakeKey, Waker,
};
use rune_kit::ImageZoom;

use crate::theme::{Palette, ThemeConfig};

pub const TOAST_WAKE: WakeKey = WakeKey::new(1);
pub const GIF_DEBOUNCE_WAKE: WakeKey = WakeKey::new(2);
pub const VIDEO_TICK_WAKE: WakeKey = WakeKey::new(3);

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

pub type ActionSink = Arc<dyn Fn(UiAction) + Send + Sync>;

#[derive(Debug, Clone)]
pub enum UiAction {
    Login {
        homeserver: String,
        username: String,
        password: String,
    },
    Verify {
        recovery_key: String,
    },
    Logout,
    SelectRoom {
        room_id: String,
        needs_hydrate: bool,
    },
    LoadOlder {
        room_id: String,
        max_timeline_id: i64,
    },
    MarkRead {
        room_id: String,
        event_id: Option<String>,
        clear_marked_unread: bool,
        clear_famedly_marked_unread: bool,
    },
    SetMarkedUnread {
        room_id: String,
        unread: bool,
        clear_famedly: bool,
    },
    SetRoomTag {
        room_id: String,
        favourite: bool,
        low_priority: bool,
    },
    ToggleRoomCustomTag {
        room_id: String,
        tag: String,
        enabled: bool,
    },
    SaveElementFolders {
        payload: serde_json::Value,
    },
    SaveRunechatPrefs {
        payload: serde_json::Value,
    },
    CreateSpace {
        name: String,
        topic: Option<String>,
    },
    SetSpaceChild {
        space_id: String,
        child_room_id: String,
        add: bool,
    },
    SendMessage {
        room_id: String,
        text: String,
        reply_to: Option<String>,
        edit_event_id: Option<String>,
        thread_root: Option<String>,
        mentions: Option<Mentions>,
        attachments: Vec<StagedAttachment>,
    },
    ForwardMessage {
        from_room_id: String,
        event_id: String,
        to_room_id: String,
    },
    SendPoll {
        room_id: String,
        question: String,
        answers: Vec<String>,
    },
    VotePoll {
        room_id: String,
        poll_event_id: String,
        answer_id: String,
    },
    TogglePinEvent {
        room_id: String,
        event_id: String,
        pin: bool,
    },
    ToggleReaction {
        room_id: String,
        target_event_id: String,
        emoji: String,
        own_reaction_event_id: Option<String>,
    },
    RedactEvent {
        room_id: String,
        event_id: String,
    },
    ResendEvent {
        transaction_id: String,
    },
    RerequestSession {
        room_id: String,
        session_id: String,
        sender: String,
    },
    FetchEvent {
        room_id: String,
        event_id: String,
    },
    SetTyping {
        room_id: String,
        active: bool,
    },
    OpenThread {
        room_id: String,
        root_event_id: String,
    },
    LoadMoreThread {
        room_id: String,
        root_event_id: String,
        next_batch: String,
    },
    SearchMessages {
        query: String,
        room_id: Option<String>,
        use_server: bool,
        next_batch: Option<String>,
    },
    LoadMentions,
    JoinRoom {
        room_id: String,
        from_invite: bool,
    },
    PreviewRoom {
        room_id_or_alias: String,
    },
    CreateRoom {
        name: Option<String>,
        topic: Option<String>,
        invite: Vec<String>,
        is_direct: bool,
        encrypted: bool,
    },
    LeaveRoom {
        room_id: String,
    },
    ToggleMute {
        room_id: String,
        muted: bool,
    },
    SetRoomName {
        room_id: String,
        name: String,
    },
    SetRoomTopic {
        room_id: String,
        topic: String,
    },
    SetMembership {
        action: String,
        room_id: String,
        user_id: String,
        reason: String,
    },
    FetchMemberDetails {
        user_id: String,
    },
    FetchOwnDevices,
    SetDisplayName {
        name: String,
    },
    PauseSync,
    ResumeSync,
    ResetNetwork,
    RequestMedia {
        cache_key: String,
        mxc: String,
        encrypted: bool,
        avatar_thumb: bool,
        keys: Option<EncryptedFileKeys>,
    },
    SaveMediaToPath {
        mxc: String,
        encrypted: bool,
        keys: Option<EncryptedFileKeys>,
        dest: PathBuf,
    },
    OpenMediaExternally {
        mxc: String,
        encrypted: bool,
        keys: Option<EncryptedFileKeys>,
        filename: String,
    },
    ToggleAudio {
        event_id: String,
        mxc: String,
        encrypted: bool,
        keys: Option<EncryptedFileKeys>,
        mimetype: Option<String>,
        filename: Option<String>,
    },
    SeekAudio {
        event_id: String,
        ratio: f32,
    },
    CycleAudioSpeed,
    StopAudio,
    StartVoiceRecording,
    StopAndSendVoiceRecording {
        room_id: String,
    },
    CancelVoiceRecording,
    SearchGifs {
        query: String,
        seq: u64,
    },
    FetchGifPreview {
        gif_id: String,
        url: String,
    },
    SendGif {
        room_id: String,
        gif: GifItem,
        reply_to: Option<String>,
        thread_root: Option<String>,
    },
    StageAttachmentPaths {
        paths: Vec<PathBuf>,
    },
    SaveGifFavorites {
        items: Vec<GifItem>,
    },
    SaveDrafts {
        drafts: HashMap<String, String>,
    },
    SaveLayoutPrefs {
        sidebar_width: f32,
        sidebar_sort: chat_state::SidebarSortOrder,
    },
    LoadInlineVideo {
        event_id: String,
        mxc: String,
        encrypted: bool,
        keys: Option<EncryptedFileKeys>,
        filename: String,
        mimetype: Option<String>,
        dims: Option<(u32, u32)>,
        duration_ms: Option<u64>,
        file_size: Option<u64>,
        caption: Option<String>,
        expand: bool,
    },
    OpenExternalUrl(String),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GifItem {
    pub id: String,
    pub title: String,
    pub preview_url: String,
    pub full_url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GifTab {
    #[default]
    Trending,
    Search,
    Favorites,
}

#[derive(Debug, Clone, Default)]
pub struct GifPickerState {
    pub tab: GifTab,
    pub query: String,
    pub loading: bool,
    pub error: Option<String>,
    pub results: Vec<GifItem>,
    pub favorites: Vec<GifItem>,
    pub sending_id: Option<String>,
    pub search_seq: u64,
    pub selected_idx: usize,
    pub pending_debounce_query: Option<String>,
    pub debounce_deadline: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaFilter {
    #[default]
    Photos,
    Videos,
    Files,
    Audio,
}

#[derive(Clone)]
pub struct InlineVideoPlayer {
    pub event_id: String,
    pub mxc: String,
    pub encrypted: bool,
    pub keys: Option<EncryptedFileKeys>,
    pub filename: String,
    pub caption: Option<String>,
    pub dims: Option<(u32, u32)>,
    pub duration_ms: Option<u64>,
    pub file_size: Option<u64>,
    pub disk_path: PathBuf,
    pub player: Player,
    pub progress_live: Live<f32>,
    pub time_live: LiveText,
    pub last_state: PlayerState,
    pub last_muted: bool,
    pub last_rate: f32,
    pub last_looping: bool,
}

#[derive(Debug, Clone)]
pub struct VideoLightboxState {
    pub event_id: String,
    pub mxc: String,
    pub encrypted: bool,
    pub keys: Option<EncryptedFileKeys>,
    pub filename: String,
    pub caption: Option<String>,
    pub dims: Option<(u32, u32)>,
    pub duration_ms: Option<u64>,
    pub file_size: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct AudioPlaybackUi {
    pub active_event_id: Option<String>,
    pub loading: bool,
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub speed: f32,
    pub error: Option<String>,
}

impl Default for AudioPlaybackUi {
    fn default() -> Self {
        Self {
            active_event_id: None,
            loading: false,
            playing: false,
            position_ms: 0,
            duration_ms: 0,
            speed: 1.0,
            error: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct VoiceRecordingUi {
    pub active: bool,
    pub elapsed_ms: u64,
    pub encoding: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LightboxState {
    pub mxc: String,
    pub cache_key: String,
    pub encrypted: bool,
    pub keys: Option<EncryptedFileKeys>,
    pub filename: String,
    pub caption: Option<String>,
    pub dims: Option<(u32, u32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RightDrawerTab {
    #[default]
    None,
    Thread,
    Search,
    RoomInfo,
    Mentions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RoomInfoSection {
    #[default]
    Overview,
    Members,
    Media,
    Pinned,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmojiPickerTarget {
    Reaction {
        room_id: String,
        event_id: String,
    },
    Composer,
}

#[derive(Debug, Clone)]
pub struct MemberInspectState {
    pub user_id: String,
    pub display_name: String,
    pub avatar_mxc: Option<String>,
    pub room_id: String,
    pub loading: bool,
    pub encryption: Option<ProfileEncryptionInfo>,
}

#[derive(Debug, Clone)]
pub enum ActiveModal {
    EmojiPicker {
        target: EmojiPickerTarget,
    },
    GifPicker,
    MessageMenu {
        room_id: String,
        event_id: String,
    },
    RoomMenu {
        room_id: String,
    },
    ForwardMessage {
        from_room_id: String,
        event_id: String,
        preview: String,
    },
    EventSource {
        event_id: String,
        json: String,
    },
    EditHistory {
        room_id: String,
        event_id: String,
    },
    CreatePoll {
        room_id: String,
    },
    NewChat {
        tab: NewChatTab,
        preview: Option<RoomSummaryResponse>,
        preview_error: Option<String>,
        busy: bool,
    },
    Settings {
        tab: SettingsTab,
        devices: Option<GetOwnDevicesResponse>,
        loading_devices: bool,
    },
    MemberProfile(MemberInspectState),
    ConfirmLeave {
        room_id: String,
        room_name: String,
    },
    ManageFolders {
        tab: OrganizeTab,
    },
    EditFolderRooms {
        tag: String,
        name: String,
    },
    SpaceMenu {
        space_id: String,
    },
    EditSpaceRooms {
        space_id: String,
        name: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OrganizeTab {
    #[default]
    Folders,
    Spaces,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NewChatTab {
    #[default]
    DirectMessage,
    CreateRoom,
    JoinRoom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Account,
    Security,
    Preferences,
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
    pub media_disk_paths: HashMap<String, PathBuf>,
    pub staged_thumbs: HashMap<u64, Image>,
    pub pending_media: HashSet<String>,
    pub failed_media: HashSet<String>,
    pub media_ver: u64,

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
    pub gif_search_edit: TextEdit,
    pub gif_picker: GifPickerState,
    pub gif_previews: HashMap<String, Image>,
    pub pending_gif_previews: HashSet<String>,
    pub forward_filter_edit: TextEdit,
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
    pub scrolled_up: bool,
    pub drop_overlay_active: bool,
    pub lightbox: Option<LightboxState>,
    pub lightbox_zoom: ImageZoom,
    pub pending_jump_event_id: Option<(String, String)>,
    pub highlight_event_id: Option<(String, Instant)>,
    pub timeline_key_ver: u64,
    pub last_typing_sent: Option<Instant>,
    pub copied_key: Option<String>,
    toast: Option<String>,
    toast_set_at: Option<Instant>,
    pub window_width: f32,
    sidebar_cache: RefCell<Option<SidebarDerivedCache>>,
}

impl UiState {
    pub fn new(default_homeserver: &str) -> Self {
        let mut login_homeserver = TextEdit::default();
        login_homeserver.replace_text(default_homeserver.to_owned());
        let layout_prefs = load_layout_prefs();
        let chat = ChatState {
            drafts: load_drafts(),
            sidebar_sort: layout_prefs.sidebar_sort,
            ..Default::default()
        };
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
            media_disk_paths: HashMap::new(),
            staged_thumbs: HashMap::new(),
            pending_media: HashSet::new(),
            failed_media: HashSet::new(),
            media_ver: 1,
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
            gif_search_edit: TextEdit::default(),
            gif_picker: GifPickerState {
                favorites: load_gif_favorites(),
                ..Default::default()
            },
            gif_previews: HashMap::new(),
            pending_gif_previews: HashSet::new(),
            forward_filter_edit: TextEdit::default(),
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
            scrolled_up: false,
            drop_overlay_active: false,
            lightbox: None,
            lightbox_zoom: ImageZoom::new(),
            pending_jump_event_id: None,
            highlight_event_id: None,
            timeline_key_ver: 1,
            last_typing_sent: None,
            copied_key: None,
            toast: None,
            toast_set_at: None,
            window_width: 1280.0,
            sidebar_cache: RefCell::new(None),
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

    /// Applies Matrix-synced `sidebar_width` preference if the user isn't actively dragging.
    pub fn sync_sidebar_width_from_prefs(&mut self) {
        if !self.sidebar_resizing
            && let Some(w) = self.chat.sidebar_width
        {
            self.sidebar_width = w.round().clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX);
        }
    }

    /// Requests downloading/decrypting a video clip for native inline playback (and optionally expands it).
    #[allow(clippy::too_many_arguments)]
    pub fn request_inline_video(
        &mut self,
        event_id: String,
        mxc: String,
        encrypted: bool,
        keys: Option<EncryptedFileKeys>,
        filename: String,
        mimetype: Option<String>,
        dims: Option<(u32, u32)>,
        duration_ms: Option<u64>,
        file_size: Option<u64>,
        caption: Option<String>,
        expand: bool,
        tx: &mut Tx,
    ) {
        if expand {
            self.video_lightbox = Some(VideoLightboxState {
                event_id: event_id.clone(),
                mxc: mxc.clone(),
                encrypted,
                keys: keys.clone(),
                filename: filename.clone(),
                caption: caption.clone(),
                dims,
                duration_ms,
                file_size,
            });
            self.video_ver = self.video_ver.wrapping_add(1);
        }

        // If already loaded, immediately play/resume it!
        if self.video_players.contains_key(&event_id) {
            self.play_loaded_video(&event_id, tx);
            return;
        }
        if self.loading_videos.contains(&event_id) {
            return;
        }
        self.failed_videos.remove(&event_id);
        self.loading_videos.insert(event_id.clone());
        self.video_ver = self.video_ver.wrapping_add(1);
        self.emit(UiAction::LoadInlineVideo {
            event_id,
            mxc,
            encrypted,
            keys,
            filename,
            mimetype,
            dims,
            duration_ms,
            file_size,
            caption,
            expand,
        });
    }

    /// Called by the background worker once the decrypted video file is ready on disk.
    #[allow(clippy::too_many_arguments)]
    pub fn attach_loaded_video(
        &mut self,
        event_id: String,
        mxc: String,
        encrypted: bool,
        keys: Option<EncryptedFileKeys>,
        filename: String,
        caption: Option<String>,
        dims: Option<(u32, u32)>,
        duration_ms: Option<u64>,
        file_size: Option<u64>,
        disk_path: PathBuf,
        expand: bool,
        tx: &mut Tx,
    ) {
        self.loading_videos.remove(&event_id);
        self.failed_videos.remove(&event_id);

        // Stop any active voice note & pause other playing inline videos so audio never overlaps.
        if self.audio.playing {
            self.emit(UiAction::StopAudio);
        }
        self.pause_all_videos(Some(&event_id));

        let player = Player::file(&disk_path);
        if let Some(waker) = &self.waker {
            player.set_waker(waker.clone());
        }
        player.set_muted(false);
        player.play();

        let total_s = duration_ms.map(|ms| ms as f64 / 1000.0).unwrap_or(0.0);
        let init_time = format!("0:00 / {}", format_video_secs(total_s));
        let vp = InlineVideoPlayer {
            event_id: event_id.clone(),
            mxc: mxc.clone(),
            encrypted,
            keys: keys.clone(),
            filename: filename.clone(),
            caption: caption.clone(),
            dims,
            duration_ms,
            file_size,
            disk_path,
            last_state: player.state(),
            last_muted: false,
            last_rate: 1.0,
            last_looping: false,
            player,
            progress_live: Live::new(0.0),
            time_live: LiveText::new(init_time),
        };
        self.video_players.insert(event_id.clone(), vp);
        self.video_player_lru.retain(|id| id != &event_id);
        self.video_player_lru.push_back(event_id.clone());
        self.enforce_video_cache_cap();

        if expand {
            self.video_lightbox = Some(VideoLightboxState {
                event_id,
                mxc,
                encrypted,
                keys,
                filename,
                caption,
                dims,
                duration_ms,
                file_size,
            });
        }

        self.video_ver = self.video_ver.wrapping_add(1);
        tx.wake_after_key(VIDEO_TICK_WAKE, Duration::from_millis(80));
    }

    pub fn mark_video_failed(&mut self, event_id: &str, err: String) {
        self.loading_videos.remove(event_id);
        self.failed_videos.insert(event_id.to_owned(), err);
        self.video_ver = self.video_ver.wrapping_add(1);
    }

    pub fn play_loaded_video(&mut self, event_id: &str, tx: &mut Tx) {
        if self.audio.playing {
            self.emit(UiAction::StopAudio);
        }
        self.pause_all_videos(Some(event_id));
        if let Some(vp) = self.video_players.get_mut(event_id) {
            if vp.player.state() == PlayerState::Ended {
                vp.player.seek(0.0);
            }
            vp.player.play();
            vp.last_state = vp.player.state();
            self.video_player_lru.retain(|id| id != event_id);
            self.video_player_lru.push_back(event_id.to_owned());
            self.video_ver = self.video_ver.wrapping_add(1);
            tx.wake_after_key(VIDEO_TICK_WAKE, Duration::from_millis(80));
        }
    }

    pub fn toggle_inline_video(&mut self, event_id: &str, tx: &mut Tx) {
        let is_playing = self
            .video_players
            .get(event_id)
            .is_some_and(|vp| vp.player.is_playing());
        if is_playing {
            if let Some(vp) = self.video_players.get_mut(event_id) {
                vp.player.pause();
                vp.last_state = vp.player.state();
                self.video_ver = self.video_ver.wrapping_add(1);
            }
        } else {
            self.play_loaded_video(event_id, tx);
        }
    }

    pub fn expand_loaded_video(&mut self, event_id: &str) {
        if let Some(vp) = self.video_players.get(event_id) {
            self.video_lightbox = Some(VideoLightboxState {
                event_id: vp.event_id.clone(),
                mxc: vp.mxc.clone(),
                encrypted: vp.encrypted,
                keys: vp.keys.clone(),
                filename: vp.filename.clone(),
                caption: vp.caption.clone(),
                dims: vp.dims,
                duration_ms: vp.duration_ms,
                file_size: vp.file_size,
            });
            self.video_ver = self.video_ver.wrapping_add(1);
        }
    }

    pub fn close_video_lightbox(&mut self, tx: &mut Tx) {
        if self.video_lightbox.take().is_some() {
            self.video_ver = self.video_ver.wrapping_add(1);
            tx.focus("composer-input", false);
        }
    }

    pub fn pause_all_videos(&mut self, except_event_id: Option<&str>) {
        let mut any = false;
        for (id, vp) in &mut self.video_players {
            if except_event_id == Some(id.as_str()) {
                continue;
            }
            if vp.player.is_playing() {
                vp.player.pause();
                vp.last_state = vp.player.state();
                any = true;
            }
        }
        if any {
            self.video_ver = self.video_ver.wrapping_add(1);
        }
    }

    pub fn seek_video(&mut self, event_id: &str, frac: f32, exact: bool, tx: &mut Tx) {
        if let Some(vp) = self.video_players.get_mut(event_id) {
            let dur = vp
                .player
                .duration()
                .or_else(|| vp.duration_ms.map(|ms| ms as f64 / 1000.0))
                .unwrap_or(0.0);
            if dur > 0.0 {
                let clamped = frac.clamp(0.0, 1.0);
                let target = dur * clamped as f64;
                if exact {
                    vp.player.seek(target);
                } else {
                    vp.player.seek_fast(target);
                }
                vp.progress_live.set(clamped);
                vp.time_live.set(format!(
                    "{} / {}",
                    format_video_secs(target),
                    format_video_secs(dur)
                ));
                if vp.player.is_playing() {
                    tx.wake_after_key(VIDEO_TICK_WAKE, Duration::from_millis(80));
                }
            }
        }
    }

    pub fn step_video_seconds(&mut self, event_id: &str, delta_secs: f64, tx: &mut Tx) {
        if let Some(vp) = self.video_players.get_mut(event_id) {
            let dur = vp
                .player
                .duration()
                .or_else(|| vp.duration_ms.map(|ms| ms as f64 / 1000.0))
                .unwrap_or(0.0);
            if dur > 0.0 {
                let target = (vp.player.time() + delta_secs).clamp(0.0, dur);
                vp.player.seek(target);
                vp.progress_live.set((target / dur).clamp(0.0, 1.0) as f32);
                vp.time_live.set(format!(
                    "{} / {}",
                    format_video_secs(target),
                    format_video_secs(dur)
                ));
                if vp.player.is_playing() {
                    tx.wake_after_key(VIDEO_TICK_WAKE, Duration::from_millis(80));
                }
            }
        }
    }

    pub fn toggle_video_mute(&mut self, event_id: &str) {
        if let Some(vp) = self.video_players.get_mut(event_id) {
            let next = !vp.player.muted();
            vp.player.set_muted(next);
            vp.last_muted = next;
            self.video_ver = self.video_ver.wrapping_add(1);
        }
    }

    pub fn cycle_video_speed(&mut self, event_id: &str) {
        if let Some(vp) = self.video_players.get_mut(event_id) {
            let cur = vp.player.rate();
            let next = if cur < 1.2 {
                1.5
            } else if cur < 1.8 {
                2.0
            } else {
                1.0
            };
            vp.player.set_rate(next);
            vp.last_rate = next;
            self.video_ver = self.video_ver.wrapping_add(1);
        }
    }

    pub fn toggle_video_loop(&mut self, event_id: &str) {
        if let Some(vp) = self.video_players.get_mut(event_id) {
            let next = !vp.player.looping();
            vp.player.set_looping(next);
            vp.last_looping = next;
            self.video_ver = self.video_ver.wrapping_add(1);
        }
    }

    /// Zero-rebuild 12.5 Hz progress & time ticker for active inline/expanded video players.
    /// Only returns `true` (requesting a UI rebuild) when a player's discrete state changes.
    fn poll_video_players(&mut self, tx: &mut Tx) -> bool {
        let mut any_active = false;
        let mut state_changed = false;
        for vp in self.video_players.values_mut() {
            let st = vp.player.state();
            if st != vp.last_state {
                vp.last_state = st.clone();
                state_changed = true;
            }
            if let Some((nw, nh)) = vp.player.natural_size()
                && nw > 0
                && nh > 0
                && vp.dims != Some((nw, nh))
            {
                vp.dims = Some((nw, nh));
                state_changed = true;
            }
            let dur = vp
                .player
                .duration()
                .or_else(|| vp.duration_ms.map(|ms| ms as f64 / 1000.0))
                .unwrap_or(0.0);
            let pos = vp.player.time().max(0.0);
            if dur > 0.0 {
                let frac = (pos / dur).clamp(0.0, 1.0) as f32;
                vp.progress_live.set(frac);
                vp.time_live.set(format!(
                    "{} / {}",
                    format_video_secs(pos),
                    format_video_secs(dur)
                ));
            } else if pos > 0.0 {
                vp.time_live.set(format_video_secs(pos));
            }
            if vp.player.is_playing() || st == PlayerState::Loading {
                any_active = true;
            }
        }
        if state_changed {
            self.video_ver = self.video_ver.wrapping_add(1);
        }
        if any_active {
            tx.wake_after_key(VIDEO_TICK_WAKE, Duration::from_millis(80));
        }
        state_changed
    }

    fn enforce_video_cache_cap(&mut self) {
        const MAX_VIDEO_PLAYERS: usize = 6;
        let lb_id = self.video_lightbox.as_ref().map(|v| v.event_id.clone());
        let mut scanned = 0usize;
        let max_scan = self.video_player_lru.len();
        while self.video_players.len() > MAX_VIDEO_PLAYERS && scanned < max_scan {
            scanned += 1;
            let Some(oldest) = self.video_player_lru.pop_front() else {
                break;
            };
            let keep = lb_id.as_deref() == Some(oldest.as_str())
                || self
                    .video_players
                    .get(&oldest)
                    .is_some_and(|vp| vp.player.is_playing());
            if keep {
                self.video_player_lru.push_back(oldest);
                continue;
            }
            self.video_players.remove(&oldest);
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
        let key = Self::media_cache_key(m, avatar_thumb);
        self.loaded_images.contains_key(&key)
    }

    /// Returns whether a cached image has finished background decoding and has ready GPU pixels.
    pub fn is_media_ready(&self, mxc: Option<&str>, avatar_thumb: bool) -> bool {
        let Some(m) = mxc else {
            return false;
        };
        let key = Self::media_cache_key(m, avatar_thumb);
        self.loaded_images
            .get(&key)
            .is_some_and(|im| im.size().is_some())
    }

    /// Returns whether a cached image failed decoding or downloading.
    pub fn is_media_failed(&self, mxc: Option<&str>, avatar_thumb: bool) -> bool {
        let Some(m) = mxc else {
            return false;
        };
        let key = Self::media_cache_key(m, avatar_thumb);
        if self.failed_media.contains(&key) {
            return true;
        }
        self.loaded_images
            .get(&key)
            .is_some_and(|im| im.error().is_some())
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
        self.loaded_image_lru.push_back(cache_key);
        self.enforce_image_cache_cap();
        self.media_ver = self.media_ver.wrapping_add(1);
    }

    /// Keeps decoded image handles bounded so long sessions never accumulate multi-GB RAM.
    fn enforce_image_cache_cap(&mut self) {
        const MAX_LOADED_IMAGES: usize = 340;
        let lightbox_key = self.lightbox.as_ref().map(|lb| lb.cache_key.clone());
        let mut scanned = 0usize;
        let max_scan = self.loaded_image_lru.len();
        while self.loaded_images.len() > MAX_LOADED_IMAGES && scanned < max_scan {
            scanned += 1;
            let Some(oldest) = self.loaded_image_lru.pop_front() else {
                break;
            };
            if lightbox_key.as_deref() == Some(oldest.as_str()) {
                self.loaded_image_lru.push_back(oldest);
                continue;
            }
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
                if let Some(img) = self.loaded_images.remove(&k)
                    && let Some(cache) = self.images.as_ref()
                {
                    cache.evict(img.id());
                }
            }
            self.loaded_image_lru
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
        let visible_indices: Vec<usize> = room
            .projected
            .iter()
            .enumerate()
            .filter_map(|(i, m)| {
                if !show_state && matches!(m.kind, chat_state::MessageKind::StateSummary) {
                    None
                } else {
                    Some(i)
                }
            })
            .collect();
        if visible_indices.is_empty() {
            return;
        }
        let start = range.start.saturating_sub(12);
        let end = (range.end + 12).min(visible_indices.len());
        let rid = room.meta.room_id.clone();
        let mut to_fetch: Vec<(String, bool, bool, Option<EncryptedFileKeys>)> = Vec::new();
        let mut missing_replies: Vec<(String, String)> = Vec::new();
        for &idx in &visible_indices[start..end] {
            let msg = &room.projected[idx];
            if let Some(av) = &msg.sender_avatar {
                to_fetch.push((av.clone(), false, true, None));
            }
            if matches!(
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
                if matches!(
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
                if matches!(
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
    }

    /// Selects `room_id` and scrolls to `event_id` without fighting `scroll_to_bottom` or hydration.
    pub fn select_room_and_jump(&mut self, room_id: &str, event_id: &str, tx: &mut Tx) {
        let switched = self.chat.selected_room_id.as_deref() != Some(room_id);
        if switched {
            self.select_room(room_id, tx);
        }
        let already_present = self
            .chat
            .rooms
            .get(room_id)
            .is_some_and(|r| r.events_by_id.contains_key(event_id));
        if already_present {
            self.pending_jump_event_id = None;
            self.highlight_event_id = Some((event_id.to_owned(), Instant::now()));
            tx.scroll_into_view(event_id.to_owned());
        } else {
            self.pending_jump_event_id = Some((room_id.to_owned(), event_id.to_owned()));
            if self.fetched_reply_ids.insert(event_id.to_owned()) {
                self.emit(UiAction::FetchEvent {
                    room_id: room_id.to_owned(),
                    event_id: event_id.to_owned(),
                });
            }
        }
    }

    /// Completes any pending jump-to-event once room hydration/fetch brings the event into view.
    pub fn flush_pending_jump(&mut self, tx: &mut Tx) {
        let Some((rid, eid)) = self.pending_jump_event_id.clone() else {
            return;
        };
        if self.chat.selected_room_id.as_deref() != Some(rid.as_str()) {
            self.pending_jump_event_id = None;
            return;
        }
        if self
            .chat
            .rooms
            .get(&rid)
            .is_some_and(|r| r.projected.iter().any(|m| m.event_id == eid))
        {
            self.pending_jump_event_id = None;
            self.highlight_event_id = Some((eid.clone(), Instant::now()));
            tx.scroll_into_view(eid);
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
            tx.focus("composer-input", false);
            return;
        }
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
            // Clear the previous room's visit-scoped unread divider snapshot
            if let Some(prev_room) = self.chat.rooms.get_mut(&prev_id) {
                prev_room.unread_divider_event_id = None;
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
        self.autocomplete_idx = 0;
        self.autocomplete_dismissed_text = None;
        self.scrolled_up = false;
        self.timeline_key_ver = self.timeline_key_ver.wrapping_add(1);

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
                    let thumb = cache.load_scaled(att.bytes.clone(), 64.0, 2.0);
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
            if room.unread_divider_event_id.is_some() {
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
            self.chat.drafts.remove(&room_id);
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
        if self.chat.drafts.remove(&room_id).is_some() {
            self.emit(UiAction::SaveDrafts {
                drafts: self.chat.drafts.clone(),
            });
        }
        self.autocomplete_idx = 0;
        self.autocomplete_dismissed_text = None;
        self.last_typing_sent = None;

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
        tx.grow_visible_tail("chat-rows");
    }

    fn extract_mentions(&self, room_id: &str, text: &str) -> Option<Mentions> {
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
        self.composer_edit.replace_text(s);
        self.composer_edit.anchor = next_pos;
        self.composer_edit.focus = next_pos;
        tx.focus("composer-input", false);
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
        self.composer_edit.replace_text(s);
        if was_empty {
            self.composer_edit.anchor = sel_start;
            self.composer_edit.focus = sel_end;
        } else {
            self.composer_edit.anchor = sel_end + suffix.len();
            self.composer_edit.focus = sel_end + suffix.len();
        }
        tx.focus("composer-input", false);
    }

    pub fn replace_composer_last_token(&mut self, prefix: char, replacement: &str, tx: &mut Tx) {
        let text = self.composer_edit.text.clone();
        // Replace trailing whitespace-delimited token starting with `prefix` (or full command if prefix == '/')
        let token_start = if prefix == '/' && text.starts_with('/') {
            Some(0)
        } else {
            let trimmed_end = text.trim_end_matches(|c: char| !c.is_whitespace());
            let start = trimmed_end.len();
            if text[start..].starts_with(prefix) {
                Some(start)
            } else {
                text.rfind(prefix)
            }
        };
        let next = if let Some(pos) = token_start {
            let mut n = text[..pos].to_owned();
            n.push_str(replacement);
            n
        } else {
            let mut n = text;
            n.push_str(replacement);
            n
        };
        let end_pos = next.len();
        self.composer_edit.replace_text(next);
        self.composer_edit.anchor = end_pos;
        self.composer_edit.focus = end_pos;
        self.autocomplete_idx = 0;
        self.autocomplete_dismissed_text = None;
        tx.focus("composer-input", false);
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
        tx.focus("composer-input", false);
    }

    pub fn start_edit(&mut self, event_id: String, current_text: String, tx: &mut Tx) {
        let preview: String = current_text.chars().take(72).collect();
        self.chat.composer_target = ComposerTarget::Edit {
            event_id,
            original_preview: preview,
        };
        self.composer_edit.replace_text(current_text);
        tx.focus("composer-input", false);
    }

    pub fn start_edit_last_own_message(&mut self, tx: &mut Tx) -> bool {
        let Some(room) = self.chat.selected_room() else {
            return false;
        };
        let last_own = room.projected.iter().rev().find(|m| {
            m.is_own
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
                self.composer_edit.replace_text(String::new());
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
            if self.last_typing_sent.is_some() {
                self.last_typing_sent = None;
                self.emit(UiAction::SetTyping {
                    room_id,
                    active: false,
                });
            }
            return;
        }
        let now = Instant::now();
        let should_send = self
            .last_typing_sent
            .is_none_or(|prev| now.duration_since(prev).as_secs() >= 4);
        if should_send {
            self.last_typing_sent = Some(now);
            self.emit(UiAction::SetTyping {
                room_id,
                active: true,
            });
        }
    }

    pub fn stage_pasted_image(&mut self, png_bytes: Vec<u8>, w: u32, h: u32) {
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
        let id = self.chat.next_attachment_id;
        self.chat.next_attachment_id += 1;
        if mime.starts_with("image/")
            && let Some(cache) = self.images.as_ref()
        {
            let thumb = cache.load_scaled(bytes.clone(), 64.0, 2.0);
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
        self.staged_thumbs.remove(&id);
    }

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
        self.active_modal = Some(ActiveModal::EmojiPicker { target });
        tx.focus("emoji-search-input", false);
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
        tx.focus("composer-input", false);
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
        tx.focus("composer-input", false);
    }

    pub fn open_forward_modal(
        &mut self,
        from_room_id: String,
        event_id: String,
        preview: String,
        tx: &mut Tx,
    ) {
        self.forward_filter_edit.replace_text(String::new());
        self.active_modal = Some(ActiveModal::ForwardMessage {
            from_room_id,
            event_id,
            preview,
        });
        tx.focus("forward-filter-input", false);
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
        tx.focus("composer-input", false);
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
                tx.focus("composer-input", false);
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
        let cache_key = Self::media_cache_key(&mxc, false);
        self.ensure_media_requested(&mxc, encrypted, false, keys.clone());
        self.lightbox_zoom.reset();
        self.lightbox = Some(LightboxState {
            mxc,
            cache_key,
            encrypted,
            keys,
            filename,
            caption,
            dims,
        });
    }

    pub fn close_lightbox(&mut self, tx: &mut Tx) {
        self.lightbox = None;
        self.lightbox_zoom.reset();
        tx.focus("composer-input", false);
    }

    /// Steps through photos in the active room gallery while the lightbox is open (`Left` / `Right`).
    pub fn step_lightbox(&mut self, delta: isize) -> bool {
        let Some(cur_mxc) = self.lightbox.as_ref().map(|lb| lb.mxc.clone()) else {
            return false;
        };
        let Some(room) = self.chat.selected_room() else {
            return false;
        };
        let photos: Vec<_> = room
            .projected
            .iter()
            .filter(|m| {
                matches!(m.kind, chat_state::MessageKind::Image) && m.media_mxc.is_some()
            })
            .collect();
        if photos.len() < 2 {
            return false;
        }
        let Some(idx) = photos
            .iter()
            .position(|m| m.media_mxc.as_deref() == Some(cur_mxc.as_str()))
        else {
            return false;
        };
        let next_idx = (idx as isize + delta).rem_euclid(photos.len() as isize) as usize;
        let m = photos[next_idx];
        let Some(mxc) = m.media_mxc.clone() else {
            return false;
        };
        let encrypted = m.media_encrypted;
        let keys = m.media_keys.clone();
        let filename = m
            .media_filename
            .clone()
            .unwrap_or_else(|| "image.png".to_owned());
        let caption = m.media_caption.clone();
        let dims = m.media_dims;
        self.open_lightbox(mxc, encrypted, keys, filename, caption, dims);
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

/// Strips zero-payload DHT (`0xFF 0xC4 0x00 0x02`) marker segments from progressive JPEGs.
///
/// WhatsApp's progressive JPEG encoder emits empty `0xC4` (length 2) segments between scans
/// which are valid no-ops in libjpeg, but `rune-jpeg`'s strict parser rejects them with
/// `InvalidHuffmanTable`. Non-JPEG inputs and normal JPEGs return untouched with zero copies.
pub fn sanitize_jpeg_empty_dht(bytes: Vec<u8>) -> Vec<u8> {
    if bytes.len() < 6 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return bytes;
    }
    let mut out: Option<Vec<u8>> = None;
    let mut i = 2usize;
    let len = bytes.len();

    while i < len {
        if bytes[i] != 0xFF {
            if let Some(buf) = &mut out {
                buf.push(bytes[i]);
            }
            i += 1;
            continue;
        }
        let marker_start = i;
        while i < len && bytes[i] == 0xFF {
            i += 1;
        }
        if i >= len {
            if let Some(buf) = &mut out {
                buf.extend_from_slice(&bytes[marker_start..]);
            }
            break;
        }
        let marker = bytes[i];
        i += 1;

        // EOI: copy rest and finish
        if marker == 0xD9 {
            if let Some(buf) = &mut out {
                buf.extend_from_slice(&bytes[marker_start..]);
            }
            break;
        }
        // Standalone markers with no length field (RST0..RST7, SOI, TEM, stuffed 0x00)
        if marker == 0x00 || marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
            if let Some(buf) = &mut out {
                buf.extend_from_slice(&bytes[marker_start..i]);
            }
            continue;
        }
        if i + 2 > len {
            if let Some(buf) = &mut out {
                buf.extend_from_slice(&bytes[marker_start..]);
            }
            break;
        }
        let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > len {
            if let Some(buf) = &mut out {
                buf.extend_from_slice(&bytes[marker_start..]);
            }
            break;
        }
        let seg_end = i + seg_len;

        // Empty DHT segment (0xFF 0xC4 0x00 0x02): skip it!
        if marker == 0xC4 && seg_len == 2 {
            let buf = out.get_or_insert_with(|| {
                let mut v = Vec::with_capacity(len);
                v.extend_from_slice(&bytes[..marker_start]);
                v
            });
            let _ = buf;
            i = seg_end;
            continue;
        }

        if let Some(buf) = &mut out {
            buf.extend_from_slice(&bytes[marker_start..seg_end]);
        }
        i = seg_end;

        // Start of Scan (0xDA): skip entropy-coded data verbatim until next real marker
        if marker == 0xDA {
            let scan_start = i;
            while i < len {
                if bytes[i] == 0xFF {
                    if i + 1 >= len {
                        i = len;
                        break;
                    }
                    let next = bytes[i + 1];
                    if next == 0x00 || (0xD0..=0xD7).contains(&next) {
                        i += 2;
                        continue;
                    }
                    if next == 0xFF {
                        i += 1;
                        continue;
                    }
                    break;
                }
                i += 1;
            }
            if let Some(buf) = &mut out {
                buf.extend_from_slice(&bytes[scan_start..i]);
            }
        }
    }

    out.unwrap_or(bytes)
}

fn clamp_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

pub fn data_dir_path() -> PathBuf {
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_owned());
            PathBuf::from(home).join(".local").join("share")
        });
    base.join("runechat")
}

pub fn gif_favorites_path() -> PathBuf {
    data_dir_path().join("gif_favorites.json")
}

pub fn drafts_path() -> PathBuf {
    data_dir_path().join("drafts.json")
}

fn load_drafts() -> HashMap<String, String> {
    std::fs::read_to_string(drafts_path())
        .ok()
        .and_then(|s| serde_json::from_str::<HashMap<String, String>>(&s).ok())
        .unwrap_or_default()
}

pub fn save_drafts_sync(drafts: &HashMap<String, String>) {
    let path = drafts_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(drafts) {
        let _ = std::fs::write(path, json);
    }
}

fn load_gif_favorites() -> Vec<GifItem> {
    let path = gif_favorites_path();
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<GifItem>>(&s).ok())
        .unwrap_or_default()
}

pub fn save_gif_favorites(items: &[GifItem]) {
    let path = gif_favorites_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(items) {
        let _ = std::fs::write(path, json);
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct LayoutPrefsFile {
    sidebar_width: f32,
    #[serde(default)]
    sidebar_sort: Option<String>,
}

struct LoadedLayoutPrefs {
    sidebar_width: Option<f32>,
    sidebar_sort: chat_state::SidebarSortOrder,
}

pub fn layout_prefs_path() -> PathBuf {
    data_dir_path().join("layout.json")
}

fn load_layout_prefs() -> LoadedLayoutPrefs {
    let Some(raw) = std::fs::read_to_string(layout_prefs_path()).ok() else {
        return LoadedLayoutPrefs {
            sidebar_width: None,
            sidebar_sort: chat_state::SidebarSortOrder::default(),
        };
    };
    let Some(prefs) = serde_json::from_str::<LayoutPrefsFile>(&raw).ok() else {
        return LoadedLayoutPrefs {
            sidebar_width: None,
            sidebar_sort: chat_state::SidebarSortOrder::default(),
        };
    };
    let sidebar_width = (prefs.sidebar_width.is_finite()
        && (SIDEBAR_WIDTH_MIN..=SIDEBAR_WIDTH_MAX).contains(&prefs.sidebar_width))
    .then_some(prefs.sidebar_width.round());
    let sidebar_sort = prefs
        .sidebar_sort
        .as_deref()
        .and_then(chat_state::SidebarSortOrder::parse)
        .unwrap_or_default();
    LoadedLayoutPrefs {
        sidebar_width,
        sidebar_sort,
    }
}

pub fn save_layout_prefs_sync(sidebar_width: f32, sidebar_sort: chat_state::SidebarSortOrder) {
    let path = layout_prefs_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let payload = LayoutPrefsFile {
        sidebar_width: sidebar_width
            .round()
            .clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX),
        sidebar_sort: Some(sidebar_sort.as_str().to_owned()),
    };
    if let Ok(json) = serde_json::to_string_pretty(&payload) {
        let _ = std::fs::write(path, json);
    }
}

pub fn format_video_secs(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "0:00".to_owned();
    }
    let total = secs.floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}
