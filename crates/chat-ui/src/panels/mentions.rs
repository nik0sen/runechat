// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::drawer_header;


use rune::{
    El,
    ScrollSpec, Tx, col, el, row,
    text,
};
use rune_kit::{Kit, ScrollBar, Spinner};

use crate::state::UiState;
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_META, TYPE_SUB, ui_style,
};


pub fn build_mentions_panel(s: &UiState, pal: &Palette, kit: &Kit) -> El {
    let mut list = col()
        .key("mentions-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(10.0)
        .py(8.0)
        .gap(6.0)
        .scroll(ScrollSpec::default());

    if s.chat.mentions.loading {
        list = list.child(
            row()
                .w_full()
                .py(20.0)
                .gap(8.0)
                .center()
                .child(Spinner::new().size(13.0).color(pal.accent).build(kit))
                .child(text("Loading mentions…").font(TYPE_META).color(pal.fg_muted)),
        );
    } else if s.chat.mentions.hits.is_empty() {
        list = list.child(
            el().w_full()
                .py(20.0)
                .center()
                .child(text("No recent mentions").font(TYPE_SUB).color(pal.fg_muted)),
        );
    }

    for hit in &s.chat.mentions.hits {
        let rid = hit.room_id.clone();
        let eid = hit.event_id.clone();
        list = list.child(
            col()
                .key(format!("mhit-{}", hit.event_id))
                .w_full()
                .padding(9.0)
                .gap(4.0)
                .radius(pal.radii.card)
                .fill(pal.bg_mid)
                .hover_fill(pal.bg_elevated)
                .border(1.0, pal.border_subtle)
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    st.select_room_and_jump(&rid, &eid, tx);
                })
                .child(
                    row()
                        .w_full()
                        .min_w(0.0)
                        .gap(6.0)
                        .center_y()
                        .child(
                            text(&hit.room_name)
                                .font(TYPE_META)
                                .color(pal.purple)
                                .truncate()
                                .grow(1.0)
                                .min_w(0.0),
                        )
                        .child(text(&hit.time_label).font(TYPE_BADGE).color(pal.fg_muted)),
                )
                .child(
                    text(&hit.sender_name)
                        .font(ui_style(12.0, 650.0))
                        .color(pal.sender_color(&hit.sender_name)),
                )
                .child(
                    text(&hit.body)
                        .font(TYPE_SUB)
                        .color(pal.fg_mid)
                        .wrap_anywhere(),
                ),
        );
    }

    col()
        .key("mentions-panel")
        .w(340.0)
        .h_full()
        .min_h(0.0)
        .fill(pal.bg_sidebar)
        .border_sides([0.0, 0.0, 0.0, 1.0], pal.border_subtle)
        .child(drawer_header("Mentions & Activity", pal, |st| {
            st.close_right_drawer();
        }))
        .child(list.scroll_bar(kit))
}

