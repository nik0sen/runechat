// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use rune::tok::motion;
use rune::{
    Color, Cursor, El, Transition, Tx,
    Vec2, col, el, row, text,
};

use super::{
    OVERFLOW_PILL_H, RAIL_BUBBLE_LANE_W, BubblePeekKind,
    BubblePeekSnapshot, BubbleRailState,
};
use crate::icons::{self, ui_icon};
use crate::sidebar::format_badge_count;
use crate::theme::{Palette, TYPE_BADGE, TYPE_META, glass_panel, mono_style, ui_style};

use super::rail::build_overlay_avatar;
pub(super) fn build_peek_pill(
    peek: &BubblePeekSnapshot,
    clean_room_name: &str,
    slot_idx: usize,
    is_right: bool,
    pal: &Palette,
) -> El {
    let edge_sign = if is_right { 1.0 } else { -1.0 };
    let edge_x = if is_right { 1.0 } else { 0.0 };
    let tether_color = if peek.highlight { pal.red } else { pal.accent };

    let rid_click = peek.room_id.clone();
    let rid_dismiss = peek.room_id.clone();
    let rid_dismiss_btn = peek.room_id.clone();
    let rid_hover = peek.room_id.clone();

    let mut header = row().w_full().min_w(0.0).gap(5.0).center_y();
    header = header.child(
        text(clean_room_name)
            .font(ui_style(12.0, 650.0))
            .color(pal.fg)
            .truncate()
            .min_w(0.0),
    );
    if peek.is_group && !peek.sender_name.is_empty() && peek.sender_name != clean_room_name {
        header = header
            .child(text("·").font(TYPE_META).color(pal.fg_muted))
            .child(
                text(&peek.sender_name)
                    .font(ui_style(11.5, 600.0))
                    .color(pal.sender_color(&peek.sender_seed))
                    .truncate()
                    .min_w(0.0),
            );
    }
    header = header.child(el().grow(1.0));
    if peek.burst_count > 1 {
        header = header.child(
            el().px(4.5)
                .py(1.0)
                .radius(pal.radii.pill)
                .fill(pal.tint(tether_color, 0.20))
                .child(
                    text(format!("+{}", peek.burst_count - 1))
                        .font(mono_style(9.5, 750.0))
                        .color(tether_color),
                ),
        );
    }
    if !peek.time_label.is_empty() {
        header = header.child(text(&peek.time_label).font(TYPE_BADGE).color(pal.fg_muted));
    }
    header = header.child(
        el().size(18.0, 18.0)
            .center()
            .radius(9.0)
            .hover_fill(pal.bg_elevated)
            .group_opacity(0.0, 1.0)
            .cursor(Cursor::Pointer)
            .hit()
            .on_press(move |rs: &mut BubbleRailState| {
                if let Some(ref main) = rs.main_handle {
                    let rid = rid_dismiss_btn.clone();
                    main.update(move |st, _| st.dismiss_bubble_peek(&rid));
                }
            })
            .child(ui_icon(&icons::X, 10.5, pal.fg_muted)),
    );

    let body_row = match &peek.kind {
        BubblePeekKind::Text => text(&peek.body)
            .font(ui_style(12.5, 450.0))
            .color(pal.fg_mid)
            .wrap()
            .max_lines(2)
            .w_full(),
        BubblePeekKind::Reaction { emoji } => row()
            .w_full()
            .gap(5.0)
            .center_y()
            .child(text(emoji).font(ui_style(13.0, 500.0)))
            .child(
                text(&peek.body)
                    .font(ui_style(12.5, 450.0))
                    .color(pal.fg_mid)
                    .truncate()
                    .grow(1.0)
                    .min_w(0.0),
            ),
        other => {
            let (ic, col_ic) = match other {
                BubblePeekKind::Image => (&icons::IMAGE, pal.blue),
                BubblePeekKind::Video => (&icons::FILM, pal.purple),
                BubblePeekKind::Audio { .. } => (&icons::MIC, pal.green),
                BubblePeekKind::File => (&icons::FILE_TEXT, pal.orange),
                BubblePeekKind::Location => (&icons::MAP_PIN, pal.red),
                BubblePeekKind::Poll => (&icons::BAR_CHART_2, pal.accent),
                BubblePeekKind::Sticker => (&icons::SPARKLES, pal.yellow),
                BubblePeekKind::Text | BubblePeekKind::Reaction { .. } => (&icons::MESSAGE_SQUARE, pal.fg_muted),
            };
            row()
                .w_full()
                .gap(5.0)
                .center_y()
                .child(ui_icon(ic, 12.5, col_ic))
                .child(
                    text(&peek.body)
                        .font(ui_style(12.5, 450.0))
                        .color(pal.fg_mid)
                        .wrap()
                        .max_lines(2)
                        .grow(1.0)
                        .min_w(0.0),
                )
        }
    };

    let mut content = col()
        .min_w(176.0)
        .max_w(266.0)
        .px(11.0)
        .py(8.0)
        .gap(3.0)
        .child(header)
        .child(body_row);

    // Directional 2.5pt accent tether stripe along the bubble-facing edge.
    let tether_bar = el()
        .pin(
            if is_right { None } else { Some(0.0) },
            Some(8.0),
            if is_right { Some(0.0) } else { None },
            Some(8.0),
        )
        .w(2.5)
        .radius(1.5)
        .fill(tether_color);
    content = content.child(tether_bar);

    glass_panel(content, pal, pal.radii.panel, pal.tint(pal.bg_sidebar, 0.96))
        .key(format!("bb-peek-{}", peek.room_id))
        .hover_group()
        .cursor(Cursor::Pointer)
        .hit()
        .shadow(
            6.0,
            18.0,
            pal.tint(Color::BLACK, if pal.dark { 0.44 } else { 0.16 }),
        )
        .transition(
            Transition::offset(edge_sign * 18.0, 0.0)
                .combined(Transition::scale_anchor(0.96, Vec2::new(edge_x, 0.5)))
                .combined(Transition::opacity()),
        )
        .transition_motion(motion::GLIDE, motion::SNAP_EXIT)
        .on_hover_change(move |rs: &mut BubbleRailState, hovered: bool, _tx: &mut Tx| {
            if let Some(ref main) = rs.main_handle {
                let rid = rid_hover.clone();
                main.update_if(move |st, tx| {
                    st.set_bubble_peek_hovered(&rid, hovered, tx);
                    false
                });
            }
        })
        .on_press(move |rs: &mut BubbleRailState| {
            if let Some(ref main) = rs.main_handle {
                let rid = rid_click.clone();
                main.update(move |st, _| {
                    st.expand_bubble_room(&rid, Some(slot_idx));
                });
            }
        })
        .on_secondary_press(move |rs: &mut BubbleRailState, _pos, _tx| {
            if let Some(ref main) = rs.main_handle {
                let rid = rid_dismiss.clone();
                main.update(move |st, _| st.dismiss_bubble_peek(&rid));
            }
        })
}

pub(super) fn build_overflow_slot(s: &BubbleRailState, is_right: bool, pal: &Palette) -> El {
    let count = s.snap.overflow_items.len();
    let any_unread = s
        .snap
        .overflow_items
        .iter()
        .any(|i| i.marked_unread || (i.unread_count > 0 && !i.is_muted));

    let mut pill = el()
        .key("bb-overflow-pill")
        .w(44.0)
        .h(OVERFLOW_PILL_H)
        .center()
        .radius(15.0)
        .fill(pal.bg_elevated)
        .hover_fill(pal.bg_mid)
        .border(1.0, pal.border_strong)
        .cursor(Cursor::Pointer)
        .hit()
        .shadow(
            4.0,
            12.0,
            pal.tint(Color::BLACK, if pal.dark { 0.42 } else { 0.16 }),
        )
        .on_press(|rs: &mut BubbleRailState| {
            if let Some(ref main) = rs.main_handle {
                main.update(|st, _| {
                    st.bubbles.overflow_open = !st.bubbles.overflow_open;
                    st.bubbles.bump();
                    st.sync_bubble_overlays(true);
                });
            }
        })
        .child(
            text(format!("+{count}"))
                .font(mono_style(11.0, 750.0))
                .color(pal.fg_mid),
        );

    if any_unread {
        pill = pill.child(
            el().pin(None, Some(2.0), Some(3.0), None)
                .size(7.0, 7.0)
                .radius(3.5)
                .fill(pal.accent),
        );
    }

    let lane = el().w(RAIL_BUBBLE_LANE_W).center().child(pill);

    if !s.snap.overflow_open {
        return lane;
    }

    let mut list = col().w(208.0).padding(6.0).gap(2.0);
    for item in &s.snap.overflow_items {
        let rid = item.room_id.clone();
        let unread_loud = item.marked_unread || (item.unread_count > 0 && !item.is_muted);
        let mut r = row()
            .w_full()
            .px(7.0)
            .py(5.0)
            .gap(7.0)
            .center_y()
            .radius(pal.radii.control)
            .hover_fill(pal.bg_elevated)
            .cursor(Cursor::Pointer)
            .hit()
            .on_press(move |rs: &mut BubbleRailState| {
                if let Some(ref main) = rs.main_handle {
                    let rid = rid.clone();
                    main.update(move |st, _| {
                        st.expand_bubble_room(&rid, Some(0));
                    });
                }
            })
            .child(build_overlay_avatar(
                item.avatar.as_ref(),
                &item.clean_name,
                &item.room_id,
                22.0,
                pal,
            ))
            .child(
                text(&item.clean_name)
                    .font(ui_style(12.5, if unread_loud { 700.0 } else { 500.0 }))
                    .color(if unread_loud { pal.fg } else { pal.fg_mid })
                    .truncate()
                    .grow(1.0)
                    .min_w(0.0),
            );
        if unread_loud && item.unread_count > 0 {
            r = r.child(
                el().px(5.0)
                    .py(1.0)
                    .radius(pal.radii.pill)
                    .fill(pal.accent)
                    .child(
                        text(format_badge_count(item.unread_count))
                            .font(mono_style(9.5, 800.0))
                            .color(pal.on_accent()),
                    ),
            );
        }
        list = list.child(r);
    }

    let popover = glass_panel(list, pal, pal.radii.panel, pal.tint(pal.bg_sidebar, 0.97))
        .hit()
        .shadow(
            8.0,
            24.0,
            pal.tint(Color::BLACK, if pal.dark { 0.50 } else { 0.18 }),
        );

    let mut wrap = row().gap(8.0).items_end();
    if is_right {
        wrap = wrap.child(popover).child(lane);
    } else {
        wrap = wrap.child(lane).child(popover);
    }
    wrap
}
