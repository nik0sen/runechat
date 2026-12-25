// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

//! Native floating contact bubbles (PiP chat heads) built on two coordinated Rune
//! Wayland layer-shell / cross-platform overlays:
//! - `runechat-bubbles-rail`: tight-`Rect` click-through surface at rest (`KeyPolicy::None`,
//!   `OverlayInput::Regions`) that expands to `FullScreen` only during active 2D dragging for
//!   minimal idle VRAM, circular contact avatars, 4-quadrant badges, and live-peek pills.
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

#[cfg(test)]
pub(crate) use card_messages::extract_url_ranges;
#[cfg(test)]
pub(crate) use rail::resolve_drag_screen_point;
#[cfg(test)]
pub(crate) use types::sanitize_bubble_settings;
pub use types::{
    BUBBLE_PEEK_WAKE, BubbleCardMode, BubbleCardState, BubbleChatSnapshot, BubbleEdge,
    BubbleItemSnapshot, BubbleManager, BubbleMenuSnapshot, BubbleMessageSnapshot, BubblePeek,
    BubblePeekKind, BubblePeekSnapshot, BubbleRailSnapshot, BubbleRailState, BubbleSettings,
    MAX_PINNED_BUBBLES, MAX_VISIBLE_BUBBLES, load_bubble_settings, save_bubble_settings_sync,
};

use rune::{
    ExclusiveZone, KeyPolicy, OverlayInput, OverlayOptions, OverlayPlacement, OverlaySpec,
    OutsideArea, OutsideHoleFrame, WaylandLayer,
};

// ─── Shared Geometry Constants (logical points) ───────────────────────────────

/// Minimum horizontal margin from screen left/right edge for floating bubbles.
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

/// Gap between the bubble rail lane and the expanded card/menu interior edge.
pub const CARD_RAIL_GAP: f32 = 8.0;
/// Distance (pt) within which a dragged bubble gently snaps flush to the screen edge.
pub const EDGE_MAGNET_SNAP: f32 = 14.0;
/// Minimum pointer travel (pt) before a press turns into a free-drag gesture.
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

/// Computes the bubble stack's `(left_x, top_y)` origin inside the clear viewport.
pub fn compute_rail_pos(
    viewport_w: f32,
    viewport_h: f32,
    rail_x_ratio: f32,
    rail_y_ratio: f32,
    total_pinned: usize,
) -> (f32, f32) {
    let min_x = RAIL_EDGE_MARGIN;
    let max_x = (viewport_w - RAIL_BUBBLE_LANE_W - RAIL_EDGE_MARGIN).max(min_x);
    let x = (min_x + rail_x_ratio.clamp(0.0, 1.0) * (max_x - min_x)).round();
    let y = compute_rail_top_y(viewport_h, rail_y_ratio, total_pinned);
    (x, y)
}

/// Computes the rail stack's top Y offset inside a viewport of height `viewport_h`.
pub fn compute_rail_top_y(viewport_h: f32, rail_y_ratio: f32, total_pinned: usize) -> f32 {
    let stack_h = rail_stack_height(total_pinned);
    let min_y = 18.0;
    let max_y = (viewport_h - stack_h - 18.0).max(min_y);
    let span = (max_y - min_y).max(0.0);
    (min_y + rail_y_ratio.clamp(0.0, 1.0) * span).round()
}

/// Determines which horizontal side (`Right` vs `Left`) the bubble stack sits on so
/// live peeks, hover pills, and expanded PiP cards open toward the open screen interior.
pub fn effective_side_from_x(rail_left_x: f32, viewport_w: f32) -> BubbleEdge {
    if rail_left_x + RAIL_BUBBLE_LANE_W * 0.5 >= viewport_w * 0.5 {
        BubbleEdge::Right
    } else {
        BubbleEdge::Left
    }
}

/// Computes the Y center of visible bubble slot `slot_idx` inside the viewport.
pub fn bubble_slot_center_y(rail_top_y: f32, slot_idx: usize) -> f32 {
    // 14pt top air allowance inside the stack container.
    rail_top_y + 14.0 + slot_idx as f32 * (BUBBLE_SLOT_SIZE + BUBBLE_SLOT_GAP) + BUBBLE_SLOT_SIZE * 0.5
}

/// Computes the clamped `(left_x, top_y)` and effective side for the card/menu overlay
/// surface positioned right beside a bubble stack at `rail_left_x`.
pub fn compute_card_rect(
    viewport_w: f32,
    viewport_h: f32,
    rail_left_x: f32,
    anchor_center_y: f32,
    surface_w: f32,
    surface_h: f32,
) -> (f32, f32, BubbleEdge) {
    let side = effective_side_from_x(rail_left_x, viewport_w);
    let raw_x = match side {
        // Bubbles on right half -> open card to the left of the bubbles.
        BubbleEdge::Right => rail_left_x - CARD_RAIL_GAP - surface_w + CARD_SHADOW_BLEED,
        // Bubbles on left half -> open card to the right of the bubbles.
        BubbleEdge::Left => rail_left_x + RAIL_BUBBLE_LANE_W + CARD_RAIL_GAP - CARD_SHADOW_BLEED,
    };
    let min_x = 4.0;
    let max_x = (viewport_w - surface_w - 4.0).max(min_x);
    let card_x = raw_x.clamp(min_x, max_x).round();

    let min_y = 8.0;
    let max_y = (viewport_h - surface_h - 8.0).max(min_y);
    let card_y = (anchor_center_y - surface_h * 0.5)
        .clamp(min_y, max_y)
        .round();
    (card_x, card_y, side)
}

/// Computes the Wayland `OutsideArea` (in `OutsideHoleFrame::Overlay` coordinates) for
/// `runechat-bubble-card` so clicks outside collapse the card while clicks on the card
/// itself and on the adjacent bubble stack pass straight through to the rail.
pub fn compute_card_outside_area(
    card_left_x: f32,
    card_top_y: f32,
    card_surface_w: f32,
    card_surface_h: f32,
    rail_left_x: f32,
    rail_top_y: f32,
    rail_stack_h: f32,
) -> OutsideArea {
    let card_hole = [0.0, 0.0, card_surface_w, card_surface_h];
    let rail_hole = [
        rail_left_x - card_left_x - 14.0,
        rail_top_y - card_top_y - 14.0,
        RAIL_BUBBLE_LANE_W + 28.0,
        (rail_stack_h + 28.0).max(80.0),
    ];
    OutsideArea {
        holes: vec![card_hole, rail_hole],
        bands: [0.0; 4],
    }
}

/// Inward companion width when idle (covers 180pt hover name pill + 8pt gap + shadow bleed).
pub const RAIL_IDLE_INWARD_W: f32 = 214.0;
/// Inward companion width when a live peek or overflow popover is open (266pt + gap + shadow).
pub const RAIL_PEEK_INWARD_W: f32 = 296.0;
/// Outer edge shadow/hover bleed beside the bubble column.
pub const RAIL_OUTER_BLEED: f32 = 12.0;
/// Extra vertical bleed above and below the bubble stack for hover scale & drop shadows.
pub const RAIL_TOP_BLEED: f32 = 14.0;
pub const RAIL_BOTTOM_BLEED: f32 = 26.0;
/// Extra vertical space below the stack when the `+N` overflow popover is expanded.
pub const RAIL_OVERFLOW_EXTRA_H: f32 = 240.0;

/// Computes the tight rest-state overlay surface rect `[x, y, width, height]` that frames
/// the visible bubble stack plus its inward hover/peek/overflow lane without allocating a
/// full-screen swapchain while idle.
pub fn compute_rail_rest_rect(
    viewport_w: f32,
    viewport_h: f32,
    rail_x_ratio: f32,
    rail_y_ratio: f32,
    total_pinned: usize,
    has_peek: bool,
    overflow_open: bool,
) -> [f32; 4] {
    let vw = viewport_w.max(320.0);
    let vh = viewport_h.max(240.0);
    let (rail_left, rail_top) =
        compute_rail_pos(vw, vh, rail_x_ratio, rail_y_ratio, total_pinned.max(1));
    let is_right = effective_side_from_x(rail_left, vw) == BubbleEdge::Right;
    let inward_w = if has_peek || overflow_open {
        RAIL_PEEK_INWARD_W
    } else {
        RAIL_IDLE_INWARD_W
    };
    let desired_w = (RAIL_BUBBLE_LANE_W + inward_w + RAIL_OUTER_BLEED).min(vw);
    let rect_x = if is_right {
        (rail_left + RAIL_BUBBLE_LANE_W + RAIL_OUTER_BLEED - desired_w)
            .clamp(0.0, (vw - desired_w).max(0.0))
            .round()
    } else {
        (rail_left - RAIL_OUTER_BLEED)
            .clamp(0.0, (vw - desired_w).max(0.0))
            .round()
    };
    let rect_w = desired_w.min((vw - rect_x).max(RAIL_BUBBLE_LANE_W + 20.0)).round();

    let stack_h = rail_stack_height(total_pinned.max(1));
    let extra_bottom = if overflow_open {
        RAIL_OVERFLOW_EXTRA_H
    } else {
        0.0
    };
    let rect_y = (rail_top - RAIL_TOP_BLEED).max(0.0).round();
    let desired_h = (stack_h + RAIL_TOP_BLEED + RAIL_BOTTOM_BLEED + extra_bottom).min(vh);
    let rect_h = desired_h.min((vh - rect_y).max(96.0)).round();

    [rect_x, rect_y, rect_w, rect_h]
}

/// Constructs the `OverlaySpec` for the floating bubble rail.
/// Uses a tight `OverlayPlacement::Rect` at rest for minimal VRAM and expands to
/// `OverlayPlacement::FullScreen` only while the user is actively dragging the stack.
pub fn build_rail_overlay_spec(above_fullscreen: bool) -> OverlaySpec<BubbleRailState> {
    let layer = if above_fullscreen {
        WaylandLayer::Overlay
    } else {
        WaylandLayer::Top
    };
    let initial_rect = compute_rail_rest_rect(1600.0, 900.0, 1.0, 0.42, 1, false, false);
    let spec = OverlaySpec::new(
        "runechat-bubbles-rail",
        (initial_rect[2], initial_rect[3]),
        rail::rail_view,
    )
    .wayland_layer(layer)
    .exclusive_zone(ExclusiveZone::None)
    .options(OverlayOptions {
        placement: Some(OverlayPlacement::Rect {
            x: initial_rect[0],
            y: initial_rect[1],
            width: initial_rect[2],
            height: initial_rect[3],
        }),
        input: OverlayInput::Regions,
        keys: KeyPolicy::None,
        prewarm: false,
        ..Default::default()
    })
    .on_displays(rail::rail_on_displays)
    .release_gpu_when_hidden()
    .suspend_during_file_dialog(true);

    #[cfg(target_os = "linux")]
    let spec = spec.frame_latency(1);

    spec
}

/// Constructs the `OverlaySpec` for the on-demand PiP mini-chat card / context menu.
pub fn build_card_overlay_spec(above_fullscreen: bool) -> OverlaySpec<BubbleCardState> {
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
    .wayland_layer(layer)
    .exclusive_zone(ExclusiveZone::None)
    .options(OverlayOptions {
        placement: Some(OverlayPlacement::Rect {
            x: 80.0,
            y: 80.0,
            width: CARD_SURFACE_W,
            height: CARD_SURFACE_H,
        }),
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
