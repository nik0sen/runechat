// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

mod projection;
mod room;
mod sidebar;
mod spaces;
mod sync;
mod unread;

pub use room::RoomState;

use std::collections::{HashMap, HashSet};

use gomuks_client::{
    ClientState, ConnectionStatus, InvitedRoom, SpaceEdge, SyncStatusData,
};
use serde_json::Value;

use crate::model::*;

#[derive(Debug, Clone, Default)]
pub struct MentionsInboxState {
    pub open: bool,
    pub loading: bool,
    pub hits: Vec<MentionHit>,
}

#[derive(Debug, Clone, Default)]
pub struct ThreadPanelState {
    pub open: bool,
    pub room_id: String,
    pub root_event_id: String,
    pub messages: Vec<TimelineMessage>,
    pub next_batch: Option<String>,
    pub loading: bool,
    pub revision: u64,
}

#[derive(Debug, Clone, Default)]
pub struct SearchPanelState {
    pub open: bool,
    pub query: String,
    pub scope_current_room: bool,
    pub use_server: bool,
    pub loading: bool,
    pub results: Vec<SearchHit>,
    pub next_batch: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct QuickSwitcherState {
    pub open: bool,
    pub query: String,
    pub selected: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComposerTarget {
    Normal,
    Reply {
        event_id: String,
        sender_name: String,
        preview: String,
    },
    Edit {
        event_id: String,
        original_preview: String,
    },
}

/// Complete normalized Matrix client state.
#[derive(Debug, Clone)]
pub struct ChatState {
    pub connection: ConnectionStatus,
    pub client_state: ClientState,
    pub sync_status: SyncStatusData,
    pub initialized: bool,
    pub rooms: HashMap<String, RoomState>,
    pub invites: HashMap<String, InvitedRoom>,
    pub space_edges: HashMap<String, Vec<SpaceEdge>>,
    pub top_level_spaces: Vec<String>,
    pub(crate) bridge_spaces_cache: HashMap<String, (crate::bridge::BridgeKind, BridgeAccount)>,
    pub(crate) room_bridge_accounts_cache:
        HashMap<String, (crate::bridge::BridgeKind, BridgeAccount)>,
    pub hidden_spaces: HashSet<String>,
    pub custom_folders: Vec<CustomFolder>,
    pub collapsed_folders: HashSet<String>,
    pub element_web_settings: Value,
    pub muted_rooms: HashSet<String>,
    pub active_space: SpaceFilter,
    pub selected_room_id: Option<String>,
    pub sidebar_filter: String,
    pub thread: ThreadPanelState,
    pub search: SearchPanelState,
    pub mentions: MentionsInboxState,
    pub switcher: QuickSwitcherState,
    pub composer_target: ComposerTarget,
    pub drafts: HashMap<String, String>,
    pub staged_attachments: Vec<StagedAttachment>,
    pub staged_attachments_by_room: HashMap<String, Vec<StagedAttachment>>,
    pub next_attachment_id: u64,
    pub window_focused: bool,
    pub notifications_enabled: bool,
    pub compact_mode: bool,
    pub show_state_events: bool,
    pub sidebar_width: Option<f32>,
    pub sidebar_sort: SidebarSortOrder,
    pub spaces_rail_collapsed: Option<bool>,
    pub pinned_bubble_rooms: Option<Vec<String>>,
    pub status_banner: Option<String>,
    pub state_revision: u64,
}

impl Default for ChatState {
    fn default() -> Self {
        Self {
            connection: ConnectionStatus::Connecting,
            client_state: ClientState::default(),
            sync_status: SyncStatusData::default(),
            initialized: false,
            rooms: HashMap::new(),
            invites: HashMap::new(),
            space_edges: HashMap::new(),
            top_level_spaces: Vec::new(),
            bridge_spaces_cache: HashMap::new(),
            room_bridge_accounts_cache: HashMap::new(),
            hidden_spaces: HashSet::new(),
            custom_folders: Vec::new(),
            collapsed_folders: HashSet::new(),
            element_web_settings: Value::Object(serde_json::Map::new()),
            muted_rooms: HashSet::new(),
            active_space: SpaceFilter::Home,
            selected_room_id: None,
            sidebar_filter: String::new(),
            thread: ThreadPanelState::default(),
            search: SearchPanelState::default(),
            mentions: MentionsInboxState::default(),
            switcher: QuickSwitcherState::default(),
            composer_target: ComposerTarget::Normal,
            drafts: HashMap::new(),
            staged_attachments: Vec::new(),
            staged_attachments_by_room: HashMap::new(),
            next_attachment_id: 1,
            window_focused: true,
            notifications_enabled: true,
            compact_mode: false,
            show_state_events: true,
            sidebar_width: None,
            sidebar_sort: SidebarSortOrder::UnreadFirst,
            spaces_rail_collapsed: None,
            pinned_bubble_rooms: None,
            status_banner: None,
            state_revision: 0,
        }
    }
}

impl ChatState {
    pub fn bump(&mut self) {
        self.state_revision = self.state_revision.wrapping_add(1);
    }

    /// Ensures a room's projected timeline is up-to-date (used by floating PiP chat cards
    /// and lazy room selection without mutating `selected_room_id`). No-op when clean.
    pub fn ensure_room_projected(&mut self, room_id: &str) {
        let own_uid = self.client_state.user_id.clone();
        if let Some(room) = self.rooms.get_mut(room_id)
            && room.projection_dirty
        {
            room.rebuild_projection(&own_uid);
        }
    }

    pub fn set_connection(&mut self, status: ConnectionStatus) {
        if matches!(status, ConnectionStatus::Reconnecting(_) | ConnectionStatus::Connecting) {
            for r in self.rooms.values_mut() {
                r.typing_users.clear();
            }
        }
        self.connection = status;
        self.bump();
    }

    pub fn set_client_state(&mut self, cs: ClientState) {
        self.client_state = cs;
        self.bump();
    }

    fn is_tombstoned_hidden(&self, room: &RoomState) -> bool {
        let Some(tomb) = room.meta.tombstone.as_ref() else {
            return false;
        };
        if tomb.replacement_room.is_empty() {
            return false;
        }
        self.rooms.get(&tomb.replacement_room).is_some_and(|rep| {
            rep.meta
                .creation_content
                .as_ref()
                .and_then(|c| c.predecessor.as_ref())
                .is_some_and(|p| p.room_id == room.meta.room_id)
        })
    }

    pub fn selected_room(&self) -> Option<&RoomState> {
        self.selected_room_id
            .as_deref()
            .and_then(|id| self.rooms.get(id))
    }

    pub fn selected_room_mut(&mut self) -> Option<&mut RoomState> {
        let id = self.selected_room_id.clone()?;
        self.rooms.get_mut(&id)
    }

    pub fn total_unread_highlights(&self) -> i64 {
        self.rooms
            .values()
            .filter(|r| !r.meta.is_space() && !r.is_muted && !self.is_tombstoned_hidden(r))
            .map(|r| r.meta.unread_highlights)
            .sum()
    }

    pub fn find_existing_dm_room(&self, user_id: &str) -> Option<String> {
        self.rooms
            .values()
            .filter(|r| !r.meta.is_space() && !self.is_tombstoned_hidden(r))
            .filter(|r| r.meta.dm_partner() == Some(user_id))
            .max_by_key(|r| r.meta.sorting_timestamp)
            .map(|r| r.meta.room_id.clone())
    }

    pub fn total_unread_notifications(&self) -> i64 {
        self.rooms
            .values()
            .filter(|r| !r.meta.is_space() && !self.is_tombstoned_hidden(r))
            .map(RoomState::effective_badge_count)
            .sum()
    }
}

fn truncate_preview(s: &str, max_chars: usize) -> String {
    let one_line: String = s
        .chars()
        .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
        .collect();
    let trimmed = one_line.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_owned()
    } else {
        let cut: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}
