// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::rc::Rc;

use chat_state::{MessageKind, format_bytes};
use rune::{
    BackdropBlur, Color, Drag, DragItem, El, FileDialogOptions, Key, KeyEvent, Phase, PlayerState,
    ScrollSpec, Shadow, Spring, SurfaceFit, Transition, Tx, auto_grow, col, el, memo, row, spacer,
    text, text_input,
};
use rune_kit::{Kit, Preview, ScrollBar, Skeleton, Spinner};

use crate::icons::{self, ui_icon};
use crate::sidebar::build_avatar;
use crate::state::{
    ActiveModal, LightboxState, MediaFilter, RoomInfoSection, UiAction, UiState, VideoLightboxState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_BODY, TYPE_META, TYPE_ROOM, TYPE_SUB, TYPE_TITLE, ui_style,
};
use crate::timeline::build_message_row;

pub fn build_thread_panel(s: &UiState, pal: &Palette, kit: &Rc<Kit>) -> El {
    let mut scroll = col()
        .key("thread-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(10.0)
        .py(8.0)
        .gap(4.0)
        .scroll(ScrollSpec::stick_bottom());

    if let Some(nb) = s.chat.thread.next_batch.clone() {
        let rid = s.chat.thread.room_id.clone();
        let root_id = s.chat.thread.root_event_id.clone();
        scroll = scroll.child(
            el().w_full()
                .py(6.0)
                .center()
                .radius(pal.radii.control)
                .fill(pal.bg_mid)
                .hover_fill(pal.bg_elevated)
                .on_press(move |st: &mut UiState| {
                    st.emit(UiAction::LoadMoreThread {
                        room_id: rid.clone(),
                        root_event_id: root_id.clone(),
                        next_batch: nb.clone(),
                    });
                })
                .child(
                    text("Load older thread replies")
                        .font(TYPE_META)
                        .color(pal.blue),
                ),
        );
    }

    if s.chat.thread.loading && s.chat.thread.messages.is_empty() {
        scroll = scroll.child(
            row()
                .w_full()
                .py(20.0)
                .gap(8.0)
                .center()
                .child(Spinner::new().size(13.0).color(pal.accent).build(kit))
                .child(text("Loading thread…").font(TYPE_META).color(pal.fg_muted)),
        );
    }

    let rid = s.chat.thread.room_id.clone();
    let theme_ver = s.theme_ver;
    let compact = s.chat.compact_mode;
    for msg in &s.chat.thread.messages {
        let av_ready = s.is_media_ready(msg.sender_avatar.as_deref(), true);
        let media_ready = s.is_media_ready(msg.media_mxc.as_deref(), false);
        let spoiler_open = s.revealed_spoilers.contains(&msg.event_id);
        let rev = (
            msg.revision,
            theme_ver,
            av_ready,
            media_ready,
            spoiler_open,
            compact,
        );
        scroll = scroll.child(memo(format!("th-row-{}", msg.event_id), rev, || {
            build_message_row(s, &rid, msg, pal, kit, true)
        }));
    }

    let field = text_input(&s.thread_composer_edit, TYPE_BODY)
        .key("thread-composer")
        .w_full()
        .min_w(0.0)
        .color(pal.fg)
        .placeholder("Reply in thread…", pal.fg_muted)
        .caret(pal.accent, pal.tint(pal.accent, 0.25))
        .spellcheck(true)
        .on_edit(|st: &mut UiState| &mut st.thread_composer_edit)
        .on_submit(|st: &mut UiState, tx: &mut Tx| {
            st.send_thread_message(tx);
        });

    let can_send_thread = !s.thread_composer_edit.text.trim().is_empty();
    let composer = row()
        .w_full()
        .px(10.0)
        .py(8.0)
        .gap(6.0)
        .items_end()
        .border_sides([1.0, 0.0, 0.0, 0.0], pal.border_subtle)
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .min_h(30.0)
                .px(8.0)
                .py(4.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(pal.bg)
                .border(1.0, pal.border_subtle)
                .focus_within_ring(1.0, 0.0, pal.tint(pal.accent, 0.55))
                .child(auto_grow(field, 1, 5).grow(1.0).min_w(0.0)),
        )
        .child(
            el().size(30.0, 30.0)
                .center()
                .radius(pal.radii.control)
                .fill(if can_send_thread {
                    pal.accent
                } else {
                    pal.bg_mid
                })
                .hover_fill(if can_send_thread {
                    pal.yellow
                } else {
                    pal.bg_elevated
                })
                .on_press(|st: &mut UiState, tx: &mut Tx| st.send_thread_message(tx))
                .child(ui_icon(
                    &icons::SEND_HORIZONTAL,
                    14.0,
                    if can_send_thread {
                        pal.on_accent()
                    } else {
                        pal.fg_muted
                    },
                )),
        );

    col()
        .key("thread-panel")
        .w(340.0)
        .h_full()
        .min_h(0.0)
        .fill(pal.bg_sidebar)
        .border_sides([0.0, 0.0, 0.0, 1.0], pal.border_subtle)
        .child(drawer_header("Thread", pal, |st| st.close_thread()))
        .child(scroll.scroll_bar(kit))
        .child(composer)
}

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

pub fn build_room_info_panel(s: &UiState, pal: &Palette, kit: &Kit) -> El {
    let Some(room) = s.chat.selected_room() else {
        return el().w(0.0);
    };
    let section = s.room_info_section;
    let tabs = el()
        .w_full()
        .px(10.0)
        .py(8.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border_subtle)
        .child(
            row()
                .w_full()
                .padding(3.0)
                .gap(2.0)
                .radius(pal.radii.control)
                .fill(pal.bg)
                .border(1.0, pal.border_subtle)
                .child(drawer_tab(
                    "Info",
                    None,
                    section == RoomInfoSection::Overview,
                    pal,
                    |st| st.room_info_section = RoomInfoSection::Overview,
                ))
                .child(drawer_tab(
                    "Members",
                    Some(room.members.len()),
                    section == RoomInfoSection::Members,
                    pal,
                    |st| st.room_info_section = RoomInfoSection::Members,
                ))
                .child(drawer_tab(
                    "Media",
                    None,
                    section == RoomInfoSection::Media,
                    pal,
                    |st| {
                        st.room_info_section = RoomInfoSection::Media;
                        st.queue_visible_media();
                    },
                ))
                .child(drawer_tab(
                    "Pins",
                    if room.pinned_event_ids.is_empty() {
                        None
                    } else {
                        Some(room.pinned_event_ids.len())
                    },
                    section == RoomInfoSection::Pinned,
                    pal,
                    |st| {
                        st.room_info_section = RoomInfoSection::Pinned;
                        st.queue_visible_media();
                    },
                )),
        );

    let body = match section {
        RoomInfoSection::Overview => build_room_overview_tab(s, room, pal, kit),
        RoomInfoSection::Members => build_room_members_tab(s, room, pal, kit),
        RoomInfoSection::Media => build_room_media_tab(s, room, pal, kit),
        RoomInfoSection::Pinned => build_room_pinned_tab(s, room, pal, kit),
    };

    col()
        .key("room-info-panel")
        .w(340.0)
        .h_full()
        .min_h(0.0)
        .fill(pal.bg_sidebar)
        .border_sides([0.0, 0.0, 0.0, 1.0], pal.border_subtle)
        .child(drawer_header("Room Info", pal, |st| {
            st.close_right_drawer();
        }))
        .child(tabs)
        .child(body)
}

fn build_room_overview_tab(
    s: &UiState,
    room: &chat_state::RoomState,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let rid = room.meta.room_id.clone();
    let rid_topic = rid.clone();
    let rid_invite = rid.clone();
    let rid_fav = rid.clone();
    let rid_mute = rid.clone();
    let rid_leave = rid.clone();
    let rid_copy = rid.clone();
    let name = room.display_name();
    let name_leave = name.clone();
    let is_fav = room.is_favourite;
    let is_lp = room.is_low_priority;
    let is_muted = room.is_muted;

    let mut content = col()
        .key("room-info-overview")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(12.0)
        .gap(12.0)
        .scroll(ScrollSpec::default())
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(build_avatar(
                    s,
                    room.meta.avatar.as_deref(),
                    &name,
                    &rid,
                    46.0,
                    pal,
                ))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text(&name).font(TYPE_TITLE).color(pal.fg).wrap())
                        .child(
                            text(room.meta.canonical_alias.as_deref().unwrap_or(&rid))
                                .font(TYPE_BADGE)
                                .color(pal.fg_muted)
                                .truncate(),
                        ),
                ),
        );

    // Security & Bridge metadata card
    let mut meta_card = col()
        .w_full()
        .padding(10.0)
        .gap(6.0)
        .radius(pal.radii.card)
        .fill(pal.bg_mid)
        .border(1.0, pal.border_subtle)
        .child(
            row()
                .w_full()
                .child(text("Encryption").font(TYPE_META).color(pal.fg_muted))
                .child(spacer())
                .child(
                    text(if room.meta.is_encrypted() {
                        "E2EE (Megolm AES-SHA2)"
                    } else {
                        "Unencrypted"
                    })
                    .font(TYPE_META)
                    .color(if room.meta.is_encrypted() {
                        pal.green
                    } else {
                        pal.orange
                    }),
                ),
        );
    let room_bridge_acc = s.chat.bridge_account_for_room(&room.meta.room_id);
    let effective_bridge = room
        .bridge
        .as_ref()
        .or_else(|| room_bridge_acc.as_ref().map(|(b, _)| b));
    if let Some(b) = effective_bridge {
        let acc = room_bridge_acc
            .as_ref()
            .filter(|(kb, _)| kb == b)
            .map(|(_, a)| a);
        let bc = pal.bridge_account_color(b, acc);
        let label = match acc.filter(|a| a.account_count > 1) {
            Some(a) => format!("{} · {}", b.label(), a.label),
            None => b.label().to_owned(),
        };
        meta_card = meta_card.child(
            row()
                .w_full()
                .child(text("Bridge").font(TYPE_META).color(pal.fg_muted))
                .child(spacer())
                .child(text(label).font(TYPE_META).color(bc)),
        );
    }
    meta_card = meta_card.child(
        row()
            .w_full()
            .child(text("Events loaded").font(TYPE_META).color(pal.fg_muted))
            .child(spacer())
            .child(
                text(room.projected.len().to_string())
                    .font(TYPE_META)
                    .color(pal.fg),
            ),
    );
    content = content.child(meta_card);

    // Quick toggles
    content = content.child(
        row()
            .w_full()
            .flex_wrap()
            .gap(6.0)
            .child(
                row()
                    .px(9.0)
                    .py(5.0)
                    .gap(5.0)
                    .center_y()
                    .radius(pal.radii.control)
                    .fill(if is_fav {
                        pal.tint(pal.yellow, 0.16)
                    } else {
                        pal.bg_mid
                    })
                    .hover_fill(pal.bg_elevated)
                    .border(
                        1.0,
                        if is_fav {
                            pal.tint(pal.yellow, 0.5)
                        } else {
                            pal.border_subtle
                        },
                    )
                    .on_press(move |st: &mut UiState| {
                        st.emit(UiAction::SetRoomTag {
                            room_id: rid_fav.clone(),
                            favourite: !is_fav,
                            low_priority: false,
                        });
                    })
                    .child(ui_icon(
                        if is_fav {
                            &icons::STAR_FILLED
                        } else {
                            &icons::STAR
                        },
                        13.0,
                        if is_fav { pal.yellow } else { pal.fg_muted },
                    ))
                    .child(
                        text("Favourite")
                            .font(TYPE_BADGE)
                            .color(if is_fav { pal.yellow } else { pal.fg_mid }),
                    ),
            )
            .child(
                row()
                    .px(9.0)
                    .py(5.0)
                    .gap(5.0)
                    .center_y()
                    .radius(pal.radii.control)
                    .fill(if is_muted {
                        pal.tint(pal.orange, 0.16)
                    } else {
                        pal.bg_mid
                    })
                    .hover_fill(pal.bg_elevated)
                    .border(
                        1.0,
                        if is_muted {
                            pal.tint(pal.orange, 0.5)
                        } else {
                            pal.border_subtle
                        },
                    )
                    .on_press(move |st: &mut UiState| {
                        st.emit(UiAction::ToggleMute {
                            room_id: rid_mute.clone(),
                            muted: !is_muted,
                        });
                    })
                    .child(ui_icon(
                        if is_muted {
                            &icons::BELL_OFF
                        } else {
                            &icons::BELL
                        },
                        13.0,
                        if is_muted { pal.orange } else { pal.fg_muted },
                    ))
                    .child(
                        text(if is_muted { "Muted" } else { "Alerts on" })
                            .font(TYPE_BADGE)
                            .color(if is_muted { pal.orange } else { pal.fg_mid }),
                    ),
            )
            .child(
                row()
                    .px(9.0)
                    .py(5.0)
                    .gap(5.0)
                    .center_y()
                    .radius(pal.radii.control)
                    .fill(pal.bg_mid)
                    .hover_fill(pal.bg_elevated)
                    .border(1.0, pal.border_subtle)
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        tx.copy(rid_copy.clone());
                        st.set_toast("Copied room ID");
                    })
                    .child(ui_icon(&icons::COPY, 12.0, pal.fg_muted))
                    .child(text("Copy ID").font(TYPE_BADGE).color(pal.fg_mid)),
            ),
    );

    // Topic editor
    content = content.child(
        col()
            .w_full()
            .gap(5.0)
            .child(text("TOPIC").font(TYPE_BADGE).color(pal.fg_muted))
            .child(
                el().w_full()
                    .px(9.0)
                    .py(6.0)
                    .radius(pal.radii.control)
                    .fill(pal.bg)
                    .border(1.0, pal.border_subtle)
                    .child(
                        text_input(&s.room_topic_edit, TYPE_SUB)
                            .key("room-topic-input")
                            .w_full()
                            .color(pal.fg)
                            .placeholder("Room topic…", pal.fg_muted)
                            .caret(pal.accent, pal.tint(pal.accent, 0.25))
                            .on_edit(|st: &mut UiState| &mut st.room_topic_edit)
                            .on_submit(move |st: &mut UiState, _tx: &mut Tx| {
                                let topic = st.room_topic_edit.text.trim().to_owned();
                                st.emit(UiAction::SetRoomTopic {
                                    room_id: rid_topic.clone(),
                                    topic,
                                });
                            }),
                    ),
            ),
    );

    // Invite user box
    content = content.child(
        col()
            .w_full()
            .gap(5.0)
            .child(text("INVITE USER").font(TYPE_BADGE).color(pal.fg_muted))
            .child(
                row()
                    .w_full()
                    .gap(6.0)
                    .child(
                        el().grow(1.0)
                            .min_w(0.0)
                            .px(9.0)
                            .py(6.0)
                            .radius(pal.radii.control)
                            .fill(pal.bg)
                            .border(1.0, pal.border_subtle)
                            .child(
                                text_input(&s.invite_user_edit, TYPE_SUB)
                                    .key("invite-user-input")
                                    .single_line()
                                    .w_full()
                                    .color(pal.fg)
                                    .placeholder("@user:server", pal.fg_muted)
                                    .caret(pal.accent, pal.tint(pal.accent, 0.25))
                                    .on_edit(|st: &mut UiState| &mut st.invite_user_edit)
                                    .on_submit({
                                        let rid_inv = rid_invite.clone();
                                        move |st: &mut UiState, _tx: &mut Tx| {
                                            let uid = st.invite_user_edit.text.trim().to_owned();
                                            if !uid.is_empty() {
                                                st.emit(UiAction::SetMembership {
                                                    action: "invite".to_owned(),
                                                    room_id: rid_inv.clone(),
                                                    user_id: uid,
                                                    reason: String::new(),
                                                });
                                                st.invite_user_edit.replace_text(String::new());
                                            }
                                        }
                                    }),
                            ),
                    )
                    .child(
                        el().px(10.0)
                            .py(6.0)
                            .radius(pal.radii.control)
                            .fill(pal.accent)
                            .on_press(move |st: &mut UiState| {
                                let uid = st.invite_user_edit.text.trim().to_owned();
                                if !uid.is_empty() {
                                    st.emit(UiAction::SetMembership {
                                        action: "invite".to_owned(),
                                        room_id: rid_invite.clone(),
                                        user_id: uid,
                                        reason: String::new(),
                                    });
                                    st.invite_user_edit.replace_text(String::new());
                                }
                            })
                            .child(text("Invite").font(TYPE_BADGE).color(pal.on_accent())),
                    ),
            ),
    );

    let _ = is_lp;

    // Danger zone: Leave room
    content.child(
        el().w_full()
            .py(8.0)
            .center()
            .radius(pal.radii.control)
            .fill(pal.tint(pal.red, 0.14))
            .hover_fill(pal.tint(pal.red, 0.26))
            .border(1.0, pal.tint(pal.red, 0.4))
            .on_press(move |st: &mut UiState| {
                st.active_modal = Some(ActiveModal::ConfirmLeave {
                    room_id: rid_leave.clone(),
                    room_name: name_leave.clone(),
                });
            })
            .child(text("Leave Room").font(TYPE_META).color(pal.red)),
    )
    .scroll_bar(kit)
}

fn build_room_members_tab(
    s: &UiState,
    room: &chat_state::RoomState,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let q = s.member_filter_edit.text.trim().to_ascii_lowercase();
    let rid = room.meta.room_id.clone();

    // Filter BEFORE sorting so large rooms stay instant!
    let mut members: Vec<chat_state::RoomMemberRow> = room
        .members
        .iter()
        .filter_map(|(uid, prof)| {
            let dn = prof
                .displayname
                .clone()
                .unwrap_or_else(|| room.resolve_member_name(uid));
            if !q.is_empty()
                && !dn.to_ascii_lowercase().contains(&q)
                && !uid.to_ascii_lowercase().contains(&q)
            {
                return None;
            }
            let pl = room
                .member_power_levels
                .get(uid)
                .copied()
                .unwrap_or(room.default_power_level);
            let role_label = if pl >= 100 {
                Some("Admin")
            } else if pl >= 50 {
                Some("Mod")
            } else {
                None
            };
            Some(chat_state::RoomMemberRow {
                user_id: uid.clone(),
                display_name: dn,
                avatar_mxc: prof.avatar_url.clone(),
                power_level: pl,
                role_label,
            })
        })
        .collect();
    members.sort_by(|a, b| {
        b.power_level
            .cmp(&a.power_level)
            .then_with(|| a.display_name.to_ascii_lowercase().cmp(&b.display_name.to_ascii_lowercase()))
    });

    let members_rc = Rc::new(members);
    let m_for_key = Rc::clone(&members_rc);
    let m_for_render = Rc::clone(&members_rc);
    let count = members_rc.len();
    let pal_copy = *pal;
    let theme_ver = s.theme_ver;
    let rid_virt = rid.clone();

    let virt = col()
        .key("members-virtual")
        .w_full()
        .virtual_rows(
            count,
            44.0,
            move |_st: &UiState, i| format!("mem-{}", m_for_key[i].user_id).into(),
            move |st: &UiState, i| {
                let m = &m_for_render[i];
                let av_ready = st.is_media_ready(m.avatar_mxc.as_deref(), true);
                let av_loaded = st.is_media_loaded(m.avatar_mxc.as_deref(), true);
                let rev = (m.power_level, av_loaded, av_ready, theme_ver);
                memo(format!("mem-{}", m.user_id), rev, || {
                    let rid_c = rid_virt.clone();
                    let uid_c = m.user_id.clone();
                    let dn_c = m.display_name.clone();
                    let av_c = m.avatar_mxc.clone();
                    let mut r = row()
                        .w_full()
                        .h(44.0)
                        .px(8.0)
                        .gap(8.0)
                        .center_y()
                        .radius(pal_copy.radii.control)
                        .hover_fill(pal_copy.bg_mid)
                        .on_press(move |st: &mut UiState| {
                            st.open_member_profile(
                                rid_c.clone(),
                                uid_c.clone(),
                                dn_c.clone(),
                                av_c.clone(),
                            );
                        })
                        .child(build_avatar(
                            st,
                            m.avatar_mxc.as_deref(),
                            &m.display_name,
                            &m.user_id,
                            28.0,
                            &pal_copy,
                        ))
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .gap(1.0)
                                .child(
                                    text(&m.display_name)
                                        .font(TYPE_ROOM)
                                        .color(pal_copy.fg)
                                        .truncate(),
                                )
                                .child(
                                    text(&m.user_id)
                                        .font(TYPE_BADGE)
                                        .color(pal_copy.fg_muted)
                                        .truncate(),
                                ),
                        );
                    if let Some(role) = m.role_label {
                        r = r.child(
                            el().px(5.0)
                                .py(1.5)
                                .radius(pal_copy.radii.micro)
                                .fill(pal_copy.tint(pal_copy.accent, 0.2))
                                .child(text(role).font(TYPE_BADGE).color(pal_copy.accent)),
                        );
                    }
                    r
                })
            },
        )
        .virtual_rows_version((room.members.len(), q.clone(), theme_ver))
        .virtual_overscan(0.5, 0.5);

    let list = col()
        .key("members-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(10.0)
        .py(8.0)
        .scroll(ScrollSpec::default())
        .child(virt)
        .scroll_bar(kit);

    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            el().w_full().px(10.0).pt(8.0).child(
                el().w_full()
                    .px(9.0)
                    .py(6.0)
                    .radius(pal.radii.control)
                    .fill(pal.bg)
                    .border(1.0, pal.border_subtle)
                    .focus_within_ring(1.0, 0.0, pal.tint(pal.accent, 0.55))
                    .child(
                        text_input(&s.member_filter_edit, TYPE_SUB)
                            .key("member-filter-input")
                            .single_line()
                            .w_full()
                            .color(pal.fg)
                            .placeholder("Filter members…", pal.fg_muted)
                            .caret(pal.accent, pal.tint(pal.accent, 0.25))
                            .on_edit(|st: &mut UiState| &mut st.member_filter_edit),
                    ),
            ),
        )
        .child(list)
}

fn build_room_media_tab(
    s: &UiState,
    room: &chat_state::RoomState,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let all_items = room.media_gallery_items();
    let filter = s.media_filter;

    let photo_count = all_items
        .iter()
        .filter(|m| matches!(m.kind, MessageKind::Image))
        .count();
    let video_count = all_items
        .iter()
        .filter(|m| matches!(m.kind, MessageKind::Video))
        .count();
    let file_count = all_items
        .iter()
        .filter(|m| matches!(m.kind, MessageKind::File))
        .count();
    let audio_count = all_items
        .iter()
        .filter(|m| matches!(m.kind, MessageKind::Audio))
        .count();

    let filter_bar = row()
        .w_full()
        .flex_wrap()
        .px(10.0)
        .pt(8.0)
        .pb(4.0)
        .gap(5.0)
        .child(scope_chip(
            &format!("Photos ({photo_count})"),
            filter == MediaFilter::Photos,
            pal,
            |st| st.media_filter = MediaFilter::Photos,
        ))
        .child(scope_chip(
            &format!("Videos ({video_count})"),
            filter == MediaFilter::Videos,
            pal,
            |st| st.media_filter = MediaFilter::Videos,
        ))
        .child(scope_chip(
            &format!("Files ({file_count})"),
            filter == MediaFilter::Files,
            pal,
            |st| st.media_filter = MediaFilter::Files,
        ))
        .child(scope_chip(
            &format!("Audio ({audio_count})"),
            filter == MediaFilter::Audio,
            pal,
            |st| st.media_filter = MediaFilter::Audio,
        ));

    let filtered: Vec<&chat_state::TimelineMessage> = all_items
        .into_iter()
        .filter(|m| match filter {
            MediaFilter::Photos => matches!(m.kind, MessageKind::Image),
            MediaFilter::Videos => matches!(m.kind, MessageKind::Video),
            MediaFilter::Files => matches!(m.kind, MessageKind::File),
            MediaFilter::Audio => matches!(m.kind, MessageKind::Audio),
        })
        .collect();

    let mut list = col()
        .key("media-gallery-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(10.0)
        .py(8.0)
        .gap(6.0)
        .scroll(ScrollSpec::default());

    if filtered.is_empty() {
        let empty_label = match filter {
            MediaFilter::Photos => "No photos in loaded history",
            MediaFilter::Videos => "No videos in loaded history",
            MediaFilter::Files => "No files in loaded history",
            MediaFilter::Audio => "No voice notes or audio in loaded history",
        };
        list = list.child(
            el().w_full()
                .py(28.0)
                .center()
                .child(text(empty_label).font(TYPE_SUB).color(pal.fg_muted)),
        );
    } else if matches!(filter, MediaFilter::Photos | MediaFilter::Videos) {
        // 3-column crisp photo/video grid!
        let mut grid = row().w_full().flex_wrap().gap(6.0);
        for msg in filtered.into_iter().take(90) {
            let fname = msg
                .media_filename
                .clone()
                .unwrap_or_else(|| msg.body.clone());
            let is_img = matches!(msg.kind, MessageKind::Image);
            let mxc_opt = msg.media_mxc.clone();
            let thumb_mxc = if is_img {
                msg.media_mxc.as_deref()
            } else {
                msg.media_thumb_mxc.as_deref()
            };
            let enc = msg.media_encrypted;
            let keys = msg.media_keys.clone();
            let cap = msg.media_caption.clone();
            let dims = msg.media_dims;
            let eid_click = msg.event_id.clone();
            let mime_click = msg.media_mimetype.clone();
            let dur_click = msg.audio_duration_ms;
            let sz_click = msg.media_size;
            let fname_click = fname.clone();

            let mut tile = el()
                .key(format!("mg-{}", msg.event_id))
                .size(100.0, 100.0)
                .min_w(100.0)
                .min_h(100.0)
                .max_w(100.0)
                .max_h(100.0)
                .radius(pal.radii.control)
                .clip_corners([pal.radii.control; 4])
                .fill(pal.bg_mid)
                .border(1.0, pal.border_subtle)
                .help(&fname)
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    if let Some(m) = mxc_opt.clone() {
                        if is_img {
                            st.open_lightbox(
                                m,
                                enc,
                                keys.clone(),
                                fname_click.clone(),
                                cap.clone(),
                                dims,
                            );
                        } else {
                            st.request_inline_video(
                                eid_click.clone(),
                                m,
                                enc,
                                keys.clone(),
                                fname_click.clone(),
                                mime_click.clone(),
                                dims,
                                dur_click,
                                sz_click,
                                cap.clone(),
                                true,
                                tx,
                            );
                        }
                    }
                });

            if let Some(tm) = thumb_mxc
                && let Some(im) = s.loaded_images.get(&UiState::media_cache_key(tm, false))
                && im.error().is_none()
            {
                tile = tile.pixels_fit(im.pixels(), SurfaceFit::Fill);
            } else {
                tile = tile.center().child(ui_icon(
                    if is_img { &icons::IMAGE } else { &icons::FILM },
                    22.0,
                    if is_img { pal.blue } else { pal.purple },
                ));
            }

            if !is_img {
                tile = tile.child(
                    el().pin(None, None, Some(6.0), Some(6.0))
                        .size(24.0, 24.0)
                        .center()
                        .radius(12.0)
                        .fill(pal.tint(Color::BLACK, 0.72))
                        .child(ui_icon(&icons::PLAY_FILLED, 11.0, Color::WHITE)),
                );
            }

            grid = grid.child(tile);
        }
        list = list.child(grid);
    } else {
        for msg in filtered.into_iter().take(90) {
            let fname = msg
                .media_filename
                .clone()
                .unwrap_or_else(|| msg.body.clone());
            let mxc_opt = msg.media_mxc.clone();
            let mxc_save = msg.media_mxc.clone();
            let enc = msg.media_encrypted;
            let keys = msg.media_keys.clone();
            let keys_save = msg.media_keys.clone();
            let fname_click = fname.clone();
            let fname_save = fname.clone();
            let (ic, ic_col) = match msg.kind {
                MessageKind::Audio => (&icons::MIC, pal.accent2),
                _ => (&icons::FILE_TEXT, pal.accent),
            };
            let meta = format!(
                "{} · {}{}",
                msg.sender_name,
                msg.time_label,
                msg.media_size
                    .map(|sz| format!(" · {}", format_bytes(sz)))
                    .unwrap_or_default()
            );

            list = list.child(
                row()
                    .key(format!("mg-{}", msg.event_id))
                    .w_full()
                    .px(8.0)
                    .py(6.0)
                    .gap(9.0)
                    .center_y()
                    .radius(pal.radii.card)
                    .fill(pal.bg_mid)
                    .hover_fill(pal.bg_elevated)
                    .border(1.0, pal.border_subtle)
                    .on_press(move |st: &mut UiState| {
                        if let Some(m) = mxc_opt.clone() {
                            st.emit(UiAction::OpenMediaExternally {
                                mxc: m,
                                encrypted: enc,
                                keys: keys.clone(),
                                filename: fname_click.clone(),
                            });
                        }
                    })
                    .child(
                        el().size(36.0, 36.0)
                            .center()
                            .radius(pal.radii.control)
                            .fill(pal.bg_elevated)
                            .child(ui_icon(ic, 16.0, ic_col)),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(
                                text(&fname)
                                    .font(TYPE_SUB)
                                    .color(pal.fg)
                                    .truncate_middle()
                                    .help_when_truncated(&fname),
                            )
                            .child(text(meta).font(TYPE_BADGE).color(pal.fg_muted).truncate()),
                    )
                    .child(
                        el().size(26.0, 26.0)
                            .center()
                            .radius(pal.radii.micro)
                            .hover_fill(pal.border_subtle)
                            .help("Save")
                            .on_press(move |_: &mut UiState, tx: &mut Tx| {
                                let Some(mxc_val) = mxc_save.clone() else {
                                    return;
                                };
                                let k_cb = keys_save.clone();
                                tx.save_file(
                                    FileDialogOptions {
                                        title: "Save file".into(),
                                        file_name: Some(fname_save.clone()),
                                        ..Default::default()
                                    },
                                    move |st: &mut UiState, res, _| {
                                        if let Ok(Some(dest)) = res {
                                            st.emit(UiAction::SaveMediaToPath {
                                                mxc: mxc_val,
                                                encrypted: enc,
                                                keys: k_cb,
                                                dest,
                                            });
                                        }
                                    },
                                );
                            })
                            .child(ui_icon(&icons::DOWNLOAD, 13.0, pal.fg_mid)),
                    ),
            );
        }
    }

    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(filter_bar)
        .child(list.scroll_bar(kit))
}

fn build_room_pinned_tab(
    s: &UiState,
    room: &chat_state::RoomState,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let rid = room.meta.room_id.clone();
    let mut list = col()
        .key("pinned-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(10.0)
        .py(8.0)
        .gap(8.0)
        .scroll(ScrollSpec::default());

    if room.pinned_event_ids.is_empty() {
        return list.child(
            col()
                .w_full()
                .py(28.0)
                .gap(8.0)
                .center()
                .child(ui_icon(&icons::PIN, 22.0, pal.tint(pal.fg_muted, 0.5)))
                .child(text("No pinned messages").font(TYPE_SUB).color(pal.fg_muted)),
        );
    }

    for eid in room.pinned_event_ids.iter().rev() {
        let eid_jump = eid.clone();
        let eid_unpin = eid.clone();
        let rid_unpin = rid.clone();

        if let Some(pin) = room.resolve_pinned_item(eid) {
            let sender_col = pal.sender_color(&pin.sender);
            let when = if pin.date_label.is_empty() {
                pin.time_label.clone()
            } else {
                format!("{} · {}", pin.date_label, pin.time_label)
            };

            let header = row()
                .w_full()
                .min_w(0.0)
                .gap(7.0)
                .center_y()
                .child(build_avatar(
                    s,
                    pin.sender_avatar.as_deref(),
                    &pin.sender_name,
                    &pin.sender,
                    22.0,
                    pal,
                ))
                .child(
                    text(&pin.sender_name)
                        .font(ui_style(12.5, 650.0))
                        .color(sender_col)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(text(when).font(TYPE_BADGE).color(pal.fg_muted));

            let mut body_row = row().w_full().min_w(0.0).gap(8.0).center_y();
            if let Some(mxc) = pin.media_mxc.as_deref()
                && let Some(im) = s.loaded_images.get(&UiState::media_cache_key(mxc, false))
                && im.error().is_none()
            {
                body_row = body_row.child(
                    el().size(40.0, 40.0)
                        .radius(pal.radii.control)
                        .clip_corners([pal.radii.control; 4])
                        .fill(pal.bg_elevated)
                        .pixels_fit(im.pixels(), SurfaceFit::Fill),
                );
            }

            let mut text_col = col().grow(1.0).min_w(0.0).gap(3.0);
            if let Some(ml) = &pin.media_label {
                let (mic, mcol) = match pin.kind {
                    MessageKind::Image | MessageKind::Sticker => (&icons::IMAGE, pal.blue),
                    MessageKind::Video => (&icons::FILM, pal.purple),
                    MessageKind::Audio => (&icons::MIC, pal.accent2),
                    MessageKind::Poll => (&icons::BAR_CHART_2, pal.accent),
                    MessageKind::Location => (&icons::MAP_PIN, pal.green),
                    _ => (&icons::FILE_TEXT, pal.fg_mid),
                };
                text_col = text_col.child(
                    row()
                        .gap(4.0)
                        .center_y()
                        .child(ui_icon(mic, 12.0, mcol))
                        .child(text(ml).font(TYPE_BADGE).color(mcol)),
                );
            }
            if !pin.body_excerpt.is_empty() {
                text_col = text_col.child(
                    text(&pin.body_excerpt)
                        .font(TYPE_SUB)
                        .color(if pin.is_redacted {
                            pal.fg_muted
                        } else {
                            pal.fg
                        })
                        .wrap_anywhere()
                        .max_lines(3),
                );
            }
            body_row = body_row.child(text_col);

            let in_tl = pin.in_loaded_timeline;
            let eid_card = eid_jump.clone();
            let mut footer = row().w_full().gap(6.0).center_y().child(spacer());
            if !pin.is_redacted {
                footer = footer.child(
                    row()
                        .px(8.0)
                        .py(4.0)
                        .gap(4.0)
                        .center_y()
                        .radius(pal.radii.control)
                        .fill(pal.bg_elevated)
                        .hover_fill(pal.border_subtle)
                        .on_press(move |st: &mut UiState, tx: &mut Tx| {
                            if in_tl {
                                tx.scroll_into_view(eid_jump.clone());
                            } else {
                                st.request_older_messages();
                                st.set_toast("Loading older history to reach pinned message…");
                            }
                        })
                        .child(ui_icon(&icons::ARROW_UP_RIGHT, 12.0, pal.accent))
                        .child(text("Jump").font(TYPE_BADGE).color(pal.fg_mid)),
                );
            }
            footer = footer.child(
                row()
                    .px(8.0)
                    .py(4.0)
                    .gap(4.0)
                    .center_y()
                    .radius(pal.radii.control)
                    .fill(Color::TRANSPARENT)
                    .hover_fill(pal.tint(pal.red, 0.14))
                    .on_press(move |st: &mut UiState| {
                        st.emit(UiAction::TogglePinEvent {
                            room_id: rid_unpin.clone(),
                            event_id: eid_unpin.clone(),
                            pin: false,
                        });
                    })
                    .child(ui_icon(&icons::PIN_OFF, 12.0, pal.fg_muted))
                    .child(text("Unpin").font(TYPE_BADGE).color(pal.fg_muted)),
            );

            list = list.child(
                col()
                    .key(format!("pin-{eid}"))
                    .w_full()
                    .padding(10.0)
                    .gap(8.0)
                    .radius(pal.radii.card)
                    .fill(pal.bg_mid)
                    .hover_fill(pal.tint(pal.bg_elevated, 0.72))
                    .border(1.0, pal.border_subtle)
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        if in_tl {
                            tx.scroll_into_view(eid_card.clone());
                        } else {
                            st.request_older_messages();
                            st.set_toast("Loading older history to reach pinned message…");
                        }
                    })
                    .child(header)
                    .child(body_row)
                    .child(footer),
            );
        } else if s.failed_event_ids.contains(eid) {
            let rid_retry = rid.clone();
            let eid_retry = eid.clone();
            list = list.child(
                col()
                    .key(format!("pin-{eid}"))
                    .w_full()
                    .padding(10.0)
                    .gap(7.0)
                    .radius(pal.radii.card)
                    .fill(pal.bg_mid)
                    .border(1.0, pal.border_subtle)
                    .child(
                        text("Unable to load pinned message")
                            .font(TYPE_SUB)
                            .color(pal.fg_muted),
                    )
                    .child(
                        row()
                            .gap(6.0)
                            .child(spacer())
                            .child(
                                row()
                                    .px(8.0)
                                    .py(4.0)
                                    .gap(4.0)
                                    .center_y()
                                    .radius(pal.radii.control)
                                    .fill(pal.bg_elevated)
                                    .hover_fill(pal.border_subtle)
                                    .on_press(move |st: &mut UiState| {
                                        st.failed_event_ids.remove(&eid_retry);
                                        st.fetched_reply_ids.insert(eid_retry.clone());
                                        st.emit(UiAction::FetchEvent {
                                            room_id: rid_retry.clone(),
                                            event_id: eid_retry.clone(),
                                        });
                                    })
                                    .child(ui_icon(&icons::REFRESH_CW, 11.0, pal.fg_mid))
                                    .child(text("Retry").font(TYPE_BADGE).color(pal.fg_mid)),
                            )
                            .child(
                                row()
                                    .px(8.0)
                                    .py(4.0)
                                    .gap(4.0)
                                    .center_y()
                                    .radius(pal.radii.control)
                                    .hover_fill(pal.tint(pal.red, 0.14))
                                    .on_press(move |st: &mut UiState| {
                                        st.emit(UiAction::TogglePinEvent {
                                            room_id: rid_unpin.clone(),
                                            event_id: eid_unpin.clone(),
                                            pin: false,
                                        });
                                    })
                                    .child(ui_icon(&icons::PIN_OFF, 11.0, pal.red))
                                    .child(text("Unpin").font(TYPE_BADGE).color(pal.red)),
                            ),
                    ),
            );
        } else {
            // GPU-driven animated loading skeleton — never dump raw `$event_id` hashes!
            list = list.child(
                col()
                    .key(format!("pin-{eid}"))
                    .w_full()
                    .padding(10.0)
                    .gap(8.0)
                    .radius(pal.radii.card)
                    .fill(pal.bg_mid)
                    .border(1.0, pal.border_subtle)
                    .child(
                        row()
                            .gap(8.0)
                            .center_y()
                            .child(Skeleton::new().width(22.0).height(22.0).radius(11.0).build(kit))
                            .child(Skeleton::new().width(104.0).height(10.0).build(kit)),
                    )
                    .child(Skeleton::new().width(210.0).height(10.0).build(kit))
                    .child(
                        row()
                            .gap(6.0)
                            .center_y()
                            .child(Spinner::new().size(11.0).color(pal.fg_muted).build(kit))
                            .child(
                                text("Loading pinned message…")
                                    .font(TYPE_BADGE)
                                    .color(pal.fg_muted),
                            ),
                    ),
            );
        }
    }
    list.scroll_bar(kit)
}

fn drawer_tab(
    label: &str,
    count: Option<usize>,
    active: bool,
    pal: &Palette,
    on_click: impl Fn(&mut UiState) + 'static,
) -> El {
    let mut tab = row()
        .grow(1.0)
        .min_w(0.0)
        .h(26.0)
        .px(4.0)
        .gap(4.0)
        .center()
        .radius(pal.radii.micro)
        .fill(if active {
            pal.bg_elevated
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if active {
            pal.bg_elevated
        } else {
            pal.tint(pal.bg_mid, 0.7)
        })
        .on_press(on_click)
        .child(
            text(label)
                .font(ui_style(11.5, if active { 600.0 } else { 500.0 }))
                .color(if active { pal.fg } else { pal.fg_muted }),
        );
    if let Some(c) = count {
        tab = tab.child(
            text(c.to_string())
                .font(TYPE_BADGE)
                .color(if active { pal.accent } else { pal.fg_muted }),
        );
    }
    if active {
        tab = tab.matched("room-info-tab").matched_in_place();
    }
    tab
}

fn drawer_header(title: &str, pal: &Palette, on_close: impl Fn(&mut UiState) + 'static) -> El {
    row()
        .w_full()
        .h(52.0)
        .px(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border_subtle)
        .child(text(title).font(TYPE_TITLE).color(pal.fg))
        .child(spacer())
        .child(
            el().size(28.0, 28.0)
                .center()
                .radius(pal.radii.control)
                .hover_fill(pal.bg_mid)
                .on_press(on_close)
                .child(ui_icon(&icons::X, 15.0, pal.fg_muted)),
        )
}

fn scope_chip(
    label: &str,
    active: bool,
    pal: &Palette,
    on_click: impl Fn(&mut UiState) + 'static,
) -> El {
    el().px(8.0)
        .py(3.5)
        .radius(pal.radii.control)
        .fill(if active {
            pal.tint(pal.accent, 0.2)
        } else {
            pal.bg_mid
        })
        .border(
            1.0,
            if active {
                pal.accent
            } else {
                pal.border_subtle
            },
        )
        .on_press(on_click)
        .child(
            text(label)
                .font(TYPE_BADGE)
                .color(if active { pal.accent } else { pal.fg_muted }),
        )
}

pub fn build_quick_switcher(s: &UiState, pal: &Palette, kit: &Kit) -> El {
    let matches = s.chat.quick_switcher_matches();
    let selected = s.chat.switcher.selected.min(matches.len().saturating_sub(1));

    let input = text_input(&s.switcher_edit, ui_style(15.0, 500.0))
        .key("switcher-input")
        .single_line()
        .w_full()
        .color(pal.fg)
        .placeholder("Jump to room, DM, or space…", pal.fg_muted)
        .caret(pal.accent, pal.tint(pal.accent, 0.25))
        .on_edit(|st: &mut UiState| &mut st.switcher_edit)
        .on_input_change(|st: &mut UiState, _tx: &mut Tx| {
            st.chat.switcher.query = st.switcher_edit.text.clone();
            st.chat.switcher.selected = 0;
        })
        .on_input_key(|st: &mut UiState, ev: &KeyEvent, tx: &mut Tx| match &ev.key {
            Key::Down => {
                st.step_quick_switcher(1, tx);
                true
            }
            Key::Up => {
                st.step_quick_switcher(-1, tx);
                true
            }
            Key::Tab => {
                st.step_quick_switcher(if ev.mods.shift { -1 } else { 1 }, tx);
                true
            }
            Key::Command('n') => {
                st.step_quick_switcher(1, tx);
                true
            }
            Key::Command('p') => {
                st.step_quick_switcher(-1, tx);
                true
            }
            Key::Escape => {
                st.close_quick_switcher(tx);
                true
            }
            _ => false,
        })
        .on_submit(|st: &mut UiState, tx: &mut Tx| {
            st.confirm_quick_switcher(tx);
        });

    let mut list = col()
        .key("switcher-list")
        .w_full()
        .max_h(360.0)
        .min_h(0.0)
        .gap(3.0)
        .scroll(ScrollSpec::default());

    if matches.is_empty() {
        list = list.child(
            el().w_full()
                .py(22.0)
                .center()
                .child(
                    text("No matching rooms or spaces")
                        .font(TYPE_SUB)
                        .color(pal.fg_muted),
                ),
        );
    }

    for (idx, item) in matches.iter().enumerate() {
        let is_sel = idx == selected;
        let rid = item.room_id.clone();
        let is_space = item.is_space;
        let av_mxc = s
            .chat
            .rooms
            .get(&item.room_id)
            .and_then(|r| r.meta.avatar.as_deref());
        let mut r = row()
            .key(format!("sw-{}", item.room_id))
            .w_full()
            .px(10.0)
            .py(7.0)
            .gap(8.0)
            .center_y()
            .radius(pal.radii.control)
            .fill(if is_sel {
                pal.bg_elevated
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(if is_sel { pal.bg_elevated } else { pal.bg_mid })
            .border(
                1.0,
                if is_sel {
                    pal.accent
                } else {
                    Color::TRANSPARENT
                },
            )
            .on_press(move |st: &mut UiState, tx: &mut Tx| {
                st.chat.switcher.open = false;
                if is_space {
                    st.chat.active_space = chat_state::SpaceFilter::Space(rid.clone());
                    st.sidebar_collapsed = false;
                    st.chat.bump();
                    st.queue_visible_media();
                    tx.focus("composer-input", false);
                } else {
                    st.select_room(&rid, tx);
                }
            })
            .child(build_avatar(s, av_mxc, &item.name, &item.room_id, 26.0, pal))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(1.0)
                    .child(text(&item.name).font(TYPE_ROOM).color(pal.fg).truncate())
                    .child(
                        text(&item.subtitle)
                            .font(TYPE_META)
                            .color(pal.fg_muted)
                            .truncate(),
                    ),
            );
        if is_space {
            r = r.child(
                el().px(5.0)
                    .py(1.0)
                    .radius(pal.radii.micro)
                    .fill(pal.tint(pal.purple, 0.16))
                    .child(text("SPACE").font(TYPE_BADGE).color(pal.purple)),
            );
        }
        if item.highlights > 0 {
            r = r.child(
                el().px(6.0)
                    .py(1.0)
                    .radius(pal.radii.pill)
                    .fill(pal.red)
                    .child(
                        text(item.highlights.to_string())
                            .font(TYPE_BADGE)
                            .color(pal.on_accent()),
                    ),
            );
        } else if item.unread > 0 {
            r = r.child(
                el().px(6.0)
                    .py(1.0)
                    .radius(pal.radii.pill)
                    .fill(pal.blue)
                    .child(
                        text(item.unread.to_string())
                            .font(TYPE_BADGE)
                            .color(pal.on_accent()),
                    ),
            );
        }
        list = list.child(r);
    }

    el().key("quick-switcher-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(pal.tint(Color::BLACK, 0.58))
        .center()
        .raise()
        .on_press(|st: &mut UiState, tx: &mut Tx| {
            st.close_quick_switcher(tx);
        })
        .child(
            col()
                .key("quick-switcher-modal")
                .w(520.0)
                .padding(14.0)
                .gap(10.0)
                .radius(pal.radii.panel)
                .backdrop_blur(BackdropBlur::new(16.0).saturate(1.3))
                .fill(pal.tint(pal.bg_sidebar, 0.92))
                .border(1.0, pal.border_strong)
                .transition(Transition::scale(0.97).combined(Transition::opacity()))
                .box_shadow(Shadow {
                    x: 0.0,
                    y: 16.0,
                    blur: 40.0,
                    spread: 0.0,
                    color: pal.tint(Color::BLACK, 0.5),
                    inset: false,
                })
                .on_press(|_: &mut UiState| {})
                .child(
                    row()
                        .w_full()
                        .px(10.0)
                        .py(8.0)
                        .gap(8.0)
                        .center_y()
                        .radius(pal.radii.control)
                        .fill(pal.bg)
                        .border(1.0, pal.accent)
                        .child(ui_icon(&icons::SEARCH, 15.0, pal.fg_muted))
                        .child(input.grow(1.0).min_w(0.0)),
                )
                .child(list.scroll_bar(kit))
                .child(
                    row().w_full().px(4.0).child(
                        text("↑/↓ or Tab navigate · Enter open · Esc close")
                            .font(TYPE_BADGE)
                            .color(pal.fg_muted),
                    ),
                ),
        )
}

#[allow(clippy::too_many_arguments)]
pub fn build_lightbox(
    s: &UiState,
    lb: &LightboxState,
    pal: &Palette,
    kit: &Kit,
    win_w: f32,
    win_h: f32,
    reduced_motion: bool,
) -> El {
    let img = s.loaded_images.get(&lb.cache_key);
    let mxc_save = lb.mxc.clone();
    let mxc_open = lb.mxc.clone();
    let enc = lb.encrypted;
    let keys_save = lb.keys.clone();
    let keys_open = lb.keys.clone();
    let fname = lb.filename.clone();
    let fname_open = lb.filename.clone();
    let img_for_copy = img.cloned();
    let drag_key = lb.cache_key.clone();

    let dims_label = img
        .and_then(|im| im.size())
        .map(|[w, h]| format!("{w}×{h}"))
        .or_else(|| lb.dims.map(|(w, h)| format!("{w}×{h}")));

    // Leading pill: filename + dimensions + gallery prev/next buttons
    let mut leading = row()
        .px(10.0)
        .py(5.0)
        .gap(8.0)
        .center_y()
        .radius(pal.radii.pill)
        .backdrop_blur(BackdropBlur::new(14.0).saturate(1.25))
        .fill(pal.tint(pal.bg_sidebar, 0.88))
        .border(1.0, pal.border_subtle)
        .child(
            el().size(22.0, 22.0)
                .center()
                .radius(11.0)
                .hover_fill(pal.bg_elevated)
                .help("Previous photo (←)")
                .on_press(|st: &mut UiState| {
                    st.step_lightbox(-1);
                })
                .child(ui_icon(&icons::CHEVRON_LEFT, 14.0, pal.fg_mid)),
        )
        .child(
            el().size(22.0, 22.0)
                .center()
                .radius(11.0)
                .hover_fill(pal.bg_elevated)
                .help("Next photo (→)")
                .on_press(|st: &mut UiState| {
                    st.step_lightbox(1);
                })
                .child(ui_icon(&icons::CHEVRON_RIGHT, 14.0, pal.fg_mid)),
        )
        .child(
            text(&lb.filename)
                .font(TYPE_META)
                .color(pal.fg)
                .max_w(220.0)
                .truncate_middle(),
        );
    if let Some(dl) = dims_label {
        leading = leading.child(text(dl).font(TYPE_BADGE).color(pal.fg_muted));
    }

    // Trailing pill: Copy Image, Open, Save
    let mut trailing = row()
        .px(8.0)
        .py(4.0)
        .gap(6.0)
        .center_y()
        .radius(pal.radii.pill)
        .backdrop_blur(BackdropBlur::new(14.0).saturate(1.25))
        .fill(pal.tint(pal.bg_sidebar, 0.88))
        .border(1.0, pal.border_subtle);
    if let Some(im_copy) = img_for_copy {
        trailing = trailing.child(
            row()
                .px(8.0)
                .py(4.0)
                .gap(5.0)
                .center_y()
                .radius(pal.radii.control)
                .hover_fill(pal.bg_elevated)
                .help("Copy image to clipboard")
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    tx.copy_image(&im_copy);
                    st.set_toast_tx("Copied image to clipboard", tx);
                })
                .child(ui_icon(&icons::COPY, 13.0, pal.fg_mid))
                .child(text("Copy").font(TYPE_META).color(pal.fg)),
        );
    }
    trailing = trailing
        .child(
            row()
                .px(8.0)
                .py(4.0)
                .gap(5.0)
                .center_y()
                .radius(pal.radii.control)
                .hover_fill(pal.bg_elevated)
                .help("Open externally")
                .on_press(move |st: &mut UiState| {
                    st.emit(UiAction::OpenMediaExternally {
                        mxc: mxc_open.clone(),
                        encrypted: enc,
                        keys: keys_open.clone(),
                        filename: fname_open.clone(),
                    });
                })
                .child(ui_icon(&icons::ARROW_UP_RIGHT, 13.0, pal.fg_mid))
                .child(text("Open").font(TYPE_META).color(pal.fg_mid)),
        )
        .child(
            row()
                .px(9.0)
                .py(4.0)
                .gap(5.0)
                .center_y()
                .radius(pal.radii.pill)
                .fill(pal.accent)
                .help("Save to disk")
                .on_press(move |_: &mut UiState, tx: &mut Tx| {
                    let mxc_cb = mxc_save.clone();
                    let k_cb = keys_save.clone();
                    tx.save_file(
                        FileDialogOptions {
                            title: "Save image".into(),
                            file_name: Some(fname.clone()),
                            ..Default::default()
                        },
                        move |st: &mut UiState, res, _| {
                            if let Ok(Some(dest)) = res {
                                st.emit(UiAction::SaveMediaToPath {
                                    mxc: mxc_cb,
                                    encrypted: enc,
                                    keys: k_cb,
                                    dest,
                                });
                            }
                        },
                    );
                })
                .child(ui_icon(&icons::DOWNLOAD, 13.0, pal.on_accent()))
                .child(text("Save").font(TYPE_META).color(pal.on_accent())),
        );

    // When decoded & ready, power the lightbox with Rune's native pan/zoom/pinch `Preview`!
    if let Some(im) = img
        && im.error().is_none()
        && let Some([nw, nh]) = im.size()
        && nw > 0
        && nh > 0
    {
        let image_el = el()
            .key(format!("lb-img-{}", lb.cache_key))
            .pixels(im.pixels())
            .drag_out(move |st: &UiState| {
                st.media_disk_paths
                    .get(&drag_key)
                    .map(|p| DragItem::new().file(p))
            });

        let preview = Preview::new(
            |st: &mut UiState| &mut st.lightbox_zoom,
            [nw as f32, nh as f32],
            image_el,
        )
        .leading(leading)
        .trailing(trailing)
        .icons(&icons::MINUS, &icons::PLUS)
        .focus_return("composer-input")
        .on_key(|st: &mut UiState, ev: &KeyEvent, _tx: &mut Tx| match ev.key {
            Key::Left => st.step_lightbox(-1),
            Key::Right => st.step_lightbox(1),
            _ => false,
        })
        .on_close(|st: &mut UiState, tx: &mut Tx| {
            st.close_lightbox(tx);
        });

        let mut overlay = el()
            .key("lightbox-backdrop")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .raise()
            .child(if win_w > 0.0 && win_h > 0.0 {
                preview.build(&s.lightbox_zoom, kit, [win_w, win_h], reduced_motion)
            } else {
                preview.build_auto(&s.lightbox_zoom, kit, reduced_motion)
            });

        if let Some(cap) = &lb.caption {
            overlay = overlay.child(
                el().pin(Some(40.0), None, Some(40.0), Some(68.0))
                    .center()
                    .child(
                        el().max_w(720.0)
                            .px(12.0)
                            .py(6.0)
                            .radius(pal.radii.control)
                            .backdrop_blur(BackdropBlur::new(14.0))
                            .fill(pal.tint(pal.bg_sidebar, 0.86))
                            .border(1.0, pal.border_subtle)
                            .child(text(cap).font(TYPE_SUB).color(pal.fg).wrap().max_lines(3)),
                    ),
            );
        }
        return overlay;
    }

    // Fallback card while loading or if decode failed
    let fallback_body = if img.is_some_and(|im| im.error().is_some()) {
        col()
            .size(400.0, 220.0)
            .center()
            .gap(8.0)
            .radius(pal.radii.card)
            .fill(pal.bg_mid)
            .child(ui_icon(&icons::IMAGE_OFF, 26.0, pal.red))
            .child(text("Couldn't decode image").font(TYPE_META).color(pal.red))
    } else {
        col()
            .size(400.0, 220.0)
            .center()
            .gap(10.0)
            .radius(pal.radii.card)
            .fill(pal.bg_mid)
            .child(Spinner::new().size(22.0).color(pal.accent).build(kit))
            .child(text("Loading image…").font(TYPE_META).color(pal.fg_muted))
    };

    el().key("lightbox-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(pal.tint(Color::BLACK, 0.82))
        .center()
        .raise()
        .on_press(|st: &mut UiState, tx: &mut Tx| st.close_lightbox(tx))
        .child(
            col()
                .padding(16.0)
                .gap(12.0)
                .radius(pal.radii.panel)
                .fill(pal.bg_sidebar)
                .border(1.0, pal.border_strong)
                .on_press(|_: &mut UiState| {})
                .child(row().gap(12.0).center_y().child(leading).child(trailing))
                .child(fallback_body),
        )
}

pub fn build_video_lightbox(
    s: &UiState,
    vlb: &VideoLightboxState,
    pal: &Palette,
    kit: &Kit,
    win_w: f32,
    win_h: f32,
) -> El {
    let vp_opt = s.video_players.get(&vlb.event_id);
    let is_loading = s.loading_videos.contains(&vlb.event_id);
    let failed_err = s.failed_videos.get(&vlb.event_id);

    let effective_dims = vp_opt.and_then(|vp| vp.dims).or(vlb.dims);
    let max_w = if win_w > 0.0 {
        (win_w - 84.0).clamp(420.0, 1280.0)
    } else {
        920.0
    };
    let max_h = if win_h > 0.0 {
        (win_h - 190.0).clamp(260.0, 780.0)
    } else {
        560.0
    };
    let (stage_w, stage_h) = if let Some((w, h)) = effective_dims
        && w > 0
        && h > 0
    {
        let scale = (max_w / w as f32).min(max_h / h as f32);
        (
            (w as f32 * scale).clamp(320.0, max_w),
            (h as f32 * scale).clamp(220.0, max_h),
        )
    } else {
        (max_w.min(860.0), max_h.min(500.0))
    };

    let mut meta_parts = Vec::new();
    if let Some((w, h)) = effective_dims {
        meta_parts.push(format!("{w}×{h}"));
    }
    if let Some(sz) = vlb.file_size {
        meta_parts.push(format_bytes(sz));
    }
    let meta_str = meta_parts.join(" · ");

    let mxc_open = vlb.mxc.clone();
    let mxc_save = vlb.mxc.clone();
    let enc = vlb.encrypted;
    let keys_open = vlb.keys.clone();
    let keys_save = vlb.keys.clone();
    let fname_open = vlb.filename.clone();
    let fname_save = vlb.filename.clone();

    let mut top_left = row()
        .px(12.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .radius(pal.radii.pill)
        .backdrop_blur(BackdropBlur::new(14.0).saturate(1.25))
        .fill(pal.tint(pal.bg_sidebar, 0.88))
        .border(1.0, pal.border_subtle)
        .child(ui_icon(&icons::FILM, 14.0, pal.purple))
        .child(
            text(&vlb.filename)
                .font(TYPE_META)
                .color(pal.fg)
                .max_w(280.0)
                .truncate_middle(),
        );
    if !meta_str.is_empty() {
        top_left = top_left.child(text(meta_str).font(TYPE_BADGE).color(pal.fg_muted));
    }

    let top_right = row()
        .px(8.0)
        .py(4.0)
        .gap(6.0)
        .center_y()
        .radius(pal.radii.pill)
        .backdrop_blur(BackdropBlur::new(14.0).saturate(1.25))
        .fill(pal.tint(pal.bg_sidebar, 0.88))
        .border(1.0, pal.border_subtle)
        .child(
            row()
                .px(8.0)
                .py(4.0)
                .gap(5.0)
                .center_y()
                .radius(pal.radii.control)
                .hover_fill(pal.bg_elevated)
                .help("Open in external player")
                .on_press(move |st: &mut UiState| {
                    st.emit(UiAction::OpenMediaExternally {
                        mxc: mxc_open.clone(),
                        encrypted: enc,
                        keys: keys_open.clone(),
                        filename: fname_open.clone(),
                    });
                })
                .child(ui_icon(&icons::ARROW_UP_RIGHT, 13.0, pal.fg_mid))
                .child(text("Open").font(TYPE_META).color(pal.fg_mid)),
        )
        .child(
            row()
                .px(9.0)
                .py(4.0)
                .gap(5.0)
                .center_y()
                .radius(pal.radii.pill)
                .fill(pal.accent)
                .help("Save video to disk")
                .on_press(move |_: &mut UiState, tx: &mut Tx| {
                    let mxc_cb = mxc_save.clone();
                    let k_cb = keys_save.clone();
                    tx.save_file(
                        FileDialogOptions {
                            title: "Save video".into(),
                            file_name: Some(fname_save.clone()),
                            ..Default::default()
                        },
                        move |st: &mut UiState, res, _| {
                            if let Ok(Some(dest)) = res {
                                st.emit(UiAction::SaveMediaToPath {
                                    mxc: mxc_cb,
                                    encrypted: enc,
                                    keys: k_cb,
                                    dest,
                                });
                            }
                        },
                    );
                })
                .child(ui_icon(&icons::DOWNLOAD, 13.0, pal.on_accent()))
                .child(text("Save").font(TYPE_META).color(pal.on_accent())),
        )
        .child(
            row()
                .px(8.0)
                .py(4.0)
                .gap(5.0)
                .center_y()
                .radius(pal.radii.control)
                .hover_fill(pal.bg_elevated)
                .help("Return to inline player (Esc)")
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.close_video_lightbox(tx);
                })
                .child(ui_icon(&icons::MINIMIZE_2, 13.0, pal.fg_mid))
                .child(text("Inline").font(TYPE_META).color(pal.fg_mid)),
        )
        .child(
            el().size(26.0, 26.0)
                .center()
                .radius(13.0)
                .hover_fill(pal.bg_elevated)
                .help("Close (Esc)")
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.close_video_lightbox(tx);
                })
                .child(ui_icon(&icons::X, 14.0, pal.fg_mid)),
        );

    let top_bar = row()
        .w(stage_w.max(520.0).min(max_w))
        .center_y()
        .justify_between()
        .on_press(|_: &mut UiState| {})
        .child(top_left)
        .child(top_right);

    let stage_and_controls = if let Some(vp) = vp_opt {
        let p_state = vp.player.state();
        let is_playing = vp.player.is_playing();
        let is_muted = vp.player.muted();
        let is_looping = vp.player.looping();
        let rate = vp.player.rate();
        let rate_label = if rate > 1.8 {
            "2×"
        } else if rate > 1.2 {
            "1.5×"
        } else {
            "1×"
        };
        let eid = vlb.event_id.clone();
        let eid_toggle = eid.clone();
        let eid_play = eid.clone();
        let eid_scrub = eid.clone();
        let eid_mute = eid.clone();
        let eid_speed = eid.clone();
        let eid_loop = eid.clone();
        let drag_path = vp.disk_path.clone();

        let mut video_box = el()
            .key(format!("vlb-stage-{}", vlb.event_id))
            .size(stage_w, stage_h)
            .radius(pal.radii.panel)
            .clip_corners([pal.radii.panel; 4])
            .fill(Color::BLACK)
            .border(1.0, pal.border_strong)
            .box_shadow(Shadow {
                x: 0.0,
                y: 20.0,
                blur: 48.0,
                spread: 0.0,
                color: pal.tint(Color::BLACK, 0.65),
                inset: false,
            })
            .on_press(|_: &mut UiState| {})
            .child(
                el().key(format!("vlb-surf-{}", vlb.event_id))
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .video(&vp.player, SurfaceFit::Fit)
                    .drag_out(move |_st: &UiState| Some(DragItem::new().file(&drag_path)))
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        st.toggle_inline_video(&eid_toggle, tx);
                    })
                    .on_double_press(|st: &mut UiState, tx: &mut Tx| {
                        st.close_video_lightbox(tx);
                    }),
            );

        if p_state == PlayerState::Loading {
            video_box = video_box.child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .center()
                    .child(
                        row()
                            .px(14.0)
                            .py(8.0)
                            .gap(9.0)
                            .center_y()
                            .radius(pal.radii.pill)
                            .fill(pal.tint(Color::BLACK, 0.75))
                            .child(Spinner::new().size(18.0).color(pal.accent).build(kit))
                            .child(text("Starting video…").font(TYPE_META).color(Color::WHITE)),
                    ),
            );
        } else if let PlayerState::Failed(ref err_msg) = p_state {
            let err_label = if err_msg.is_empty() {
                "Couldn't decode video inline — use Open above for external player".to_owned()
            } else {
                format!("Playback error: {err_msg}")
            };
            video_box = video_box.child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .center()
                    .child(
                        col()
                            .center()
                            .gap(8.0)
                            .px(18.0)
                            .py(14.0)
                            .radius(pal.radii.card)
                            .fill(pal.tint(Color::BLACK, 0.82))
                            .child(ui_icon(&icons::FILM, 26.0, pal.red))
                            .child(
                                text(err_label)
                                    .font(TYPE_META)
                                    .color(pal.red)
                                    .max_w(stage_w - 64.0)
                                    .wrap(),
                            ),
                    ),
            );
        } else if !is_playing {
            let eid_center = eid.clone();
            video_box = video_box.child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .center()
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        st.toggle_inline_video(&eid_center, tx);
                    })
                    .child(
                        el().size(64.0, 64.0)
                            .center()
                            .radius(32.0)
                            .backdrop_blur(BackdropBlur::new(12.0))
                            .fill(pal.tint(Color::BLACK, 0.65))
                            .border(2.0, pal.accent)
                            .pl(3.0)
                            .child(ui_icon(&icons::PLAY_FILLED, 26.0, pal.accent)),
                    ),
            );
        }

        let scrub = el()
            .key(format!("vlb-scrub-{}", vlb.event_id))
            .grow(1.0)
            .min_w(120.0)
            .h(20.0)
            .center_y()
            .on_drag(move |st: &mut UiState, d: &mut Drag, tx: &mut Tx| {
                let frac = if d.w > 1.0 {
                    (d.x / d.w).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                match d.phase {
                    Phase::Down | Phase::Move => st.seek_video(&eid_scrub, frac, false, tx),
                    Phase::Up if !d.cancelled && !d.escaped => {
                        st.seek_video(&eid_scrub, frac, true, tx);
                    }
                    _ => {}
                }
            })
            .child(
                el().w_full()
                    .h(5.0)
                    .radius(2.5)
                    .fill(pal.tint(Color::WHITE, 0.22))
                    .child(
                        el().w_full()
                            .h(5.0)
                            .radius(2.5)
                            .origin(0.0, 0.5)
                            .fill(pal.accent)
                            .live_w_frac(vp.progress_live.smooth(Spring::new(0.12, 0.0))),
                    ),
            );

        let control_bar = row()
            .w(stage_w.max(520.0).min(max_w))
            .px(12.0)
            .py(8.0)
            .gap(10.0)
            .center_y()
            .radius(pal.radii.pill)
            .backdrop_blur(BackdropBlur::new(16.0).saturate(1.3))
            .fill(pal.tint(pal.bg_sidebar, 0.90))
            .border(1.0, pal.border_strong)
            .on_press(|_: &mut UiState| {})
            .child(
                el().size(30.0, 30.0)
                    .center()
                    .radius(15.0)
                    .fill(pal.accent)
                    .hover_fill(pal.tint(pal.accent, 0.85))
                    .help(if is_playing { "Pause (Space)" } else { "Play (Space)" })
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        st.toggle_inline_video(&eid_play, tx);
                    })
                    .child(ui_icon(
                        if is_playing {
                            &icons::PAUSE_FILLED
                        } else {
                            &icons::PLAY_FILLED
                        },
                        13.0,
                        pal.on_accent(),
                    )),
            )
            .child(scrub)
            .child(
                text("0:00 / 0:00")
                    .font(TYPE_META)
                    .color(pal.fg)
                    .live_text(&vp.time_live),
            )
            .child(
                el().size(28.0, 28.0)
                    .center()
                    .radius(pal.radii.control)
                    .hover_fill(pal.bg_elevated)
                    .help(if is_muted { "Unmute (M)" } else { "Mute (M)" })
                    .on_press(move |st: &mut UiState| {
                        st.toggle_video_mute(&eid_mute);
                    })
                    .child(ui_icon(
                        if is_muted {
                            &icons::VOLUME_X
                        } else {
                            &icons::VOLUME_2
                        },
                        15.0,
                        if is_muted { pal.red } else { pal.fg },
                    )),
            )
            .child(
                el().px(7.0)
                    .py(4.0)
                    .radius(pal.radii.control)
                    .hover_fill(pal.bg_elevated)
                    .help("Cycle playback speed")
                    .on_press(move |st: &mut UiState| {
                        st.cycle_video_speed(&eid_speed);
                    })
                    .child(text(rate_label).font(TYPE_META).color(pal.fg)),
            )
            .child(
                el().size(28.0, 28.0)
                    .center()
                    .radius(pal.radii.control)
                    .fill(if is_looping {
                        pal.tint(pal.accent, 0.2)
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover_fill(pal.bg_elevated)
                    .help(if is_looping { "Looping on" } else { "Loop video" })
                    .on_press(move |st: &mut UiState| {
                        st.toggle_video_loop(&eid_loop);
                    })
                    .child(ui_icon(
                        &icons::REPEAT,
                        14.0,
                        if is_looping { pal.accent } else { pal.fg_muted },
                    )),
            );

        let mut stack = col().center().gap(10.0).child(video_box).child(control_bar);
        if let Some(cap) = &vlb.caption {
            stack = stack.child(
                el().max_w(stage_w)
                    .px(12.0)
                    .py(6.0)
                    .radius(pal.radii.control)
                    .backdrop_blur(BackdropBlur::new(14.0))
                    .fill(pal.tint(pal.bg_sidebar, 0.86))
                    .border(1.0, pal.border_subtle)
                    .child(text(cap).font(TYPE_SUB).color(pal.fg).wrap().max_lines(2)),
            );
        }
        stack.child(
            text("Space play/pause · ←/→ seek ±5s · M mute · Double-click or Esc to return inline")
                .font(TYPE_BADGE)
                .color(pal.tint(Color::WHITE, 0.55)),
        )
    } else {
        // Still downloading/decrypting before Player mounts
        let body = if let Some(err) = failed_err {
            col()
                .size(440.0, 240.0)
                .center()
                .gap(8.0)
                .radius(pal.radii.panel)
                .fill(pal.bg_mid)
                .border(1.0, pal.tint(pal.red, 0.45))
                .child(ui_icon(&icons::FILM, 26.0, pal.red))
                .child(text(err).font(TYPE_META).color(pal.red))
        } else {
            col()
                .size(440.0, 240.0)
                .center()
                .gap(10.0)
                .radius(pal.radii.panel)
                .fill(pal.bg_mid)
                .border(1.0, pal.border_subtle)
                .child(Spinner::new().size(24.0).color(pal.accent).build(kit))
                .child(
                    text(if is_loading {
                        "Downloading & decrypting video…"
                    } else {
                        "Preparing video…"
                    })
                    .font(TYPE_META)
                    .color(pal.fg_muted),
                )
        };
        body.on_press(|_: &mut UiState| {})
    };

    el().key("video-lightbox-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(pal.tint(Color::BLACK, 0.86))
        .center()
        .transition(Transition::opacity())
        .raise()
        .on_press(|st: &mut UiState, tx: &mut Tx| {
            st.close_video_lightbox(tx);
        })
        .child(
            col()
                .center()
                .gap(12.0)
                .child(top_bar)
                .child(stage_and_controls),
        )
}

pub fn build_drop_overlay(pal: &Palette) -> El {
    el().key("drop-overlay")
        .pin(Some(12.0), Some(12.0), Some(12.0), Some(12.0))
        .center()
        .radius(pal.radii.panel)
        .backdrop_blur(BackdropBlur::new(14.0).saturate(1.2))
        .fill(pal.tint(pal.bg_sidebar, 0.84))
        .border(2.0, pal.accent)
        .transition(Transition::scale(0.97).combined(Transition::opacity()))
        .raise()
        .child(
            col()
                .center()
                .gap(6.0)
                .child(
                    text("Drop files to attach")
                        .font(ui_style(18.0, 700.0))
                        .color(pal.accent),
                )
                .child(
                    text("Encrypted automatically in E2EE rooms")
                        .font(TYPE_SUB)
                        .color(pal.fg_muted),
                ),
        )
}
