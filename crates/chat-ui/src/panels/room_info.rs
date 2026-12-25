// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::room_media::{build_room_media_tab, build_room_pinned_tab};
use super::{drawer_header, drawer_tab};

use std::rc::Rc;

use rune::{
    El,
    ScrollSpec, Tx, col, el, memo, row, spacer,
    text, text_input,
};
use rune_kit::{Kit, ScrollBar};

use crate::icons::{self, ui_icon};
use crate::sidebar::build_avatar;
use crate::state::{
    ActiveModal, RoomInfoSection, UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_META, TYPE_ROOM, TYPE_SUB, TYPE_TITLE,
};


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

