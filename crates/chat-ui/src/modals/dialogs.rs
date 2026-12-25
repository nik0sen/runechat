// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::{action_pill, labeled_input, modal_shell, tab_chip};

use rune::{
    El, ScrollSpec, Tx, col, el, row, spacer, text, text_input,
};
use rune_kit::{Kit, ScrollBar};

use crate::icons::{self, ui_icon};
use crate::sidebar::build_avatar;
use crate::state::{
    ActiveModal, NewChatTab, UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_BODY, TYPE_META, TYPE_ROOM, TYPE_SUB,
    mono_style, ui_style,
};


pub(super) fn build_forward_modal(
    s: &UiState,
    from_room_id: &str,
    event_id: &str,
    preview: &str,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let q = s.forward_filter_edit.text.trim().to_ascii_lowercase();
    let mut rooms = s.chat.visible_sidebar_rooms();
    if !q.is_empty() {
        rooms.retain(|r| r.name.to_ascii_lowercase().contains(&q));
    }
    rooms.truncate(20);

    let mut list = col()
        .w_full()
        .max_h(300.0)
        .gap(3.0)
        .scroll(ScrollSpec::default());

    for r in rooms {
        let from_rid = from_room_id.to_owned();
        let eid = event_id.to_owned();
        let to_rid = r.room_id.clone();
        let to_name = r.name.clone();
        list = list.child(
            row()
                .key(format!("fwd-{}", r.room_id))
                .w_full()
                .px(8.0)
                .py(6.0)
                .gap(8.0)
                .center_y()
                .radius(pal.radii.control)
                .hover_fill(pal.bg_mid)
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    st.close_active_modal(tx);
                    st.emit(UiAction::ForwardMessage {
                        from_room_id: from_rid.clone(),
                        event_id: eid.clone(),
                        to_room_id: to_rid.clone(),
                    });
                    st.set_toast_tx(format!("Forwarded to {to_name}"), tx);
                })
                .child(build_avatar(
                    s,
                    r.avatar_mxc.as_deref(),
                    &r.name,
                    &r.room_id,
                    26.0,
                    pal,
                ))
                .child(text(&r.name).font(TYPE_ROOM).color(pal.fg).truncate()),
        );
    }

    modal_shell("forward-modal", 440.0, "Forward Message", pal)
        .child(
            el().w_full()
                .px(9.0)
                .py(6.0)
                .radius(pal.radii.control)
                .fill(pal.bg_mid)
                .child(text(preview).font(TYPE_SUB).color(pal.fg_muted).truncate()),
        )
        .child(
            el().w_full()
                .px(10.0)
                .py(7.0)
                .radius(pal.radii.control)
                .fill(pal.bg)
                .border(1.0, pal.accent)
                .child(
                    text_input(&s.forward_filter_edit, TYPE_BODY)
                        .key("forward-filter-input")
                        .single_line()
                        .w_full()
                        .color(pal.fg)
                        .placeholder("Search target room…", pal.fg_muted)
                        .caret(pal.accent, pal.tint(pal.accent, 0.25))
                        .on_edit(|st: &mut UiState| &mut st.forward_filter_edit),
                ),
        )
        .child(list.scroll_bar(kit))
}

pub(super) fn build_event_source(event_id: &str, json: &str, pal: &Palette, kit: &Kit) -> El {
    let json_copy = json.to_owned();
    modal_shell("event-source-modal", 620.0, "Event Source (Decrypted JSON)", pal)
        .child(
            row()
                .w_full()
                .center_y()
                .child(text(event_id).font(TYPE_BADGE).color(pal.fg_muted).truncate())
                .child(spacer())
                .child(
                    el().px(9.0)
                        .py(4.0)
                        .radius(pal.radii.control)
                        .fill(pal.accent)
                        .on_press(move |st: &mut UiState, tx: &mut Tx| {
                            tx.copy(json_copy.clone());
                            st.set_toast_tx("Copied event JSON", tx);
                        })
                        .child(text("Copy JSON").font(TYPE_BADGE).color(pal.on_accent())),
                ),
        )
        .child(
            col()
                .w_full()
                .max_h(440.0)
                .padding(10.0)
                .radius(pal.radii.control)
                .fill(pal.bg)
                .border(1.0, pal.border_subtle)
                .scroll(ScrollSpec::default())
                .child(
                    text(json)
                        .font(mono_style(11.0, 450.0))
                        .color(pal.fg_mid)
                        .wrap_anywhere(),
                )
                .scroll_bar(kit),
        )
}

pub(super) fn build_edit_history(s: &UiState, room_id: &str, event_id: &str, pal: &Palette) -> El {
    let revs = s
        .chat
        .rooms
        .get(room_id)
        .map(|r| r.edit_history_for(event_id))
        .unwrap_or_default();

    let mut list = col()
        .w_full()
        .max_h(360.0)
        .gap(8.0)
        .scroll(ScrollSpec::default());

    for (idx, rev) in revs.iter().enumerate() {
        let tag = if idx == 0 {
            "Original".to_owned()
        } else {
            format!("Edit #{idx}")
        };
        list = list.child(
            col()
                .w_full()
                .padding(9.0)
                .gap(4.0)
                .radius(pal.radii.control)
                .fill(pal.bg_mid)
                .border(1.0, pal.border_subtle)
                .child(
                    row()
                        .w_full()
                        .child(text(tag).font(TYPE_BADGE).color(pal.yellow))
                        .child(spacer())
                        .child(text(&rev.time_label).font(TYPE_BADGE).color(pal.fg_muted)),
                )
                .child(text(&rev.body).font(TYPE_BODY).color(pal.fg).wrap_anywhere()),
        );
    }

    modal_shell("edit-history-modal", 460.0, "Edit History", pal).child(list)
}

pub(super) fn build_create_poll(s: &UiState, room_id: &str, pal: &Palette) -> El {
    let rid = room_id.to_owned();
    modal_shell("create-poll-modal", 440.0, "Create Poll", pal)
        .child(labeled_input(
            "Question",
            "poll-question-input",
            &s.poll_question_edit,
            "What should we do?",
            pal,
            |st| &mut st.poll_question_edit,
        ))
        .child(labeled_input(
            "Option 1",
            "poll-opt1-input",
            &s.poll_opt1_edit,
            "First choice",
            pal,
            |st| &mut st.poll_opt1_edit,
        ))
        .child(labeled_input(
            "Option 2",
            "poll-opt2-input",
            &s.poll_opt2_edit,
            "Second choice",
            pal,
            |st| &mut st.poll_opt2_edit,
        ))
        .child(labeled_input(
            "Option 3 (optional)",
            "poll-opt3-input",
            &s.poll_opt3_edit,
            "Third choice",
            pal,
            |st| &mut st.poll_opt3_edit,
        ))
        .child(labeled_input(
            "Option 4 (optional)",
            "poll-opt4-input",
            &s.poll_opt4_edit,
            "Fourth choice",
            pal,
            |st| &mut st.poll_opt4_edit,
        ))
        .child(
            row()
                .w_full()
                .child(spacer())
                .child(
                    el().px(14.0)
                        .py(8.0)
                        .radius(pal.radii.control)
                        .fill(pal.accent)
                        .on_press(move |st: &mut UiState| {
                            let q = st.poll_question_edit.text.trim().to_owned();
                            let answers: Vec<String> = [
                                st.poll_opt1_edit.text.trim(),
                                st.poll_opt2_edit.text.trim(),
                                st.poll_opt3_edit.text.trim(),
                                st.poll_opt4_edit.text.trim(),
                            ]
                            .into_iter()
                            .filter(|x| !x.is_empty())
                            .map(str::to_owned)
                            .collect();
                            if q.is_empty() || answers.len() < 2 {
                                st.set_toast("Enter a question and at least 2 options");
                                return;
                            }
                            st.active_modal = None;
                            st.emit(UiAction::SendPoll {
                                room_id: rid.clone(),
                                question: q,
                                answers,
                            });
                        })
                        .child(
                            text("Send Poll")
                                .font(ui_style(12.5, 700.0))
                                .color(pal.on_accent()),
                        ),
                ),
        )
}

pub(super) fn build_new_chat(
    s: &UiState,
    tab: NewChatTab,
    preview: Option<&gomuks_client::RoomSummaryResponse>,
    preview_error: Option<&str>,
    busy: bool,
    pal: &Palette,
) -> El {
    let tabs = row()
        .gap(6.0)
        .child(tab_chip(
            "Direct Message",
            tab == NewChatTab::DirectMessage,
            pal,
            |st| {
                if let Some(ActiveModal::NewChat { tab, .. }) = &mut st.active_modal {
                    *tab = NewChatTab::DirectMessage;
                }
            },
        ))
        .child(tab_chip(
            "Create Room",
            tab == NewChatTab::CreateRoom,
            pal,
            |st| {
                if let Some(ActiveModal::NewChat { tab, .. }) = &mut st.active_modal {
                    *tab = NewChatTab::CreateRoom;
                }
            },
        ))
        .child(tab_chip("Join Room", tab == NewChatTab::JoinRoom, pal, |st| {
            if let Some(ActiveModal::NewChat { tab, .. }) = &mut st.active_modal {
                *tab = NewChatTab::JoinRoom;
            }
        }));

    let mut card = modal_shell("new-chat-modal", 460.0, "New Chat / Join Room", pal).child(tabs);

    match tab {
        NewChatTab::DirectMessage => {
            card = card
                .child(labeled_input(
                    "Matrix User ID",
                    "new-chat-input",
                    &s.new_chat_target_edit,
                    "@user:matrix.org",
                    pal,
                    |st| &mut st.new_chat_target_edit,
                ))
                .child(
                    text("Starts an encrypted direct message room. For WhatsApp contacts, use !wa pm <phone> in WhatsApp bridge bot.")
                        .font(TYPE_SUB)
                        .color(pal.fg_muted)
                        .wrap(),
                )
                .child(
                    row().w_full().child(spacer()).child(
                        el().px(14.0)
                            .py(8.0)
                            .radius(pal.radii.control)
                            .fill(pal.accent)
                            .on_press(move |st: &mut UiState, tx: &mut Tx| {
                                if busy {
                                    return;
                                }
                                let target = st.new_chat_target_edit.text.trim().to_owned();
                                if !target.starts_with('@') {
                                    st.set_toast_tx("Enter a full Matrix ID (@user:server)", tx);
                                    return;
                                }
                                st.close_active_modal(tx);
                                if let Some(existing) = st.chat.find_existing_dm_room(&target) {
                                    st.select_room(&existing, tx);
                                } else {
                                    st.emit(UiAction::CreateRoom {
                                        name: None,
                                        topic: None,
                                        invite: vec![target],
                                        is_direct: true,
                                        encrypted: true,
                                    });
                                }
                            })
                            .child(
                                text("Start DM")
                                    .font(ui_style(12.5, 700.0))
                                    .color(pal.on_accent()),
                            ),
                    ),
                );
        }
        NewChatTab::CreateRoom => {
            let enc = s.new_room_encrypted;
            card = card
                .child(labeled_input(
                    "Room Name",
                    "new-chat-input",
                    &s.new_room_name_edit,
                    "Engineering",
                    pal,
                    |st| &mut st.new_room_name_edit,
                ))
                .child(labeled_input(
                    "Topic (optional)",
                    "new-room-topic-input",
                    &s.new_room_topic_edit,
                    "Daily sync & releases",
                    pal,
                    |st| &mut st.new_room_topic_edit,
                ))
                .child(labeled_input(
                    "Invite MXIDs (comma separated, optional)",
                    "new-room-invite-input",
                    &s.new_chat_target_edit,
                    "@alice:server, @bob:server",
                    pal,
                    |st| &mut st.new_chat_target_edit,
                ))
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(
                            row()
                                .px(9.0)
                                .py(5.0)
                                .gap(5.0)
                                .center_y()
                                .radius(pal.radii.control)
                                .fill(if enc {
                                    pal.tint(pal.green, 0.16)
                                } else {
                                    pal.bg_mid
                                })
                                .hover_fill(pal.bg_elevated)
                                .border(
                                    1.0,
                                    if enc {
                                        pal.tint(pal.green, 0.5)
                                    } else {
                                        pal.border_subtle
                                    },
                                )
                                .on_press(|st: &mut UiState| {
                                    st.new_room_encrypted = !st.new_room_encrypted;
                                })
                                .child(ui_icon(
                                    if enc { &icons::LOCK } else { &icons::LOCK_OPEN },
                                    13.0,
                                    if enc { pal.green } else { pal.fg_muted },
                                ))
                                .child(
                                    text(if enc {
                                        "End-to-end encrypted: ON"
                                    } else {
                                        "End-to-end encrypted: OFF"
                                    })
                                    .font(TYPE_BADGE)
                                    .color(if enc { pal.green } else { pal.fg_muted }),
                                ),
                        )
                        .child(spacer())
                        .child(
                            el().px(14.0)
                                .py(8.0)
                                .radius(pal.radii.control)
                                .fill(pal.accent)
                                .on_press(|st: &mut UiState| {
                                    let name = st.new_room_name_edit.text.trim().to_owned();
                                    if name.is_empty() {
                                        st.set_toast("Enter a room name");
                                        return;
                                    }
                                    let topic = st.new_room_topic_edit.text.trim().to_owned();
                                    let invites: Vec<String> = st
                                        .new_chat_target_edit
                                        .text
                                        .split(',')
                                        .map(|x| x.trim().to_owned())
                                        .filter(|x| x.starts_with('@'))
                                        .collect();
                                    let encrypted = st.new_room_encrypted;
                                    st.active_modal = None;
                                    st.emit(UiAction::CreateRoom {
                                        name: Some(name),
                                        topic: (!topic.is_empty()).then_some(topic),
                                        invite: invites,
                                        is_direct: false,
                                        encrypted,
                                    });
                                })
                                .child(
                                    text("Create Room")
                                        .font(ui_style(12.5, 700.0))
                                        .color(pal.on_accent()),
                                ),
                        ),
                );
        }
        NewChatTab::JoinRoom => {
            card = card.child(labeled_input(
                "Room Alias or ID",
                "new-chat-input",
                &s.new_chat_target_edit,
                "#room:matrix.org or !roomid:server",
                pal,
                |st| &mut st.new_chat_target_edit,
            ));
            if let Some(p) = preview {
                card = card.child(
                    col()
                        .w_full()
                        .padding(10.0)
                        .gap(4.0)
                        .radius(pal.radii.card)
                        .fill(pal.bg_mid)
                        .border(1.0, pal.green)
                        .child(
                            text(p.name.as_deref().unwrap_or(&p.room_id))
                                .font(TYPE_ROOM)
                                .color(pal.fg),
                        )
                        .child(
                            text(format!(
                                "{} members{}",
                                p.num_joined_members,
                                p.topic
                                    .as_deref()
                                    .filter(|t| !t.is_empty())
                                    .map(|t| format!(" · {t}"))
                                    .unwrap_or_default()
                            ))
                            .font(TYPE_SUB)
                            .color(pal.fg_muted)
                            .wrap(),
                        ),
                );
            }
            if let Some(err) = preview_error {
                card = card.child(text(err).font(TYPE_META).color(pal.red).wrap());
            }
            card = card.child(
                row()
                    .w_full()
                    .gap(8.0)
                    .child(spacer())
                    .child(
                        el().px(12.0)
                            .py(8.0)
                            .radius(pal.radii.control)
                            .fill(pal.bg_mid)
                            .hover_fill(pal.bg_elevated)
                            .on_press(|st: &mut UiState| {
                                let target = st.new_chat_target_edit.text.trim().to_owned();
                                if !target.is_empty() {
                                    st.emit(UiAction::PreviewRoom {
                                        room_id_or_alias: target,
                                    });
                                }
                            })
                            .child(text("Preview").font(TYPE_META).color(pal.fg_mid)),
                    )
                    .child(
                        el().px(14.0)
                            .py(8.0)
                            .radius(pal.radii.control)
                            .fill(pal.accent)
                            .on_press(|st: &mut UiState| {
                                let target = st.new_chat_target_edit.text.trim().to_owned();
                                if !target.is_empty() {
                                    st.active_modal = None;
                                    st.emit(UiAction::JoinRoom {
                                        room_id: target,
                                        from_invite: false,
                                    });
                                }
                            })
                            .child(
                                text("Join Room")
                                    .font(ui_style(12.5, 700.0))
                                    .color(pal.on_accent()),
                            ),
                    ),
            );
        }
    }

    card
}


pub(super) fn build_confirm_leave(s: &UiState, room_id: &str, room_name: &str, pal: &Palette) -> El {
    let rid = room_id.to_owned();
    let room = s.chat.rooms.get(room_id);
    let is_space = room.is_some_and(|r| r.meta.is_space());
    let is_dm = room.is_some_and(|r| r.meta.dm_partner().is_some());
    let is_bridged = room.is_some_and(|r| r.bridge.is_some())
        || s.chat.bridge_account_for_room(room_id).is_some();
    let (title, body, btn) = if is_space {
        (
            "Leave Space?",
            format!(
                "Leave the \"{room_name}\" Space? Your chats inside it won't be deleted, only removed from this Space view."
            ),
            "Leave Space",
        )
    } else if is_dm {
        (
            "Close Chat?",
            format!(
                "Close your chat with \"{room_name}\"? It will reappear automatically if they message you again."
            ),
            "Close Chat",
        )
    } else if is_bridged {
        (
            "Leave Group?",
            format!(
                "Are you sure you want to leave the \"{room_name}\" group?"
            ),
            "Leave Group",
        )
    } else {
        (
            "Leave Room?",
            format!(
                "Are you sure you want to leave \"{room_name}\"? You may need a new invite to rejoin private rooms."
            ),
            "Leave Room",
        )
    };
    modal_shell("confirm-leave-modal", 380.0, title, pal)
        .child(text(body).font(TYPE_BODY).color(pal.fg_mid).wrap())
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(spacer())
                .child(action_pill("Cancel", pal.fg_mid, pal, |st| {
                    st.active_modal = None
                }))
                .child(
                    el().px(14.0)
                        .py(7.0)
                        .radius(pal.radii.control)
                        .fill(pal.red)
                        .on_press(move |st: &mut UiState| {
                            st.active_modal = None;
                            st.emit(UiAction::LeaveRoom {
                                room_id: rid.clone(),
                            });
                        })
                        .child(
                            text(btn)
                                .font(ui_style(12.5, 700.0))
                                .color(pal.on_accent()),
                        ),
                ),
        )
}

