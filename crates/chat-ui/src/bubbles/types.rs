// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use chat_state::{
    BridgeAccount, BridgeKind, MessageKind, ReactionPill, ReplyQuote,
};
use gomuks_client::EncryptedFileKeys;
use rune::{AppHandle, Image, OverlayCapabilities, OverlayHandle, OverlaySupport, TextEdit, WakeKey};
use tracing::warn;

use crate::state::{UiState, data_dir_path, write_private_atomic};
use crate::theme::ThemeConfig;


pub const BUBBLE_PEEK_WAKE: WakeKey = WakeKey::new(4);
pub const MAX_VISIBLE_BUBBLES: usize = 5;
pub const MAX_PINNED_BUBBLES: usize = 12;
const MAX_SIMULTANEOUS_PEEKS: usize = 2;
pub(super) const MAX_CARD_MESSAGES: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BubbleEdge {
    #[default]
    Right,
    Left,
}

impl BubbleEdge {
    pub fn opposite(self) -> Self {
        match self {
            Self::Right => Self::Left,
            Self::Left => Self::Right,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Right => "Right edge",
            Self::Left => "Left edge",
        }
    }
}

/// Persisted user preferences for floating contact bubbles (`bubbles.json`).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct BubbleSettings {
    pub pinned_rooms: Vec<String>,
    pub edge: BubbleEdge,
    pub rail_x_ratio: Option<f32>,
    pub rail_y_ratio: f32,
    pub auto_hide_when_focused: bool,
    pub above_fullscreen: bool,
    pub suppress_os_notifications: bool,
}

impl Default for BubbleSettings {
    fn default() -> Self {
        Self {
            pinned_rooms: Vec::new(),
            edge: BubbleEdge::Right,
            rail_x_ratio: None,
            rail_y_ratio: 0.42,
            auto_hide_when_focused: true,
            above_fullscreen: false,
            suppress_os_notifications: true,
        }
    }
}

impl BubbleSettings {
    pub fn effective_x_ratio(&self) -> f32 {
        self.rail_x_ratio.unwrap_or(match self.edge {
            BubbleEdge::Right => 1.0,
            BubbleEdge::Left => 0.0,
        })
    }
}

pub fn bubble_settings_path() -> Option<PathBuf> {
    Some(data_dir_path()?.join("bubbles.json"))
}

pub fn load_bubble_settings() -> BubbleSettings {
    let mut cfg = bubble_settings_path()
        .and_then(|path| {
            let raw = std::fs::read_to_string(&path).ok()?;
            match serde_json::from_str::<BubbleSettings>(&raw) {
                Ok(parsed) => Some(parsed),
                Err(e) => {
                    warn!(path = %path.display(), error = %e, "failed to parse bubbles.json; using defaults");
                    None
                }
            }
        })
        .unwrap_or_default();
    sanitize_bubble_settings(&mut cfg);
    cfg
}

pub fn save_bubble_settings_sync(settings: &BubbleSettings) {
    let Some(path) = bubble_settings_path() else {
        return;
    };
    let mut clean = settings.clone();
    sanitize_bubble_settings(&mut clean);
    if let Ok(json) = serde_json::to_string_pretty(&clean)
        && let Err(e) = write_private_atomic(&path, json.as_bytes())
    {
        warn!(path = %path.display(), error = %e, "failed to save bubbles.json");
    }
}

pub(crate) fn sanitize_bubble_settings(cfg: &mut BubbleSettings) {
    let mut seen = HashSet::new();
    cfg.pinned_rooms
        .retain(|r| !r.is_empty() && seen.insert(r.clone()));
    if cfg.pinned_rooms.len() > MAX_PINNED_BUBBLES {
        cfg.pinned_rooms.truncate(MAX_PINNED_BUBBLES);
    }
    if let Some(x) = cfg.rail_x_ratio {
        cfg.rail_x_ratio = x.is_finite().then(|| x.clamp(0.0, 1.0));
    }
    if !cfg.rail_y_ratio.is_finite() {
        cfg.rail_y_ratio = 0.42;
    } else {
        cfg.rail_y_ratio = cfg.rail_y_ratio.clamp(0.0, 1.0);
    }
}

// ─── Live Peek Model ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BubblePeekKind {
    Text,
    Image,
    Video,
    Audio { duration_label: Option<String> },
    File,
    Location,
    Poll,
    Sticker,
}

#[derive(Debug, Clone)]
pub struct BubblePeek {
    pub room_id: String,
    pub event_id: String,
    pub sender_name: String,
    pub sender_seed: String,
    pub is_group: bool,
    pub body: String,
    pub kind: BubblePeekKind,
    pub time_label: String,
    pub highlight: bool,
    pub burst_count: usize,
    pub created_at: Instant,
    pub expires_at: Instant,
    pub hovered: bool,
}

// ─── Immutable Overlay Snapshots ──────────────────────────────────────────────

#[derive(Clone)]
pub struct BubbleItemSnapshot {
    pub room_id: String,
    pub clean_name: String,
    pub avatar: Option<Image>,
    pub avatar_ready: bool,
    pub bridge: Option<BridgeKind>,
    pub bridge_account: Option<BridgeAccount>,
    pub unread_count: i64,
    pub unread_highlights: i64,
    pub marked_unread: bool,
    pub is_muted: bool,
    pub is_typing: bool,
    pub is_expanded: bool,
    pub is_menu_open: bool,
    pub peek: Option<BubblePeekSnapshot>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct BubblePeekSnapshot {
    pub room_id: String,
    pub event_id: String,
    pub sender_name: String,
    pub sender_seed: String,
    pub is_group: bool,
    pub body: String,
    pub kind: BubblePeekKind,
    pub time_label: String,
    pub highlight: bool,
    pub burst_count: usize,
}

#[derive(Clone)]
pub struct BubbleRailSnapshot {
    pub revision: u64,
    pub theme: ThemeConfig,
    pub edge: BubbleEdge,
    pub rail_x_ratio: f32,
    pub rail_y_ratio: f32,
    pub items: Vec<BubbleItemSnapshot>,
    pub overflow_items: Vec<BubbleItemSnapshot>,
    pub overflow_open: bool,
    pub any_card_open: bool,
}

impl Default for BubbleRailSnapshot {
    fn default() -> Self {
        Self {
            revision: 0,
            theme: ThemeConfig::default(),
            edge: BubbleEdge::Right,
            rail_x_ratio: 1.0,
            rail_y_ratio: 0.42,
            items: Vec::new(),
            overflow_items: Vec::new(),
            overflow_open: false,
            any_card_open: false,
        }
    }
}

#[derive(Clone)]
pub struct BubbleMessageSnapshot {
    pub event_id: String,
    pub sender: String,
    pub sender_name: String,
    pub sender_avatar: Option<Image>,
    pub is_own: bool,
    pub grouped_with_prev: bool,
    pub last_in_group: bool,
    pub show_date_divider: Option<String>,
    pub time_label: String,
    pub body: String,
    pub kind: MessageKind,
    pub media_caption: Option<String>,
    pub media_image: Option<Image>,
    pub media_mxc: Option<String>,
    pub media_encrypted: bool,
    pub media_keys: Option<EncryptedFileKeys>,
    pub media_filename: Option<String>,
    pub media_mimetype: Option<String>,
    pub media_duration_ms: Option<u64>,
    pub reply_to: Option<ReplyQuote>,
    pub reactions: Vec<ReactionPill>,
    pub is_read_by_other: bool,
    pub is_redacted: bool,
    pub is_edited: bool,
    pub is_pending_send: bool,
    pub send_error: Option<String>,
    pub is_audio_active: bool,
    pub is_audio_playing: bool,
}

#[derive(Clone)]
pub struct BubbleChatSnapshot {
    pub room_id: String,
    pub clean_name: String,
    pub subtitle: String,
    pub typing_text: Option<String>,
    pub is_group: bool,
    pub is_encrypted: bool,
    pub is_muted: bool,
    pub pinned_open: bool,
    pub avatar: Option<Image>,
    pub bridge: Option<BridgeKind>,
    pub bridge_account: Option<BridgeAccount>,
    pub messages: Vec<BubbleMessageSnapshot>,
    pub loading_history: bool,
    pub has_more_history: bool,
    pub oldest_timeline_id: Option<i64>,
    pub unread_below: i64,
    pub reply_to: Option<(String, String, String)>,
    pub quick_emoji_open: bool,
    pub initial_draft: String,
    pub composer_reset_gen: u64,
    pub scroll_bottom_gen: u64,
    pub focus_composer_gen: u64,
}

#[derive(Clone)]
pub struct BubbleMenuSnapshot {
    pub room_id: String,
    pub clean_name: String,
    pub kind_label: String,
    pub avatar: Option<Image>,
    pub is_unread: bool,
    pub is_muted: bool,
    pub edge: BubbleEdge,
}

#[derive(Clone, Default)]
pub enum BubbleCardMode {
    #[default]
    Hidden,
    Chat(Box<BubbleChatSnapshot>),
    Menu(BubbleMenuSnapshot),
}

// ─── Overlay State Types ──────────────────────────────────────────────────────

pub struct BubbleRailState {
    pub snap: BubbleRailSnapshot,
    pub main_handle: Option<AppHandle<UiState>>,
    pub self_handle: Option<OverlayHandle<BubbleRailState>>,
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub surface_w: f32,
    pub surface_h: f32,
    /// Tight rest-state `[x, y, width, height]` placement rect in monitor logical points.
    pub rest_rect: [f32; 4],
    /// True while the overlay has been temporarily expanded to `FullScreen` for 2D dragging.
    pub drag_fullscreen: bool,
    /// Live 2D drag state (0 compositor calls mid-drag once expanded to `FullScreen`).
    pub dragging: bool,
    pub drag_start_screen: [f32; 2],
    pub drag_last_screen: [f32; 2],
    pub drag_grab_offset: [f32; 2],
    pub drag_origin_shifted: bool,
    pub drag_live_left_x: f32,
    pub drag_live_top_y: f32,
}

impl Default for BubbleRailState {
    fn default() -> Self {
        let rest = super::compute_rail_rest_rect(1600.0, 900.0, 1.0, 0.42, 1, false, false);
        Self {
            snap: BubbleRailSnapshot::default(),
            main_handle: None,
            self_handle: None,
            viewport_w: 1600.0,
            viewport_h: 900.0,
            surface_w: rest[2],
            surface_h: rest[3],
            rest_rect: rest,
            drag_fullscreen: false,
            dragging: false,
            drag_start_screen: [0.0, 0.0],
            drag_last_screen: [0.0, 0.0],
            drag_grab_offset: [0.0, 0.0],
            drag_origin_shifted: false,
            drag_live_left_x: 1520.0,
            drag_live_top_y: 300.0,
        }
    }
}

pub struct BubbleCardState {
    pub revision: u64,
    pub theme: ThemeConfig,
    pub edge: BubbleEdge,
    pub mode: BubbleCardMode,
    pub composer_edit: TextEdit,
    pub last_composer_reset_gen: u64,
    pub last_scroll_bottom_gen: u64,
    pub last_focus_composer_gen: u64,
    pub scrolled_up: bool,
    pub was_focused: bool,
    pub main_handle: Option<AppHandle<UiState>>,
    pub self_handle: Option<OverlayHandle<BubbleCardState>>,
}

impl Default for BubbleCardState {
    fn default() -> Self {
        Self {
            revision: 0,
            theme: ThemeConfig::default(),
            edge: BubbleEdge::Right,
            mode: BubbleCardMode::Hidden,
            composer_edit: TextEdit::default(),
            last_composer_reset_gen: 0,
            last_scroll_bottom_gen: 0,
            last_focus_composer_gen: 0,
            scrolled_up: false,
            was_focused: false,
            main_handle: None,
            self_handle: None,
        }
    }
}

// ─── Manager Embedded on UiState ──────────────────────────────────────────────

pub struct BubbleManager {
    pub settings: BubbleSettings,
    pub expanded_room_id: Option<String>,
    pub pinned_open: bool,
    pub context_menu_room_id: Option<String>,
    pub overflow_open: bool,
    pub card_focused: bool,
    pub card_scrolled_up: bool,
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub card_left_x: f32,
    pub card_top_y: f32,
    pub peeks: Vec<BubblePeek>,
    pub reply_to: Option<(String, String, String)>,
    pub quick_emoji_open: bool,
    /// Brief preview deadline when pinning a contact while main window is focused & auto-hide is ON.
    pub preview_until: Option<Instant>,
    pub composer_reset_gen: u64,
    pub scroll_bottom_gen: u64,
    pub focus_composer_gen: u64,
    pub revision: u64,
    pub rail_visible: bool,
    pub card_visible: bool,
    pub last_card_is_menu: Option<bool>,
    pub last_media_ready_hash: u64,
    pub last_rail_fingerprint: u64,
    pub last_card_fingerprint: u64,
    pub last_rail_rect: Option<[f32; 4]>,
    pub last_card_rect: Option<[f32; 4]>,
    pub last_card_outside: Option<rune::OutsideArea>,
    /// True while the user is actively dragging the bubble rail in `FullScreen` mode
    /// (prevents `sync_bubble_overlays` from shrinking placement back to `Rect` mid-drag).
    pub drag_active: bool,
    pub rail_caps: OverlayCapabilities,
    pub matrix_prefs_applied: bool,
    pub rail_handle: Option<OverlayHandle<BubbleRailState>>,
    pub card_handle: Option<OverlayHandle<BubbleCardState>>,
}

impl Default for BubbleManager {
    fn default() -> Self {
        Self {
            settings: load_bubble_settings(),
            expanded_room_id: None,
            pinned_open: false,
            context_menu_room_id: None,
            overflow_open: false,
            card_focused: false,
            card_scrolled_up: false,
            viewport_w: 1600.0,
            viewport_h: 900.0,
            card_left_x: 1120.0,
            card_top_y: 80.0,
            peeks: Vec::new(),
            reply_to: None,
            quick_emoji_open: false,
            preview_until: None,
            composer_reset_gen: 1,
            scroll_bottom_gen: 1,
            focus_composer_gen: 1,
            revision: 1,
            rail_visible: false,
            card_visible: false,
            last_card_is_menu: None,
            last_media_ready_hash: 0,
            last_rail_fingerprint: 0,
            last_card_fingerprint: 0,
            last_rail_rect: None,
            last_card_rect: None,
            last_card_outside: None,
            drag_active: false,
            rail_caps: OverlayCapabilities::default(),
            matrix_prefs_applied: false,
            rail_handle: None,
            card_handle: None,
        }
    }
}

impl BubbleManager {
    pub fn is_pinned(&self, room_id: &str) -> bool {
        self.settings.pinned_rooms.iter().any(|r| r == room_id)
    }

    /// True when the compositor/platform cannot position or pass clicks through overlays
    /// (e.g. plain Wayland toplevel fallback on compositors without `zwlr_layer_shell_v1`).
    pub fn overlays_unsupported(&self) -> bool {
        self.rail_caps.placement == OverlaySupport::Unsupported
            || self.rail_caps.click_through == OverlaySupport::Unsupported
    }

    pub fn should_show_rail(&self, main_window_focused: bool) -> bool {
        if self.settings.pinned_rooms.is_empty() || self.overlays_unsupported() {
            return false;
        }
        if !self.settings.auto_hide_when_focused || !main_window_focused {
            return true;
        }
        self.preview_until.is_some_and(|dl| Instant::now() < dl)
    }

    pub fn bump(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// Promotes `room_id` into the visible 5 slots when an overflowed bubble receives
    /// new activity so the user never misses a pinned contact's message.
    pub fn promote_if_overflowed(&mut self, room_id: &str) -> bool {
        let Some(pos) = self.settings.pinned_rooms.iter().position(|r| r == room_id) else {
            return false;
        };
        if pos >= MAX_VISIBLE_BUBBLES {
            let rid = self.settings.pinned_rooms.remove(pos);
            self.settings.pinned_rooms.insert(0, rid);
            true
        } else {
            false
        }
    }

    /// Inserts or coalesces a live peek pill with anti-spam cap (`MAX_SIMULTANEOUS_PEEKS`).
    pub fn push_peek(&mut self, incoming: BubblePeekSnapshot, now: Instant) -> Duration {
        let ttl = if incoming.body.chars().count() < 60 {
            Duration::from_millis(4500)
        } else {
            Duration::from_secs(6)
        };
        if let Some(existing) = self.peeks.iter_mut().find(|p| p.room_id == incoming.room_id) {
            if existing.event_id != incoming.event_id {
                existing.burst_count = existing.burst_count.saturating_add(1);
            }
            existing.event_id = incoming.event_id;
            existing.sender_name = incoming.sender_name;
            existing.sender_seed = incoming.sender_seed;
            existing.is_group = incoming.is_group;
            existing.body = incoming.body;
            existing.kind = incoming.kind;
            existing.time_label = incoming.time_label;
            existing.highlight = existing.highlight || incoming.highlight;
            existing.expires_at = now + ttl;
            return ttl;
        }
        // Cap simultaneous peeks to avoid notification waterfall clutter.
        while self.peeks.len() >= MAX_SIMULTANEOUS_PEEKS {
            if let Some((oldest_idx, _)) = self
                .peeks
                .iter()
                .enumerate()
                .min_by_key(|(_, p)| p.created_at)
            {
                self.peeks.remove(oldest_idx);
            } else {
                break;
            }
        }
        self.peeks.push(BubblePeek {
            room_id: incoming.room_id,
            event_id: incoming.event_id,
            sender_name: incoming.sender_name,
            sender_seed: incoming.sender_seed,
            is_group: incoming.is_group,
            body: incoming.body,
            kind: incoming.kind,
            time_label: incoming.time_label,
            highlight: incoming.highlight,
            burst_count: 1,
            created_at: now,
            expires_at: now + ttl,
            hovered: false,
        });
        ttl
    }

    pub fn expire_peeks(&mut self, now: Instant) -> bool {
        let before = self.peeks.len();
        self.peeks.retain(|p| p.hovered || now < p.expires_at);
        let mut changed = self.peeks.len() != before;
        if let Some(dl) = self.preview_until
            && now >= dl
        {
            self.preview_until = None;
            changed = true;
        }
        changed
    }

    pub fn next_wake_delay(&self, now: Instant) -> Option<Duration> {
        let mut min_dl: Option<Instant> = self.preview_until;
        for p in &self.peeks {
            if !p.hovered {
                min_dl = Some(match min_dl {
                    Some(cur) => cur.min(p.expires_at),
                    None => p.expires_at,
                });
            }
        }
        min_dl.map(|dl| dl.saturating_duration_since(now).max(Duration::from_millis(50)))
    }
}

// ─── UiState Coordination Methods ─────────────────────────────────────────────

