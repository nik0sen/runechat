// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::time::{Duration, Instant};

use chat_state::strip_bridge_suffix;
use rune::{OverlayHandle, Tx};

use super::types::{
    BUBBLE_PEEK_WAKE, BubbleCardState, BubbleEdge, BubbleRailState, MAX_PINNED_BUBBLES,
    MAX_VISIBLE_BUBBLES, sanitize_bubble_settings,
};
use super::{
    CARD_SURFACE_H, CARD_SURFACE_W, MENU_SURFACE_H, MENU_SURFACE_W, bubble_slot_center_y,
    compute_card_rect, compute_rail_pos, effective_side_from_x,
};
use crate::state::{UiAction, UiState};

impl UiState {
    pub fn attach_bubble_overlays(
        &mut self,
        rail: OverlayHandle<BubbleRailState>,
        card: OverlayHandle<BubbleCardState>,
    ) {
        self.bubbles.rail_caps = rail.capabilities();
        self.bubbles.rail_handle = Some(rail);
        self.bubbles.card_handle = Some(card);
        self.sync_bubble_overlays(false);
    }

    pub fn on_bubble_rail_created(&mut self, caps: rune::OverlayCapabilities) {
        self.bubbles.rail_caps = caps;
        if self.bubbles.overlays_unsupported() {
            self.collapse_bubble_card_inner(false);
            self.sync_bubble_overlays(false);
        }
    }

    pub fn is_room_bubbled(&self, room_id: &str) -> bool {
        self.bubbles.is_pinned(room_id)
    }

    pub fn toggle_bubble_room(&mut self, room_id: &str, tx: Option<&mut Tx>) {
        if self.bubbles.is_pinned(room_id) {
            self.unbubble_room(room_id, tx);
            return;
        }
        if let Some(ref rail) = self.bubbles.rail_handle {
            self.bubbles.rail_caps = rail.capabilities();
        }
        if self.bubbles.overlays_unsupported() {
            if let Some(tx) = tx {
                self.set_toast_tx(
                    "Floating bubbles require a compositor with layer-shell / overlay support",
                    tx,
                );
            }
            return;
        }
        if self.bubbles.settings.pinned_rooms.len() >= MAX_PINNED_BUBBLES {
            if let Some(tx) = tx {
                self.set_toast_tx(
                    format!("Maximum {MAX_PINNED_BUBBLES} floating bubbles reached"),
                    tx,
                );
            }
            return;
        }
        self.bubbles
            .settings
            .pinned_rooms
            .insert(0, room_id.to_owned());
        self.persist_bubble_settings(true);

        let clean = self
            .chat
            .rooms
            .get(room_id)
            .map(|r| strip_bridge_suffix(&r.display_name(), r.bridge.as_ref()).to_owned())
            .unwrap_or_else(|| "Contact".to_owned());

        // When auto-hide is ON and RuneChat is focused, briefly preview the rail for 2.5s
        // so the user gets immediate visual confirmation of their new floating bubble!
        if self.bubbles.settings.auto_hide_when_focused && self.chat.window_focused {
            self.bubbles.preview_until = Some(Instant::now() + Duration::from_millis(2600));
            if let Some(tx) = tx {
                tx.wake_after_key(BUBBLE_PEEK_WAKE, Duration::from_millis(2650));
                self.set_toast_tx(
                    format!("Bubbled {clean} — floats when you switch windows"),
                    tx,
                );
            }
        } else if let Some(tx) = tx {
            self.set_toast_tx(format!("Bubbled {clean}"), tx);
        }

        self.queue_bubble_media();
        self.bubbles.bump();
        self.sync_bubble_overlays(true);
    }

    pub fn unbubble_room(&mut self, room_id: &str, tx: Option<&mut Tx>) {
        let before = self.bubbles.settings.pinned_rooms.len();
        self.bubbles
            .settings
            .pinned_rooms
            .retain(|r| r != room_id);
        if self.bubbles.settings.pinned_rooms.len() == before {
            return;
        }
        self.bubbles.peeks.retain(|p| p.room_id != room_id);
        if self.bubbles.expanded_room_id.as_deref() == Some(room_id) {
            self.collapse_bubble_card_inner(false);
        }
        if self.bubbles.context_menu_room_id.as_deref() == Some(room_id) {
            self.bubbles.context_menu_room_id = None;
        }
        if self.bubbles.settings.pinned_rooms.len() <= MAX_VISIBLE_BUBBLES {
            self.bubbles.overflow_open = false;
        }
        self.persist_bubble_settings(true);
        if let Some(tx) = tx {
            self.set_toast_tx("Removed floating bubble", tx);
        }
        self.bubbles.bump();
        self.sync_bubble_overlays(true);
    }

    pub fn expand_bubble_room(&mut self, room_id: &str, slot_idx: Option<usize>) {
        // Clicking the already-expanded bubble toggles it closed.
        if self.bubbles.expanded_room_id.as_deref() == Some(room_id)
            && self.bubbles.context_menu_room_id.is_none()
        {
            self.collapse_bubble_card();
            return;
        }

        // Promote overflowed bubble into visible slots if clicked from overflow list.
        if self.bubbles.promote_if_overflowed(room_id) {
            self.persist_bubble_settings(true);
        }
        self.bubbles.overflow_open = false;
        self.bubbles.context_menu_room_id = None;
        self.bubbles.peeks.clear();
        self.bubbles.reply_to = None;
        self.bubbles.quick_emoji_open = false;
        self.bubbles.card_scrolled_up = false;

        let switching_in_place = self.bubbles.expanded_room_id.is_some();
        self.bubbles.expanded_room_id = Some(room_id.to_owned());
        self.bubbles.composer_reset_gen = self.bubbles.composer_reset_gen.wrapping_add(1);
        self.bubbles.scroll_bottom_gen = self.bubbles.scroll_bottom_gen.wrapping_add(1);
        self.bubbles.focus_composer_gen = self.bubbles.focus_composer_gen.wrapping_add(1);

        let idx = slot_idx.unwrap_or_else(|| {
            self.bubbles
                .settings
                .pinned_rooms
                .iter()
                .position(|r| r == room_id)
                .unwrap_or(0)
                .min(MAX_VISIBLE_BUBBLES.saturating_sub(1))
        });
        let (rail_left, rail_top) = compute_rail_pos(
            self.bubbles.viewport_w,
            self.bubbles.viewport_h,
            self.bubbles.settings.effective_x_ratio(),
            self.bubbles.settings.rail_y_ratio,
            self.bubbles.settings.pinned_rooms.len(),
        );
        let anchor_y = bubble_slot_center_y(rail_top, idx);
        let (cx, cy, side) = compute_card_rect(
            self.bubbles.viewport_w,
            self.bubbles.viewport_h,
            rail_left,
            anchor_y,
            CARD_SURFACE_W,
            CARD_SURFACE_H,
        );
        self.bubbles.card_left_x = cx;
        self.bubbles.card_top_y = cy;
        self.bubbles.settings.edge = side;

        // Ensure projected timeline exists and trigger non-clobbering hydration if needed.
        self.chat.ensure_room_projected(room_id);
        let (needs_hydrate, already_hydrated) = self
            .chat
            .rooms
            .get(room_id)
            .map(|r| (!r.state_loaded || !r.initial_paginated, r.initial_paginated))
            .unwrap_or((false, false));

        if needs_hydrate {
            self.emit(UiAction::HydrateBubbleRoom {
                room_id: room_id.to_owned(),
            });
        } else if already_hydrated {
            // Room is already hydrated & user explicitly opened it at bottom -> mark read.
            if self
                .chat
                .rooms
                .get(room_id)
                .is_some_and(|r| r.has_numeric_unread())
            {
                self.mark_room_read(room_id, None);
            }
        }

        self.queue_bubble_media();
        self.bubbles.bump();
        self.sync_bubble_overlays(!switching_in_place);
    }

    pub fn open_bubble_context_menu(&mut self, room_id: &str, slot_idx: Option<usize>) {
        self.bubbles.overflow_open = false;
        self.bubbles.expanded_room_id = None;
        self.bubbles.pinned_open = false;
        self.bubbles.reply_to = None;
        self.bubbles.quick_emoji_open = false;
        self.bubbles.context_menu_room_id = Some(room_id.to_owned());

        let idx = slot_idx.unwrap_or_else(|| {
            self.bubbles
                .settings
                .pinned_rooms
                .iter()
                .position(|r| r == room_id)
                .unwrap_or(0)
                .min(MAX_VISIBLE_BUBBLES.saturating_sub(1))
        });
        let (rail_left, rail_top) = compute_rail_pos(
            self.bubbles.viewport_w,
            self.bubbles.viewport_h,
            self.bubbles.settings.effective_x_ratio(),
            self.bubbles.settings.rail_y_ratio,
            self.bubbles.settings.pinned_rooms.len(),
        );
        let anchor_y = bubble_slot_center_y(rail_top, idx);
        let (cx, cy, side) = compute_card_rect(
            self.bubbles.viewport_w,
            self.bubbles.viewport_h,
            rail_left,
            anchor_y,
            MENU_SURFACE_W,
            MENU_SURFACE_H,
        );
        self.bubbles.card_left_x = cx;
        self.bubbles.card_top_y = cy;
        self.bubbles.settings.edge = side;

        self.bubbles.bump();
        self.sync_bubble_overlays(true);
    }

    pub fn collapse_bubble_card(&mut self) {
        self.collapse_bubble_card_inner(true);
    }

    pub(super) fn collapse_bubble_card_inner(&mut self, sync: bool) {
        let was_open = self.bubbles.expanded_room_id.is_some()
            || self.bubbles.context_menu_room_id.is_some()
            || self.bubbles.overflow_open;
        self.bubbles.expanded_room_id = None;
        self.bubbles.context_menu_room_id = None;
        self.bubbles.pinned_open = false;
        self.bubbles.overflow_open = false;
        self.bubbles.reply_to = None;
        self.bubbles.quick_emoji_open = false;
        self.bubbles.card_focused = false;
        self.bubbles.card_scrolled_up = false;
        if was_open {
            self.bubbles.bump();
            if sync {
                self.sync_bubble_overlays(false);
            }
        }
    }

    pub fn toggle_bubble_pin_open(&mut self) {
        if self.bubbles.expanded_room_id.is_none() {
            return;
        }
        self.bubbles.pinned_open = !self.bubbles.pinned_open;
        if let Some(card) = &self.bubbles.card_handle {
            if self.bubbles.pinned_open {
                card.set_outside(None);
                self.bubbles.last_card_outside = None;
                card.release_keys();
            } else {
                let area = self.current_card_outside_area();
                card.set_outside(Some(area.clone()));
                self.bubbles.last_card_outside = Some(area);
                card.request_keys();
            }
        }
        self.bubbles.bump();
        self.sync_bubble_overlays(false);
    }

    pub fn set_bubble_edge(&mut self, edge: BubbleEdge) {
        self.bubbles.settings.edge = edge;
        self.bubbles.settings.rail_x_ratio = Some(match edge {
            BubbleEdge::Right => 1.0,
            BubbleEdge::Left => 0.0,
        });
        self.persist_bubble_settings(false);
        self.bubbles.bump();
        self.sync_bubble_overlays(true);
    }

    pub fn commit_bubble_drag(&mut self, new_x_ratio: f32, new_y_ratio: f32) {
        self.bubbles.drag_active = false;
        self.bubbles.last_rail_rect = None;
        let xr = new_x_ratio.clamp(0.0, 1.0);
        let yr = new_y_ratio.clamp(0.0, 1.0);
        self.bubbles.settings.rail_x_ratio = Some(xr);
        self.bubbles.settings.rail_y_ratio = yr;
        let (rail_left, _) = compute_rail_pos(
            self.bubbles.viewport_w,
            self.bubbles.viewport_h,
            xr,
            yr,
            self.bubbles.settings.pinned_rooms.len(),
        );
        self.bubbles.settings.edge = effective_side_from_x(rail_left, self.bubbles.viewport_w);
        self.persist_bubble_settings(false);
        self.bubbles.bump();
        self.sync_bubble_overlays(true);
    }

    pub fn set_bubble_auto_hide(&mut self, enabled: bool) {
        self.bubbles.settings.auto_hide_when_focused = enabled;
        if !enabled {
            self.bubbles.preview_until = None;
        }
        self.persist_bubble_settings(false);
        self.bubbles.bump();
        self.sync_bubble_overlays(true);
    }

    pub fn set_bubble_above_fullscreen(&mut self, enabled: bool) {
        self.bubbles.settings.above_fullscreen = enabled;
        let layer = if enabled {
            rune::WaylandLayer::Overlay
        } else {
            rune::WaylandLayer::Top
        };
        if let Some(rail) = &self.bubbles.rail_handle {
            rail.set_wayland_layer(layer);
        }
        if let Some(card) = &self.bubbles.card_handle {
            card.set_wayland_layer(layer);
        }
        self.persist_bubble_settings(false);
        self.bubbles.bump();
    }

    pub fn set_bubble_suppress_os_notifications(&mut self, enabled: bool) {
        self.bubbles.settings.suppress_os_notifications = enabled;
        self.persist_bubble_settings(false);
        self.bubbles.bump();
    }

    pub fn dismiss_bubble_peek(&mut self, room_id: &str) {
        let before = self.bubbles.peeks.len();
        self.bubbles.peeks.retain(|p| p.room_id != room_id);
        if self.bubbles.peeks.len() != before {
            self.bubbles.bump();
            self.sync_bubble_overlays(true);
        }
    }

    pub fn set_bubble_peek_hovered(&mut self, room_id: &str, hovered: bool, tx: &mut Tx) {
        let now = Instant::now();
        if let Some(peek) = self.bubbles.peeks.iter_mut().find(|p| p.room_id == room_id) {
            peek.hovered = hovered;
            if !hovered {
                // Grant 1.5s grace countdown after pointer leaves the peek pill.
                peek.expires_at = peek.expires_at.max(now + Duration::from_millis(1500));
                if let Some(delay) = self.bubbles.next_wake_delay(now) {
                    tx.wake_after_key(BUBBLE_PEEK_WAKE, delay);
                }
            }
        }
    }

    pub fn on_main_window_focus_for_bubbles(&mut self, focused: bool) {
        if self.bubbles.settings.pinned_rooms.is_empty()
            && !self.bubbles.rail_visible
            && !self.bubbles.card_visible
        {
            return;
        }
        if focused && self.bubbles.settings.auto_hide_when_focused {
            self.bubbles.preview_until = None;
            self.collapse_bubble_card_inner(false);
        }
        self.bubbles.bump();
        self.sync_bubble_overlays(false);
    }

    pub fn sync_bubbles_from_matrix_prefs(&mut self) {
        if self.bubbles.matrix_prefs_applied {
            return;
        }
        if let Some(remote) = self.chat.pinned_bubble_rooms.clone() {
            self.bubbles.matrix_prefs_applied = true;
            if self.bubbles.settings.pinned_rooms.is_empty() && !remote.is_empty() {
                self.bubbles.settings.pinned_rooms = remote;
                sanitize_bubble_settings(&mut self.bubbles.settings);
                self.emit(UiAction::SaveBubbleSettings {
                    settings: self.bubbles.settings.clone(),
                });
                self.queue_bubble_media();
                self.bubbles.bump();
                self.sync_bubble_overlays(false);
            }
        }
    }

    pub fn prune_left_bubble_rooms(&mut self, left_rooms: &[String]) {
        if left_rooms.is_empty() {
            return;
        }
        let before = self.bubbles.settings.pinned_rooms.len();
        self.bubbles
            .settings
            .pinned_rooms
            .retain(|r| !left_rooms.iter().any(|l| l == r));
        if self.bubbles.settings.pinned_rooms.len() != before {
            for l in left_rooms {
                self.bubbles.peeks.retain(|p| p.room_id != *l);
                if self.bubbles.expanded_room_id.as_deref() == Some(l.as_str()) {
                    self.collapse_bubble_card_inner(false);
                }
                if self.bubbles.context_menu_room_id.as_deref() == Some(l.as_str()) {
                    self.bubbles.context_menu_room_id = None;
                }
            }
            self.persist_bubble_settings(true);
            self.bubbles.bump();
            self.sync_bubble_overlays(false);
        }
    }

    pub(super) fn persist_bubble_settings(&mut self, sync_matrix: bool) {
        self.emit(UiAction::SaveBubbleSettings {
            settings: self.bubbles.settings.clone(),
        });
        if sync_matrix {
            self.chat.pinned_bubble_rooms = Some(self.bubbles.settings.pinned_rooms.clone());
            self.emit(UiAction::SaveRunechatPrefs {
                payload: self.chat.build_runechat_preferences_payload(),
            });
        }
    }

}
