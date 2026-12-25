// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use rune::tok::motion;
use rune::{
    Color, Cursor, El, Transition, Vec2, col, el,
    row, text,
};

use super::card::jump_to_main_window;
use super::{
    CARD_SHADOW_BLEED, MENU_HEIGHT, MENU_WIDTH, BubbleCardState, BubbleEdge, BubbleMenuSnapshot,
};
use crate::icons::{self, ui_icon};
use crate::sidebar::build_avatar_from_image;
use crate::state::UiAction;
use crate::theme::{Palette, TYPE_SUB, glass_panel, ui_style};

pub(super) fn build_context_menu(
    s: &BubbleCardState,
    menu: &BubbleMenuSnapshot,
    pal: &Palette,
) -> El {
    let is_right = s.edge == BubbleEdge::Right;
    let edge_x = if is_right { 1.0 } else { 0.0 };

    let rid_open = menu.room_id.clone();
    let rid_read = menu.room_id.clone();
    let rid_mute = menu.room_id.clone();
    let rid_unpin = menu.room_id.clone();
    let is_unread = menu.is_unread;
    let is_muted = menu.is_muted;
    let next_edge = menu.edge.opposite();

    let mut content = col()
        .w(MENU_WIDTH)
        .h(MENU_HEIGHT)
        .padding(8.0)
        .gap(3.0)
        .child(
            row()
                .w_full()
                .px(6.0)
                .py(5.0)
                .gap(8.0)
                .center_y()
                .child(build_avatar_from_image(
                    menu.avatar.as_ref(),
                    &menu.clean_name,
                    &menu.room_id,
                    26.0,
                    pal,
                ))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(1.0)
                        .child(
                            text(&menu.clean_name)
                                .font(ui_style(13.0, 650.0))
                                .color(pal.fg)
                                .truncate(),
                        )
                        .child(
                            text(&menu.kind_label)
                                .font(TYPE_SUB)
                                .color(pal.fg_muted)
                                .truncate(),
                        ),
                ),
        )
        .child(el().w_full().h(1.0).my(2.0).fill(pal.border_subtle))
        .child(ctx_row(
            &icons::MAXIMIZE_2,
            "Open in RuneChat",
            false,
            pal,
            move |cs| {
                jump_to_main_window(cs, rid_open.clone());
            },
        ))
        .child(ctx_row(
            if is_unread {
                &icons::CHECK_CHECK
            } else {
                &icons::MAIL_UNREAD
            },
            if is_unread {
                "Mark as Read"
            } else {
                "Mark as Unread"
            },
            false,
            pal,
            move |cs| {
                if let Some(ref main) = cs.main_handle {
                    let rid = rid_read.clone();
                    main.update(move |st, tx| {
                        st.collapse_bubble_card();
                        if is_unread {
                            st.mark_room_read(&rid, Some(tx));
                        } else {
                            st.set_room_marked_unread(&rid, true, Some(tx));
                        }
                    });
                }
            },
        ))
        .child(ctx_row(
            if is_muted {
                &icons::BELL
            } else {
                &icons::BELL_OFF
            },
            if is_muted { "Unmute Chat" } else { "Mute Chat" },
            false,
            pal,
            move |cs| {
                if let Some(ref main) = cs.main_handle {
                    let rid = rid_mute.clone();
                    main.update(move |st, _| {
                        st.collapse_bubble_card();
                        st.emit(UiAction::ToggleMute {
                            room_id: rid,
                            muted: !is_muted,
                        });
                    });
                }
            },
        ))
        .child(ctx_row(
            match next_edge {
                BubbleEdge::Left => &icons::CHEVRON_LEFT,
                BubbleEdge::Right => &icons::CHEVRON_RIGHT,
            },
            match next_edge {
                BubbleEdge::Left => "Move Rail to Left Edge",
                BubbleEdge::Right => "Move Rail to Right Edge",
            },
            false,
            pal,
            move |cs| {
                if let Some(ref main) = cs.main_handle {
                    main.update(move |st, _| {
                        st.collapse_bubble_card();
                        st.set_bubble_edge(next_edge);
                    });
                }
            },
        ))
        .child(el().w_full().h(1.0).my(2.0).fill(pal.border_subtle))
        .child(ctx_row(
            &icons::PICTURE_IN_PICTURE_OFF,
            "Remove Floating Bubble",
            true,
            pal,
            move |cs| {
                if let Some(ref main) = cs.main_handle {
                    let rid = rid_unpin.clone();
                    main.update(move |st, tx| {
                        st.unbubble_room(&rid, Some(tx));
                    });
                }
            },
        ));

    let shell = glass_panel(content, pal, pal.radii.panel, pal.tint(pal.bg_sidebar, 0.97))
        .key("bubble-context-menu-shell")
        .hit()
        .shadow(
            8.0,
            28.0,
            pal.tint(Color::BLACK, if pal.dark { 0.52 } else { 0.20 }),
        )
        .transition(
            Transition::scale_anchor(0.94, Vec2::new(edge_x, 0.5)).combined(Transition::opacity()),
        )
        .transition_motion(motion::POP, motion::SNAP_EXIT);

    content = el()
        .w_full()
        .h_full()
        .padding(CARD_SHADOW_BLEED)
        .child(shell);
    content
}

fn ctx_row(
    ic: &'static rune::Icon,
    label: &str,
    danger: bool,
    pal: &Palette,
    on_press: impl Fn(&mut BubbleCardState) + 'static,
) -> El {
    let fg = if danger { pal.red } else { pal.fg };
    let ic_col = if danger { pal.red } else { pal.fg_mid };
    row()
        .w_full()
        .h(30.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(pal.radii.control)
        .hover_fill(if danger {
            pal.tint(pal.red, 0.14)
        } else {
            pal.bg_elevated
        })
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(ui_icon(ic, 14.0, ic_col))
        .child(text(label).font(ui_style(12.5, 550.0)).color(fg).truncate())
}
