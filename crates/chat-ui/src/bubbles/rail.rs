// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use chat_state::{BridgeKind, initials_for};
use rune::tok::motion;
use rune::{
    Color, Cursor, Cycle, Cx, DotCycle, DotCycleDot, Drag, El, Phase, SurfaceFit, Transition, Tx, col, el, row, text,
};

use super::{
    BUBBLE_SLOT_GAP, BUBBLE_SLOT_SIZE, DRAG_START_THRESHOLD, EDGE_FLIP_THRESHOLD, RAIL_BUBBLE_LANE_W, BubbleEdge, BubbleItemSnapshot, BubbleRailState, compute_rail_top_y, rail_stack_height,
};
use crate::icons::{self, ui_icon};
use crate::sidebar::format_badge_count;
use crate::theme::{Palette, glass_panel, mono_style, ui_style};

const TYPING_STOPS_0: &[(f32, f32)] = &[(0.0, 1.0), (0.35, 0.3), (0.7, 0.3), (1.0, 1.0)];

use super::peek::{build_overflow_slot, build_peek_pill};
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

pub(super) fn rail_view(s: &BubbleRailState, cx: &mut Cx<BubbleRailState>) -> El {
    let pal = s.snap.theme.palette();
    let (_, vp_h) = cx.window_size();
    let vh = if vp_h > 100.0 { vp_h } else { s.viewport_h };
    let total_pinned = s.snap.items.len() + s.snap.overflow_items.len();

    if total_pinned == 0 {
        return el().w_full().h_full();
    }

    let is_right = s.snap.edge == BubbleEdge::Right;
    let rail_top = if s.dragging {
        s.drag_live_top_y
    } else {
        compute_rail_top_y(vh, s.snap.rail_y_ratio, total_pinned)
    };

    let mut root = el()
        .key("bubble-rail-root")
        .w_full()
        .h_full()
        .on_layout(|rs: &mut BubbleRailState, rect| {
            if rect[3] > 100.0 && (rs.viewport_h - rect[3]).abs() > 1.5 {
                rs.viewport_h = rect[3];
                let new_vh = rect[3];
                if let Some(ref main) = rs.main_handle {
                    main.update(move |st, _| {
                        st.bubbles.viewport_h = new_vh;
                    });
                }
            }
        });

    // Subtle drag-to-flip magnetic cue while dragging inward past threshold.
    if s.dragging && s.drag_flip_preview {
        let target_label = match s.snap.edge {
            BubbleEdge::Right => "Release to dock Left",
            BubbleEdge::Left => "Release to dock Right",
        };
        let cue_icon = match s.snap.edge {
            BubbleEdge::Right => &icons::CHEVRON_LEFT,
            BubbleEdge::Left => &icons::CHEVRON_RIGHT,
        };
        let cue = glass_panel(
            row()
                .px(11.0)
                .py(7.0)
                .gap(6.0)
                .center_y()
                .child(ui_icon(cue_icon, 13.0, pal.accent))
                .child(text(target_label).font(ui_style(12.0, 650.0)).color(pal.fg)),
            &pal,
            pal.radii.pill,
            pal.tint(pal.bg_elevated, 0.96),
        )
        .shadow(
            6.0,
            18.0,
            pal.tint(Color::BLACK, if pal.dark { 0.45 } else { 0.18 }),
        );
        let cue_top = (rail_top + 14.0).clamp(16.0, (vh - 52.0).max(16.0));
        root = root.child(
            el().key("bubble-flip-cue")
                .pin(
                    if is_right { Some(16.0) } else { None },
                    Some(cue_top),
                    if is_right { None } else { Some(16.0) },
                    None,
                )
                .child(cue),
        );
    }

    // Build vertical bubble rows anchored at `rail_top` on the chosen edge.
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
            vh,
            total_pinned,
            &pal,
        ));
    }

    // Optional "+N" overflow capsule when > MAX_VISIBLE_BUBBLES are pinned.
    if !s.snap.overflow_items.is_empty() {
        stack = stack.child(build_overflow_slot(s, is_right, &pal));
    }

    root = root.child(
        el().key("bubble-rail-stack")
            .pin(
                if is_right { None } else { Some(0.0) },
                Some(rail_top),
                if is_right { Some(0.0) } else { None },
                None,
            )
            .child(stack),
    );

    root
}

fn build_bubble_slot(
    s: &BubbleRailState,
    item: &BubbleItemSnapshot,
    slot_idx: usize,
    is_right: bool,
    viewport_h: f32,
    total_pinned: usize,
    pal: &Palette,
) -> El {
    let edge_sign = if is_right { 1.0 } else { -1.0 };
    let has_highlight = item.unread_highlights > 0 && !item.is_muted;
    let is_unread_loud = item.marked_unread || (item.unread_count > 0 && !item.is_muted);
    let unread_color = if has_highlight { pal.red } else { pal.accent };

    // 46pt circular avatar inside a 50pt dual-contrast collar.
    let avatar_el = build_overlay_avatar(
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

    let mut collar = el()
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
        .child(avatar_el);

    if item.is_expanded {
        collar = collar.shadow(0.0, 10.0, pal.tint(pal.accent, 0.35));
    }

    let rid_drag = item.room_id.clone();
    let rid_menu = item.room_id.clone();
    let rid_mid = item.room_id.clone();
    let rid_unpin = item.room_id.clone();

    let mut bubble_box = el()
        .key(format!("bb-disc-{}", item.room_id))
        .size(BUBBLE_SLOT_SIZE, BUBBLE_SLOT_SIZE)
        .min_w(BUBBLE_SLOT_SIZE)
        .min_h(BUBBLE_SLOT_SIZE)
        .center()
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
            match drag.phase {
                Phase::Down => {
                    let cur_top = compute_rail_top_y(
                        viewport_h,
                        rs.snap.rail_y_ratio,
                        total_pinned,
                    );
                    drag.data = cur_top;
                    rs.dragging = false;
                    rs.drag_start_top_y = cur_top;
                    rs.drag_live_top_y = cur_top;
                    rs.drag_flip_preview = false;
                }
                Phase::Move => {
                    let dist = drag.dx.hypot(drag.dy);
                    if !rs.dragging && dist > DRAG_START_THRESHOLD {
                        rs.dragging = true;
                        if rs.snap.any_card_open
                            && let Some(ref main) = rs.main_handle
                        {
                            main.update(|st, _| st.collapse_bubble_card());
                        }
                    }
                    if rs.dragging {
                        let stack_h = rail_stack_height(total_pinned);
                        let min_y = 18.0;
                        let max_y = (viewport_h - stack_h - 18.0).max(min_y);
                        rs.drag_live_top_y = (drag.data + drag.dy).clamp(min_y, max_y).round();
                        let inward = match rs.snap.edge {
                            BubbleEdge::Right => -drag.dx,
                            BubbleEdge::Left => drag.dx,
                        };
                        rs.drag_flip_preview = inward > EDGE_FLIP_THRESHOLD;
                    }
                }
                Phase::Up => {
                    let was_dragging = rs.dragging;
                    let flip = rs.drag_flip_preview;
                    let live_y = rs.drag_live_top_y;
                    rs.dragging = false;
                    rs.drag_flip_preview = false;
                    if drag.cancelled() {
                        return;
                    }
                    if was_dragging {
                        let stack_h = rail_stack_height(total_pinned);
                        let min_y = 18.0;
                        let max_y = (viewport_h - stack_h - 18.0).max(min_y);
                        let span = (max_y - min_y).max(1.0);
                        let ratio = ((live_y - min_y) / span).clamp(0.0, 1.0);
                        if let Some(ref main) = rs.main_handle {
                            main.update(move |st, _| {
                                st.commit_bubble_drag(ratio, flip);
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
        .child(collar);

    // Quadrant 1 (Bottom-Right): Bridge account brand badge
    if let Some(ref bridge) = item.bridge {
        let bc = pal.bridge_account_color(bridge, item.bridge_account.as_ref());
        let brand_ic = match bridge {
            BridgeKind::WhatsApp => &icons::BRAND_WHATSAPP,
            BridgeKind::Telegram => &icons::BRAND_TELEGRAM,
            BridgeKind::Signal => &icons::BRAND_SIGNAL,
            _ => &icons::BRAND_BRIDGE,
        };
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

    // Quadrant 3 (Top-Left): Hover-only `×` unbubble chip
    bubble_box = bubble_box.child(
        el().key(format!("bb-close-{}", item.room_id))
            .pin(Some(0.0), Some(0.0), None, None)
            .size(18.0, 18.0)
            .center()
            .radius(9.0)
            .fill(pal.bg_elevated)
            .hover_fill(pal.red)
            .border(1.0, pal.border_strong)
            .group_opacity(0.0, 1.0)
            .hover_alone()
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
            .child(ui_icon(&icons::X, 10.0, pal.fg)),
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


pub(super) fn build_overlay_avatar(
    img: Option<&rune::Image>,
    name: &str,
    seed: &str,
    size: f32,
    pal: &Palette,
) -> El {
    let r = size * 0.5;
    if let Some(im) = img
        && im.error().is_none()
    {
        return el()
            .size(size, size)
            .min_w(size)
            .min_h(size)
            .max_w(size)
            .max_h(size)
            .radius(r)
            .clip_corners([r; 4])
            .fill(pal.bg_mid)
            .pixels_fit(im.pixels(), SurfaceFit::Fill);
    }
    let bg = pal.sender_color(seed);
    el().size(size, size)
        .min_w(size)
        .min_h(size)
        .max_w(size)
        .max_h(size)
        .center()
        .radius(r)
        .fill(pal.tint(bg, 0.22))
        .border(1.0, pal.tint(bg, 0.45))
        .child(
            text(initials_for(name))
                .font(ui_style((size * 0.36).max(8.5), 700.0))
                .color(bg),
        )
}
