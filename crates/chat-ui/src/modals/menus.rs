// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::{action_pill, context_menu_shell};

use chat_state::{MessageKind, strip_bridge_suffix};
use rune::{
    El, FileDialogOptions, ScrollSpec, Tx, col, el, row, text, text_input,
};
use rune_kit::{Kit, ScrollBar};

use crate::icons::{self, menu_divider, menu_row, ui_icon};
use crate::state::{
    ActiveModal, EmojiPickerTarget, OrganizeTab, RoomInfoSection, UiAction, UiState,
    build_forward_summary_for_rows, collect_bundle_download_items, is_message_selectable,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_SUB,
};


#[allow(clippy::too_many_arguments)]
pub(super) fn build_message_menu(
    s: &UiState,
    room_id: &str,
    event_id: &str,
    selected_text: Option<&str>,
    target_bundle_item: bool,
    pal: &Palette,
    kit: &Kit,
    max_h: f32,
) -> El {
    let msg = s
        .chat
        .rooms
        .get(room_id)
        .and_then(|r| r.projected.iter().find(|m| m.contains_event_id(event_id)));
    let Some(msg) = msg else {
        return context_menu_shell("msg-menu-empty", 260.0, max_h, "Message", None, pal);
    };

    let is_bundle = matches!(msg.kind, MessageKind::MediaAlbum | MessageKind::FileBundle)
        && msg.bundle_items.len() > 1;
    let target_item = if target_bundle_item && is_bundle {
        msg.bundle_item_by_event_id(event_id)
    } else {
        None
    };
    let all_bundle_event_ids: Vec<String> = if is_bundle {
        msg.bundle_items
            .iter()
            .filter(|b| !b.event_id.starts_with('~'))
            .map(|b| b.event_id.clone())
            .collect()
    } else {
        Vec::new()
    };

    let rid = room_id.to_owned();
    let eid = event_id.to_owned();
    let (room_bridge, _) = s.chat.effective_bridge_for_room(room_id);
    let sender = strip_bridge_suffix(&msg.sender_name, room_bridge.as_ref()).to_owned();
    let preview: String = target_item
        .and_then(|it| {
            it.caption
                .as_deref()
                .or(msg.media_caption.as_deref())
                .or(it.filename.as_deref())
        })
        .or(msg.media_caption.as_deref())
        .unwrap_or(&msg.body)
        .chars()
        .take(72)
        .collect();
    let copy_text = target_item
        .and_then(|it| {
            it.caption
                .clone()
                .or_else(|| msg.media_caption.clone())
                .or_else(|| it.filename.clone())
        })
        .or_else(|| msg.media_caption.clone())
        .unwrap_or_else(|| msg.body.clone());
    let link = format!("https://matrix.to/#/{rid}/{eid}");
    let is_pinned = msg.is_pinned;
    let is_own = msg.is_own;
    let is_editable = is_own
        && matches!(
            msg.kind,
            MessageKind::Text | MessageKind::Emote | MessageKind::Notice
        );
    let is_edited = msg.is_edited;
    let edit_src = msg.edit_source.clone();
    let root_id = msg.thread_root.clone().unwrap_or_else(|| eid.clone());

    let modal_title = if let Some(item) = target_item {
        if let Some(ref name) = item.filename {
            let trimmed: String = name.chars().take(24).collect();
            if name.chars().count() > 24 {
                format!("{trimmed}…")
            } else {
                trimmed
            }
        } else if matches!(msg.kind, MessageKind::MediaAlbum) {
            "Photo Actions".to_owned()
        } else {
            "File Actions".to_owned()
        }
    } else if is_bundle {
        msg.body.clone()
    } else {
        "Message Actions".to_owned()
    };

    let shell = context_menu_shell("msg-menu-modal", 276.0, max_h, &modal_title, None, pal);
    let body_max_h = (max_h - 64.0).max(96.0);
    let mut card = col()
        .key("msg-menu-scroll")
        .w_full()
        .max_h(body_max_h)
        .gap(2.0)
        .scroll(ScrollSpec::default());

    // Item-specific media actions when right-clicking a photo tile or file row inside a bundle
    if let Some(item) = target_item
        && let Some(ref mxc) = item.mxc
    {
        let fname = item
            .filename
            .clone()
            .unwrap_or_else(|| {
                if matches!(msg.kind, MessageKind::MediaAlbum) {
                    "image.png".to_owned()
                } else {
                    "attachment.bin".to_owned()
                }
            });
        let mxc_open = mxc.clone();
        let keys_open = item.keys.clone();
        let enc = item.encrypted;
        let fname_open = fname.clone();
        let mxc_save = mxc.clone();
        let keys_save = item.keys.clone();
        let fname_save = fname.clone();

        card = card.child(menu_row(
            &icons::ARROW_UP_RIGHT,
            "Open Externally",
            false,
            pal,
            move |st, tx| {
                st.emit(UiAction::OpenMediaExternally {
                    mxc: mxc_open.clone(),
                    encrypted: enc,
                    keys: keys_open.clone(),
                    filename: fname_open.clone(),
                });
                st.close_active_modal(tx);
            },
        ));
        card = card.child(menu_row(&icons::DOWNLOAD, "Save As…", false, pal, move |_, tx| {
            let mxc_cb = mxc_save.clone();
            let k_cb = keys_save.clone();
            tx.save_file(
                FileDialogOptions {
                    title: "Save file".into(),
                    file_name: Some(fname_save.clone()),
                    ..Default::default()
                },
                move |st: &mut UiState, res, _| {
                    st.active_modal = None;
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
        }));
        if matches!(msg.kind, MessageKind::MediaAlbum) {
            let cache_key = UiState::media_cache_key(mxc, false);
            if let Some(im) = s.loaded_images.get(&cache_key).cloned()
                && im.size().is_some()
                && im.error().is_none()
            {
                card = card.child(menu_row(&icons::COPY, "Copy Image", false, pal, move |st, tx| {
                    tx.copy_image(&im);
                    st.set_toast_tx("Copied image to clipboard", tx);
                    st.close_active_modal(tx);
                }));
            }
        }
        let all_dl = collect_bundle_download_items(msg);
        if all_dl.len() >= 2 {
            let dl_label = format!("Download All ({})…", all_dl.len());
            card = card.child(menu_row(&icons::DOWNLOAD, &dl_label, false, pal, move |st, tx| {
                st.prompt_download_media_batch(all_dl.clone(), tx);
            }));
        }
        card = card.child(menu_divider(pal));
    } else if is_bundle {
        let all_dl = collect_bundle_download_items(msg);
        if all_dl.len() >= 2 {
            let dl_label = format!("Download All ({})…", all_dl.len());
            card = card
                .child(menu_row(&icons::DOWNLOAD, &dl_label, false, pal, move |st, tx| {
                    st.prompt_download_media_batch(all_dl.clone(), tx);
                }))
                .child(menu_divider(pal));
        }
    }
    if let Some(sel) = selected_text.filter(|t| !t.trim().is_empty()) {
        let sel_owned = sel.to_owned();
        card = card
            .child(menu_row(&icons::COPY, "Copy Selection", false, pal, move |st, tx| {
                tx.copy(sel_owned.clone());
                st.set_toast_tx("Copied selected text", tx);
                st.close_active_modal(tx);
            }))
            .child(menu_divider(pal));
    }
    card = card
        .child(menu_row(&icons::REPLY, "Reply", false, pal, {
            let eid = eid.clone();
            let sender = sender.clone();
            let preview = preview.clone();
            move |st, tx| {
                st.active_modal = None;
                st.start_reply(eid.clone(), sender.clone(), preview.clone(), tx);
            }
        }))
        .child(menu_row(&icons::MESSAGE_SQUARE_TEXT, "Open Thread", false, pal, {
            let rid = rid.clone();
            let root = root_id.clone();
            move |st, tx| {
                st.active_modal = None;
                st.open_thread(rid.clone(), root.clone(), tx);
            }
        }))
        .child(menu_row(&icons::SMILE_PLUS, "Add Reaction…", false, pal, {
            let rid = rid.clone();
            let eid = eid.clone();
            move |st, tx| {
                st.open_emoji_picker(
                    EmojiPickerTarget::Reaction {
                        room_id: rid.clone(),
                        event_id: eid.clone(),
                    },
                    tx,
                );
            }
        }))
        .child({
            let rid_fwd = rid.clone();
            if is_bundle && target_item.is_none() && all_bundle_event_ids.len() > 1 {
                let ids_fwd = all_bundle_event_ids.clone();
                let summary_fwd = build_forward_summary_for_rows(&[msg]);
                let fwd_label = format!("Forward All ({})…", ids_fwd.len());
                menu_row(&icons::FORWARD, &fwd_label, false, pal, move |st, tx| {
                    st.open_forward_events(
                        rid_fwd.clone(),
                        ids_fwd.clone(),
                        summary_fwd.clone(),
                        tx,
                    );
                })
            } else {
                let eid_fwd = eid.clone();
                let preview_fwd = preview.clone();
                menu_row(&icons::FORWARD, "Forward to Room…", false, pal, move |st, tx| {
                    st.open_forward_modal(rid_fwd.clone(), eid_fwd.clone(), preview_fwd.clone(), tx);
                })
            }
        });

    if is_message_selectable(msg) {
        let rid_sel = rid.clone();
        let rk_sel = msg.row_key.clone();
        card = card.child(menu_row(
            &icons::CHECK_CIRCLE_2,
            "Select Messages",
            false,
            pal,
            move |st, tx| {
                st.active_modal = None;
                st.context_anchor = None;
                st.enter_message_selection(rid_sel.clone(), Some(rk_sel.clone()), tx);
            },
        ));
    }

    card = card
        .child(menu_row(
            if is_pinned { &icons::PIN_OFF } else { &icons::PIN },
            if is_pinned { "Unpin Message" } else { "Pin Message" },
            false,
            pal,
            {
                let rid = rid.clone();
                let eid = eid.clone();
                move |st, _| {
                    st.active_modal = None;
                    st.emit(UiAction::TogglePinEvent {
                        room_id: rid.clone(),
                        event_id: eid.clone(),
                        pin: !is_pinned,
                    });
                }
            },
        ));

    if is_editable {
        card = card.child(menu_row(&icons::PENCIL, "Edit Message", false, pal, {
            let eid = eid.clone();
            let src = edit_src.clone();
            move |st, tx| {
                st.close_active_modal(tx);
                st.start_edit(eid.clone(), src.clone(), tx);
            }
        }));
    }

    if is_edited {
        card = card.child(menu_row(&icons::HISTORY, "View Edit History", false, pal, {
            let rid = rid.clone();
            let eid = eid.clone();
            move |st, _| {
                st.active_modal = Some(ActiveModal::EditHistory {
                    room_id: rid.clone(),
                    event_id: eid.clone(),
                });
            }
        }));
    }

    let copy_label = if selected_text.is_some_and(|t| !t.trim().is_empty()) {
        "Copy Full Message"
    } else {
        "Copy Text"
    };
    card = card
        .child(menu_divider(pal))
        .child(menu_row(&icons::COPY, copy_label, false, pal, move |st, tx| {
            tx.copy(copy_text.clone());
            st.set_toast_tx("Copied message text", tx);
            st.close_active_modal(tx);
        }))
        .child(menu_row(&icons::LINK, "Copy Matrix Link", false, pal, move |st, tx| {
            tx.copy(link.clone());
            st.set_toast_tx("Copied matrix.to link", tx);
            st.close_active_modal(tx);
        }))
        .child(menu_row(&icons::CODE, "View Event Source", false, pal, {
            let rid = rid.clone();
            let eid = eid.clone();
            move |st, _| {
                let json = st
                    .chat
                    .rooms
                    .get(&rid)
                    .and_then(|r| r.raw_event_json(&eid))
                    .unwrap_or_else(|| "{}".to_owned());
                st.active_modal = Some(ActiveModal::EventSource {
                    event_id: eid.clone(),
                    json,
                });
            }
        }));

    if is_own {
        card = card.child(menu_divider(pal));
        if target_item.is_some() || !is_bundle {
            let rid_del = rid.clone();
            let eid_del = eid.clone();
            let del_label = if is_bundle {
                "Delete Item"
            } else {
                "Delete / Redact"
            };
            card = card.child(menu_row(&icons::TRASH_2, del_label, true, pal, move |st, _| {
                st.active_modal = None;
                st.emit(UiAction::RedactEvent {
                    room_id: rid_del.clone(),
                    event_id: eid_del.clone(),
                });
            }));
        }
        if is_bundle && !all_bundle_event_ids.is_empty() {
            let count = all_bundle_event_ids.len();
            let rid_all = rid.clone();
            let ids_all = all_bundle_event_ids;
            card = card.child(menu_row(
                &icons::TRASH_2,
                &format!("Delete All ({count})"),
                true,
                pal,
                move |st, _| {
                    st.active_modal = None;
                    for id in &ids_all {
                        st.emit(UiAction::RedactEvent {
                            room_id: rid_all.clone(),
                            event_id: id.clone(),
                        });
                    }
                },
            ));
        }
    }

    shell.child(card.scroll_bar(kit))
}

pub(super) fn build_room_menu(
    s: &UiState,
    room_id: &str,
    pal: &Palette,
    kit: &Kit,
    max_h: f32,
) -> El {
    let Some(room) = s.chat.rooms.get(room_id) else {
        return context_menu_shell("room-menu-empty", 260.0, max_h, "Chat", None, pal);
    };
    let room_bridge_acc = s.chat.bridge_account_for_room(room_id);
    let effective_bridge = room
        .bridge
        .as_ref()
        .or_else(|| room_bridge_acc.as_ref().map(|(b, _)| b));
    let raw_name = room.display_name();
    let clean_name = chat_state::strip_bridge_suffix(&raw_name, effective_bridge).to_owned();
    let rid = room_id.to_owned();
    let is_dm = room.meta.dm_partner().is_some();
    let is_bridged = effective_bridge.is_some();
    let is_fav = room.is_favourite;
    let is_lp = room.is_low_priority;
    let is_muted = room.is_muted;
    let is_unread = room.has_any_unread();
    let is_bubbled = s.is_room_bubbled(room_id);

    let (mute_label, unmute_label, info_label, leave_label) = if is_dm {
        ("Mute Chat", "Unmute Chat", "Contact Info & Media", "Close Chat…")
    } else if is_bridged {
        ("Mute Group", "Unmute Group", "Group Info & Media", "Leave Group…")
    } else {
        ("Mute Room", "Unmute Room", "Room Info & Media", "Leave Room…")
    };

    // Subtle context subtitle (e.g. "WhatsApp · Work · Direct" vs "Group" vs "Matrix Room")
    let kind_label = match effective_bridge {
        Some(b) => {
            let acc_suffix = room_bridge_acc
                .as_ref()
                .filter(|(_, a)| a.account_count > 1)
                .map(|(_, a)| format!(" · {}", a.label))
                .unwrap_or_default();
            format!(
                "{}{} · {}",
                b.label(),
                acc_suffix,
                if is_dm { "Direct" } else { "Group" }
            )
        }
        None => {
            if is_dm {
                "Direct Message".to_owned()
            } else {
                "Matrix Room".to_owned()
            }
        }
    };

    let shell = context_menu_shell(
        "room-menu-modal",
        272.0,
        max_h,
        &clean_name,
        Some(&kind_label),
        pal,
    );
    let body_max_h = (max_h - 84.0).max(96.0);
    let mut card = col()
        .key("room-menu-scroll")
        .w_full()
        .max_h(body_max_h)
        .gap(2.0)
        .scroll(ScrollSpec::default());

    // 1. Single mutually exclusive Read / Unread toggle based on current state
    if is_unread {
        let rid_r = rid.clone();
        card = card.child(menu_row(
            &icons::CHECK_CHECK,
            "Mark as Read",
            false,
            pal,
            move |st, tx| {
                st.active_modal = None;
                st.mark_room_read(&rid_r, Some(tx));
            },
        ));
    } else {
        let rid_u = rid.clone();
        card = card.child(menu_row(
            &icons::MAIL_UNREAD,
            "Mark as Unread",
            false,
            pal,
            move |st, tx| {
                st.active_modal = None;
                st.set_room_marked_unread(&rid_u, true, Some(tx));
            },
        ));
    }

    // 1b. Floating Contact Bubble toggle
    {
        let rid_b = rid.clone();
        card = card.child(menu_row(
            if is_bubbled {
                &icons::PICTURE_IN_PICTURE_OFF
            } else {
                &icons::PICTURE_IN_PICTURE_2
            },
            if is_bubbled {
                "Remove Floating Bubble"
            } else {
                "Float Contact Bubble"
            },
            false,
            pal,
            move |st, tx| {
                st.active_modal = None;
                st.toggle_bubble_room(&rid_b, Some(tx));
            },
        ));
    }

    // 2. Notifications & Priority
    card = card
        .child(menu_row(
            if is_muted {
                &icons::BELL
            } else {
                &icons::BELL_OFF
            },
            if is_muted { unmute_label } else { mute_label },
            false,
            pal,
            {
                let rid_m = rid.clone();
                move |st, _| {
                    st.active_modal = None;
                    st.emit(UiAction::ToggleMute {
                        room_id: rid_m.clone(),
                        muted: !is_muted,
                    });
                }
            },
        ))
        .child(menu_row(
            if is_fav {
                &icons::STAR_FILLED
            } else {
                &icons::STAR
            },
            if is_fav {
                "Remove from Favourites"
            } else {
                "Add to Favourites"
            },
            false,
            pal,
            {
                let rid_f = rid.clone();
                move |st, _| {
                    st.active_modal = None;
                    st.emit(UiAction::SetRoomTag {
                        room_id: rid_f.clone(),
                        favourite: !is_fav,
                        low_priority: false,
                    });
                }
            },
        ))
        .child(menu_row(
            if is_lp {
                &icons::ARROW_UP
            } else {
                &icons::ARROW_DOWN
            },
            if is_lp {
                "Remove Low Priority"
            } else {
                "Move to Low Priority"
            },
            false,
            pal,
            {
                let rid_l = rid.clone();
                move |st, _| {
                    st.active_modal = None;
                    st.emit(UiAction::SetRoomTag {
                        room_id: rid_l.clone(),
                        favourite: false,
                        low_priority: !is_lp,
                    });
                }
            },
        ));

    // 3. Inline custom folder chips (Element-compatible)
    if !s.chat.custom_folders.is_empty() {
        let mut fld_chips = row().w_full().flex_wrap().gap(5.0).px(6.0).py(4.0);
        for f in &s.chat.custom_folders {
            let in_fld = room.custom_tags.contains(&f.tag);
            let rid_f = rid.clone();
            let tag_f = f.tag.clone();
            fld_chips = fld_chips.child(
                row()
                    .px(8.0)
                    .py(4.0)
                    .gap(5.0)
                    .center_y()
                    .radius(pal.radii.control)
                    .fill(if in_fld {
                        pal.tint(pal.accent, 0.18)
                    } else {
                        pal.bg_mid
                    })
                    .hover_fill(pal.bg_elevated)
                    .border(
                        1.0,
                        if in_fld {
                            pal.accent
                        } else {
                            pal.border_subtle
                        },
                    )
                    .on_press(move |st: &mut UiState| {
                        st.toggle_room_in_folder(&rid_f, &tag_f);
                    })
                    .child(ui_icon(
                        if in_fld { &icons::CHECK } else { &icons::PLUS },
                        11.0,
                        if in_fld { pal.accent } else { pal.fg_muted },
                    ))
                    .child(
                        text(&f.name)
                            .font(TYPE_BADGE)
                            .color(if in_fld { pal.accent } else { pal.fg_mid }),
                    ),
            );
        }
        card = card
            .child(menu_divider(pal))
            .child(
                text("FOLDERS")
                    .font(TYPE_BADGE)
                    .color(pal.fg_muted)
                    .px(10.0)
                    .pt(2.0),
            )
            .child(fld_chips);
    }

    // 4. Inspect & Destructive
    card = card
        .child(menu_divider(pal))
        .child(menu_row(&icons::SEARCH, "Search Messages", false, pal, {
            let rid_s = rid.clone();
            move |st, tx| {
                st.close_active_modal(tx);
                st.select_room(&rid_s, tx);
                st.open_search(tx);
            }
        }))
        .child(menu_row(&icons::CHECK_CIRCLE_2, "Select Messages", false, pal, {
            let rid_sel = rid.clone();
            move |st, tx| {
                st.active_modal = None;
                st.context_anchor = None;
                st.select_room(&rid_sel, tx);
                st.enter_message_selection(rid_sel.clone(), None, tx);
            }
        }))
        .child(menu_row(&icons::INFO, info_label, false, pal, {
            let rid_i = rid.clone();
            move |st, tx| {
                st.close_active_modal(tx);
                st.select_room(&rid_i, tx);
                st.open_room_info(RoomInfoSection::Overview);
            }
        }))
        .child(menu_divider(pal))
        .child(menu_row(&icons::LOG_OUT, leave_label, true, pal, move |st, _| {
            st.active_modal = Some(ActiveModal::ConfirmLeave {
                room_id: rid.clone(),
                room_name: clean_name.clone(),
            });
        }));

    shell.child(card.scroll_bar(kit))
}


pub(super) fn build_space_menu(
    s: &UiState,
    space_id: &str,
    pal: &Palette,
    kit: &Kit,
    max_h: f32,
) -> El {
    let Some(sp) = s.chat.rooms.get(space_id) else {
        return context_menu_shell("space-menu-empty", 260.0, max_h, "Space", None, pal);
    };
    let name = sp.display_name();
    let sid = space_id.to_owned();
    let hidden = s.chat.hidden_spaces.contains(space_id);

    let shell = context_menu_shell(
        "space-menu-modal",
        340.0,
        max_h,
        &format!("Space: {name}"),
        None,
        pal,
    );
    let body_max_h = (max_h - 64.0).max(96.0);
    let list = col()
        .key("space-menu-scroll")
        .w_full()
        .max_h(body_max_h)
        .gap(3.0)
        .scroll(ScrollSpec::default())
        .child(menu_row(&icons::LIST_CHECKS, "Manage Rooms in Space…", false, pal, {
            let sid = sid.clone();
            let name = name.clone();
            move |st, tx| {
                st.folder_room_filter_edit.replace_text(String::new());
                st.active_modal = Some(ActiveModal::EditSpaceRooms {
                    space_id: sid.clone(),
                    name: name.clone(),
                });
                tx.focus("space-room-filter-input", false);
            }
        }))
        .child(menu_row(
            if hidden { &icons::EYE } else { &icons::EYE_OFF },
            if hidden {
                "Show Space on Rail"
            } else {
                "Hide Space from Rail"
            },
            false,
            pal,
            {
                let sid = sid.clone();
                move |st, _| {
                    st.toggle_space_hidden(&sid);
                    st.active_modal = None;
                }
            },
        ))
        .child(
            row()
                .w_full()
                .px(6.0)
                .py(2.0)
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
                            text_input(&s.space_rename_edit, TYPE_SUB)
                                .key("space-rename-input")
                                .single_line()
                                .w_full()
                                .color(pal.fg)
                                .placeholder("New space name…", pal.fg_muted)
                                .caret(pal.accent, pal.tint(pal.accent, 0.25))
                                .on_edit(|st: &mut UiState| &mut st.space_rename_edit)
                                .on_submit({
                                    let sid_sub = sid.clone();
                                    move |st: &mut UiState, _tx: &mut Tx| {
                                        let nn = st.space_rename_edit.text.trim().to_owned();
                                        if !nn.is_empty() {
                                            st.emit(UiAction::SetRoomName {
                                                room_id: sid_sub.clone(),
                                                name: nn,
                                            });
                                            st.active_modal = None;
                                        }
                                    }
                                }),
                        ),
                )
                .child(action_pill("Rename", pal.blue, pal, {
                    let sid = sid.clone();
                    move |st| {
                        let nn = st.space_rename_edit.text.trim().to_owned();
                        if !nn.is_empty() {
                            st.emit(UiAction::SetRoomName {
                                room_id: sid.clone(),
                                name: nn,
                            });
                            st.active_modal = None;
                        }
                    }
                })),
        )
        .child(menu_divider(pal))
        .child(menu_row(&icons::LAYOUT_GRID, "Organize All Spaces & Folders…", false, pal, |st, tx| {
            st.open_organize_modal(OrganizeTab::Spaces, tx);
        }))
        .child(menu_divider(pal))
        .child(menu_row(&icons::TRASH_2, "Leave / Remove Space…", true, pal, move |st, _| {
            st.active_modal = Some(ActiveModal::ConfirmLeave {
                room_id: sid.clone(),
                room_name: name.clone(),
            });
        }));

    shell.child(list.scroll_bar(kit))
}

