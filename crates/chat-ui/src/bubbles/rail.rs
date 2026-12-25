// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use rune::tok::motion;
use rune::{
    Color, Cursor, Cycle, Cx, Display, DisplayEvent, DotCycle, DotCycleDot, Drag, El,
    OverlayPlacement, Phase, Transition, Tx, col, el, row, text,
};

use super::peek::{build_overflow_slot, build_peek_pill};
use super::{
    BUBBLE_SLOT_GAP, BUBBLE_SLOT_SIZE, DRAG_START_THRESHOLD, EDGE_MAGNET_SNAP,
    RAIL_BUBBLE_LANE_W, RAIL_EDGE_MARGIN, BubbleEdge, BubbleItemSnapshot, BubbleRailState,
    compute_rail_pos, effective_side_from_x, rail_stack_height,
};
use crate::icons::{self, ui_icon};
use crate::sidebar::{build_avatar_from_image, format_badge_count};
use crate::theme::{Palette, glass_panel, mono_style, ui_style};

const TYPING_STOPS_0: &[(f32, f32)] = &[(0.0, 1.0), (0.35, 0.3), (0.7, 0.3), (1.0, 1.0)];
const TYPING_STOPS_1: &[(f32, f32)] = &[(0.0, 0.3), (0.33, 1.0), (0.68, 0.3), (1.0, 0.3)];
const TYPING_STOPS_2: &[(f32, f32)] = &[(0.0, 0.3), (0.33, 0.3), (0.66, 1.0), (1.0, 0.3)];

const TYPING_DOTS: &[DotCycleDot] = &[
    DotCycleDot {
        x: 2.0,
        y: 6.5,
        size: 3.0,
        radius: 1.5,
        still: 0.7,
        cycle: Some(Cycle {
            period: 1.05,
            phase: 0.0,
            stops: TYPING_STOPS_0,
            still: 0.7,
            fps: 15.0,
        }),
    },
    DotCycleDot {
        x: 8.5,
        y: 6.5,
        size: 3.0,
        radius: 1.5,
        still: 0.7,
        cycle: Some(Cycle {
            period: 1.05,
            phase: 0.0,
            stops: TYPING_STOPS_1,
            still: 0.7,
            fps: 15.0,
        }),
    },
    DotCycleDot {
        x: 15.0,
        y: 6.5,
        size: 3.0,
        radius: 1.5,
        still: 0.7,
        cycle: Some(Cycle {
            period: 1.05,
            phase: 0.0,
            stops: TYPING_STOPS_2,
            still: 0.7,
            fps: 15.0,
        }),
    },
];

/// Keeps monitor logical dimensions accurate even while the rail uses a tight `Rect`
/// at rest (so rest rects and card placement clamp cleanly to the real display size).
pub(super) fn rail_on_displays(
    rs: &mut BubbleRailState,
    _ev: &DisplayEvent,
    displays: &[Display],
    _tx: &mut Tx,
) {
    let Some(disp) = displays.iter().find(|d| d.primary).or_else(|| displays.first()) else {
        return;
    };
    let scale = if disp.scale.is_finite() && disp.scale > 0.25 {
        disp.scale as f32
    } else {
        1.0
    };
    let new_vw = (disp.size.0 as f32 / scale).round();
    let new_vh = (disp.size.1 as f32 / scale).round();
    if new_vw < 200.0 || new_vh < 200.0 {
        return;
    }
    let changed = (rs.viewport_w - new_vw).abs() > 1.5 || (rs.viewport_h - new_vh).abs() > 1.5;
    if !changed {
        return;
    }
    rs.viewport_w = new_vw;
    rs.viewport_h = new_vh;
    if let Some(ref main) = rs.main_handle {
        main.update_if(move |st, _| {
            st.bubbles.viewport_w = new_vw;
            st.bubbles.viewport_h = new_vh;
            if st.bubbles.rail_visible {
                st.sync_bubble_overlays(false);
            }
            false
        });
    }
}

/// Resolves a surface-local pointer position (`drag.window_point()`) into monitor-space
/// coordinates across the asynchronous Wayland `Rect -> FullScreen` surface transition.
///
/// Before the compositor shifts the surface origin from `(rest_origin.0, rest_origin.1)` to
/// `(0, 0)`, `window_pt` is offset by `rest_origin`; once shifted, `window_pt` is already in
/// monitor coordinates. Comparing continuity against `last_screen` detects the exact event
/// where the origin shifts with zero teleport or oscillation, and latches `origin_shifted`.
pub(crate) fn resolve_drag_screen_point(
    window_pt: [f32; 2],
    rest_origin: [f32; 2],
    drag_fullscreen: bool,
    live_fs: bool,
    origin_shifted: &mut bool,
    last_screen: [f32; 2],
) -> [f32; 2] {
    let shift_dist = rest_origin[0].hypot(rest_origin[1]);
    if *origin_shifted || shift_dist < 1.0 {
        return window_pt;
    }
    let cand_rect = [rest_origin[0] + window_pt[0], rest_origin[1] + window_pt[1]];
    if !drag_fullscreen {
        return cand_rect;
    }
    if shift_dist < 48.0 {
        if live_fs {
            *origin_shifted = true;
            return window_pt;
        }
        return cand_rect;
    }
    let d_rect = (cand_rect[0] - last_screen[0]).hypot(cand_rect[1] - last_screen[1]);
    let d_fs = (window_pt[0] - last_screen[0]).hypot(window_pt[1] - last_screen[1]);
    if d_fs < d_rect {
        *origin_shifted = true;
        window_pt
    } else {
        cand_rect
    }
}

pub(super) fn rail_view(s: &BubbleRailState, cx: &mut Cx<BubbleRailState>) -> El {
    let pal = s.snap.theme.palette();
    let (surf_w_raw, surf_h_raw) = cx.window_size();
    let surf_w = if surf_w_raw > 10.0 {
        surf_w_raw
    } else {
        s.rest_rect[2].max(RAIL_BUBBLE_LANE_W)
    };
    let surf_h = if surf_h_raw > 10.0 {
        surf_h_raw
    } else {
        s.rest_rect[3].max(96.0)
    };
    // Only use FullScreen `(0, 0)` origin once the overlay surface has ACTUALLY resized
    // beyond the tight rest rect — never prematurely on the same frame `set_placement` was queued.
    let surf_is_fs = surf_w > s.rest_rect[2] + 32.0
        || (surf_w >= s.viewport_w - 4.0 && surf_h >= s.viewport_h - 4.0);
    let vw = if surf_is_fs && surf_w > 200.0 {
        surf_w
    } else {
        s.viewport_w
    };
    let vh = if surf_is_fs && surf_h > 200.0 {
        surf_h
    } else {
        s.viewport_h
    };
    let (surf_origin_x, surf_origin_y) = if surf_is_fs {
        (0.0, 0.0)
    } else {
        (s.rest_rect[0], s.rest_rect[1])
    };
    let total_pinned = s.snap.items.len() + s.snap.overflow_items.len();

    if total_pinned == 0 {
        return el().w_full().h_full();
    }

    let (rail_left, rail_top) = if s.dragging {
        (s.drag_live_left_x, s.drag_live_top_y)
    } else {
        compute_rail_pos(vw, vh, s.snap.rail_x_ratio, s.snap.rail_y_ratio, total_pinned)
    };
    let is_right = effective_side_from_x(rail_left, vw) == BubbleEdge::Right;

    let mut root = el()
        .key("bubble-rail-root")
        .w_full()
        .h_full()
        .on_layout(|rs: &mut BubbleRailState, rect| {
            if rect[2] > 10.0 {
                rs.surface_w = rect[2];
            }
            if rect[3] > 10.0 {
                rs.surface_h = rect[3];
            }
            // Only adopt surface dimensions as monitor viewport while configured FullScreen
            // (this captures Wayland exclusive-zone clear area automatically during drag).
            if rs.drag_fullscreen && rect[2] > rs.rest_rect[2] + 32.0 && rect[3] > 200.0 {
                let w_changed = (rs.viewport_w - rect[2]).abs() > 1.5;
                let h_changed = (rs.viewport_h - rect[3]).abs() > 1.5;
                if w_changed || h_changed {
                    rs.viewport_w = rect[2];
                    rs.viewport_h = rect[3];
                    let new_vw = rs.viewport_w;
                    let new_vh = rs.viewport_h;
                    if let Some(ref main) = rs.main_handle {
                        main.update_if(move |st, _| {
                            st.bubbles.viewport_w = new_vw;
                            st.bubbles.viewport_h = new_vh;
                            false
                        });
                    }
                }
            }
        });

    // While actively dragging on the FullScreen canvas, mark the root hit-active so the
    // Wayland input region covers the entire drag plane and keeps the grab cursor steady.
    if s.dragging && surf_is_fs {
        root = root.hit().cursor(Cursor::Grabbing);
    }

    // Build vertical bubble rows anchored cleanly at `(rail_left, rail_top)` in monitor space,
    // translated into the current surface frame (tight `Rect` at rest, `FullScreen` during drag).
    let mut stack = col().gap(BUBBLE_SLOT_GAP).pt(14.0);
    if is_right {
        stack = stack.items_end();
    } else {
        stack = stack.items_start();
    }

    for (slot_idx, item) in s.snap.items.iter().enumerate() {
        stack = stack.child(build_bubble_slot(
            s,
            item,
            slot_idx,
            is_right,
            vw,
            vh,
            total_pinned,
            &pal,
        ));
    }

    // Optional "+N" overflow capsule when > MAX_VISIBLE_BUBBLES are pinned.
    if !s.snap.overflow_items.is_empty() {
        stack = stack.child(build_overflow_slot(s, is_right, &pal));
    }

    // Anchor right-side stacks by their right edge so hover pills & peeks grow leftward
    // without ever shifting the bubble column's X coordinate.
    let local_rail_left = (rail_left - surf_origin_x).max(0.0);
    let local_rail_top = (rail_top - surf_origin_y).max(0.0);
    let right_inset = (surf_w - (local_rail_left + RAIL_BUBBLE_LANE_W)).max(0.0);
    root = root.child(
        el().key("bubble-rail-stack")
            .pin(
                if is_right { None } else { Some(local_rail_left) },
                Some(local_rail_top),
                if is_right { Some(right_inset) } else { None },
                None,
            )
            .child(stack),
    );

    root
}

#[allow(clippy::too_many_arguments)]
fn build_bubble_slot(
    s: &BubbleRailState,
    item: &BubbleItemSnapshot,
    slot_idx: usize,
    is_right: bool,
    viewport_w: f32,
    viewport_h: f32,
    total_pinned: usize,
    pal: &Palette,
) -> El {
    let edge_sign = if is_right { 1.0 } else { -1.0 };
    let has_highlight = item.unread_highlights > 0 && !item.is_muted;
    let is_unread_loud = item.marked_unread || (item.unread_count > 0 && !item.is_muted);
    let unread_color = if has_highlight { pal.red } else { pal.accent };

    // 46pt circular avatar inside a 50pt dual-contrast collar.
    let avatar_el = build_avatar_from_image(
        item.avatar.as_ref(),
        &item.clean_name,
        &item.room_id,
        46.0,
        pal,
    );

    let (ring_w, ring_color) = if item.is_expanded {
        (2.5, pal.accent)
    } else if is_unread_loud {
        (2.0, unread_color)
    } else {
        (
            1.0,
            if pal.dark {
                pal.tint(pal.fg, 0.20)
            } else {
                pal.border_strong
            },
        )
    };

    let rid_drag = item.room_id.clone();
    let rid_menu = item.room_id.clone();
    let rid_mid = item.room_id.clone();
    let rid_unpin = item.room_id.clone();

    let mut collar = el()
        .key(format!("bb-disc-{}", item.room_id))
        .size(50.0, 50.0)
        .min_w(50.0)
        .min_h(50.0)
        .max_w(50.0)
        .max_h(50.0)
        .center()
        .radius(25.0)
        .fill(pal.bg_elevated)
        .border(ring_w, ring_color)
        .shadow(
            2.0,
            6.0,
            pal.tint(Color::BLACK, if pal.dark { 0.48 } else { 0.18 }),
        )
        .shadow(
            8.0,
            20.0,
            pal.tint(Color::BLACK, if pal.dark { 0.38 } else { 0.14 }),
        )
        .cursor(if s.dragging {
            Cursor::Grabbing
        } else {
            Cursor::Pointer
        })
        .hover_scale(if item.is_expanded { 1.04 } else { 1.06 })
        .press_scale(0.93)
        .motion(motion::INSTANT)
        .hit()
        .on_drag(move |rs: &mut BubbleRailState, drag: &mut Drag, _tx: &mut Tx| {
            let vw_live = rs.viewport_w.max(viewport_w);
            let vh_live = rs.viewport_h.max(viewport_h);
            let min_x = RAIL_EDGE_MARGIN;
            let max_x = (vw_live - RAIL_BUBBLE_LANE_W - RAIL_EDGE_MARGIN).max(min_x);
            let stack_h = rail_stack_height(total_pinned);
            let min_y = 18.0;
            let max_y = (vh_live - stack_h - 18.0).max(min_y);

            let live_fs = rs.surface_w > rs.rest_rect[2] + 32.0
                || (rs.surface_w >= vw_live - 8.0 && rs.surface_h >= vh_live - 8.0);
            let wpt = drag.window_point();
            let rest_origin = [rs.rest_rect[0], rs.rest_rect[1]];

            match drag.phase {
                Phase::Down => {
                    let (cur_x, cur_y) = compute_rail_pos(
                        vw_live,
                        vh_live,
                        rs.snap.rail_x_ratio,
                        rs.snap.rail_y_ratio,
                        total_pinned,
                    );
                    let down_origin = if live_fs { [0.0, 0.0] } else { rest_origin };
                    let down_screen = [down_origin[0] + wpt[0], down_origin[1] + wpt[1]];
                    rs.drag_start_screen = down_screen;
                    rs.drag_last_screen = down_screen;
                    rs.drag_grab_offset = [down_screen[0] - cur_x, down_screen[1] - cur_y];
                    rs.drag_origin_shifted = live_fs;
                    rs.dragging = false;
                    rs.drag_live_left_x = cur_x;
                    rs.drag_live_top_y = cur_y;
                }
                Phase::Move => {
                    let ptr_screen = resolve_drag_screen_point(
                        wpt,
                        rest_origin,
                        rs.drag_fullscreen,
                        live_fs,
                        &mut rs.drag_origin_shifted,
                        rs.drag_last_screen,
                    );
                    rs.drag_last_screen = ptr_screen;
                    let dist = (ptr_screen[0] - rs.drag_start_screen[0])
                        .hypot(ptr_screen[1] - rs.drag_start_screen[1]);
                    if !rs.dragging && dist > DRAG_START_THRESHOLD {
                        rs.dragging = true;
                        if !rs.drag_fullscreen
                            && let Some(ref h) = rs.self_handle
                        {
                            h.set_placement(Some(OverlayPlacement::FullScreen));
                            rs.drag_fullscreen = true;
                        }
                        if let Some(ref main) = rs.main_handle {
                            let collapse = rs.snap.any_card_open;
                            main.update_if(move |st, _| {
                                st.bubbles.drag_active = true;
                                if collapse {
                                    st.collapse_bubble_card();
                                }
                                false
                            });
                        }
                    }
                    if rs.dragging {
                        let mut nx =
                            (ptr_screen[0] - rs.drag_grab_offset[0]).clamp(min_x, max_x);
                        if (nx - min_x).abs() <= EDGE_MAGNET_SNAP {
                            nx = min_x;
                        } else if (max_x - nx).abs() <= EDGE_MAGNET_SNAP {
                            nx = max_x;
                        }
                        let ny = (ptr_screen[1] - rs.drag_grab_offset[1]).clamp(min_y, max_y);
                        rs.drag_live_left_x = nx.round();
                        rs.drag_live_top_y = ny.round();
                    }
                }
                Phase::Up => {
                    let was_dragging = rs.dragging;
                    let live_x = rs.drag_live_left_x;
                    let live_y = rs.drag_live_top_y;
                    rs.dragging = false;
                    rs.drag_origin_shifted = false;
                    if drag.cancelled() {
                        if rs.drag_fullscreen
                            && let Some(ref h) = rs.self_handle
                        {
                            let r = rs.rest_rect;
                            h.set_placement(Some(OverlayPlacement::Rect {
                                x: r[0],
                                y: r[1],
                                width: r[2],
                                height: r[3],
                            }));
                            rs.drag_fullscreen = false;
                        }
                        if let Some(ref main) = rs.main_handle {
                            main.update_if(|st, _| {
                                st.bubbles.drag_active = false;
                                st.bubbles.last_rail_rect = None;
                                st.sync_bubble_overlays(false);
                                false
                            });
                        }
                        return;
                    }
                    if was_dragging {
                        let span_x = (max_x - min_x).max(1.0);
                        let span_y = (max_y - min_y).max(1.0);
                        let rx = ((live_x - min_x) / span_x).clamp(0.0, 1.0);
                        let ry = ((live_y - min_y) / span_y).clamp(0.0, 1.0);
                        // Optimistically update local snapshot ratios so the bubble never flashes
                        // back to its pre-drag coordinates for 1 frame before main responds.
                        rs.snap.rail_x_ratio = rx;
                        rs.snap.rail_y_ratio = ry;
                        rs.snap.edge = effective_side_from_x(live_x, vw_live);
                        rs.drag_fullscreen = false;
                        if let Some(ref main) = rs.main_handle {
                            main.update(move |st, _| {
                                st.bubbles.drag_active = false;
                                st.bubbles.last_rail_rect = None;
                                st.commit_bubble_drag(rx, ry);
                            });
                        }
                    } else if let Some(ref main) = rs.main_handle {
                        let rid = rid_drag.clone();
                        main.update(move |st, _| {
                            st.expand_bubble_room(&rid, Some(slot_idx));
                        });
                    }
                }
            }
        })
        .on_secondary_press(move |rs: &mut BubbleRailState, _pos, _tx| {
            if let Some(ref main) = rs.main_handle {
                let rid = rid_menu.clone();
                main.update(move |st, _| {
                    st.open_bubble_context_menu(&rid, Some(slot_idx));
                });
            }
        })
        .on_middle_press(move |rs: &mut BubbleRailState| {
            if let Some(ref main) = rs.main_handle {
                let rid = rid_mid.clone();
                main.update(move |st, tx| {
                    st.unbubble_room(&rid, Some(tx));
                });
            }
        })
        .child(avatar_el);

    if item.is_expanded {
        collar = collar.shadow(0.0, 10.0, pal.tint(pal.accent, 0.35));
    }

    // Outer slot keeps badges & the hover `×` button as siblings of `collar` so hovering
    // or clicking `×` never drops the `.hover_group()` state or triggers `collar`'s drag.
    let mut bubble_box = el()
        .size(BUBBLE_SLOT_SIZE, BUBBLE_SLOT_SIZE)
        .min_w(BUBBLE_SLOT_SIZE)
        .min_h(BUBBLE_SLOT_SIZE)
        .center()
        .child(collar);

    // Quadrant 1 (Bottom-Right): Bridge account brand badge
    if let Some(ref bridge) = item.bridge {
        let bc = pal.bridge_account_color(bridge, item.bridge_account.as_ref());
        let brand_ic = icons::bridge_icon(bridge);
        bubble_box = bubble_box.child(
            el().pin(None, None, Some(1.0), Some(1.0))
                .size(17.0, 17.0)
                .min_w(17.0)
                .min_h(17.0)
                .center()
                .radius(8.5)
                .fill(bc)
                .border(2.0, pal.bg_elevated)
                .child(ui_icon(brand_ic, 10.5, pal.on_accent())),
        );
    }

    // Quadrant 2 (Top-Right): Unread / Highlight pill
    if is_unread_loud {
        let badge_txt = if has_highlight && item.unread_highlights > 0 {
            format!("@{}", format_badge_count(item.unread_highlights))
        } else if item.unread_count > 0 {
            format_badge_count(item.unread_count)
        } else {
            "•".to_owned()
        };
        bubble_box = bubble_box.child(
            el().key(format!("bb-unread-{}", item.room_id))
                .pin(None, Some(0.0), Some(0.0), None)
                .min_w(19.0)
                .h(18.0)
                .px(5.0)
                .center()
                .radius(9.0)
                .fill(unread_color)
                .border(1.5, pal.bg_elevated)
                .transition(
                    Transition::scale(0.65)
                        .allow_small_scale()
                        .combined(Transition::opacity()),
                )
                .transition_motion(motion::POP, motion::SNAP_EXIT)
                .child(
                    text(badge_txt)
                        .font(mono_style(10.0, 800.0))
                        .color(pal.on_accent()),
                ),
        );
    }

    // Quadrant 3 (Top-Left): Hover-only `×` unbubble chip (no `.hover_alone()` so it stays
    // solid and clickable when the cursor moves onto it!).
    bubble_box = bubble_box.child(
        el().key(format!("bb-close-{}", item.room_id))
            .pin(Some(-2.0), Some(-2.0), None, None)
            .size(20.0, 20.0)
            .center()
            .radius(10.0)
            .fill(pal.bg_elevated)
            .hover_fill(pal.red)
            .border(1.0, pal.border_strong)
            .group_opacity(0.0, 1.0)
            .cursor(Cursor::Pointer)
            .hit()
            .on_press(move |rs: &mut BubbleRailState| {
                if let Some(ref main) = rs.main_handle {
                    let rid = rid_unpin.clone();
                    main.update(move |st, tx| {
                        st.unbubble_room(&rid, Some(tx));
                    });
                }
            })
            .child(ui_icon(&icons::X, 11.0, pal.fg)),
    );

    // Quadrant 4 (Bottom-Center): Animated typing pill (mounted ONLY while actively typing)
    if item.is_typing {
        bubble_box = bubble_box.child(
            el().key(format!("bb-typing-{}", item.room_id))
                .pin(Some(14.0), None, None, Some(0.0))
                .size(26.0, 13.0)
                .center()
                .radius(6.5)
                .fill(pal.bg_elevated)
                .border(1.0, pal.tint(pal.blue, 0.55))
                .child(
                    el().size(20.0, 13.0).dot_cycle(DotCycle {
                        view: 20.0,
                        color: pal.blue,
                        fps: 15.0,
                        dots: TYPING_DOTS,
                        essential: false,
                    }),
                ),
        );
    }

    let lane = el()
        .w(RAIL_BUBBLE_LANE_W)
        .center()
        .child(bubble_box);

    // Companion inward element: either an active Live Peek Pill OR hover-only Name Pill.
    let companion = if let Some(ref peek) = item.peek {
        Some(build_peek_pill(peek, &item.clean_name, slot_idx, is_right, pal))
    } else if !s.snap.any_card_open && !s.dragging {
        let name_pill = glass_panel(
            el().h(26.0)
                .px(9.0)
                .max_w(180.0)
                .center_y()
                .child(
                    text(&item.clean_name)
                        .font(ui_style(12.5, 600.0))
                        .color(pal.fg)
                        .truncate(),
                ),
            pal,
            pal.radii.control,
            pal.tint(pal.bg_elevated, 0.96),
        )
        .shadow(
            4.0,
            14.0,
            pal.tint(Color::BLACK, if pal.dark { 0.40 } else { 0.14 }),
        )
        .group_opacity(0.0, 1.0);
        Some(name_pill)
    } else {
        None
    };

    let mut slot_row = row()
        .key(format!("bb-slot-{}", item.room_id))
        .gap(8.0)
        .center_y()
        .hover_group()
        .frame_motion(motion::REFLOW)
        .transition(
            Transition::scale(0.72)
                .allow_small_scale()
                .combined(Transition::offset(edge_sign * 16.0, 0.0))
                .combined(Transition::opacity()),
        )
        .transition_motion(motion::POP, motion::SNAP_EXIT);

    if is_right {
        if let Some(comp) = companion {
            slot_row = slot_row.child(comp);
        }
        slot_row = slot_row.child(lane);
    } else {
        slot_row = slot_row.child(lane);
        if let Some(comp) = companion {
            slot_row = slot_row.child(comp);
        }
    }

    slot_row
}
