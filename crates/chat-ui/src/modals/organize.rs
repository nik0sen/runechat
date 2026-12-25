// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::{action_pill, modal_shell};

use rune::{
    Color, El, ScrollSpec, Tx, col, el, row, text, text_input,
};
use rune_kit::{Kit, ScrollBar};

use crate::icons::{self, checkbox, ui_icon};
use crate::sidebar::build_avatar;
use crate::state::{
    ActiveModal, OrganizeTab, UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_BODY, TYPE_ROOM, TYPE_SUB, ui_style,
};


pub(super) fn build_organize_modal(s: &UiState, tab: OrganizeTab, pal: &Palette, kit: &Kit) -> El {
    let tabs = row()
        .gap(6.0)
        .child(
            row()
                .px(10.0)
                .py(5.0)
                .gap(6.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(if tab == OrganizeTab::Folders {
                    pal.tint(pal.accent, 0.16)
                } else {
                    pal.bg_mid
                })
                .hover_fill(pal.bg_elevated)
                .border(
                    1.0,
                    if tab == OrganizeTab::Folders {
                        pal.accent
                    } else {
                        pal.border_subtle
                    },
                )
                .on_press(|st: &mut UiState| {
                    if let Some(ActiveModal::ManageFolders { tab }) = &mut st.active_modal {
                        *tab = OrganizeTab::Folders;
                    }
                })
                .child(ui_icon(
                    &icons::FOLDER,
                    13.0,
                    if tab == OrganizeTab::Folders {
                        pal.accent
                    } else {
                        pal.fg_muted
                    },
                ))
                .child(
                    text(format!("Folders ({})", s.chat.custom_folders.len()))
                        .font(TYPE_BADGE)
                        .color(if tab == OrganizeTab::Folders {
                            pal.accent
                        } else {
                            pal.fg_muted
                        }),
                ),
        )
        .child(
            row()
                .px(10.0)
                .py(5.0)
                .gap(6.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(if tab == OrganizeTab::Spaces {
                    pal.tint(pal.accent, 0.16)
                } else {
                    pal.bg_mid
                })
                .hover_fill(pal.bg_elevated)
                .border(
                    1.0,
                    if tab == OrganizeTab::Spaces {
                        pal.accent
                    } else {
                        pal.border_subtle
                    },
                )
                .on_press(|st: &mut UiState| {
                    if let Some(ActiveModal::ManageFolders { tab }) = &mut st.active_modal {
                        *tab = OrganizeTab::Spaces;
                    }
                })
                .child(ui_icon(
                    &icons::LAYOUT_GRID,
                    13.0,
                    if tab == OrganizeTab::Spaces {
                        pal.accent
                    } else {
                        pal.fg_muted
                    },
                ))
                .child(
                    text(format!("Spaces ({})", s.chat.all_spaces().len()))
                        .font(TYPE_BADGE)
                        .color(if tab == OrganizeTab::Spaces {
                            pal.accent
                        } else {
                            pal.fg_muted
                        }),
                ),
        );

    let mut card = modal_shell("organize-modal", 520.0, "Organize Folders & Spaces", pal).child(tabs);

    match tab {
        OrganizeTab::Folders => {
            card = card
                .child(
                    text("Custom folders sync two-way with Element (im.vector.web.settings + room tags). Create folders like Family, Work, Friends, then add contacts to them.")
                        .font(TYPE_SUB)
                        .color(pal.fg_muted)
                        .wrap(),
                )
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .child(
                            el().grow(1.0)
                                .min_w(0.0)
                                .px(10.0)
                                .py(7.0)
                                .radius(pal.radii.control)
                                .fill(pal.bg)
                                .border(1.0, pal.accent)
                                .child(
                                    text_input(&s.folder_name_edit, TYPE_BODY)
                                        .key("new-folder-name-input")
                                        .single_line()
                                        .w_full()
                                        .color(pal.fg)
                                        .placeholder("New folder name (e.g. Family, Work)…", pal.fg_muted)
                                        .caret(pal.accent, pal.tint(pal.accent, 0.25))
                                        .on_edit(|st: &mut UiState| &mut st.folder_name_edit)
                                        .on_submit(|st: &mut UiState, _tx: &mut Tx| {
                                            let name = st.folder_name_edit.text.clone();
                                            st.create_custom_folder(name);
                                            st.folder_name_edit.replace_text(String::new());
                                        }),
                                ),
                        )
                        .child(
                            el().px(14.0)
                                .py(7.0)
                                .radius(pal.radii.control)
                                .fill(pal.accent)
                                .on_press(|st: &mut UiState| {
                                    let name = st.folder_name_edit.text.clone();
                                    st.create_custom_folder(name);
                                    st.folder_name_edit.replace_text(String::new());
                                })
                                .child(
                                    text("Create")
                                        .font(ui_style(12.5, 700.0))
                                        .color(pal.on_accent()),
                                ),
                        ),
                );

            let mut list = col()
                .w_full()
                .max_h(320.0)
                .gap(6.0)
                .scroll(ScrollSpec::default());

            if s.chat.custom_folders.is_empty() {
                list = list.child(
                    el().w_full()
                        .py(18.0)
                        .center()
                        .child(text("No custom folders yet").font(TYPE_SUB).color(pal.fg_muted)),
                );
            }

            for f in &s.chat.custom_folders {
                let count = s
                    .chat
                    .rooms
                    .values()
                    .filter(|r| r.custom_tags.contains(&f.tag))
                    .count();
                let tag_rooms = f.tag.clone();
                let name_rooms = f.name.clone();
                let tag_up = f.tag.clone();
                let tag_dn = f.tag.clone();
                let tag_del = f.tag.clone();
                list = list.child(
                    row()
                        .key(format!("org-fld-{}", f.tag))
                        .w_full()
                        .px(10.0)
                        .py(8.0)
                        .gap(6.0)
                        .center_y()
                        .radius(pal.radii.card)
                        .fill(pal.bg_mid)
                        .border(1.0, pal.border_subtle)
                        .child(ui_icon(&icons::FOLDER, 15.0, pal.accent2))
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .child(text(&f.name).font(TYPE_ROOM).color(pal.fg).truncate())
                                .child(
                                    text(format!(
                                        "{count} contact{}",
                                        if count == 1 { "" } else { "s" }
                                    ))
                                    .font(TYPE_BADGE)
                                    .color(pal.fg_muted),
                                ),
                        )
                        .child(
                            el().px(9.0)
                                .py(4.5)
                                .radius(pal.radii.control)
                                .fill(pal.tint(pal.accent, 0.16))
                                .hover_fill(pal.tint(pal.accent, 0.28))
                                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                                    st.folder_name_edit.replace_text(name_rooms.clone());
                                    st.folder_room_filter_edit.replace_text(String::new());
                                    st.active_modal = Some(ActiveModal::EditFolderRooms {
                                        tag: tag_rooms.clone(),
                                        name: name_rooms.clone(),
                                    });
                                    tx.focus("folder-room-filter-input", false);
                                })
                                .child(text("Contacts").font(TYPE_BADGE).color(pal.accent)),
                        )
                        .child(
                            el().size(24.0, 24.0)
                                .center()
                                .radius(pal.radii.control)
                                .fill(pal.bg_elevated)
                                .hover_fill(pal.border_subtle)
                                .on_press(move |st: &mut UiState| {
                                    st.move_custom_folder(&tag_up, -1);
                                })
                                .child(ui_icon(&icons::CHEVRON_UP, 14.0, pal.fg_mid)),
                        )
                        .child(
                            el().size(24.0, 24.0)
                                .center()
                                .radius(pal.radii.control)
                                .fill(pal.bg_elevated)
                                .hover_fill(pal.border_subtle)
                                .on_press(move |st: &mut UiState| {
                                    st.move_custom_folder(&tag_dn, 1);
                                })
                                .child(ui_icon(&icons::CHEVRON_DOWN, 14.0, pal.fg_mid)),
                        )
                        .child(
                            el().size(24.0, 24.0)
                                .center()
                                .radius(pal.radii.control)
                                .fill(pal.tint(pal.red, 0.14))
                                .hover_fill(pal.tint(pal.red, 0.26))
                                .on_press(move |st: &mut UiState| {
                                    st.delete_custom_folder(&tag_del);
                                })
                                .child(ui_icon(&icons::TRASH_2, 13.0, pal.red)),
                        ),
                );
            }
            card = card.child(list.scroll_bar(kit));
        }
        OrganizeTab::Spaces => {
            card = card
                .child(
                    text("Create new Matrix Spaces, hide spaces you don't want on the left rail, manage rooms inside a Space, or leave unwanted Spaces.")
                        .font(TYPE_SUB)
                        .color(pal.fg_muted)
                        .wrap(),
                )
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .child(
                            el().grow(1.0)
                                .min_w(0.0)
                                .px(10.0)
                                .py(7.0)
                                .radius(pal.radii.control)
                                .fill(pal.bg)
                                .border(1.0, pal.accent)
                                .child(
                                    text_input(&s.new_space_name_edit, TYPE_BODY)
                                        .key("new-space-name-input")
                                        .single_line()
                                        .w_full()
                                        .color(pal.fg)
                                        .placeholder("Create new Matrix Space…", pal.fg_muted)
                                        .caret(pal.accent, pal.tint(pal.accent, 0.25))
                                        .on_edit(|st: &mut UiState| &mut st.new_space_name_edit)
                                        .on_submit(|st: &mut UiState, _tx: &mut Tx| {
                                            let name =
                                                st.new_space_name_edit.text.trim().to_owned();
                                            if !name.is_empty() {
                                                st.new_space_name_edit.replace_text(String::new());
                                                st.emit(UiAction::CreateSpace {
                                                    name,
                                                    topic: None,
                                                });
                                            }
                                        }),
                                ),
                        )
                        .child(
                            el().px(14.0)
                                .py(7.0)
                                .radius(pal.radii.control)
                                .fill(pal.accent)
                                .on_press(|st: &mut UiState| {
                                    let name = st.new_space_name_edit.text.trim().to_owned();
                                    if !name.is_empty() {
                                        st.new_space_name_edit.replace_text(String::new());
                                        st.emit(UiAction::CreateSpace { name, topic: None });
                                    }
                                })
                                .child(
                                    text("Create Space")
                                        .font(ui_style(12.5, 700.0))
                                        .color(pal.on_accent()),
                                ),
                        ),
                );

            let mut list = col()
                .w_full()
                .max_h(320.0)
                .gap(6.0)
                .scroll(ScrollSpec::default());

            for sp in s.chat.all_spaces() {
                let hidden = s.chat.hidden_spaces.contains(&sp.room_id);
                let child_count = s.chat.space_descendants(&sp.room_id).len();
                let sid_hide = sp.room_id.clone();
                let sid_rooms = sp.room_id.clone();
                let sname_rooms = sp.name.clone();
                let sid_leave = sp.room_id.clone();
                let sname_leave = sp.name.clone();
                list = list.child(
                    row()
                        .key(format!("org-sp-{}", sp.room_id))
                        .w_full()
                        .px(10.0)
                        .py(8.0)
                        .gap(6.0)
                        .center_y()
                        .radius(pal.radii.card)
                        .fill(pal.bg_mid)
                        .border(1.0, pal.border_subtle)
                        .child(build_avatar(
                            s,
                            sp.avatar_mxc.as_deref(),
                            &sp.name,
                            &sp.room_id,
                            28.0,
                            pal,
                        ))
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .child(text(&sp.name).font(TYPE_ROOM).color(if hidden { pal.fg_muted } else { pal.fg }).truncate())
                                .child(
                                    text(format!(
                                        "{child_count} rooms{}",
                                        if hidden { " · Hidden from rail" } else { "" }
                                    ))
                                    .font(TYPE_BADGE)
                                    .color(pal.fg_muted),
                                ),
                        )
                        .child(
                            el().px(10.0)
                                .py(6.0)
                                .radius(pal.radii.control)
                                .fill(pal.tint(pal.accent, 0.16))
                                .hover_fill(pal.tint(pal.accent, 0.28))
                                .border(1.0, pal.tint(pal.accent, 0.4))
                                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                                    st.folder_room_filter_edit.replace_text(String::new());
                                    st.active_modal = Some(ActiveModal::EditSpaceRooms {
                                        space_id: sid_rooms.clone(),
                                        name: sname_rooms.clone(),
                                    });
                                    tx.focus("space-room-filter-input", false);
                                })
                                .child(text("Rooms").font(TYPE_BADGE).color(pal.accent)),
                        )
                        .child(action_pill(
                            if hidden { "Show" } else { "Hide" },
                            if hidden { pal.green } else { pal.yellow },
                            pal,
                            move |st| {
                                st.toggle_space_hidden(&sid_hide);
                            },
                        ))
                        .child(action_pill("Leave", pal.red, pal, move |st| {
                            st.active_modal = Some(ActiveModal::ConfirmLeave {
                                room_id: sid_leave.clone(),
                                room_name: sname_leave.clone(),
                            });
                        })),
                );
            }
            card = card.child(list.scroll_bar(kit));
        }
    }

    card
}

pub(super) fn build_edit_folder_rooms(
    s: &UiState,
    tag: &str,
    name: &str,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let q = s.folder_room_filter_edit.text.trim().to_ascii_lowercase();
    let mut rooms: Vec<_> = s
        .chat
        .rooms
        .values()
        .filter(|r| !r.meta.is_space())
        .map(|r| {
            (
                r.meta.room_id.clone(),
                r.display_name(),
                r.meta.avatar.clone(),
                r.custom_tags.contains(tag),
                r.meta.sorting_timestamp,
            )
        })
        .collect();
    if !q.is_empty() {
        rooms.retain(|(_, n, _, _, _)| n.to_ascii_lowercase().contains(&q));
    }
    rooms.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| b.4.cmp(&a.4)));
    rooms.truncate(60);

    let mut list = col()
        .w_full()
        .max_h(360.0)
        .gap(3.0)
        .scroll(ScrollSpec::default());

    for (rid, rname, av, in_fld, _) in rooms {
        let tag_c = tag.to_owned();
        let rid_c = rid.clone();
        list = list.child(
            row()
                .key(format!("fr-{rid}"))
                .w_full()
                .px(8.0)
                .py(6.0)
                .gap(8.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(if in_fld {
                    pal.tint(pal.accent, 0.14)
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.bg_mid)
                .on_press(move |st: &mut UiState| {
                    st.toggle_room_in_folder(&rid_c, &tag_c);
                })
                .child(checkbox(in_fld, pal))
                .child(build_avatar(s, av.as_deref(), &rname, &rid, 24.0, pal))
                .child(text(&rname).font(TYPE_ROOM).color(pal.fg).truncate()),
        );
    }

    let tag_ren = tag.to_owned();
    modal_shell("edit-folder-rooms-modal", 480.0, &format!("Folder: {name}"), pal)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(
                    el().grow(1.0)
                        .min_w(0.0)
                        .px(10.0)
                        .py(7.0)
                        .radius(pal.radii.control)
                        .fill(pal.bg)
                        .border(1.0, pal.accent)
                        .child(
                            text_input(&s.folder_room_filter_edit, TYPE_BODY)
                                .key("folder-room-filter-input")
                                .single_line()
                                .w_full()
                                .color(pal.fg)
                                .placeholder("Search contacts/rooms to add or remove…", pal.fg_muted)
                                .caret(pal.accent, pal.tint(pal.accent, 0.25))
                                .on_edit(|st: &mut UiState| &mut st.folder_room_filter_edit),
                        ),
                )
                .child(action_pill("Back", pal.fg_mid, pal, |st| {
                    st.active_modal = Some(ActiveModal::ManageFolders {
                        tab: OrganizeTab::Folders,
                    });
                })),
        )
        .child(list.scroll_bar(kit))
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
                            text_input(&s.folder_name_edit, TYPE_SUB)
                                .key("rename-folder-input")
                                .single_line()
                                .w_full()
                                .color(pal.fg)
                                .placeholder("Rename folder…", pal.fg_muted)
                                .caret(pal.accent, pal.tint(pal.accent, 0.25))
                                .on_edit(|st: &mut UiState| &mut st.folder_name_edit)
                                .on_submit({
                                    let tag_sub = tag_ren.clone();
                                    move |st: &mut UiState, _tx: &mut Tx| {
                                        let nn = st.folder_name_edit.text.trim().to_owned();
                                        if !nn.is_empty() {
                                            st.rename_custom_folder(&tag_sub, nn.clone());
                                            st.folder_name_edit.replace_text(String::new());
                                            if let Some(ActiveModal::EditFolderRooms {
                                                name, ..
                                            }) = &mut st.active_modal
                                            {
                                                *name = nn;
                                            }
                                        }
                                    }
                                }),
                        ),
                )
                .child(action_pill("Rename", pal.yellow, pal, move |st| {
                    let nn = st.folder_name_edit.text.trim().to_owned();
                    if !nn.is_empty() {
                        st.rename_custom_folder(&tag_ren, nn.clone());
                        st.folder_name_edit.replace_text(String::new());
                        if let Some(ActiveModal::EditFolderRooms { name, .. }) =
                            &mut st.active_modal
                        {
                            *name = nn;
                        }
                    }
                })),
        )
}


pub(super) fn build_edit_space_rooms(
    s: &UiState,
    space_id: &str,
    name: &str,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let q = s.folder_room_filter_edit.text.trim().to_ascii_lowercase();
    let current_children = s.chat.space_descendants(space_id);
    let mut rooms: Vec<_> = s
        .chat
        .rooms
        .values()
        .filter(|r| !r.meta.is_space())
        .map(|r| {
            (
                r.meta.room_id.clone(),
                r.display_name(),
                r.meta.avatar.clone(),
                current_children.contains(&r.meta.room_id),
                r.meta.sorting_timestamp,
            )
        })
        .collect();
    if !q.is_empty() {
        rooms.retain(|(_, n, _, _, _)| n.to_ascii_lowercase().contains(&q));
    }
    rooms.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| b.4.cmp(&a.4)));
    rooms.truncate(60);

    let mut list = col()
        .w_full()
        .max_h(380.0)
        .gap(3.0)
        .scroll(ScrollSpec::default());

    for (rid, rname, av, in_space, _) in rooms {
        let sid_c = space_id.to_owned();
        let rid_c = rid.clone();
        list = list.child(
            row()
                .key(format!("sr-{rid}"))
                .w_full()
                .px(8.0)
                .py(6.0)
                .gap(8.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(if in_space {
                    pal.tint(pal.accent, 0.14)
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.bg_mid)
                .on_press(move |st: &mut UiState| {
                    st.emit(UiAction::SetSpaceChild {
                        space_id: sid_c.clone(),
                        child_room_id: rid_c.clone(),
                        add: !in_space,
                    });
                })
                .child(checkbox(in_space, pal))
                .child(build_avatar(s, av.as_deref(), &rname, &rid, 24.0, pal))
                .child(text(&rname).font(TYPE_ROOM).color(pal.fg).truncate()),
        );
    }

    modal_shell("edit-space-rooms-modal", 480.0, &format!("Space Rooms: {name}"), pal)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(
                    el().grow(1.0)
                        .min_w(0.0)
                        .px(10.0)
                        .py(7.0)
                        .radius(pal.radii.control)
                        .fill(pal.bg)
                        .border(1.0, pal.accent)
                        .child(
                            text_input(&s.folder_room_filter_edit, TYPE_BODY)
                                .key("space-room-filter-input")
                                .single_line()
                                .w_full()
                                .color(pal.fg)
                                .placeholder("Search rooms to add/remove from Space…", pal.fg_muted)
                                .caret(pal.accent, pal.tint(pal.accent, 0.25))
                                .on_edit(|st: &mut UiState| &mut st.folder_room_filter_edit),
                        ),
                )
                .child(action_pill("Back", pal.fg_mid, pal, |st| {
                    st.active_modal = Some(ActiveModal::ManageFolders {
                        tab: OrganizeTab::Spaces,
                    });
                })),
        )
        .child(list.scroll_bar(kit))
}

