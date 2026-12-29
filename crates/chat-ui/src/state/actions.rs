// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use chat_state::StagedAttachment;
use gomuks_client::{
    EncryptedFileKeys, GetOwnDevicesResponse, Mentions, ProfileEncryptionInfo, RoomSummaryResponse,
};
use rune::{Live, LiveText, Player, PlayerState};

pub type ActionSink = Arc<dyn Fn(UiAction) + Send + Sync>;

#[derive(Debug, Clone)]
pub struct DownloadMediaItem {
    pub mxc: String,
    pub encrypted: bool,
    pub keys: Option<EncryptedFileKeys>,
    pub filename: String,
}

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
    HydrateBubbleRoom {
        room_id: String,
    },
    SaveBubbleSettings {
        settings: crate::bubbles::BubbleSettings,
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
    ForwardMessages {
        from_room_id: String,
        event_ids: Vec<String>,
        to_room_id: String,
        to_room_name: String,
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
    ResetNetwork { silent: bool },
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
    SaveMediaBatchToDir {
        items: Vec<DownloadMediaItem>,
        dir: PathBuf,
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
        spaces_rail_collapsed: bool,
    },
    SaveEmojiPrefs {
        skin_tone: u8,
        frecency: HashMap<String, f64>,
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
    FocusMainWindow,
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
pub struct EmojiPickerState {
    pub category: crate::modals::emoji_catalog::EmojiCategory,
    pub selected_idx: usize,
    pub hovered_glyph: Option<String>,
    pub skin_tone: u8,
    pub frecency: HashMap<String, f64>,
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
    pub event_id: Option<String>,
    pub mxc: String,
    pub cache_key: String,
    pub encrypted: bool,
    pub keys: Option<EncryptedFileKeys>,
    pub filename: String,
    pub caption: Option<String>,
    pub dims: Option<(u32, u32)>,
    /// `(1-based index, total)` when viewing a photo inside a grouped `MediaAlbum`.
    pub album_counter: Option<(usize, usize)>,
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
pub struct MessageSelection {
    pub room_id: String,
    pub row_keys: std::collections::HashSet<String>,
    pub anchor_row_key: Option<String>,
    /// True once at least one message has been checked so deselecting back to 0 exits cleanly.
    pub had_any: bool,
}

#[derive(Debug, Clone)]
pub struct ForwardSummary {
    pub title: String,
    pub subtitle: Option<String>,
    pub previews: Vec<String>,
    pub overflow: usize,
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
        selected_text: Option<String>,
        target_bundle_item: bool,
    },
    RoomMenu {
        room_id: String,
    },
    ForwardMessages {
        from_room_id: String,
        event_ids: Vec<String>,
        summary: ForwardSummary,
    },
    ConfirmBatchDelete {
        room_id: String,
        event_ids: Vec<String>,
        row_count: usize,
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
