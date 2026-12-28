// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

mod avatar;
mod rail;
mod row;

pub use avatar::{build_avatar, build_avatar_from_image};
pub use rail::build_spaces_rail;

use self::row::build_room_row;

use std::hash::{Hash, Hasher};

use chat_state::{
    FolderIcon, SidebarInviteRow, SidebarListEntry,
    SpaceFilter,
};
use gomuks_client::ConnectionStatus;
use rune::tok::motion;
use rune::{
    BackdropBlur, Color, Cursor, Drag, El, GrowthSpec, Phase, ScrollSpec, Shadow, Spring,
    Transition, Tx, col, el, memo, row, text, text_input,
};
use rune_kit::{Kit, ScrollBar};

use crate::icons::{self, icon_btn, ui_icon};
use crate::state::{
    ActiveModal, DRAWER_WIDTH, NewChatTab, OrganizeTab, RightDrawerTab,
    SIDEBAR_COLLAPSE_DRAG_THRESHOLD, SIDEBAR_COMPACT_THRESHOLD, SIDEBAR_WIDTH_DEFAULT,
    SIDEBAR_WIDTH_MAX, SIDEBAR_WIDTH_MIN, UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_META, TYPE_ROOM, TYPE_TITLE, mono_style, ui_style,
};


pub(crate) fn format_badge_count(n: i64) -> String {
    if n > 99 {
        "99+".to_owned()
    } else {
        n.to_string()
    }
}

fn quick_hash<T: Hash>(v: &T) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}


pub fn build_room_sidebar(s: &UiState, pal: &Palette, kit: &Kit) -> El {
    let snap = s.sidebar_snapshot();
    let entries_rc = std::rc::Rc::clone(&snap.entries);
    let invites = &snap.invites;
    let compact_sidebar = s.sidebar_width < SIDEBAR_COMPACT_THRESHOLD;
    let is_grouped =
        s.chat.sidebar_filter.trim().is_empty() && !matches!(s.chat.active_space, SpaceFilter::Unread);

    let space_title = match &s.chat.active_space {
        SpaceFilter::Home => "All Chats".to_owned(),
        SpaceFilter::DirectMessages => "Direct Messages".to_owned(),
        SpaceFilter::Unread => "Unread".to_owned(),
        SpaceFilter::Space(sid) => s
            .chat
            .rooms
            .get(sid)
            .map(|r| r.display_name())
            .unwrap_or_else(|| "Space".to_owned()),
    };

    let sort_order = s.chat.sidebar_sort;
    let rail_collapsed = s.spaces_rail_collapsed;
    let mut header = row()
        .key("sidebar-header")
        .w_full()
        .h(52.0)
        .px(if compact_sidebar { 8.0 } else { 10.0 })
        .gap(if compact_sidebar { 2.0 } else { 4.0 })
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border_subtle)
        .child(
            icon_btn(
                "toggle-spaces-rail-btn",
                &icons::SPACES_RAIL,
                26.0,
                14.5,
                false,
                Some(pal.fg_muted),
                pal,
                |st: &mut UiState, tx: &mut Tx| {
                    st.toggle_spaces_rail(Some(tx));
                },
            )
            .help(if rail_collapsed {
                "Show Spaces Rail"
            } else {
                "Hide Spaces Rail"
            })
            .help_keys(["Ctrl", "Alt", "B"]),
        )
        .child(
            text(&space_title)
                .font(TYPE_TITLE)
                .color(pal.fg)
                .truncate()
                .help_when_truncated(&space_title)
                .grow(1.0)
                .min_w(0.0),
        );

    if rail_collapsed && s.chat.active_space != SpaceFilter::Home {
        header = header.child(
            el().key("clear-space-filter-btn")
                .size(20.0, 20.0)
                .center()
                .radius(pal.radii.micro)
                .hover_fill(pal.bg_mid)
                .help("Back to All Chats")
                .on_press(|st: &mut UiState| {
                    st.chat.active_space = SpaceFilter::Home;
                    st.chat.bump();
                })
                .child(ui_icon(&icons::X, 12.0, pal.fg_muted)),
        );
    }

    header = header.child(
        icon_btn(
            "sidebar-sort-btn",
            &icons::ARROW_UP_DOWN,
            28.0,
            14.5,
            false,
            Some(pal.fg_muted),
            pal,
            |st: &mut UiState, tx: &mut Tx| {
                st.cycle_sidebar_sort(tx);
            },
        )
        .help(format!(
            "Sort: {} · Click to switch",
            sort_order.label()
        )),
    );
    if !(compact_sidebar && rail_collapsed) {
        header = header.child(
            icon_btn(
                "sidebar-folders-btn",
                &icons::FOLDERS,
                28.0,
                15.0,
                false,
                Some(pal.fg_muted),
                pal,
                |st: &mut UiState, tx: &mut Tx| {
                    st.open_organize_modal(OrganizeTab::Folders, tx);
                },
            )
            .help("Manage Folders"),
        );
    }
    header = header.child(
        icon_btn(
            "sidebar-new-chat-btn",
            &icons::SQUARE_PEN,
            28.0,
            15.0,
            false,
            Some(pal.fg_muted),
            pal,
            |st: &mut UiState, tx: &mut Tx| {
                st.open_new_chat(NewChatTab::DirectMessage, tx);
            },
        )
        .help("New Chat / Room")
        .help_keys(["Ctrl", "N"]),
    );
    if rail_collapsed {
        let (sync_dot_color, sync_label) = match &s.chat.connection {
            ConnectionStatus::Connected => match s.chat.sync_status.kind.as_str() {
                "ok" | "" => (pal.green, "Connected & synced".to_owned()),
                "waiting" => (pal.yellow, "Syncing…".to_owned()),
                _ => {
                    let detail = if s.chat.sync_status.error.is_empty() {
                        format!("Sync error ({})", s.chat.sync_status.error_count)
                    } else {
                        format!(
                            "Sync error ({}): {}",
                            s.chat.sync_status.error_count, s.chat.sync_status.error
                        )
                    };
                    (pal.red, detail)
                }
            },
            ConnectionStatus::Connecting => (pal.yellow, "Connecting…".to_owned()),
            ConnectionStatus::Reconnecting(_) => (pal.red, "Reconnecting…".to_owned()),
        };
        let profile_tip = if s.chat.client_state.displayname.is_empty() {
            format!("Settings · {sync_label}")
        } else {
            format!("{} · {sync_label}", s.chat.client_state.displayname)
        };
        header = header.child(
            el().key("rail-settings")
                .size(28.0, 28.0)
                .center()
                .radius(14.0)
                .hover_fill(pal.bg_mid)
                .help(profile_tip)
                .help_keys(["Ctrl", ","])
                .on_press(|st: &mut UiState| st.open_settings())
                .child(build_avatar(
                    s,
                    if s.chat.client_state.avatar_url.starts_with("mxc://") {
                        Some(s.chat.client_state.avatar_url.as_str())
                    } else {
                        None
                    },
                    if s.chat.client_state.displayname.is_empty() {
                        &s.chat.client_state.user_id
                    } else {
                        &s.chat.client_state.displayname
                    },
                    &s.chat.client_state.user_id,
                    24.0,
                    pal,
                ))
                .child(
                    el().pin(None, None, Some(1.0), Some(1.0))
                        .size(7.5, 7.5)
                        .radius(3.75)
                        .fill(sync_dot_color)
                        .border(1.5, pal.bg_sidebar),
                ),
        );
    }

    let has_filter = !s.sidebar_filter_edit.text.is_empty();
    let mut filter_row = row()
        .w_full()
        .px(9.0)
        .py(6.0)
        .gap(7.0)
        .center_y()
        .radius(pal.radii.control)
        .fill(pal.bg)
        .border(1.0, pal.border_subtle)
        .focus_within_ring(1.0, -1.0, pal.border_strong)
        .child(ui_icon(&icons::SEARCH, 13.0, pal.fg_muted))
        .child(
            text_input(&s.sidebar_filter_edit, ui_style(12.5, 450.0))
                .key("sidebar-filter-input")
                .label("Filter rooms")
                .single_line()
                .grow(1.0)
                .min_w(0.0)
                .color(pal.fg)
                .placeholder("Filter rooms… (Ctrl+K)", pal.fg_muted)
                .caret(pal.accent, pal.tint(pal.accent, 0.25))
                .on_edit(|st: &mut UiState| &mut st.sidebar_filter_edit)
                .on_input_change(|st: &mut UiState, _tx: &mut Tx| {
                    st.chat.sidebar_filter = st.sidebar_filter_edit.text.clone();
                    st.chat.bump();
                })
                .on_submit(|st: &mut UiState, tx: &mut Tx| {
                    let first_room = st
                        .sidebar_snapshot()
                        .entries
                        .iter()
                        .find_map(|e| match e {
                            SidebarListEntry::Room(r) => Some(r.room_id.clone()),
                            _ => None,
                        });
                    if let Some(rid) = first_room {
                        st.sidebar_filter_edit.replace_text(String::new());
                        st.chat.sidebar_filter.clear();
                        st.select_room(&rid, tx);
                    }
                }),
        );
    if has_filter {
        filter_row = filter_row.child(
            el().key("sidebar-filter-clear")
                .size(18.0, 18.0)
                .center()
                .radius(pal.radii.micro)
                .hover_fill(pal.bg_mid)
                .help("Clear filter")
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.sidebar_filter_edit.replace_text(String::new());
                    st.chat.sidebar_filter.clear();
                    st.chat.bump();
                    tx.focus("sidebar-filter-input", false);
                })
                .child(ui_icon(&icons::X, 12.0, pal.fg_muted)),
        );
    }

    let filter_box = el()
        .key("sidebar-filter-wrap")
        .w_full()
        .px(10.0)
        .py(8.0)
        .child(filter_row);

    let mut list_col = col()
        .key("room-list-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(6.0)
        .pb(8.0)
        .scroll(ScrollSpec::default())
        .scroll_anchor_off_top();

    if !invites.is_empty() {
        list_col = list_col.child(build_invites_section(invites, pal));
    }

    let selected_id = s.chat.selected_room_id.clone();
    let selected_id_ver = selected_id.clone();
    let theme_ver = s.theme_ver;
    let pal_copy = *pal;

    let sticky_indices: Vec<usize> = entries_rc
        .iter()
        .enumerate()
        .filter_map(|(i, e)| matches!(e, SidebarListEntry::FolderHeader { .. }).then_some(i))
        .collect();
    let entries_for_key = std::rc::Rc::clone(&entries_rc);
    let entries_for_render = std::rc::Rc::clone(&entries_rc);
    let count = entries_rc.len();
    let mut virtual_rooms = col()
        .key("room-list-virtual")
        .w_full()
        .growth(GrowthSpec {
            spring: Spring::new(0.14, 0.0),
            edge: rune::edge::NO_MASK,
        })
        .scroll_anchor_off_top()
        .virtual_rows(
            count,
            57.0,
            move |_st: &UiState, i| match &entries_for_key[i] {
                SidebarListEntry::FolderHeader { id, .. } => format!("fld:{id}").into(),
                SidebarListEntry::Room(r) => r.room_id.clone().into(),
            },
            move |st: &UiState, i| match &entries_for_render[i] {
                SidebarListEntry::FolderHeader {
                    id,
                    name,
                    count,
                    unread_notifications,
                    unread_highlights,
                    collapsed,
                    is_custom,
                    icon,
                } => {
                    let add_top_gap = i > 0;
                    let rev = (
                        quick_hash(&name),
                        *count,
                        *unread_notifications,
                        *unread_highlights,
                        *collapsed,
                        *is_custom,
                        add_top_gap,
                        theme_ver,
                    );
                    memo(format!("fld:{id}"), rev, || {
                        build_folder_header_row(
                            id,
                            name,
                            *count,
                            *unread_notifications,
                            *unread_highlights,
                            *collapsed,
                            *is_custom,
                            *icon,
                            add_top_gap,
                            &pal_copy,
                        )
                    })
                }
                SidebarListEntry::Room(row_data) => {
                    let is_sel = selected_id.as_deref() == Some(row_data.room_id.as_str());
                    let av_loaded = st.is_media_loaded(row_data.avatar_mxc.as_deref(), true);
                    let av_ready = st.is_media_ready(row_data.avatar_mxc.as_deref(), true);
                    let is_bubbled = st.is_room_bubbled(&row_data.room_id);
                    let flags: u16 = u16::from(is_sel)
                        | (u16::from(row_data.marked_unread) << 1)
                        | (u16::from(row_data.is_favourite) << 2)
                        | (u16::from(row_data.is_low_priority) << 3)
                        | (u16::from(row_data.typing_text.is_some()) << 4)
                        | (u16::from(row_data.is_muted) << 5)
                        | (u16::from(av_loaded) << 6)
                        | (u16::from(av_ready) << 7)
                        | (u16::from(is_grouped) << 8)
                        | (u16::from(row_data.has_draft) << 9)
                        | (u16::from(compact_sidebar) << 10)
                        | (u16::from(is_bubbled) << 11);
                    let text_hash = quick_hash(&(
                        &row_data.name,
                        &row_data.preview,
                        &row_data.preview_reaction,
                        &row_data.draft_preview,
                        &row_data.typing_text,
                        &row_data.time_label,
                        &row_data.bridge,
                        &row_data.bridge_account,
                    ));
                    let rev = (
                        flags,
                        row_data.sorting_timestamp,
                        row_data.unread_notifications,
                        row_data.unread_highlights,
                        row_data.unread_messages,
                        text_hash,
                        theme_ver,
                    );
                    memo(&row_data.room_id, rev, || {
                        build_room_row(st, row_data, is_sel, is_grouped, compact_sidebar, &pal_copy)
                    })
                }
            },
        )
        .virtual_rows_version((
            s.chat.state_revision,
            is_grouped,
            s.theme_ver,
            s.avatar_media_ver,
            s.bubbles.revision,
            compact_sidebar,
            selected_id_ver,
            snap.minute_bucket,
        ))
        .on_visible_rows(|st: &mut UiState, range| {
            st.queue_media_for_visible_sidebar(range);
            false
        })
        .virtual_overscan(0.5, 0.5);

    if !sticky_indices.is_empty() {
        virtual_rooms = virtual_rooms.virtual_sticky_headers(sticky_indices);
    }

    list_col = list_col.child(virtual_rooms);

    col()
        .key("room-sidebar")
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(pal.bg_sidebar)
        .child(header)
        .child(filter_box)
        .child(list_col.scroll_bar(kit))
}

/// Interactive drag-to-resize divider between the contact sidebar and the chat pane.
///
/// Supports smooth 1px dragging, magnetic snap to default (264px), drag-past-left collapse,
/// double-click reset, hover glow, and a live width pill while dragging.
pub fn build_sidebar_resize_handle(s: &UiState, pal: &Palette, win_w: f32) -> El {
    let drawer_reserve = if s.right_drawer != RightDrawerTab::None && (win_w == 0.0 || win_w >= 640.0) {
        DRAWER_WIDTH
    } else {
        0.0
    };
    let rail_w = s.spaces_rail_width();
    let max_allowed = if win_w > 0.0 {
        (win_w - rail_w - drawer_reserve - 320.0).clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX)
    } else {
        SIDEBAR_WIDTH_MAX
    };
    let active = s.sidebar_resizing;
    let will_collapse = s.sidebar_drag_will_collapse;

    // 1px visual seam in flex layout, with a generous 9px invisible grab zone overlapping both sides.
    let grab_zone = el()
        .key("sidebar-resize-handle")
        .pin(Some(-4.0), Some(0.0), Some(-4.0), Some(0.0))
        .w(9.0)
        .cursor(Cursor::ResizeEw)
        .hover_group()
        .help("Drag to resize sidebar · Double-click to reset")
        .on_double_press(|st: &mut UiState, tx: &mut Tx| {
            st.reset_sidebar_width(tx);
        })
        .on_drag(move |st: &mut UiState, d: &mut Drag, _tx: &mut Tx| match d.phase {
            Phase::Down => {
                d.data = st.sidebar_width;
                st.sidebar_resizing = true;
                st.sidebar_drag_will_collapse = false;
            }
            Phase::Move => {
                let raw = d.data + d.dx;
                if raw < SIDEBAR_COLLAPSE_DRAG_THRESHOLD {
                    st.sidebar_drag_will_collapse = true;
                    st.sidebar_width = SIDEBAR_WIDTH_MIN;
                } else {
                    st.sidebar_drag_will_collapse = false;
                    st.set_sidebar_width_live(raw, max_allowed);
                }
            }
            Phase::Up => {
                if d.cancelled || d.escaped {
                    st.sidebar_width = d.data;
                } else if st.sidebar_drag_will_collapse {
                    st.sidebar_collapsed = true;
                    st.sidebar_width = d.data;
                } else {
                    st.persist_sidebar_width();
                }
                st.sidebar_resizing = false;
                st.sidebar_drag_will_collapse = false;
            }
        })
        // Crisp centered indicator bar: subtle hairline at rest, glowing accent on hover/drag
        .child(
            el().pin(Some(3.0), Some(0.0), Some(3.0), Some(0.0))
                .w(if active { 2.5 } else { 2.0 })
                .fill(if will_collapse {
                    pal.red
                } else if active {
                    pal.accent
                } else {
                    pal.tint(pal.accent, 0.72)
                })
                .group_opacity(if active { 1.0 } else { 0.0 }, 1.0),
        )
        // Tactile center grip pill on hover/drag
        .child(
            el().pin(Some(2.0), Some(0.0), Some(2.0), Some(0.0))
                .center()
                .child(
                    el().w(3.0)
                        .h(34.0)
                        .radius(2.0)
                        .fill(if will_collapse {
                            pal.red
                        } else if active {
                            pal.accent
                        } else {
                            pal.fg_muted
                        })
                        .group_opacity(if active { 1.0 } else { 0.0 }, 0.9),
                ),
        );

    let mut seam = el()
        .key("sidebar-resize-seam")
        .w(1.0)
        .h_full()
        .fill(if active {
            if will_collapse { pal.red } else { pal.accent }
        } else {
            pal.border_subtle
        })
        .raise()
        .child(grab_zone);

    if active {
        let w = s.sidebar_width.round() as i32;
        let label = if will_collapse {
            "Release to hide".to_owned()
        } else if (s.sidebar_width - SIDEBAR_WIDTH_DEFAULT).abs() < 0.5 {
            format!("Default · {w}px")
        } else if s.sidebar_width < SIDEBAR_COMPACT_THRESHOLD {
            format!("Compact · {w}px")
        } else {
            format!("{w}px")
        };
        seam = seam.child(
            el().key("sidebar-width-pill")
                .pin(Some(10.0), Some(14.0), None, None)
                .px(8.0)
                .py(3.5)
                .radius(pal.radii.pill)
                .backdrop_blur(BackdropBlur::new(12.0).saturate(1.25))
                .fill(pal.tint(pal.bg_elevated, 0.92))
                .border(
                    1.0,
                    if will_collapse { pal.red } else { pal.accent },
                )
                .box_shadow(Shadow {
                    x: 0.0,
                    y: 4.0,
                    blur: 12.0,
                    spread: 0.0,
                    color: pal.tint(Color::BLACK, 0.35),
                    inset: false,
                })
                .child(
                    text(label)
                        .font(TYPE_BADGE)
                        .color(if will_collapse { pal.red } else { pal.accent }),
                ),
        );
    }

    seam
}

#[allow(clippy::too_many_arguments)]
fn build_folder_header_row(
    id: &str,
    name: &str,
    count: usize,
    unread_notifs: i64,
    unread_highlights: i64,
    collapsed: bool,
    is_custom: bool,
    folder_icon: FolderIcon,
    add_top_gap: bool,
    pal: &Palette,
) -> El {
    let fid = id.to_owned();
    let fid_edit = id.to_owned();
    let fname_edit = name.to_owned();
    let (ic, accent) = match folder_icon {
        FolderIcon::Favourites => (&icons::STAR_FILLED, pal.tint(pal.yellow, 0.72)),
        FolderIcon::Custom => (&icons::FOLDER, pal.fg_muted),
        FolderIcon::Chats => (&icons::MESSAGE_SQUARE, pal.fg_muted),
        FolderIcon::LowPriority => (&icons::ARROW_DOWN, pal.fg_muted),
    };

    let mut r = row()
        .w_full()
        .h(28.0)
        .px(6.0)
        .mt(if add_top_gap { 8.0 } else { 2.0 })
        .mb(2.0)
        .gap(5.0)
        .center_y()
        .hover_group()
        .radius(pal.radii.control)
        .fill(pal.bg_sidebar)
        .press_scale(0.99)
        .motion(motion::SNAP)
        .frame_motion(Spring::new(0.16, 0.0))
        .stuck_shadow(Shadow {
            x: 0.0,
            y: 2.0,
            blur: 6.0,
            spread: 0.0,
            color: pal.tint(Color::BLACK, 0.28),
            inset: false,
        })
        .hover_fill(pal.tint(pal.bg_mid, 0.7))
        .on_press(move |st: &mut UiState| {
            st.toggle_folder_collapsed(&fid);
        })
        .child(
            ui_icon(&icons::CHEVRON_RIGHT, 12.0, pal.fg_muted)
                .key(format!("fld-chev-{id}"))
                .rotate(if collapsed {
                    0.0
                } else {
                    std::f32::consts::FRAC_PI_2
                })
                .rotate_motion(Spring::new(0.16, 0.0)),
        )
        .child(ui_icon(ic, 12.0, accent))
        .child(
            text(name.to_uppercase())
                .font(TYPE_BADGE)
                .color(if is_custom || matches!(folder_icon, FolderIcon::Favourites) {
                    pal.fg_mid
                } else {
                    pal.fg_muted
                })
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            text(count.to_string())
                .font(TYPE_BADGE)
                .color(pal.fg_muted),
        );

    if collapsed && unread_highlights > 0 {
        r = r.child(
            el().key(format!("fld-badge-{id}"))
                .min_w(18.0)
                .h(17.0)
                .px(5.0)
                .center()
                .radius(8.5)
                .fill(pal.red)
                .transition(Transition::scale(0.75).combined(Transition::opacity()))
                .transition_motion(motion::POP, motion::INSTANT_EXIT)
                .child(
                    text(format_badge_count(unread_highlights))
                        .font(mono_style(9.5, 800.0))
                        .color(pal.on_accent()),
                ),
        );
    } else if collapsed && unread_notifs > 0 {
        r = r.child(
            el().key(format!("fld-badge-{id}"))
                .min_w(18.0)
                .h(17.0)
                .px(5.0)
                .center()
                .radius(8.5)
                .fill(pal.accent)
                .transition(Transition::scale(0.75).combined(Transition::opacity()))
                .transition_motion(motion::POP, motion::INSTANT_EXIT)
                .child(
                    text(format_badge_count(unread_notifs))
                        .font(mono_style(9.5, 800.0))
                        .color(pal.on_accent()),
                ),
        );
    }

    if is_custom {
        r = r.child(
            el().size(20.0, 20.0)
                .center()
                .radius(pal.radii.micro)
                .group_opacity(0.0, 1.0)
                .hover_fill(pal.bg_elevated)
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    st.folder_name_edit.replace_text(fname_edit.clone());
                    st.folder_room_filter_edit.replace_text(String::new());
                    st.active_modal = Some(ActiveModal::EditFolderRooms {
                        tag: fid_edit.clone(),
                        name: fname_edit.clone(),
                    });
                    tx.focus("folder-room-filter-input", false);
                })
                .help("Edit folder rooms")
                .child(ui_icon(&icons::PLUS, 12.0, pal.fg_mid)),
        );
    }

    r
}

fn build_invites_section(invites: &[SidebarInviteRow], pal: &Palette) -> El {
    let mut section = col()
        .key("invites-section")
        .w_full()
        .gap(4.0)
        .pb(8.0)
        .child(
            text(format!("INVITES ({})", invites.len()))
                .font(TYPE_BADGE)
                .color(pal.orange)
                .px(6.0),
        );

    for inv in invites {
        let rid_accept = inv.room_id.clone();
        let rid_decline = inv.room_id.clone();
        section = section.child(
            col()
                .key(format!("inv-{}", inv.room_id))
                .w_full()
                .padding(8.0)
                .gap(6.0)
                .radius(pal.radii.card)
                .fill(pal.bg_mid)
                .border(1.0, pal.tint(pal.orange, 0.4))
                .child(text(&inv.name).font(TYPE_ROOM).color(pal.fg).truncate())
                .child(
                    row()
                        .gap(6.0)
                        .child(
                            el().px(10.0)
                                .py(4.0)
                                .radius(pal.radii.control)
                                .fill(pal.tint(pal.green, 0.2))
                                .hover_fill(pal.tint(pal.green, 0.35))
                                .on_press(move |st: &mut UiState| {
                                    st.emit(UiAction::JoinRoom {
                                        room_id: rid_accept.clone(),
                                        from_invite: true,
                                    });
                                })
                                .child(text("Accept").font(TYPE_META).color(pal.green)),
                        )
                        .child(
                            el().px(10.0)
                                .py(4.0)
                                .radius(pal.radii.control)
                                .fill(pal.tint(pal.red, 0.16))
                                .hover_fill(pal.tint(pal.red, 0.3))
                                .on_press(move |st: &mut UiState| {
                                    st.emit(UiAction::LeaveRoom {
                                        room_id: rid_decline.clone(),
                                    });
                                })
                                .child(text("Decline").font(TYPE_META).color(pal.red)),
                        ),
                ),
        );
    }
    section
}

