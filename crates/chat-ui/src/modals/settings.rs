// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::{action_pill, kv_row, labeled_input, modal_shell, tab_chip, toggle_row};

use rune::{
    El, ScrollSpec, Tx, col, el, row, spacer, text,
};
use rune_kit::{Kit, ScrollBar};

use crate::icons::{self, ui_icon};
use crate::sidebar::build_avatar;
use crate::state::{
    ActiveModal, MemberInspectState, SettingsTab, UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_META, TYPE_ROOM, TYPE_SUB, TYPE_TITLE, ui_style,
};


pub(super) fn build_settings(
    s: &UiState,
    tab: SettingsTab,
    devices: Option<&gomuks_client::GetOwnDevicesResponse>,
    loading_devices: bool,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let tabs = row()
        .gap(6.0)
        .child(tab_chip("Account", tab == SettingsTab::Account, pal, |st| {
            if let Some(ActiveModal::Settings { tab, .. }) = &mut st.active_modal {
                *tab = SettingsTab::Account;
            }
        }))
        .child(tab_chip(
            "Security & Devices",
            tab == SettingsTab::Security,
            pal,
            |st| {
                if let Some(ActiveModal::Settings { tab, .. }) = &mut st.active_modal {
                    *tab = SettingsTab::Security;
                }
            },
        ))
        .child(tab_chip(
            "Preferences",
            tab == SettingsTab::Preferences,
            pal,
            |st| {
                if let Some(ActiveModal::Settings { tab, .. }) = &mut st.active_modal {
                    *tab = SettingsTab::Preferences;
                }
            },
        ));

    let mut card = modal_shell("settings-modal", 540.0, "RuneChat Settings", pal).child(tabs);

    match tab {
        SettingsTab::Account => {
            let cs = &s.chat.client_state;
            card = card
                .child(
                    col()
                        .w_full()
                        .padding(10.0)
                        .gap(5.0)
                        .radius(pal.radii.card)
                        .fill(pal.bg_mid)
                        .child(kv_row("Matrix ID", &cs.user_id, pal))
                        .child(kv_row("Homeserver", &cs.homeserver_url, pal))
                        .child(kv_row("Device ID", &cs.device_id, pal))
                        .child(kv_row(
                            "Sync Status",
                            &{
                                let kind = if s.chat.sync_status.kind.is_empty() {
                                    "ok"
                                } else {
                                    s.chat.sync_status.kind.as_str()
                                };
                                if !s.chat.sync_status.error.is_empty() {
                                    format!(
                                        "{kind} (attempts: {}) · {} · {} rooms",
                                        s.chat.sync_status.error_count,
                                        s.chat.sync_status.error,
                                        s.chat.rooms.len()
                                    )
                                } else {
                                    format!("{kind} · {} rooms loaded", s.chat.rooms.len())
                                }
                            },
                            pal,
                        )),
                )
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .items_end()
                        .child(
                            el().grow(1.0).min_w(0.0).child(labeled_input(
                                "Display Name",
                                "profile-name-input",
                                &s.profile_name_edit,
                                "Your name",
                                pal,
                                |st| &mut st.profile_name_edit,
                            )),
                        )
                        .child(
                            el().px(12.0)
                                .py(8.0)
                                .radius(pal.radii.control)
                                .fill(pal.accent)
                                .on_press(|st: &mut UiState| {
                                    let name = st.profile_name_edit.text.trim().to_owned();
                                    if !name.is_empty() {
                                        st.emit(UiAction::SetDisplayName { name });
                                    }
                                })
                                .child(
                                    text("Save")
                                        .font(TYPE_BADGE)
                                        .color(pal.on_accent()),
                                ),
                        ),
                )
                .child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .child(action_pill("Resume Sync", pal.green, pal, |st| {
                            st.emit(UiAction::ResumeSync)
                        }))
                        .child(action_pill("Pause Sync", pal.yellow, pal, |st| {
                            st.emit(UiAction::PauseSync)
                        }))
                        .child(action_pill("Reset Network", pal.blue, pal, |st| {
                            st.emit(UiAction::ResetNetwork { silent: false })
                        }))
                        .child(spacer())
                        .child(action_pill("Log Out", pal.red, pal, |st| {
                            st.active_modal = None;
                            st.emit(UiAction::Logout);
                        })),
                );
        }
        SettingsTab::Security => {
            let mut list = col()
                .w_full()
                .max_h(340.0)
                .gap(6.0)
                .scroll(ScrollSpec::default());
            if loading_devices {
                list = list.child(text("Loading devices…").font(TYPE_META).color(pal.fg_muted));
            } else if let Some(d) = devices {
                for dev in &d.devices {
                    let is_curr = dev.device_id == s.chat.client_state.device_id;
                    let name = dev
                        .display_name
                        .as_deref()
                        .filter(|x| !x.is_empty())
                        .unwrap_or(&dev.device_id);
                    list = list.child(
                        row()
                            .w_full()
                            .px(10.0)
                            .py(7.0)
                            .gap(8.0)
                            .center_y()
                            .radius(pal.radii.control)
                            .fill(pal.bg_mid)
                            .border(
                                1.0,
                                if is_curr {
                                    pal.green
                                } else {
                                    pal.border_subtle
                                },
                            )
                            .child(
                                col()
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .gap(1.0)
                                    .child(text(name).font(TYPE_ROOM).color(pal.fg).truncate())
                                    .child(
                                        text(format!(
                                            "{}{}",
                                            dev.device_id,
                                            dev.last_seen_ip
                                                .as_deref()
                                                .map(|ip| format!(" · {ip}"))
                                                .unwrap_or_default()
                                        ))
                                        .font(TYPE_BADGE)
                                        .color(pal.fg_muted),
                                    ),
                            )
                            .child(
                                text(if is_curr { "This device" } else { "Signed in" })
                                    .font(TYPE_BADGE)
                                    .color(if is_curr { pal.green } else { pal.fg_muted }),
                            ),
                    );
                }
            }
            card = card
                .child(
                    row()
                        .gap(6.0)
                        .center_y()
                        .child(ui_icon(
                            &icons::SHIELD_CHECK,
                            15.0,
                            if s.chat.client_state.is_verified {
                                pal.green
                            } else {
                                pal.orange
                            },
                        ))
                        .child(
                            text(if s.chat.client_state.is_verified {
                                "Device verified with cross-signing & SSSS key backup active"
                            } else {
                                "Device not verified"
                            })
                            .font(TYPE_META)
                            .color(if s.chat.client_state.is_verified {
                                pal.green
                            } else {
                                pal.orange
                            }),
                        ),
                )
                .child(list.scroll_bar(kit));
        }
        SettingsTab::Preferences => {
            let compact = s.chat.compact_mode;
            let show_state = s.chat.show_state_events;
            let notifs = s.chat.notifications_enabled;
            let cur_sort = s.chat.sidebar_sort;
            let cur_bubble_edge = s.bubbles.settings.edge;
            let bubble_auto_hide = s.bubbles.settings.auto_hide_when_focused;
            let bubble_above_fs = s.bubbles.settings.above_fullscreen;
            let bubble_suppress_os = s.bubbles.settings.suppress_os_notifications;
            let mut bubble_edge_pills = row().gap(6.0);
            for edge in [crate::bubbles::BubbleEdge::Left, crate::bubbles::BubbleEdge::Right] {
                let active = cur_bubble_edge == edge;
                bubble_edge_pills = bubble_edge_pills.child(
                    el().px(9.0)
                        .py(5.0)
                        .radius(pal.radii.control)
                        .fill(if active {
                            pal.tint(pal.accent, 0.2)
                        } else {
                            pal.bg_elevated
                        })
                        .hover_fill(pal.bg_elevated)
                        .border(
                            1.0,
                            if active {
                                pal.accent
                            } else {
                                pal.border_subtle
                            },
                        )
                        .on_press(move |st: &mut UiState| {
                            st.set_bubble_edge(edge);
                        })
                        .child(
                            text(edge.label())
                                .font(TYPE_META)
                                .color(if active { pal.accent } else { pal.fg_mid }),
                        ),
                );
            }
            let mut sort_pills = row().gap(6.0);
            for ord in [
                chat_state::SidebarSortOrder::UnreadFirst,
                chat_state::SidebarSortOrder::RecentActivity,
                chat_state::SidebarSortOrder::Alphabetical,
            ] {
                let active = cur_sort == ord;
                sort_pills = sort_pills.child(
                    el().px(9.0)
                        .py(5.0)
                        .radius(pal.radii.control)
                        .fill(if active {
                            pal.tint(pal.accent, 0.2)
                        } else {
                            pal.bg_elevated
                        })
                        .hover_fill(pal.bg_elevated)
                        .border(
                            1.0,
                            if active {
                                pal.accent
                            } else {
                                pal.border_subtle
                            },
                        )
                        .on_press(move |st: &mut UiState, tx: &mut Tx| {
                            st.set_sidebar_sort(ord, Some(tx));
                        })
                        .child(
                            text(ord.label())
                                .font(TYPE_META)
                                .color(if active { pal.accent } else { pal.fg_mid }),
                        ),
                );
            }
            let prefs_list = col()
                .w_full()
                .min_w(0.0)
                .pr(8.0)
                .max_h(440.0)
                .gap(8.0)
                .scroll(ScrollSpec::default())
                .child(
                    col()
                        .w_full()
                        .padding(10.0)
                        .gap(8.0)
                        .radius(pal.radii.card)
                        .fill(pal.bg_mid)
                        .border(1.0, pal.border_subtle)
                        .child(
                            text("Chat list sort order")
                                .font(ui_style(13.0, 600.0))
                                .color(pal.fg),
                        )
                        .child(
                            text("Choose how conversations are ordered inside each folder")
                                .font(TYPE_SUB)
                                .color(pal.fg_muted)
                                .w_full()
                                .min_w(0.0)
                                .wrap(),
                        )
                        .child(sort_pills),
                )
                .child(toggle_row(
                    "Show spaces rail",
                    "Display the left navigation rail for All Chats, DMs, Unread, and Spaces (Ctrl+Alt+B)",
                    !s.spaces_rail_collapsed,
                    pal,
                    |st| {
                        let next_collapsed = !st.spaces_rail_collapsed;
                        st.set_spaces_rail_collapsed(next_collapsed, None);
                    },
                ))
                .child(toggle_row(
                    "Compact timeline density",
                    "Tighter message spacing and smaller avatars",
                    compact,
                    pal,
                    |st| {
                        st.chat.compact_mode = !st.chat.compact_mode;
                        st.timeline_prefix_ver = st.timeline_prefix_ver.wrapping_add(1);
                        let payload = st.chat.build_runechat_preferences_payload();
                        st.emit(UiAction::SaveRunechatPrefs { payload });
                    },
                ))
                .child(toggle_row(
                    "Show room state events",
                    "Display room name & topic changes inline",
                    show_state,
                    pal,
                    |st| {
                        st.chat.show_state_events = !st.chat.show_state_events;
                        st.timeline_prefix_ver = st.timeline_prefix_ver.wrapping_add(1);
                        let payload = st.chat.build_runechat_preferences_payload();
                        st.emit(UiAction::SaveRunechatPrefs { payload });
                    },
                ))
                .child(toggle_row(
                    "Desktop notifications",
                    "Send Wayland notifications for unfocused rooms",
                    notifs,
                    pal,
                    |st| {
                        st.chat.notifications_enabled = !st.chat.notifications_enabled;
                        let payload = st.chat.build_runechat_preferences_payload();
                        st.emit(UiAction::SaveRunechatPrefs { payload });
                    },
                ))
                .child(
                    col()
                        .w_full()
                        .padding(10.0)
                        .gap(8.0)
                        .radius(pal.radii.card)
                        .fill(pal.bg_mid)
                        .border(1.0, pal.border_subtle)
                        .child(
                            text("Floating contact bubbles")
                                .font(ui_style(13.0, 600.0))
                                .color(pal.fg),
                        )
                        .child(
                            text("Quick-snap edge for floating PiP chat heads (you can also drag bubbles freely anywhere on screen)")
                                .font(TYPE_SUB)
                                .color(pal.fg_muted)
                                .w_full()
                                .min_w(0.0)
                                .wrap(),
                        )
                        .child(bubble_edge_pills),
                )
                .child(toggle_row(
                    "Auto-hide bubbles when RuneChat is focused",
                    "Hide floating bubbles while RuneChat is in front; pop them out when you switch away",
                    bubble_auto_hide,
                    pal,
                    |st| {
                        let next = !st.bubbles.settings.auto_hide_when_focused;
                        st.set_bubble_auto_hide(next);
                    },
                ))
                .child(toggle_row(
                    "Show bubbles over fullscreen apps",
                    "Float bubbles on the Wayland overlay layer even above fullscreen windows",
                    bubble_above_fs,
                    pal,
                    |st| {
                        let next = !st.bubbles.settings.above_fullscreen;
                        st.set_bubble_above_fullscreen(next);
                    },
                ))
                .child(toggle_row(
                    "Suppress OS notifications for visible bubbles",
                    "Use live peek pills instead of duplicate desktop notifications when a contact is bubbled",
                    bubble_suppress_os,
                    pal,
                    |st| {
                        let next = !st.bubbles.settings.suppress_os_notifications;
                        st.set_bubble_suppress_os_notifications(next);
                    },
                ))
                .child(
                    col()
                        .w_full()
                        .padding(10.0)
                        .gap(4.0)
                        .radius(pal.radii.card)
                        .fill(pal.bg_mid)
                        .child(text("KEYBOARD SHORTCUTS").font(TYPE_BADGE).color(pal.accent))
                        .child(text("Ctrl+K Quick Switcher · Ctrl+F Search · Ctrl+G GIFs · Ctrl+Shift+I Room Info · Ctrl+N New Chat · Ctrl+, Settings · Ctrl+\\ Sidebar · Ctrl+Alt+B Spaces Rail · Ctrl+Shift+B Float Bubble · Ctrl+Shift+M Mute · Ctrl+Shift+E Focus Composer · Ctrl+Shift+P Preview · Ctrl+B/I/E Format · Alt+↑/↓ Switch Room · Alt+Shift+↑/↓ Next Unread · ↑ Edit Last").font(TYPE_SUB).color(pal.fg_muted).w_full().min_w(0.0).wrap()),
                );
            card = card.child(prefs_list.scroll_bar(kit));
        }
    }

    card
}

pub(super) fn build_member_profile(s: &UiState, info: &MemberInspectState, pal: &Palette) -> El {
    let uid_dm = info.user_id.clone();
    let uid_kick = info.user_id.clone();
    let uid_ban = info.user_id.clone();
    let rid_kick = info.room_id.clone();
    let rid_ban = info.room_id.clone();

    let mut card = modal_shell("member-profile-modal", 420.0, "User Profile", pal).child(
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(build_avatar(
                s,
                info.avatar_mxc.as_deref(),
                &info.display_name,
                &info.user_id,
                48.0,
                pal,
            ))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(text(&info.display_name).font(TYPE_TITLE).color(pal.fg))
                    .child(text(&info.user_id).font(TYPE_META).color(pal.fg_muted).truncate()),
            ),
    );

    if info.loading {
        card = card.child(
            text("Checking E2EE device keys…")
                .font(TYPE_META)
                .color(pal.fg_muted),
        );
    } else if let Some(enc) = &info.encryption {
        card = card.child(
            col()
                .w_full()
                .padding(9.0)
                .gap(4.0)
                .radius(pal.radii.card)
                .fill(pal.bg_mid)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .child(text("Trust").font(TYPE_META).color(pal.fg_muted))
                        .child(spacer())
                        .child(
                            row()
                                .gap(4.0)
                                .center_y()
                                .child(ui_icon(
                                    &icons::SHIELD_CHECK,
                                    13.0,
                                    if enc.user_trusted {
                                        pal.green
                                    } else {
                                        pal.orange
                                    },
                                ))
                                .child(
                                    text(if enc.user_trusted {
                                        "Verified"
                                    } else {
                                        "Unverified (TOFU)"
                                    })
                                    .font(TYPE_META)
                                    .color(if enc.user_trusted {
                                        pal.green
                                    } else {
                                        pal.fg
                                    }),
                                ),
                        ),
                )
                .child(kv_row("Tracked devices", &enc.devices.len().to_string(), pal)),
        );
    }

    card.child(
        row()
            .w_full()
            .gap(6.0)
            .child(
                el().px(10.0)
                    .py(6.0)
                    .radius(pal.radii.control)
                    .fill(pal.tint(pal.accent, 0.16))
                    .hover_fill(pal.tint(pal.accent, 0.28))
                    .border(1.0, pal.tint(pal.accent, 0.4))
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        st.close_active_modal(tx);
                        if let Some(existing) = st.chat.find_existing_dm_room(&uid_dm) {
                            st.select_room(&existing, tx);
                        } else {
                            st.emit(UiAction::CreateRoom {
                                name: None,
                                topic: None,
                                invite: vec![uid_dm.clone()],
                                is_direct: true,
                                encrypted: true,
                            });
                        }
                    })
                    .child(text("Message (DM)").font(TYPE_BADGE).color(pal.accent)),
            )
            .child(spacer())
            .child(action_pill("Kick", pal.orange, pal, move |st| {
                st.active_modal = None;
                st.emit(UiAction::SetMembership {
                    action: "kick".to_owned(),
                    room_id: rid_kick.clone(),
                    user_id: uid_kick.clone(),
                    reason: String::new(),
                });
            }))
            .child(action_pill("Ban", pal.red, pal, move |st| {
                st.active_modal = None;
                st.emit(UiAction::SetMembership {
                    action: "ban".to_owned(),
                    room_id: rid_ban.clone(),
                    user_id: uid_ban.clone(),
                    reason: String::new(),
                });
            })),
    )
}

