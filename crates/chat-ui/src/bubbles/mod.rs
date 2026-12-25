// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

//! Native floating contact bubbles (PiP chat heads) built on two coordinated Rune
//! Wayland layer-shell / cross-platform overlays:
//! - `runechat-bubbles-rail`: full-edge click-through strip (`KeyPolicy::None`,
//!   `OverlayInput::Regions`, `span_edge(true)`) for circular contact avatars,
//!   4-quadrant badges, live-peek pills, and 120fps jitter-free vertical dragging.
//! - `runechat-bubble-card`: on-demand PiP mini-chat card or bubble context menu
//!   (`KeyPolicy::Exclusive` with `inhibit_shortcuts: false`, `OutsideArea` with
//!   `OutsideHoleFrame::Overlay` punching a hole over the adjacent rail, destroyed
//!   on collapse for 0 VRAM at rest).

mod card;
mod card_menu;
mod card_messages;
mod controller;
mod peek;
mod rail;
mod snapshot;
mod sync_bridge;
mod types;

pub use types::{
    BUBBLE_PEEK_WAKE, BubbleCardMode, BubbleCardState, BubbleChatSnapshot, BubbleEdge,
    BubbleItemSnapshot, BubbleManager, BubbleMenuSnapshot, BubbleMessageSnapshot, BubblePeek,
    BubblePeekKind, BubblePeekSnapshot, BubbleRailSnapshot, BubbleRailState, BubbleSettings,
    MAX_PINNED_BUBBLES, MAX_VISIBLE_BUBBLES, load_bubble_settings, save_bubble_settings_sync,
};

use rune::{
    Align, ExclusiveZone, KeyPolicy, OverlayInput, OverlayOptions, OverlaySpec, OutsideArea,
    OutsideHoleFrame, ScreenEdge, WaylandLayer,
};

// ─── Shared Geometry Constants (logical points) ───────────────────────────────

/// Fixed logical width of the `span_edge` rail overlay (64pt bubble lane + 10pt gap
/// + 266pt peek-pill lane + 16pt inward shadow bleed).
pub const RAIL_SURFACE_WIDTH: f32 = 356.0;
/// Distance from screen edge to the rail overlay.
pub const RAIL_EDGE_MARGIN: f32 = 10.0;
/// Width of the circular bubble column inside the rail (54pt slot + 6pt outer bleed).
pub const RAIL_BUBBLE_LANE_W: f32 = 60.0;
/// Square slot size for a single contact bubble (46pt avatar inside 50pt collar + air).
pub const BUBBLE_SLOT_SIZE: f32 = 54.0;
/// Vertical gap between adjacent bubble slots.
pub const BUBBLE_SLOT_GAP: f32 = 8.0;
/// Height of the `+N` overflow capsule when more than `MAX_VISIBLE_BUBBLES` are pinned.
pub const OVERFLOW_PILL_H: f32 = 30.0;

/// Logical shadow bleed padding around the PiP card / context menu surface.
pub const CARD_SHADOW_BLEED: f32 = 16.0;
/// Expanded PiP mini-chat card interior width & height.
pub const CARD_WIDTH: f32 = 352.0;
pub const CARD_HEIGHT: f32 = 464.0;
/// Total overlay surface dimensions for the expanded PiP mini-chat card.
pub const CARD_SURFACE_W: f32 = CARD_WIDTH + CARD_SHADOW_BLEED * 2.0;
pub const CARD_SURFACE_H: f32 = CARD_HEIGHT + CARD_SHADOW_BLEED * 2.0;

/// Bubble context menu interior width & height.
pub const MENU_WIDTH: f32 = 228.0;
pub const MENU_HEIGHT: f32 = 258.0;
/// Total overlay surface dimensions for the bubble context menu.
pub const MENU_SURFACE_W: f32 = MENU_WIDTH + CARD_SHADOW_BLEED * 2.0;
pub const MENU_SURFACE_H: f32 = MENU_HEIGHT + CARD_SHADOW_BLEED * 2.0;

/// Margin from screen edge to the card overlay so it clears the bubble rail cleanly.
/// (`RAIL_EDGE_MARGIN` 10 + `RAIL_BUBBLE_LANE_W` 60 + 8pt air - `CARD_SHADOW_BLEED` 16 = 62pt).
pub const CARD_EDGE_MARGIN: f32 = 62.0;

/// Horizontal inward drag distance (pt) required to preview & commit an edge flip.
pub const EDGE_FLIP_THRESHOLD: f32 = 170.0;
/// Minimum pointer travel (pt) before a press turns into a rail drag gesture.
pub const DRAG_START_THRESHOLD: f32 = 6.0;

/// Computes the vertical height of the visible bubble stack in logical points.
pub fn rail_stack_height(total_pinned: usize) -> f32 {
    let vis = total_pinned.min(MAX_VISIBLE_BUBBLES);
    if vis == 0 {
        return 0.0;
    }
    let slots = vis as f32 * BUBBLE_SLOT_SIZE + (vis.saturating_sub(1) as f32) * BUBBLE_SLOT_GAP;
    let overflow = if total_pinned > MAX_VISIBLE_BUBBLES {
        BUBBLE_SLOT_GAP + OVERFLOW_PILL_H
    } else {
        0.0
    };
    // Include 16pt top/bottom hover/handle breathing room.
    slots + overflow + 20.0
}

/// Computes the rail stack's top Y offset inside a `span_edge` viewport of height `viewport_h`.
pub fn compute_rail_top_y(viewport_h: f32, rail_y_ratio: f32, total_pinned: usize) -> f32 {
    let stack_h = rail_stack_height(total_pinned);
    let min_y = 18.0;
    let max_y = (viewport_h - stack_h - 18.0).max(min_y);
    let span = (max_y - min_y).max(0.0);
    (min_y + rail_y_ratio.clamp(0.0, 1.0) * span).round()
}

/// Computes the Y center of visible bubble slot `slot_idx` inside the rail viewport.
pub fn bubble_slot_center_y(rail_top_y: f32, slot_idx: usize) -> f32 {
    // 14pt top drag-handle/air allowance inside the stack container.
    rail_top_y + 14.0 + slot_idx as f32 * (BUBBLE_SLOT_SIZE + BUBBLE_SLOT_GAP) + BUBBLE_SLOT_SIZE * 0.5
}

/// Computes the clamped top-Y inset (`Align::Start`) for the card/menu overlay surface
/// so it vertically aligns with the clicked bubble while remaining inside the display.
pub fn compute_card_top_y(viewport_h: f32, anchor_center_y: f32, surface_h: f32) -> f32 {
    let min_y = 8.0;
    let max_y = (viewport_h - surface_h - 8.0).max(min_y);
    (anchor_center_y - surface_h * 0.5)
        .clamp(min_y, max_y)
        .round()
}

/// Computes the Wayland `OutsideArea` (in `OutsideHoleFrame::Overlay` coordinates) for
/// `runechat-bubble-card` so clicks outside collapse the card while clicks on the card
/// itself and on the adjacent `runechat-bubbles-rail` pass straight through to the rail.
pub fn compute_card_outside_area(
    edge: BubbleEdge,
    card_surface_w: f32,
    card_surface_h: f32,
    card_top_y: f32,
    rail_top_y: f32,
    rail_stack_h: f32,
) -> OutsideArea {
    let card_hole = [0.0, 0.0, card_surface_w, card_surface_h];
    let rail_hole_w = RAIL_BUBBLE_LANE_W + RAIL_EDGE_MARGIN + 24.0;
    let rail_hole_y = rail_top_y - card_top_y - 16.0;
    let rail_hole_h = (rail_stack_h + 32.0).max(80.0);
    let rail_hole_x = match edge {
        // Card sits to the left of the Right-edge rail: extend hole rightward past card box.
        BubbleEdge::Right => card_surface_w - CARD_SHADOW_BLEED,
        // Card sits to the right of the Left-edge rail: extend hole leftward (negative X).
        BubbleEdge::Left => -(rail_hole_w - CARD_SHADOW_BLEED),
    };
    OutsideArea {
        holes: vec![card_hole, [rail_hole_x, rail_hole_y, rail_hole_w, rail_hole_h]],
        bands: [0.0; 4],
    }
}

/// Constructs the `OverlaySpec` for the persistent floating bubble rail & live-peek strip.
pub fn build_rail_overlay_spec(
    edge: BubbleEdge,
    above_fullscreen: bool,
) -> OverlaySpec<BubbleRailState> {
    let layer = if above_fullscreen {
        WaylandLayer::Overlay
    } else {
        WaylandLayer::Top
    };
    let spec = OverlaySpec::new(
        "runechat-bubbles-rail",
        (RAIL_SURFACE_WIDTH, 720.0),
        rail::rail_view,
    )
    .edge(edge.to_screen_edge())
    .margin(RAIL_EDGE_MARGIN)
    .align(Align::Start)
    .inset(0.0)
    .wayland_layer(layer)
    .exclusive_zone(ExclusiveZone::None)
    .span_edge(true)
    .span_insets(8.0, 8.0)
    .options(OverlayOptions {
        input: OverlayInput::Regions,
        keys: KeyPolicy::None,
        prewarm: false,
        ..Default::default()
    })
    .release_gpu_when_hidden()
    .suspend_during_file_dialog(true);

    #[cfg(target_os = "linux")]
    let spec = spec.frame_latency(1);

    spec
}

/// Constructs the `OverlaySpec` for the on-demand PiP mini-chat card / context menu.
pub fn build_card_overlay_spec(
    edge: BubbleEdge,
    above_fullscreen: bool,
) -> OverlaySpec<BubbleCardState> {
    let layer = if above_fullscreen {
        WaylandLayer::Overlay
    } else {
        WaylandLayer::Top
    };
    OverlaySpec::new(
        "runechat-bubble-card",
        (CARD_SURFACE_W, CARD_SURFACE_H),
        card::card_view,
    )
    .edge(edge.to_screen_edge())
    .margin(CARD_EDGE_MARGIN)
    .align(Align::Start)
    .inset(80.0)
    .wayland_layer(layer)
    .exclusive_zone(ExclusiveZone::None)
    .options(OverlayOptions {
        input: OverlayInput::Regions,
        keys: KeyPolicy::Exclusive,
        inhibit_shortcuts: false,
        release_keys_on_stall: true,
        prewarm: false,
        ..Default::default()
    })
    .outside("runechat-bubble-catcher", card::card_on_outside_press)
    .outside_hole_frame(OutsideHoleFrame::Overlay)
    .outside_all_outputs(true)
    .on_key(card::card_on_key)
    .on_focus(card::card_on_focus)
    .release_gpu_when_hidden()
    .suspend_during_file_dialog(true)
}

impl BubbleEdge {
    pub fn to_screen_edge(self) -> ScreenEdge {
        match self {
            BubbleEdge::Right => ScreenEdge::Right,
            BubbleEdge::Left => ScreenEdge::Left,
        }
    }
}
