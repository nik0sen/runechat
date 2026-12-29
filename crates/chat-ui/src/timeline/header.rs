// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE


use chat_state::strip_bridge_suffix;
use rune::{
    El,
    col, el, row, text,
};

use crate::icons::{self, icon_btn, ui_icon};
use crate::sidebar::build_avatar;
use crate::state::{
    ActiveModal, RightDrawerTab, RoomInfoSection, UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_SUB, TYPE_TITLE,
};

/// Responsive header density tiers based on the available chat pane width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum HeaderDensity {
    /// >= 620pt: all status badges + all 5 header buttons inline.
    Full,
    /// 460..620pt: drop wide bridge/E2EE pills and collapse Bubble + Mute into `...`.
    Compact,
    /// < 460pt: title + subtitle only, all secondary actions collapsed into `...`.
    Tight,
}

impl HeaderDensity {
    pub(super) fn from_pane_width(pane_w: f32) -> Self {
        if pane_w >= 620.0 {
            Self::Full
        } else if pane_w >= 460.0 {
            Self::Compact
        } else {
            Self::Tight
        }
    }
}

pub(super) fn build_room_header(
    s: &UiState,
    room: &chat_state::RoomState,
    pal: &Palette,
    density: HeaderDensity,
) -> El {
    let raw_name = room.display_name();
    let name = strip_bridge_suffix(&raw_name, room.bridge.as_ref()).to_owned();
    let topic = room.meta.topic.as_deref().unwrap_or("");
    let rid_bubble = room.meta.room_id.clone();
    let rid_mute = room.meta.room_id.clone();
    let rid_menu = room.meta.room_id.clone();
    let is_bubbled = s.is_room_bubbled(&room.meta.room_id);
    let muted = room.is_muted;
    let member_count = room
        .meta
        .lazy_load_summary
        .as_ref()
        .and_then(|s| s.joined_member_count)
        .unwrap_or(room.members.len() as i64);

    let mut title_row = row()
        .w_full()
        .gap(6.0)
        .center_y()
        .min_w(0.0)
        .clip_x()
        .child(
            text(&name)
                .key("room-header-title")
                .font(TYPE_TITLE)
                .color(pal.fg)
                .truncate()
                .min_w(0.0),
        );

    if density != HeaderDensity::Tight && room.is_favourite {
        title_row = title_row.child(ui_icon(
            &icons::STAR_FILLED,
            11.5,
            pal.tint(pal.yellow, 0.72),
        ));
    }

    let (effective_bridge, room_bridge_acc) =
        s.chat.effective_bridge_for_room(&room.meta.room_id);
    if density == HeaderDensity::Full && effective_bridge.is_none() && room.is_whatsapp_bot_room() {
        title_row = title_row.child(
            el().px(5.0)
                .py(1.5)
                .radius(pal.radii.micro)
                .fill(pal.tint(pal.green, 0.14))
                .child(text("MAUTRIX WA BOT").font(TYPE_BADGE).color(pal.green)),
        );
    }

    if density != HeaderDensity::Tight
        && let Some(timer_ms) = room.disappearing_timer_ms
    {
        let label = format_disappearing_timer(timer_ms);
        title_row = title_row.child(
            row()
                .px(5.0)
                .py(1.5)
                .gap(3.0)
                .center_y()
                .radius(pal.radii.micro)
                .fill(pal.tint(pal.purple, 0.14))
                .child(ui_icon(&icons::TIMER, 11.0, pal.purple))
                .child(text(label).font(TYPE_BADGE).color(pal.purple)),
        );
    }

    let bridge_sub = effective_bridge.as_ref().map(|bridge| {
        match room_bridge_acc.as_ref().filter(|a| a.account_count > 1) {
            Some(a) => format!("{} · {}", bridge.label(), a.label),
            None => bridge.label().to_owned(),
        }
    });
    let is_generic_bridge_topic = !topic.is_empty()
        && topic.to_ascii_lowercase().ends_with("private chat")
        && bridge_sub.is_some();

    let sub_line = if !topic.is_empty() && !is_generic_bridge_topic {
        topic.to_owned()
    } else if member_count > 2 {
        match &bridge_sub {
            Some(b) => format!("{member_count} members · {b}"),
            None => format!("{member_count} members"),
        }
    } else {
        bridge_sub.unwrap_or_default()
    };

    let mut title_col = col()
        .key("room-header-title-col")
        .grow(1.0)
        .min_w(0.0)
        .clip_x()
        .gap(1.0)
        .on_press(|st: &mut UiState| st.toggle_room_info(RoomInfoSection::Overview))
        .child(title_row);
    if !sub_line.is_empty() || room.meta.is_encrypted() {
        let mut sub_row = row().gap(5.0).center_y().min_w(0.0);
        if room.meta.is_encrypted() {
            sub_row = sub_row.child(
                el().help("End-to-end encrypted")
                    .child(ui_icon(&icons::LOCK, 10.5, pal.fg_muted)),
            );
        }
        if !sub_line.is_empty() {
            sub_row = sub_row.child(
                text(sub_line)
                    .font(TYPE_SUB)
                    .color(pal.fg_muted)
                    .truncate()
                    .min_w(0.0),
            );
        } else {
            sub_row = sub_row.child(text("Encrypted").font(TYPE_SUB).color(pal.fg_muted));
        }
        title_col = title_col.child(sub_row);
    }

    let info_open = s.right_drawer == RightDrawerTab::RoomInfo;
    let search_open = s.right_drawer == RightDrawerTab::Search;

    let mut hdr = row()
        .key("room-header")
        .w_full()
        .h(52.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(pal.bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border_subtle)
        .child(
            icon_btn(
                "toggle-sidebar-btn",
                &icons::PANEL_LEFT,
                30.0,
                16.0,
                s.sidebar_collapsed,
                None,
                pal,
                |st: &mut UiState, _| {
                    st.sidebar_collapsed = !st.sidebar_collapsed;
                },
            )
            .help("Toggle Sidebar")
            .help_keys(["Ctrl", "\\"]),
        )
        .child(build_avatar(
            s,
            room.meta.avatar.as_deref(),
            &name,
            &room.meta.room_id,
            30.0,
            pal,
        ))
        .child(title_col);

    if density == HeaderDensity::Full {
        hdr = hdr
            .child(
                icon_btn(
                    "header-bubble-btn",
                    &icons::PICTURE_IN_PICTURE_2,
                    30.0,
                    16.0,
                    is_bubbled,
                    None,
                    pal,
                    move |st: &mut UiState, tx| {
                        st.toggle_bubble_room(&rid_bubble, Some(tx));
                    },
                )
                .help(if is_bubbled {
                    "Remove Floating Bubble"
                } else {
                    "Float Contact Bubble"
                })
                .help_keys(["Ctrl", "Shift", "B"]),
            )
            .child(
                icon_btn(
                    "header-mute-btn",
                    if muted { &icons::BELL_OFF } else { &icons::BELL },
                    30.0,
                    16.0,
                    muted,
                    if muted { Some(pal.orange) } else { None },
                    pal,
                    move |st, _| {
                        st.emit(UiAction::ToggleMute {
                            room_id: rid_mute.clone(),
                            muted: !muted,
                        });
                    },
                )
                .help(if muted { "Unmute Room" } else { "Mute Room" })
                .help_keys(["Ctrl", "Shift", "M"]),
            );
    }

    if density != HeaderDensity::Tight {
        hdr = hdr
            .child(
                icon_btn(
                    "header-search-btn",
                    &icons::SEARCH,
                    30.0,
                    16.0,
                    search_open,
                    None,
                    pal,
                    |st, tx| {
                        if st.right_drawer == RightDrawerTab::Search {
                            st.close_search();
                        } else {
                            st.open_search(tx);
                        }
                    },
                )
                .help("Search Messages")
                .help_keys(["Ctrl", "F"]),
            )
            .child(
                icon_btn(
                    "header-info-btn",
                    &icons::INFO,
                    30.0,
                    16.0,
                    info_open,
                    None,
                    pal,
                    |st, _| {
                        st.toggle_room_info(RoomInfoSection::Overview);
                    },
                )
                .help("Room Info & Media")
                .help_keys(["Ctrl", "Shift", "I"]),
            );
    }

    hdr.child(
        icon_btn(
            "header-menu-btn",
            &icons::ELLIPSIS,
            30.0,
            16.0,
            false,
            None,
            pal,
            move |st, _| {
                st.context_anchor = None;
                st.active_modal = Some(ActiveModal::RoomMenu {
                    room_id: rid_menu.clone(),
                });
            },
        )
        .help("Room Actions"),
    )
}

fn format_disappearing_timer(ms: i64) -> String {
    let secs = ms / 1000;
    if secs < 3600 {
        format!("{}m", (secs / 60).max(1))
    } else if secs < 86_400 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86_400)
    }
}

