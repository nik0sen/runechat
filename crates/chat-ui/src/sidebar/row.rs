// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::{build_avatar, format_badge_count};


use chat_state::{
    BridgeKind, SidebarRoomRow, strip_bridge_suffix,
};
use rune::tok::motion;
use rune::{
    Color, El, Shadow, Transition, Tx, col, el, row, text,
};

use crate::icons::{self, ui_icon};
use crate::state::{
    ActiveModal, UiState,
};
use crate::theme::{
    Palette, TYPE_META, TYPE_SUB, mono_style, ui_style,
};


pub(super) fn build_room_row(
    s: &UiState,
    r: &SidebarRoomRow,
    selected: bool,
    is_grouped: bool,
    compact_sidebar: bool,
    pal: &Palette,
) -> El {
    let rid = r.room_id.clone();
    let rid_ctx = r.room_id.clone();
    let clean_name = strip_bridge_suffix(&r.name, r.bridge.as_ref());
    let av_size = if compact_sidebar { 32.0 } else { 36.0 };
    let av_box = av_size + 2.0;

    let base_avatar = build_avatar(
        s,
        r.avatar_mxc.as_deref(),
        clean_name,
        &r.room_id,
        av_size,
        pal,
    );

    // Pin a razor-sharp circular vector bridge mark to the bottom-right of bridged avatars
    let avatar = if let Some(bridge) = r.bridge.as_ref() {
        let bc = pal.bridge_account_color(bridge, r.bridge_account.as_ref());
        let brand_ic = match bridge {
            BridgeKind::WhatsApp => &icons::BRAND_WHATSAPP,
            BridgeKind::Telegram => &icons::BRAND_TELEGRAM,
            BridgeKind::Signal => &icons::BRAND_SIGNAL,
            _ => &icons::BRAND_BRIDGE,
        };
        let badge_tip = match r.bridge_account.as_ref().filter(|a| a.account_count > 1) {
            Some(acc) => format!("{} · {}", bridge.label(), acc.label),
            None => bridge.label().to_owned(),
        };
        let badge_sz = if compact_sidebar { 14.0 } else { 16.0 };
        el().size(av_box, av_box)
            .min_w(av_box)
            .min_h(av_box)
            .max_w(av_box)
            .max_h(av_box)
            .center()
            .child(base_avatar)
            .child(
                el().pin(None, None, Some(0.0), Some(0.0))
                    .size(badge_sz, badge_sz)
                    .min_w(badge_sz)
                    .min_h(badge_sz)
                    .max_w(badge_sz)
                    .max_h(badge_sz)
                    .center()
                    .radius(badge_sz / 2.0)
                    .fill(bc)
                    .border(1.5, if selected { pal.bg_mid } else { pal.bg_sidebar })
                    .help(badge_tip)
                    .child(ui_icon(
                        brand_ic,
                        if compact_sidebar { 8.5 } else { 10.0 },
                        pal.on_accent(),
                    )),
            )
    } else {
        el().size(av_box, av_box)
            .min_w(av_box)
            .min_h(av_box)
            .max_w(av_box)
            .max_h(av_box)
            .center()
            .child(base_avatar)
    };

    let has_highlight = r.unread_highlights > 0 && !r.is_muted;
    let numeric_unread = r
        .unread_highlights
        .max(r.unread_notifications)
        .max(r.unread_messages)
        .max(0);
    // Explicit `marked_unread` ALWAYS displays loudly (even on muted or selected rooms);
    // automatic unread counters display loudly on non-muted rooms.
    let is_unread_loud = r.has_badge_unread();
    let unread_accent = if has_highlight { pal.red } else { pal.accent };

    let name_color = if selected || is_unread_loud {
        pal.fg
    } else if r.is_muted || r.is_low_priority {
        pal.fg_muted
    } else {
        pal.fg_mid
    };
    let name_font = if is_unread_loud {
        ui_style(13.5, 750.0)
    } else if selected {
        ui_style(13.5, 650.0)
    } else if r.is_muted || r.is_low_priority {
        ui_style(13.5, 500.0)
    } else {
        ui_style(13.5, 550.0)
    };

    let mut top_line = row().w_full().min_w(0.0).gap(5.0).center_y();
    // Only show inline star when not already inside the grouped Favourites section
    if r.is_favourite && !is_grouped {
        top_line = top_line.child(ui_icon(&icons::STAR_FILLED, 11.0, pal.yellow));
    }
    top_line = top_line.child(
        text(clean_name)
            .font(name_font)
            .color(name_color)
            .truncate()
            .help_when_truncated(clean_name)
            .grow(1.0)
            .min_w(0.0),
    );

    if s.is_room_bubbled(&r.room_id) {
        top_line = top_line.child(
            el().help("Floating bubble active")
                .child(ui_icon(&icons::PICTURE_IN_PICTURE_2, 11.5, pal.accent2)),
        );
    }

    if !r.time_label.is_empty() {
        let (time_font, time_color) = if is_unread_loud && (!selected || r.marked_unread) {
            (mono_style(11.0, 700.0), unread_accent)
        } else {
            (TYPE_META, pal.fg_muted)
        };
        top_line = top_line.child(text(&r.time_label).font(time_font).color(time_color));
    }

    let draft_line = r
        .draft_preview
        .as_deref()
        .map(|d| format!("Draft: {d}"));
    let show_reaction_preview =
        r.typing_text.is_none() && draft_line.is_none() && r.preview_reaction.is_some();
    let reaction_sub_line = if show_reaction_preview {
        r.preview_reaction.as_ref().map(|rxn| {
            let quoted = rxn
                .target_preview
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(r.preview.as_str());
            if let Some(who) = rxn.sender_name.as_deref() {
                if quoted.is_empty() {
                    format!("{who} reacted")
                } else {
                    format!("{who} · “{quoted}”")
                }
            } else if !rxn.from_other {
                if quoted.is_empty() {
                    "You reacted".to_owned()
                } else {
                    format!("You · “{quoted}”")
                }
            } else if quoted.is_empty() {
                "Reacted".to_owned()
            } else {
                format!("“{quoted}”")
            }
        })
    } else {
        None
    };

    let (sub_text, sub_color, sub_font) = if let Some(typing) = &r.typing_text {
        (typing.as_str(), pal.blue, TYPE_SUB)
    } else if let Some(dl) = draft_line.as_deref() {
        (dl, pal.accent, TYPE_SUB)
    } else if let Some(rl) = reaction_sub_line.as_deref() {
        let rxn_from_other = r.preview_reaction.as_ref().is_some_and(|x| x.from_other);
        if (is_unread_loud && (!selected || r.marked_unread)) || (rxn_from_other && !r.is_muted) {
            (rl, pal.fg_mid, ui_style(12.0, 500.0))
        } else {
            (rl, pal.fg_muted, TYPE_SUB)
        }
    } else if !r.preview.is_empty() {
        if is_unread_loud && (!selected || r.marked_unread) {
            (r.preview.as_str(), pal.fg_mid, ui_style(12.0, 550.0))
        } else {
            (r.preview.as_str(), pal.fg_muted, TYPE_SUB)
        }
    } else {
        ("No messages yet", pal.fg_muted, TYPE_SUB)
    };

    let mut bottom_line = row().w_full().min_w(0.0).gap(5.5).center_y();
    if show_reaction_preview
        && let Some(rxn) = &r.preview_reaction
    {
        let pill_fill = if rxn.from_other {
            pal.tint(pal.accent, if pal.dark { 0.16 } else { 0.18 })
        } else {
            pal.bg_elevated
        };
        let pill_border = if rxn.from_other {
            pal.tint(pal.accent, if pal.dark { 0.36 } else { 0.42 })
        } else {
            pal.border_subtle
        };
        let tip = if let Some(who) = rxn.sender_name.as_deref() {
            format!("{who} reacted {}", rxn.emoji)
        } else if rxn.from_other {
            format!("Reacted {}", rxn.emoji)
        } else {
            format!("You reacted {}", rxn.emoji)
        };
        let is_short_emoji = rxn.emoji.chars().count() <= 4;
        let mut rxn_pill = el()
            .key(format!("rxn-preview-{}", r.room_id))
            .center()
            .radius(9.5)
            .fill(pill_fill)
            .border(1.0, pill_border)
            .transition(Transition::scale(0.68).combined(Transition::opacity()))
            .transition_motion(motion::POP, motion::SNAP_EXIT)
            .help(tip)
            .child(
                // Optical center offset for color emoji glyph metrics (descender + trailing sidebearing)
                el().pt(1.6)
                    .pl(0.8)
                    .child(text(&rxn.emoji).font(ui_style(10.5, 500.0)).color(pal.fg)),
            );
        rxn_pill = if is_short_emoji {
            rxn_pill.size(19.0, 19.0).min_w(19.0).min_h(19.0)
        } else {
            rxn_pill.h(19.0).min_w(19.0).px(5.0)
        };
        bottom_line = bottom_line.child(rxn_pill);
    }
    bottom_line = bottom_line.child(
        text(sub_text)
            .font(sub_font)
            .color(sub_color)
            .truncate()
            .grow(1.0)
            .min_w(0.0),
    );

    if r.is_muted {
        bottom_line = bottom_line.child(ui_icon(&icons::BELL_OFF, 12.0, pal.fg_muted));
    }

    if has_highlight {
        let label = if compact_sidebar {
            format_badge_count(r.unread_highlights)
        } else {
            format!("@{}", format_badge_count(r.unread_highlights))
        };
        bottom_line = bottom_line.child(
            el().key(format!("ubadge-{}", r.room_id))
                .min_w(19.0)
                .h(18.0)
                .px(5.5)
                .center()
                .radius(9.0)
                .fill(pal.red)
                .transition(Transition::scale(0.72).combined(Transition::opacity()))
                .transition_motion(motion::POP, motion::SNAP_EXIT)
                .child(
                    text(label)
                        .font(mono_style(10.0, 800.0))
                        .color(pal.on_accent()),
                ),
        );
    } else if is_unread_loud && numeric_unread > 0 {
        bottom_line = bottom_line.child(
            el().key(format!("ubadge-{}", r.room_id))
                .min_w(19.0)
                .h(18.0)
                .px(5.5)
                .center()
                .radius(9.0)
                .fill(pal.accent)
                .transition(Transition::scale(0.72).combined(Transition::opacity()))
                .transition_motion(motion::POP, motion::SNAP_EXIT)
                .child(
                    text(format_badge_count(numeric_unread))
                        .font(mono_style(10.0, 800.0))
                        .color(pal.on_accent()),
                ),
        );
    } else if r.marked_unread {
        // Explicitly marked unread with 0 numeric count (always visible even when muted/selected)
        bottom_line = bottom_line.child(
            el().key(format!("ubadge-{}", r.room_id))
                .h(18.0)
                .px(6.0)
                .center()
                .radius(9.0)
                .fill(pal.accent)
                .transition(Transition::scale(0.72).combined(Transition::opacity()))
                .transition_motion(motion::POP, motion::SNAP_EXIT)
                .child(
                    text("NEW")
                        .font(mono_style(9.0, 800.0))
                        .color(pal.on_accent()),
                ),
        );
    } else if r.is_muted && numeric_unread > 0 {
        // Truly muted room with passive unread messages: calm muted count pill
        bottom_line = bottom_line.child(
            el().key(format!("ubadge-{}", r.room_id))
                .min_w(18.0)
                .h(17.0)
                .px(5.0)
                .center()
                .radius(8.5)
                .fill(pal.bg_elevated)
                .transition(Transition::scale(0.78).combined(Transition::opacity()))
                .transition_motion(motion::SNAP, motion::SNAP_EXIT)
                .child(
                    text(format_badge_count(numeric_unread))
                        .font(mono_style(9.5, 700.0))
                        .color(pal.fg_muted),
                ),
        );
    }

    let sel_accent = if r.marked_unread || is_unread_loud {
        unread_accent
    } else {
        pal.accent
    };
    let (row_fill, row_hover, top_rim, bottom_rim) = if selected {
        (
            pal.tint(pal.bg_mid, 0.96),
            pal.bg_mid,
            if r.marked_unread {
                pal.tint(pal.accent, 0.52)
            } else if pal.dark {
                pal.tint(pal.fg, 0.14)
            } else {
                pal.border_strong
            },
            if r.marked_unread {
                pal.tint(pal.accent, 0.22)
            } else if pal.dark {
                pal.tint(pal.fg, 0.04)
            } else {
                pal.border_subtle
            },
        )
    } else if is_unread_loud {
        (
            pal.tint(unread_accent, if pal.dark { 0.085 } else { 0.10 }),
            pal.tint(unread_accent, if pal.dark { 0.15 } else { 0.17 }),
            pal.tint(unread_accent, 0.34),
            pal.tint(unread_accent, 0.14),
        )
    } else {
        (
            Color::TRANSPARENT,
            pal.tint(pal.bg_mid, 0.78),
            Color::TRANSPARENT,
            Color::TRANSPARENT,
        )
    };

    let mut item = row()
        .w_full()
        .h(52.0)
        .px(if compact_sidebar { 6.0 } else { 9.0 })
        .gap(if compact_sidebar { 7.0 } else { 10.0 })
        .center_y()
        .radius(pal.radii.card)
        .fill(row_fill)
        .hover_fill(row_hover)
        .border_gradient(1.0, top_rim, bottom_rim)
        .press_scale(0.982)
        .motion(motion::SNAP)
        .on_press(move |st: &mut UiState, tx: &mut Tx| {
            st.select_room(&rid, tx);
        })
        .on_secondary_press(move |st: &mut UiState, press, _tx: &mut Tx| {
            st.context_anchor = Some([press.x, press.y]);
            st.active_modal = Some(ActiveModal::RoomMenu {
                room_id: rid_ctx.clone(),
            });
        })
        .child(avatar)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(top_line)
                .child(bottom_line),
        );

    if pal.radii.card > 0.0 {
        item = item.continuous_corners();
    }

    if selected {
        // Subtle top-lit specular glass sheen + gliding left accent pill matching the spaces rail
        item = item
            .gradient(
                pal.tint(sel_accent, if pal.dark { 0.085 } else { 0.07 }),
                Color::TRANSPARENT,
            )
            .box_shadow(Shadow {
                x: 0.0,
                y: 1.0,
                blur: 0.0,
                spread: 0.0,
                color: pal.tint(pal.fg, if pal.dark { 0.06 } else { 0.45 }),
                inset: true,
            })
            .child(
                el().pin(Some(1.0), Some(9.0), None, Some(9.0))
                    .w(3.0)
                    .radius(2.0)
                    .fill(sel_accent)
                    .matched("active-room-pill")
                    .matched_in_place()
                    .matched_motion(motion::SNAP),
            );
    } else if is_unread_loud {
        // Crisp unread status edge bar (dissolves cleanly when marked read)
        item = item.child(
            el().key(format!("upill-{}", r.room_id))
                .pin(Some(1.0), Some(13.0), None, Some(13.0))
                .w(2.5)
                .radius(1.5)
                .fill(unread_accent)
                .transition(Transition::scale(0.55).combined(Transition::opacity()))
                .transition_motion(motion::POP, motion::SNAP_EXIT),
        );
    }

    // Outer vertical gutter + REFLOW frame motion so reordering on read/unread glides smoothly
    el().w_full()
        .py(2.5)
        .frame_motion(motion::REFLOW)
        .child(item)
}

