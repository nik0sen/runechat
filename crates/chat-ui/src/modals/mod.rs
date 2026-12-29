// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

mod dialogs;
mod emoji;
pub mod emoji_catalog;
mod gif;
mod menus;
mod organize;
mod settings;

use self::dialogs::{
    build_confirm_batch_delete, build_confirm_leave, build_create_poll, build_edit_history,
    build_event_source, build_forward_modal, build_new_chat,
};
use self::emoji::build_emoji_picker;
use self::gif::build_gif_picker;
use self::menus::{build_message_menu, build_room_menu, build_space_menu};
use self::organize::{build_edit_folder_rooms, build_edit_space_rooms, build_organize_modal};
use self::settings::{build_member_profile, build_settings};

use rune::tok::motion;
use rune::{
    BackdropBlur, Color, Curve, Easing, El, Shadow,
    Transition, Tx, col, el, row, spacer, text, text_input,
};
use rune_kit::Kit;

use crate::icons::{self, ui_icon};
use crate::state::{
    ActiveModal, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_BODY, TYPE_META, TYPE_ROOM, TYPE_SUB, TYPE_TITLE, glass_panel,
};


pub fn build_active_modal(
    s: &UiState,
    modal: &ActiveModal,
    pal: &Palette,
    kit: &Kit,
    win_w: f32,
    win_h: f32,
) -> El {
    let margin = 12.0;
    let vw = if win_w > 0.0 {
        win_w
    } else {
        s.window_width.max(360.0)
    };
    let vh = if win_h > 0.0 { win_h } else { 820.0 };
    let is_context_menu = matches!(
        modal,
        ActiveModal::MessageMenu { .. }
            | ActiveModal::RoomMenu { .. }
            | ActiveModal::SpaceMenu { .. }
    );
    let (context_pos, context_max_h) = if is_context_menu {
        context_menu_placement(s, modal, vw, vh, margin)
    } else {
        (None, (vh - 2.0 * margin).clamp(160.0, 640.0))
    };

    let card = match modal {
        ActiveModal::EmojiPicker { target } => build_emoji_picker(s, target, pal, kit),
        ActiveModal::GifPicker => build_gif_picker(s, pal, kit),
        ActiveModal::MessageMenu {
            room_id,
            event_id,
            selected_text,
            target_bundle_item,
        } => build_message_menu(
            s,
            room_id,
            event_id,
            selected_text.as_deref(),
            *target_bundle_item,
            pal,
            kit,
            context_max_h,
        ),
        ActiveModal::RoomMenu { room_id } => {
            build_room_menu(s, room_id, pal, kit, context_max_h)
        }
        ActiveModal::ForwardMessages {
            from_room_id,
            event_ids,
            summary,
        } => build_forward_modal(s, from_room_id, event_ids, summary, pal, kit),
        ActiveModal::ConfirmBatchDelete {
            room_id,
            event_ids,
            row_count,
        } => build_confirm_batch_delete(room_id, event_ids, *row_count, pal),
        ActiveModal::EventSource { event_id, json } => build_event_source(event_id, json, pal, kit),
        ActiveModal::EditHistory { room_id, event_id } => {
            build_edit_history(s, room_id, event_id, pal)
        }
        ActiveModal::CreatePoll { room_id } => build_create_poll(s, room_id, pal),
        ActiveModal::NewChat {
            tab,
            preview,
            preview_error,
            busy,
        } => build_new_chat(s, *tab, preview.as_ref(), preview_error.as_deref(), *busy, pal),
        ActiveModal::Settings {
            tab,
            devices,
            loading_devices,
        } => build_settings(s, *tab, devices.as_ref(), *loading_devices, pal, kit),
        ActiveModal::MemberProfile(info) => build_member_profile(s, info, pal),
        ActiveModal::ConfirmLeave { room_id, room_name } => {
            build_confirm_leave(s, room_id, room_name, pal)
        }
        ActiveModal::ManageFolders { tab } => build_organize_modal(s, *tab, pal, kit),
        ActiveModal::EditFolderRooms { tag, name } => {
            build_edit_folder_rooms(s, tag, name, pal, kit)
        }
        ActiveModal::SpaceMenu { space_id } => {
            build_space_menu(s, space_id, pal, kit, context_max_h)
        }
        ActiveModal::EditSpaceRooms { space_id, name } => {
            build_edit_space_rooms(s, space_id, name, pal, kit)
        }
    };

    // Anchor right-click context menus near the pointer, clamped to the live viewport
    if let Some([left, top]) = context_pos {
        return el()
            .key("active-modal-backdrop")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(pal.tint(Color::BLACK, 0.14))
            .transition(Transition::opacity())
            .transition_motion(
                Curve::tween(0.14, Easing::EASE_OUT),
                Curve::tween(0.10, Easing::EASE_IN),
            )
            .raise()
            .on_press(|st: &mut UiState, tx: &mut Tx| st.close_active_modal(tx))
            .child(card.pin(Some(left), Some(top), None, None));
    }

    el().key("active-modal-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(pal.tint(Color::BLACK, 0.62))
        .transition(Transition::opacity())
        .transition_motion(
            Curve::tween(0.16, Easing::EASE_OUT),
            Curve::tween(0.11, Easing::EASE_IN),
        )
        .center()
        .raise()
        .on_press(|st: &mut UiState, tx: &mut Tx| st.close_active_modal(tx))
        .child(card)
}

fn estimate_context_menu_size(s: &UiState, modal: &ActiveModal) -> (f32, f32) {
    match modal {
        ActiveModal::RoomMenu { .. } => {
            // Header + subtitle + 9 standard rows + 2 dividers + paddings + safety buffer.
            let mut h = 408.0;
            if !s.chat.custom_folders.is_empty() {
                let chip_rows = s.chat.custom_folders.len().div_ceil(2) as f32;
                h += 38.0 + chip_rows * 30.0;
            }
            (272.0, h)
        }
        ActiveModal::MessageMenu {
            room_id,
            event_id,
            selected_text,
            target_bundle_item,
        } => {
            let mut rows = 9usize;
            let mut dividers = 1usize;
            if selected_text.as_deref().is_some_and(|t| !t.trim().is_empty()) {
                rows += 1;
                dividers += 1;
            }
            if let Some(msg) = s
                .chat
                .rooms
                .get(room_id)
                .and_then(|r| r.projected.iter().find(|m| m.contains_event_id(event_id)))
            {
                let is_bundle = matches!(
                    msg.kind,
                    chat_state::MessageKind::MediaAlbum | chat_state::MessageKind::FileBundle
                ) && msg.bundle_items.len() > 1;
                if *target_bundle_item && is_bundle {
                    rows += 4;
                    dividers += 1;
                } else if is_bundle {
                    rows += 1;
                    dividers += 1;
                }
                if msg.is_own {
                    rows += if is_bundle { 3 } else { 2 };
                    dividers += 1;
                }
                if msg.is_edited {
                    rows += 1;
                }
            }
            let h = 72.0 + rows as f32 * 33.0 + dividers as f32 * 10.0;
            (276.0, h)
        }
        ActiveModal::SpaceMenu { .. } => (340.0, 290.0),
        _ => (290.0, 460.0),
    }
}

/// Computes `(pinned_left_top, max_card_height)` so a right-click context menu
/// stays strictly inside `[margin, vw - margin] × [margin, vh - margin]`.
pub(crate) fn context_menu_placement(
    s: &UiState,
    modal: &ActiveModal,
    vw: f32,
    vh: f32,
    margin: f32,
) -> (Option<[f32; 2]>, f32) {
    let max_viewport_h = (vh - 2.0 * margin).max(160.0);
    let Some([ax, ay]) = s.context_anchor else {
        return (None, max_viewport_h);
    };
    let (menu_w, est_h) = estimate_context_menu_size(s, modal);
    let clamped_h = est_h.min(max_viewport_h);

    let left = if ax + menu_w <= vw - margin {
        ax.max(margin)
    } else if ax - menu_w >= margin {
        ax - menu_w
    } else {
        (vw - menu_w - margin).max(margin)
    };

    let top = if ay + clamped_h <= vh - margin {
        ay.max(margin)
    } else if ay - clamped_h >= margin {
        ay - clamped_h
    } else {
        (vh - clamped_h - margin).max(margin)
    };

    let avail_h = (vh - top - margin).clamp(160.0, max_viewport_h);
    (Some([left, top]), avail_h)
}

fn context_menu_shell(
    key: &str,
    width: f32,
    max_h: f32,
    title: &str,
    subtitle: Option<&str>,
    pal: &Palette,
) -> El {
    let mut header_text = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(title).font(TYPE_TITLE).color(pal.fg).truncate());
    if let Some(sub) = subtitle {
        header_text = header_text.child(text(sub).font(TYPE_META).color(pal.fg_muted).truncate());
    }
    let header = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .px(4.0)
        .child(header_text)
        .child(
            el().size(26.0, 26.0)
                .center()
                .radius(pal.radii.control)
                .hover_fill(pal.bg_mid)
                .press_scale(0.92)
                .motion(motion::SNAP)
                .help("Close")
                .on_press(|st: &mut UiState, tx: &mut Tx| st.close_active_modal(tx))
                .child(ui_icon(&icons::X, 14.0, pal.fg_muted)),
        );
    let base = col()
        .key(key)
        .w(width)
        .max_h(max_h)
        .padding(12.0)
        .gap(8.0)
        .backdrop_blur(BackdropBlur::new(16.0).saturate(1.25))
        .transition(Transition::scale(0.96).combined(Transition::opacity()))
        .transition_motion(
            Curve::tween(0.15, Easing::EASE_OUT),
            Curve::tween(0.10, Easing::EASE_IN),
        )
        .on_press(|_: &mut UiState| {})
        .child(header);
    glass_panel(base, pal, pal.radii.panel, pal.tint(pal.bg_sidebar, 0.94)).box_shadow(Shadow {
        x: 0.0,
        y: 16.0,
        blur: 40.0,
        spread: 0.0,
        color: pal.tint(Color::BLACK, 0.55),
        inset: false,
    })
}

fn modal_shell(key: &str, width: f32, title: &str, pal: &Palette) -> El {
    let base = col()
        .key(key)
        .w(width)
        .max_h(640.0)
        .padding(14.0)
        .gap(10.0)
        .backdrop_blur(BackdropBlur::new(16.0).saturate(1.25))
        .transition(Transition::scale(0.96).combined(Transition::opacity()))
        .transition_motion(
            Curve::tween(0.15, Easing::EASE_OUT),
            Curve::tween(0.10, Easing::EASE_IN),
        )
        .on_press(|_: &mut UiState| {})
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text(title)
                        .font(TYPE_TITLE)
                        .color(pal.fg)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(
                    el().size(28.0, 28.0)
                        .center()
                        .radius(pal.radii.control)
                        .hover_fill(pal.bg_mid)
                        .press_scale(0.92)
                        .motion(motion::SNAP)
                        .help("Close")
                        .on_press(|st: &mut UiState, tx: &mut Tx| st.close_active_modal(tx))
                        .child(ui_icon(&icons::X, 15.0, pal.fg_muted)),
                ),
        );
    glass_panel(base, pal, pal.radii.panel, pal.tint(pal.bg_sidebar, 0.94)).box_shadow(Shadow {
        x: 0.0,
        y: 16.0,
        blur: 40.0,
        spread: 0.0,
        color: pal.tint(Color::BLACK, 0.55),
        inset: false,
    })
}


fn labeled_input(
    label: &str,
    key: &str,
    edit: &rune::TextEdit,
    placeholder: &str,
    pal: &Palette,
    getter: fn(&mut UiState) -> &mut rune::TextEdit,
) -> El {
    col()
        .w_full()
        .gap(4.0)
        .child(text(label).font(TYPE_BADGE).color(pal.fg_muted))
        .child(
            el().w_full()
                .px(10.0)
                .py(7.0)
                .radius(pal.radii.control)
                .fill(pal.bg)
                .border(1.0, pal.border_strong)
                .child(
                    text_input(edit, TYPE_BODY)
                        .key(key)
                        .single_line()
                        .w_full()
                        .color(pal.fg)
                        .placeholder(placeholder, pal.fg_muted)
                        .caret(pal.accent, pal.tint(pal.accent, 0.25))
                        .on_edit(getter),
                ),
        )
}

fn tab_chip(
    label: &str,
    active: bool,
    pal: &Palette,
    on_click: impl Fn(&mut UiState) + 'static,
) -> El {
    el().px(10.0)
        .py(5.0)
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

fn action_pill(
    label: &str,
    color: Color,
    pal: &Palette,
    on_click: impl Fn(&mut UiState) + 'static,
) -> El {
    el().px(10.0)
        .py(6.0)
        .radius(pal.radii.control)
        .fill(pal.tint(color, 0.16))
        .hover_fill(pal.tint(color, 0.28))
        .border(1.0, pal.tint(color, 0.4))
        .on_press(on_click)
        .child(text(label).font(TYPE_META).color(color))
}

fn kv_row(k: &str, v: &str, pal: &Palette) -> El {
    row()
        .w_full()
        .gap(8.0)
        .child(text(k).font(TYPE_META).color(pal.fg_muted))
        .child(spacer())
        .child(text(v).font(TYPE_META).color(pal.fg).truncate())
}

fn toggle_row(
    title: &str,
    subtitle: &str,
    enabled: bool,
    pal: &Palette,
    on_click: impl Fn(&mut UiState) + 'static,
) -> El {
    row()
        .w_full()
        .min_w(0.0)
        .px(10.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .radius(pal.radii.card)
        .fill(pal.bg_mid)
        .hover_fill(pal.bg_elevated)
        .on_press(on_click)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(title).font(TYPE_ROOM).color(pal.fg).w_full().min_w(0.0).wrap())
                .child(
                    text(subtitle)
                        .font(TYPE_SUB)
                        .color(pal.fg_muted)
                        .w_full()
                        .min_w(0.0)
                        .wrap(),
                ),
        )
        .child(
            el().min_w(42.0)
                .px(9.0)
                .py(3.5)
                .center()
                .radius(pal.radii.pill)
                .fill(if enabled {
                    pal.tint(pal.green, 0.25)
                } else {
                    pal.bg
                })
                .border(1.0, if enabled { pal.green } else { pal.border_strong })
                .child(
                    text(if enabled { "ON" } else { "OFF" })
                        .font(TYPE_BADGE)
                        .color(if enabled { pal.green } else { pal.fg_muted }),
                ),
        )
}

#[cfg(test)]
mod tests {
    use chat_state::CustomFolder;
    use gomuks_client::{
        ClientState, ConnectionStatus, MatrixEvent, RoomMeta, SyncComplete, SyncRoom,
        TimelineTuple,
    };
    use rune::{Env, Runtime};
    use serde_json::json;

    use crate::state::{ActiveModal, UiState};

    fn state_with_folders_and_room() -> UiState {
        let mut st = UiState::new("https://example.org");
        st.chat.set_client_state(ClientState {
            is_logged_in: true,
            is_verified: true,
            user_id: "@alice:example.org".into(),
            device_id: "DEV1".into(),
            homeserver_url: "https://example.org".into(),
            ..Default::default()
        });
        st.chat.set_connection(ConnectionStatus::Connected);

        let mut sync = SyncComplete::default();
        sync.rooms.insert(
            "!room1:example.org".into(),
            SyncRoom {
                meta: Some(RoomMeta {
                    room_id: "!room1:example.org".into(),
                    name: Some("Alex Rivera".into()),
                    dm_user_id: Some("@alex:example.org".into()),
                    sorting_timestamp: 2000,
                    ..Default::default()
                }),
                timeline: vec![TimelineTuple {
                    event_rowid: 1,
                    timeline_rowid: 1,
                }],
                events: vec![MatrixEvent {
                    rowid: 1,
                    room_id: "!room1:example.org".into(),
                    event_id: "$ev1".into(),
                    sender: "@alex:example.org".into(),
                    event_type: "m.room.message".into(),
                    timestamp: 2000,
                    content: json!({ "msgtype": "m.text", "body": "Hello there" }),
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
        sync.rooms.insert(
            "!space1:example.org".into(),
            SyncRoom {
                meta: Some(RoomMeta {
                    room_id: "!space1:example.org".into(),
                    name: Some("Team Space".into()),
                    sorting_timestamp: 1500,
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        st.chat.apply_sync_complete(sync);
        st.chat.custom_folders = vec![
            CustomFolder {
                tag: "u.work".into(),
                name: "Work".into(),
                space_id: String::new(),
            },
            CustomFolder {
                tag: "u.family".into(),
                name: "Family".into(),
                space_id: String::new(),
            },
            CustomFolder {
                tag: "u.projects".into(),
                name: "Projects".into(),
                space_id: String::new(),
            },
            CustomFolder {
                tag: "u.archive".into(),
                name: "Archive".into(),
                space_id: String::new(),
            },
        ];
        st
    }

    #[test]
    fn context_menus_stay_within_viewport_across_short_and_tall_windows() {
        let cases: &[((f32, f32), [f32; 2])] = &[
            ((640.0, 460.0), [140.0, 88.0]),
            ((640.0, 460.0), [140.0, 410.0]),
            ((640.0, 460.0), [610.0, 220.0]),
            ((820.0, 560.0), [150.0, 100.0]),
            ((820.0, 560.0), [790.0, 520.0]),
            ((1200.0, 800.0), [180.0, 120.0]),
            ((1200.0, 800.0), [180.0, 760.0]),
        ];

        for &(viewport, anchor) in cases {
            for (modal, card_key, scroll_key) in [
                (
                    ActiveModal::RoomMenu {
                        room_id: "!room1:example.org".into(),
                    },
                    "room-menu-modal",
                    "room-menu-scroll",
                ),
                (
                    ActiveModal::MessageMenu {
                        room_id: "!room1:example.org".into(),
                        event_id: "$ev1".into(),
                        selected_text: Some("Hello".into()),
                        target_bundle_item: false,
                    },
                    "msg-menu-modal",
                    "msg-menu-scroll",
                ),
                (
                    ActiveModal::SpaceMenu {
                        space_id: "!space1:example.org".into(),
                    },
                    "space-menu-modal",
                    "space-menu-scroll",
                ),
            ] {
                let mut st = state_with_folders_and_room();
                st.window_width = viewport.0;
                st.context_anchor = Some(anchor);
                st.active_modal = Some(modal);

                let mut rt = Runtime::new(st, crate::view, viewport, Env::new(true, 1.0));
                rt.frame(0.0);

                let els = rt.elements();
                let card = els
                    .iter()
                    .find(|e| e.key.as_deref() == Some(card_key))
                    .unwrap_or_else(|| {
                        panic!("missing {card_key} for vp={viewport:?} anchor={anchor:?}")
                    });
                let scroll = els
                    .iter()
                    .find(|e| e.key.as_deref() == Some(scroll_key))
                    .unwrap_or_else(|| {
                        panic!("missing {scroll_key} for vp={viewport:?} anchor={anchor:?}")
                    });

                let [x, y, w, h] = card.rect;
                assert!(
                    x >= 0.0 && x + w <= viewport.0 + 0.5,
                    "{card_key} overflows X in vp={viewport:?} anchor={anchor:?}: rect={:?}",
                    card.rect
                );
                assert!(
                    y >= 0.0 && y + h <= viewport.1 + 0.5,
                    "{card_key} overflows Y in vp={viewport:?} anchor={anchor:?}: rect={:?}",
                    card.rect
                );
                assert!(
                    scroll.rect[1] + scroll.rect[3] <= y + h + 0.5,
                    "{scroll_key} overflows its card in vp={viewport:?}: scroll={:?} card={:?}",
                    scroll.rect,
                    card.rect
                );
            }
        }
    }
}
