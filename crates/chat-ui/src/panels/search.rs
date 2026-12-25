// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::{drawer_header, scope_chip};


use rune::{
    El,
    ScrollSpec, Tx, col, el, row,
    text, text_input,
};
use rune_kit::{Kit, ScrollBar, Spinner};

use crate::state::{
    UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_BODY, TYPE_META, TYPE_SUB, ui_style,
};


pub fn build_search_panel(s: &UiState, pal: &Palette, kit: &Kit) -> El {
    let scope_room = s.chat.search.scope_current_room;
    let use_server = s.chat.search.use_server;
    let search_field = text_input(&s.search_edit, TYPE_BODY)
        .key("search-input")
        .single_line()
        .grow(1.0)
        .min_w(0.0)
        .color(pal.fg)
        .placeholder(
            if use_server {
                "Search homeserver…"
            } else {
                "Search encrypted local FTS5…"
            },
            pal.fg_muted,
        )
        .caret(pal.accent, pal.tint(pal.accent, 0.25))
        .on_edit(|st: &mut UiState| &mut st.search_edit)
        .on_submit(|st: &mut UiState, _tx: &mut Tx| {
            st.run_search();
        });

    let mut results = col()
        .key("search-results")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(10.0)
        .py(8.0)
        .gap(6.0)
        .scroll(ScrollSpec::default());

    if s.chat.search.loading {
        results = results.child(
            row()
                .w_full()
                .py(18.0)
                .gap(8.0)
                .center()
                .child(Spinner::new().size(13.0).color(pal.accent).build(kit))
                .child(
                    text(if use_server {
                        "Searching homeserver…"
                    } else {
                        "Searching local FTS5 index…"
                    })
                    .font(TYPE_META)
                    .color(pal.fg_muted),
                ),
        );
    } else if s.chat.search.results.is_empty() && !s.chat.search.query.is_empty() {
        results = results.child(
            el().w_full()
                .py(18.0)
                .center()
                .child(text("No matches found").font(TYPE_SUB).color(pal.fg_muted)),
        );
    }

    for hit in &s.chat.search.results {
        let rid = hit.room_id.clone();
        let eid = hit.event_id.clone();
        results = results.child(
            col()
                .key(format!("hit-{}", hit.event_id))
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
                                .color(pal.accent)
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

    if let Some(nb) = s.chat.search.next_batch.clone() {
        let q = s.chat.search.query.clone();
        let rid = if scope_room {
            s.chat.selected_room_id.clone()
        } else {
            None
        };
        results = results.child(
            el().w_full()
                .py(7.0)
                .center()
                .radius(pal.radii.control)
                .fill(pal.bg_mid)
                .hover_fill(pal.bg_elevated)
                .on_press(move |st: &mut UiState| {
                    st.emit(UiAction::SearchMessages {
                        query: q.clone(),
                        room_id: rid.clone(),
                        use_server,
                        next_batch: Some(nb.clone()),
                    });
                })
                .child(text("Load more results").font(TYPE_META).color(pal.accent)),
        );
    }

    col()
        .key("search-panel")
        .w(340.0)
        .h_full()
        .min_h(0.0)
        .fill(pal.bg_sidebar)
        .border_sides([0.0, 0.0, 0.0, 1.0], pal.border_subtle)
        .child(drawer_header("Search Messages", pal, |st| st.close_search()))
        .child(
            col()
                .w_full()
                .px(10.0)
                .py(8.0)
                .gap(7.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], pal.border_subtle)
                .child(
                    row()
                        .w_full()
                        .px(9.0)
                        .py(6.0)
                        .gap(6.0)
                        .center_y()
                        .radius(pal.radii.control)
                        .fill(pal.bg)
                        .border(1.0, pal.border_strong)
                        .focus_within_ring(1.0, 0.0, pal.tint(pal.accent, 0.55))
                        .child(search_field)
                        .child(
                            el().px(8.0)
                                .py(3.0)
                                .radius(pal.radii.micro)
                                .fill(pal.accent)
                                .on_press(|st: &mut UiState| st.run_search())
                                .child(text("Go").font(TYPE_BADGE).color(pal.on_accent())),
                        ),
                )
                .child(
                    row()
                        .gap(5.0)
                        .flex_wrap()
                        .child(scope_chip("All rooms", !scope_room, pal, |st| {
                            st.chat.search.scope_current_room = false;
                            if !st.search_edit.text.trim().is_empty() {
                                st.run_search();
                            }
                        }))
                        .child(scope_chip("This room", scope_room, pal, |st| {
                            st.chat.search.scope_current_room = true;
                            if !st.search_edit.text.trim().is_empty() {
                                st.run_search();
                            }
                        }))
                        .child(scope_chip("Local (E2EE)", !use_server, pal, |st| {
                            st.chat.search.use_server = false;
                            if !st.search_edit.text.trim().is_empty() {
                                st.run_search();
                            }
                        }))
                        .child(scope_chip("Server", use_server, pal, |st| {
                            st.chat.search.use_server = true;
                            if !st.search_edit.text.trim().is_empty() {
                                st.run_search();
                            }
                        })),
                ),
        )
        .child(results.scroll_bar(kit))
}

