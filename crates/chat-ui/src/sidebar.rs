// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::hash::{Hash, Hasher};

use chat_state::{
    BridgeKind, FolderIcon, SidebarInviteRow, SidebarListEntry, SidebarRoomRow, SidebarSpaceRow,
    SpaceFilter, initials_for, strip_bridge_suffix,
};
use gomuks_client::ConnectionStatus;
use rune::tok::motion;
use rune::{
    BackdropBlur, Color, Cursor, Drag, El, GrowthSpec, Icon, Phase, ScrollSpec, Shadow, Side,
    SurfaceFit, Transition, Tx, col, el, memo, row, spacer, text, text_input,
};
use rune_kit::{Kit, ScrollBar};

use crate::icons::{self, icon_btn, ui_icon};
use crate::state::{
    ActiveModal, NewChatTab, OrganizeTab, RightDrawerTab, SIDEBAR_COLLAPSE_DRAG_THRESHOLD,
    SIDEBAR_COMPACT_THRESHOLD, SIDEBAR_WIDTH_DEFAULT, SIDEBAR_WIDTH_MAX, SIDEBAR_WIDTH_MIN,
    UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_META, TYPE_ROOM, TYPE_SUB, TYPE_TITLE, mono_style, ui_style,
};

fn format_badge_count(n: i64) -> String {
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

pub fn build_spaces_rail(s: &UiState, pal: &Palette) -> El {
    let snap = s.sidebar_snapshot();
    let spaces = &snap.spaces;
    let total_hl = snap.total_highlights;
    let total_notif = snap.total_notifications;

    let (sync_dot_color, sync_label) = match &s.chat.connection {
        ConnectionStatus::Connected => match s.chat.sync_status.kind.as_str() {
            "ok" | "" => (pal.green, "Connected & synced"),
            "waiting" => (pal.yellow, "Syncing…"),
            _ => (pal.red, "Sync error"),
        },
        ConnectionStatus::Connecting => (pal.yellow, "Connecting…"),
        ConnectionStatus::Reconnecting(_) => (pal.red, "Reconnecting…"),
    };

    let mut rail = col()
        .key("spaces-rail")
        .w(52.0)
        .h_full()
        .min_h(0.0)
        .py(10.0)
        .gap(6.0)
        .items_center()
        .fill(pal.bg_rail)
        .border_sides([0.0, 1.0, 0.0, 0.0], pal.border_subtle);

    // Home / All Chats
    rail = rail.child(
        rail_vector_btn(
            "space-home",
            &icons::MESSAGES_SQUARE,
            s.chat.active_space == SpaceFilter::Home,
            total_notif,
            total_hl,
            pal.accent,
            pal,
            |st: &mut UiState, _tx: &mut Tx| {
                st.chat.active_space = SpaceFilter::Home;
                st.sidebar_collapsed = false;
                st.chat.bump();
            },
        )
        .help("All Chats")
        .help_side(Side::Right),
    );

    // Direct Messages
    rail = rail.child(
        rail_vector_btn(
            "space-dm",
            &icons::USER,
            s.chat.active_space == SpaceFilter::DirectMessages,
            0,
            0,
            pal.blue,
            pal,
            |st: &mut UiState, _tx: &mut Tx| {
                st.chat.active_space = SpaceFilter::DirectMessages;
                st.sidebar_collapsed = false;
                st.chat.bump();
            },
        )
        .help("Direct Messages")
        .help_side(Side::Right),
    );

    // Unread
    rail = rail.child(
        rail_vector_btn(
            "space-unread",
            &icons::MAIL_UNREAD,
            s.chat.active_space == SpaceFilter::Unread,
            total_notif,
            total_hl,
            pal.red,
            pal,
            |st: &mut UiState, _tx: &mut Tx| {
                st.chat.active_space = SpaceFilter::Unread;
                st.sidebar_collapsed = false;
                st.chat.bump();
            },
        )
        .help(if total_notif > 0 {
            format!("Unread ({total_notif})")
        } else {
            "Unread".to_owned()
        })
        .help_side(Side::Right),
    );

    // Mentions / Activity Inbox
    rail = rail.child(
        rail_vector_btn(
            "space-mentions",
            &icons::AT_SIGN,
            s.right_drawer == RightDrawerTab::Mentions,
            0,
            total_hl,
            pal.purple,
            pal,
            |st: &mut UiState, _tx: &mut Tx| {
                st.open_mentions();
            },
        )
        .help("Mentions & Activity")
        .help_side(Side::Right),
    );

    if !spaces.is_empty() {
        rail = rail.child(el().w(24.0).h(1.0).my(2.0).fill(pal.border_subtle));

        let mut spaces_scroll = col()
            .key("spaces-list")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(6.0)
            .items_center()
            .scroll(ScrollSpec::default());

        for sp in spaces.iter() {
            spaces_scroll = spaces_scroll.child(build_space_button(s, sp, pal));
        }
        rail = rail.child(spaces_scroll);
    } else {
        rail = rail.child(spacer());
    }

    // Divider before utility cluster
    rail = rail.child(el().w(24.0).h(1.0).my(2.0).fill(pal.border_subtle));

    let profile_tip = if s.chat.client_state.displayname.is_empty() {
        format!("Settings · {sync_label}")
    } else {
        format!("{} · {sync_label}", s.chat.client_state.displayname)
    };

    // Bottom organize spaces/folders + quick-switcher + settings/profile
    rail.child(
        icon_btn(
            "rail-organize",
            &icons::LAYOUT_GRID,
            34.0,
            16.0,
            false,
            Some(pal.fg_muted),
            pal,
            |st: &mut UiState, tx: &mut Tx| {
                st.open_organize_modal(OrganizeTab::Spaces, tx);
            },
        )
        .help("Organize Folders & Spaces")
        .help_side(Side::Right),
    )
    .child(
        icon_btn(
            "rail-quick-switch",
            &icons::SEARCH,
            34.0,
            16.0,
            s.chat.switcher.open,
            Some(pal.fg_muted),
            pal,
            |st: &mut UiState, tx: &mut Tx| st.open_quick_switcher(tx),
        )
        .help("Quick Switcher")
        .help_keys(["Ctrl", "K"])
        .help_side(Side::Right),
    )
    .child(
        el().key("rail-settings")
            .size(36.0, 36.0)
            .center()
            .radius(18.0)
            .hover_fill(pal.bg_mid)
            .help(profile_tip)
            .help_keys(["Ctrl", ","])
            .help_side(Side::Right)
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
                30.0,
                pal,
            ))
            .child(
                el().pin(None, None, Some(1.0), Some(1.0))
                    .size(9.0, 9.0)
                    .radius(4.5)
                    .fill(sync_dot_color)
                    .border(1.5, pal.bg_rail),
            ),
    )
}

#[allow(clippy::too_many_arguments)]
fn rail_vector_btn(
    key: &str,
    ic: &'static Icon,
    active: bool,
    unreads: i64,
    highlights: i64,
    accent: Color,
    pal: &Palette,
    on_click: impl Fn(&mut UiState, &mut Tx) + 'static,
) -> El {
    let mut inner = el()
        .size(34.0, 34.0)
        .center()
        .radius(pal.radii.card)
        .fill(if active {
            pal.tint(accent, 0.16)
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if active {
            pal.tint(accent, 0.22)
        } else {
            pal.bg_mid
        })
        .motion(motion::SNAP)
        .child(ui_icon(
            ic,
            17.0,
            if active { accent } else { pal.fg_muted },
        ));
    if pal.radii.card > 0.0 {
        inner = inner.continuous_corners();
    }

    wrap_rail_button(key, inner, active, unreads, highlights, accent, pal, on_click)
}

fn build_space_button(s: &UiState, sp: &SidebarSpaceRow, pal: &Palette) -> El {
    let active = s.chat.active_space == SpaceFilter::Space(sp.room_id.clone());
    let avatar_img = sp
        .avatar_mxc
        .as_deref()
        .and_then(|m| s.loaded_images.get(&UiState::media_cache_key(m, true)))
        .filter(|im| im.error().is_none());
    let sid = sp.room_id.clone();
    let sid_ctx = sp.room_id.clone();
    let multi_bridge_acc = sp
        .bridge_account
        .as_ref()
        .filter(|(_, acc)| acc.account_count > 1);
    let accent = if let Some((b, acc)) = multi_bridge_acc {
        pal.bridge_account_color(b, Some(acc))
    } else {
        pal.sender_color(&sp.room_id)
    };

    let mut inner = if let Some(im) = avatar_img {
        el().size(34.0, 34.0)
            .radius(pal.radii.card)
            .clip_corners([pal.radii.card; 4])
            .pixels_fit(im.pixels(), SurfaceFit::Fill)
    } else {
        el().size(34.0, 34.0)
            .center()
            .radius(pal.radii.card)
            .fill(if active {
                pal.tint(accent, 0.18)
            } else {
                pal.bg_mid
            })
            .hover_fill(pal.bg_elevated)
            .border(
                1.0,
                if active {
                    accent
                } else {
                    pal.border_subtle
                },
            )
            .child(
                text(&sp.initials)
                    .font(ui_style(11.5, 700.0))
                    .color(if active || multi_bridge_acc.is_some() {
                        accent
                    } else {
                        pal.fg_mid
                    }),
            )
    };

    // Pin a crisp mini tag when multiple accounts share one bridge
    if let Some((_, acc)) = multi_bridge_acc {
        let short: String = acc
            .label
            .trim()
            .chars()
            .take(3)
            .collect::<String>()
            .to_ascii_uppercase();
        if !short.is_empty() {
            inner = el()
                .size(34.0, 34.0)
                .child(inner)
                .child(
                    el().pin(None, None, Some(-2.0), Some(-2.0))
                        .px(3.5)
                        .h(13.0)
                        .center()
                        .radius(4.0)
                        .fill(accent)
                        .border(1.0, pal.bg_rail)
                        .child(
                            text(short)
                                .font(mono_style(8.0, 800.0))
                                .color(pal.on_accent()),
                        ),
                );
        }
    }

    let tip = if sp.unread_notifications > 0 {
        format!("{} ({} unread)", sp.name, sp.unread_notifications)
    } else {
        sp.name.clone()
    };

    wrap_rail_button(
        &format!("sp-{}", sp.room_id),
        inner,
        active,
        sp.unread_notifications,
        sp.unread_highlights,
        accent,
        pal,
        move |st: &mut UiState, _tx: &mut Tx| {
            st.chat.active_space = SpaceFilter::Space(sid.clone());
            st.sidebar_collapsed = false;
            st.chat.bump();
        },
    )
    .help(tip)
    .help_side(Side::Right)
    .on_secondary_press(move |st: &mut UiState, press, _tx: &mut Tx| {
        if let Some(r) = st.chat.rooms.get(&sid_ctx) {
            st.space_rename_edit.replace_text(r.display_name());
        }
        st.context_anchor = Some([press.x, press.y]);
        st.active_modal = Some(ActiveModal::SpaceMenu {
            space_id: sid_ctx.clone(),
        });
    })
}

#[allow(clippy::too_many_arguments)]
fn wrap_rail_button(
    key: &str,
    inner: El,
    active: bool,
    unreads: i64,
    highlights: i64,
    accent: Color,
    pal: &Palette,
    on_click: impl Fn(&mut UiState, &mut Tx) + 'static,
) -> El {
    let mut wrapper = el()
        .key(key)
        .size(44.0, 36.0)
        .center()
        .press_scale(0.95)
        .motion(motion::SNAP)
        .on_press(on_click)
        .child(inner);

    if active {
        wrapper = wrapper.child(
            el().pin(Some(0.0), Some(7.0), None, Some(7.0))
                .w(3.0)
                .radius(2.0)
                .fill(accent)
                .matched("active-space-pill")
                .matched_in_place()
                .matched_motion(motion::SNAP),
        );
    }

    if highlights > 0 || unreads > 0 {
        let badge_color = if highlights > 0 { pal.red } else { pal.accent };
        let badge_count = if highlights > 0 { highlights } else { unreads };
        wrapper = wrapper.child(
            el().pin(None, Some(0.0), Some(0.0), None)
                .min_w(16.0)
                .h(15.0)
                .px(3.5)
                .center()
                .radius(7.5)
                .fill(badge_color)
                .border(1.5, pal.bg_rail)
                .child(
                    text(format_badge_count(badge_count))
                        .font(mono_style(9.0, 800.0))
                        .color(pal.on_accent()),
                ),
        );
    }

    wrapper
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
    let mut header = row()
        .key("sidebar-header")
        .w_full()
        .h(52.0)
        .px(if compact_sidebar { 8.0 } else { 12.0 })
        .gap(if compact_sidebar { 2.0 } else { 4.0 })
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border_subtle)
        .child(
            text(&space_title)
                .font(TYPE_TITLE)
                .color(pal.fg)
                .truncate()
                .help_when_truncated(&space_title)
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            icon_btn(
                "sidebar-sort-btn",
                &icons::ARROW_UP_DOWN,
                28.0,
                14.5,
                sort_order != chat_state::SidebarSortOrder::RecentActivity,
                if sort_order == chat_state::SidebarSortOrder::UnreadFirst {
                    Some(pal.accent)
                } else {
                    Some(pal.fg_muted)
                },
                pal,
                |st: &mut UiState, tx: &mut Tx| {
                    st.cycle_sidebar_sort(tx);
                },
            )
            .help(format!(
                "Sort: {} · Click to switch",
                sort_order.label()
            )),
        )
        .child(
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
        )
        .child(
            icon_btn(
                "sidebar-new-chat-btn",
                &icons::SQUARE_PEN,
                28.0,
                15.0,
                false,
                Some(pal.accent),
                pal,
                |st: &mut UiState, tx: &mut Tx| {
                    st.open_new_chat(NewChatTab::DirectMessage, tx);
                },
            )
            .help("New Chat / Room")
            .help_keys(["Ctrl", "N"]),
        );
    if !compact_sidebar {
        header = header.child(
            icon_btn(
                "sidebar-search-btn",
                &icons::SEARCH,
                28.0,
                15.0,
                s.right_drawer == RightDrawerTab::Search,
                None,
                pal,
                |st: &mut UiState, tx: &mut Tx| st.open_search(tx),
            )
            .help("Search Messages")
            .help_keys(["Ctrl", "F"]),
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
        .focus_within_ring(1.0, 0.0, pal.tint(pal.accent, 0.55))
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
        .scroll(ScrollSpec::default());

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
        .growth(GrowthSpec::default())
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
                        | (u16::from(compact_sidebar) << 10);
                    let text_hash = quick_hash(&(
                        &row_data.name,
                        &row_data.preview,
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
            s.media_ver,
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
        320.0
    } else {
        0.0
    };
    let max_allowed = if win_w > 0.0 {
        (win_w - 52.0 - drawer_reserve - 320.0).clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX)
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
    let chev_ic = if collapsed {
        &icons::CHEVRON_RIGHT
    } else {
        &icons::CHEVRON_DOWN
    };
    let (ic, accent) = match folder_icon {
        FolderIcon::Favourites => (&icons::STAR_FILLED, pal.yellow),
        FolderIcon::Custom => (&icons::FOLDER, pal.accent2),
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
        .child(ui_icon(chev_ic, 12.0, pal.fg_muted))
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
            el().min_w(18.0)
                .h(17.0)
                .px(5.0)
                .center()
                .radius(8.5)
                .fill(pal.red)
                .child(
                    text(format_badge_count(unread_highlights))
                        .font(mono_style(9.5, 800.0))
                        .color(pal.on_accent()),
                ),
        );
    } else if collapsed && unread_notifs > 0 {
        r = r.child(
            el().min_w(18.0)
                .h(17.0)
                .px(5.0)
                .center()
                .radius(8.5)
                .fill(pal.accent)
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
                .group_opacity(0.45, 1.0)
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

fn build_room_row(
    s: &UiState,
    r: &SidebarRoomRow,
    selected: bool,
    is_grouped: bool,
    compact_sidebar: bool,
    pal: &Palette,
) -> El {
    let rid = r.room_id.clone();
    let rid_ctx = r.room_id.clone();
    let clean_name = strip_bridge_suffix(&r.name, r.bridge.as_ref());
    let av_size = if compact_sidebar { 32.0 } else { 36.0 };
    let av_box = av_size + 2.0;

    let base_avatar = build_avatar(
        s,
        r.avatar_mxc.as_deref(),
        clean_name,
        &r.room_id,
        av_size,
        pal,
    );

    // Pin a razor-sharp circular vector bridge mark to the bottom-right of bridged avatars
    let avatar = if let Some(bridge) = r.bridge.as_ref() {
        let bc = pal.bridge_account_color(bridge, r.bridge_account.as_ref());
        let brand_ic = match bridge {
            BridgeKind::WhatsApp => &icons::BRAND_WHATSAPP,
            BridgeKind::Telegram => &icons::BRAND_TELEGRAM,
            BridgeKind::Signal => &icons::BRAND_SIGNAL,
            _ => &icons::BRAND_BRIDGE,
        };
        let badge_tip = match r.bridge_account.as_ref().filter(|a| a.account_count > 1) {
            Some(acc) => format!("{} · {}", bridge.label(), acc.label),
            None => bridge.label().to_owned(),
        };
        let badge_sz = if compact_sidebar { 14.0 } else { 16.0 };
        el().size(av_box, av_box)
            .min_w(av_box)
            .min_h(av_box)
            .max_w(av_box)
            .max_h(av_box)
            .center()
            .child(base_avatar)
            .child(
                el().pin(None, None, Some(0.0), Some(0.0))
                    .size(badge_sz, badge_sz)
                    .min_w(badge_sz)
                    .min_h(badge_sz)
                    .max_w(badge_sz)
                    .max_h(badge_sz)
                    .center()
                    .radius(badge_sz / 2.0)
                    .fill(bc)
                    .border(1.5, if selected { pal.bg_mid } else { pal.bg_sidebar })
                    .help(badge_tip)
                    .child(ui_icon(
                        brand_ic,
                        if compact_sidebar { 8.5 } else { 10.0 },
                        pal.on_accent(),
                    )),
            )
    } else {
        el().size(av_box, av_box)
            .min_w(av_box)
            .min_h(av_box)
            .max_w(av_box)
            .max_h(av_box)
            .center()
            .child(base_avatar)
    };

    let has_highlight = r.unread_highlights > 0 && !r.is_muted;
    let numeric_unread = r
        .unread_highlights
        .max(r.unread_notifications)
        .max(r.unread_messages)
        .max(0);
    // Explicit `marked_unread` ALWAYS displays loudly (even on muted or selected rooms);
    // automatic unread counters display loudly on non-muted rooms.
    let is_unread_loud = r.has_badge_unread();
    let unread_accent = if has_highlight { pal.red } else { pal.accent };

    let name_color = if selected || is_unread_loud {
        pal.fg
    } else if r.is_muted || r.is_low_priority {
        pal.fg_muted
    } else {
        pal.fg_mid
    };
    let name_font = if is_unread_loud {
        ui_style(13.5, 750.0)
    } else if selected {
        ui_style(13.5, 650.0)
    } else if r.is_muted || r.is_low_priority {
        ui_style(13.5, 500.0)
    } else {
        ui_style(13.5, 550.0)
    };

    let mut top_line = row().w_full().min_w(0.0).gap(5.0).center_y();
    // Only show inline star when not already inside the grouped Favourites section
    if r.is_favourite && !is_grouped {
        top_line = top_line.child(ui_icon(&icons::STAR_FILLED, 11.0, pal.yellow));
    }
    top_line = top_line.child(
        text(clean_name)
            .font(name_font)
            .color(name_color)
            .truncate()
            .help_when_truncated(clean_name)
            .grow(1.0)
            .min_w(0.0),
    );

    if !r.time_label.is_empty() {
        let (time_font, time_color) = if is_unread_loud && (!selected || r.marked_unread) {
            (mono_style(11.0, 700.0), unread_accent)
        } else {
            (TYPE_META, pal.fg_muted)
        };
        top_line = top_line.child(text(&r.time_label).font(time_font).color(time_color));
    }

    let draft_line = r
        .draft_preview
        .as_deref()
        .map(|d| format!("Draft: {d}"));
    let show_reaction_preview =
        r.typing_text.is_none() && draft_line.is_none() && r.preview_reaction.is_some();
    let reaction_sub_line = if show_reaction_preview {
        r.preview_reaction.as_ref().map(|rxn| {
            let quoted = rxn
                .target_preview
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(r.preview.as_str());
            if let Some(who) = rxn.sender_name.as_deref() {
                if quoted.is_empty() {
                    format!("{who} reacted")
                } else {
                    format!("{who} · “{quoted}”")
                }
            } else if !rxn.from_other {
                if quoted.is_empty() {
                    "You reacted".to_owned()
                } else {
                    format!("You · “{quoted}”")
                }
            } else if quoted.is_empty() {
                "Reacted".to_owned()
            } else {
                format!("“{quoted}”")
            }
        })
    } else {
        None
    };

    let (sub_text, sub_color, sub_font) = if let Some(typing) = &r.typing_text {
        (typing.as_str(), pal.blue, TYPE_SUB)
    } else if let Some(dl) = draft_line.as_deref() {
        (dl, pal.accent, TYPE_SUB)
    } else if let Some(rl) = reaction_sub_line.as_deref() {
        let rxn_from_other = r.preview_reaction.as_ref().is_some_and(|x| x.from_other);
        if (is_unread_loud && (!selected || r.marked_unread)) || (rxn_from_other && !r.is_muted) {
            (rl, pal.fg_mid, ui_style(12.0, 500.0))
        } else {
            (rl, pal.fg_muted, TYPE_SUB)
        }
    } else if !r.preview.is_empty() {
        if is_unread_loud && (!selected || r.marked_unread) {
            (r.preview.as_str(), pal.fg_mid, ui_style(12.0, 550.0))
        } else {
            (r.preview.as_str(), pal.fg_muted, TYPE_SUB)
        }
    } else {
        ("No messages yet", pal.fg_muted, TYPE_SUB)
    };

    let mut bottom_line = row().w_full().min_w(0.0).gap(5.5).center_y();
    if show_reaction_preview
        && let Some(rxn) = &r.preview_reaction
    {
        let pill_fill = if rxn.from_other {
            pal.tint(pal.accent, if pal.dark { 0.16 } else { 0.18 })
        } else {
            pal.bg_elevated
        };
        let pill_border = if rxn.from_other {
            pal.tint(pal.accent, if pal.dark { 0.36 } else { 0.42 })
        } else {
            pal.border_subtle
        };
        let tip = if let Some(who) = rxn.sender_name.as_deref() {
            format!("{who} reacted {}", rxn.emoji)
        } else if rxn.from_other {
            format!("Reacted {}", rxn.emoji)
        } else {
            format!("You reacted {}", rxn.emoji)
        };
        let is_short_emoji = rxn.emoji.chars().count() <= 4;
        let mut rxn_pill = el()
            .key(format!("rxn-preview-{}", r.room_id))
            .center()
            .radius(9.5)
            .fill(pill_fill)
            .border(1.0, pill_border)
            .transition(Transition::scale(0.68).combined(Transition::opacity()))
            .transition_motion(motion::POP, motion::SNAP_EXIT)
            .help(tip)
            .child(
                // Optical center offset for color emoji glyph metrics (descender + trailing sidebearing)
                el().pt(1.6)
                    .pl(0.8)
                    .child(text(&rxn.emoji).font(ui_style(10.5, 500.0)).color(pal.fg)),
            );
        rxn_pill = if is_short_emoji {
            rxn_pill.size(19.0, 19.0).min_w(19.0).min_h(19.0)
        } else {
            rxn_pill.h(19.0).min_w(19.0).px(5.0)
        };
        bottom_line = bottom_line.child(rxn_pill);
    }
    bottom_line = bottom_line.child(
        text(sub_text)
            .font(sub_font)
            .color(sub_color)
            .truncate()
            .grow(1.0)
            .min_w(0.0),
    );

    if r.is_muted {
        bottom_line = bottom_line.child(ui_icon(&icons::BELL_OFF, 12.0, pal.fg_muted));
    }

    if has_highlight {
        let label = if compact_sidebar {
            format_badge_count(r.unread_highlights)
        } else {
            format!("@{}", format_badge_count(r.unread_highlights))
        };
        bottom_line = bottom_line.child(
            el().key(format!("ubadge-{}", r.room_id))
                .min_w(19.0)
                .h(18.0)
                .px(5.5)
                .center()
                .radius(9.0)
                .fill(pal.red)
                .transition(Transition::scale(0.72).combined(Transition::opacity()))
                .transition_motion(motion::POP, motion::SNAP_EXIT)
                .child(
                    text(label)
                        .font(mono_style(10.0, 800.0))
                        .color(pal.on_accent()),
                ),
        );
    } else if is_unread_loud && numeric_unread > 0 {
        bottom_line = bottom_line.child(
            el().key(format!("ubadge-{}", r.room_id))
                .min_w(19.0)
                .h(18.0)
                .px(5.5)
                .center()
                .radius(9.0)
                .fill(pal.accent)
                .transition(Transition::scale(0.72).combined(Transition::opacity()))
                .transition_motion(motion::POP, motion::SNAP_EXIT)
                .child(
                    text(format_badge_count(numeric_unread))
                        .font(mono_style(10.0, 800.0))
                        .color(pal.on_accent()),
                ),
        );
    } else if r.marked_unread {
        // Explicitly marked unread with 0 numeric count (always visible even when muted/selected)
        bottom_line = bottom_line.child(
            el().key(format!("ubadge-{}", r.room_id))
                .h(18.0)
                .px(6.0)
                .center()
                .radius(9.0)
                .fill(pal.accent)
                .transition(Transition::scale(0.72).combined(Transition::opacity()))
                .transition_motion(motion::POP, motion::SNAP_EXIT)
                .child(
                    text("NEW")
                        .font(mono_style(9.0, 800.0))
                        .color(pal.on_accent()),
                ),
        );
    } else if r.is_muted && numeric_unread > 0 {
        // Truly muted room with passive unread messages: calm muted count pill
        bottom_line = bottom_line.child(
            el().key(format!("ubadge-{}", r.room_id))
                .min_w(18.0)
                .h(17.0)
                .px(5.0)
                .center()
                .radius(8.5)
                .fill(pal.bg_elevated)
                .transition(Transition::scale(0.78).combined(Transition::opacity()))
                .transition_motion(motion::SNAP, motion::SNAP_EXIT)
                .child(
                    text(format_badge_count(numeric_unread))
                        .font(mono_style(9.5, 700.0))
                        .color(pal.fg_muted),
                ),
        );
    }

    let sel_accent = if r.marked_unread || is_unread_loud {
        unread_accent
    } else {
        pal.accent
    };
    let (row_fill, row_hover, top_rim, bottom_rim) = if selected {
        (
            pal.tint(pal.bg_mid, 0.96),
            pal.bg_mid,
            if r.marked_unread {
                pal.tint(pal.accent, 0.52)
            } else if pal.dark {
                pal.tint(pal.fg, 0.14)
            } else {
                pal.border_strong
            },
            if r.marked_unread {
                pal.tint(pal.accent, 0.22)
            } else if pal.dark {
                pal.tint(pal.fg, 0.04)
            } else {
                pal.border_subtle
            },
        )
    } else if is_unread_loud {
        (
            pal.tint(unread_accent, if pal.dark { 0.085 } else { 0.10 }),
            pal.tint(unread_accent, if pal.dark { 0.15 } else { 0.17 }),
            pal.tint(unread_accent, 0.34),
            pal.tint(unread_accent, 0.14),
        )
    } else {
        (
            Color::TRANSPARENT,
            pal.tint(pal.bg_mid, 0.78),
            Color::TRANSPARENT,
            Color::TRANSPARENT,
        )
    };

    let mut item = row()
        .w_full()
        .h(52.0)
        .px(if compact_sidebar { 6.0 } else { 9.0 })
        .gap(if compact_sidebar { 7.0 } else { 10.0 })
        .center_y()
        .radius(pal.radii.card)
        .fill(row_fill)
        .hover_fill(row_hover)
        .border_gradient(1.0, top_rim, bottom_rim)
        .press_scale(0.982)
        .motion(motion::SNAP)
        .on_press(move |st: &mut UiState, tx: &mut Tx| {
            st.select_room(&rid, tx);
        })
        .on_secondary_press(move |st: &mut UiState, press, _tx: &mut Tx| {
            st.context_anchor = Some([press.x, press.y]);
            st.active_modal = Some(ActiveModal::RoomMenu {
                room_id: rid_ctx.clone(),
            });
        })
        .child(avatar)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(top_line)
                .child(bottom_line),
        );

    if pal.radii.card > 0.0 {
        item = item.continuous_corners();
    }

    if selected {
        // Subtle top-lit specular glass sheen + gliding left accent pill matching the spaces rail
        item = item
            .gradient(
                pal.tint(sel_accent, if pal.dark { 0.085 } else { 0.07 }),
                Color::TRANSPARENT,
            )
            .box_shadow(Shadow {
                x: 0.0,
                y: 1.0,
                blur: 0.0,
                spread: 0.0,
                color: pal.tint(pal.fg, if pal.dark { 0.06 } else { 0.45 }),
                inset: true,
            })
            .child(
                el().pin(Some(1.0), Some(9.0), None, Some(9.0))
                    .w(3.0)
                    .radius(2.0)
                    .fill(sel_accent)
                    .matched("active-room-pill")
                    .matched_in_place()
                    .matched_motion(motion::SNAP),
            );
    } else if is_unread_loud {
        // Crisp unread status edge bar (dissolves cleanly when marked read)
        item = item.child(
            el().key(format!("upill-{}", r.room_id))
                .pin(Some(1.0), Some(13.0), None, Some(13.0))
                .w(2.5)
                .radius(1.5)
                .fill(unread_accent)
                .transition(Transition::scale(0.55).combined(Transition::opacity()))
                .transition_motion(motion::POP, motion::SNAP_EXIT),
        );
    }

    // Outer vertical gutter + REFLOW frame motion so reordering on read/unread glides smoothly
    el().w_full()
        .py(2.5)
        .frame_motion(motion::REFLOW)
        .child(item)
}

pub fn build_avatar(
    s: &UiState,
    mxc: Option<&str>,
    name: &str,
    seed: &str,
    size: f32,
    pal: &Palette,
) -> El {
    let r = size * 0.5;
    if let Some(m) = mxc
        && let Some(img) = s.loaded_images.get(&UiState::media_cache_key(m, true))
        && img.error().is_none()
    {
        return el()
            .size(size, size)
            .min_w(size)
            .min_h(size)
            .max_w(size)
            .max_h(size)
            .radius(r)
            .clip_corners([r; 4])
            .fill(pal.bg_mid)
            .pixels_fit(img.pixels(), SurfaceFit::Fill);
    }

    let bg = pal.sender_color(seed);
    el().size(size, size)
        .min_w(size)
        .min_h(size)
        .max_w(size)
        .max_h(size)
        .center()
        .radius(r)
        .fill(pal.tint(bg, 0.22))
        .border(1.0, pal.tint(bg, 0.45))
        .child(
            text(initials_for(name))
                .font(ui_style((size * 0.36).max(8.5), 700.0))
                .color(bg),
        )
}
