// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::{build_avatar, format_badge_count};


use chat_state::{
    SidebarSpaceRow,
    SpaceFilter,
};
use gomuks_client::ConnectionStatus;
use rune::tok::motion;
use rune::{
    Color, El, Icon, ScrollSpec, Side,
    SurfaceFit, Tx, col, el, spacer, text,
};

use crate::icons::{self, icon_btn, ui_icon};
use crate::state::{
    ActiveModal, OrganizeTab, RightDrawerTab, SPACES_RAIL_WIDTH, UiState,
};
use crate::theme::{
    Palette, mono_style, ui_style,
};


pub fn build_spaces_rail(s: &UiState, pal: &Palette) -> El {
    let snap = s.sidebar_snapshot();
    let spaces = &snap.spaces;
    let total_hl = snap.total_highlights;
    let total_notif = snap.total_notifications;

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

    let mut rail = col()
        .key("spaces-rail")
        .w(SPACES_RAIL_WIDTH)
        .h_full()
        .min_h(0.0)
        .py(10.0)
        .gap(6.0)
        .items_center()
        .fill(pal.bg_rail)
        .border_sides([0.0, 1.0, 0.0, 0.0], pal.border_subtle);

    // Home / All Chats (neutral active styling; unread count lives on Unread & per-space icons)
    rail = rail.child(
        rail_vector_btn(
            "space-home",
            &icons::MESSAGES_SQUARE,
            s.chat.active_space == SpaceFilter::Home,
            0,
            0,
            pal.fg_mid,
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

    // Bottom organize spaces/folders + settings/profile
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

    let inner = if let Some((b, acc)) = multi_bridge_acc {
        // Calm dark architectural tile for multi-account bridge spaces (crisp brand mark + short code,
        // avoiding full-bleed neon PNG blobs and bottom-right badge collisions).
        let short: String = acc
            .label
            .trim()
            .chars()
            .take(3)
            .collect::<String>()
            .to_ascii_uppercase();
        let brand_ic = icons::bridge_icon(b);
        let mut tile = col()
            .size(34.0, 34.0)
            .center()
            .gap(1.5)
            .radius(pal.radii.card)
            .fill(if active {
                pal.tint(accent, 0.16)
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
            .child(ui_icon(
                brand_ic,
                13.0,
                if active { accent } else { pal.tint(accent, 0.85) },
            ));
        if !short.is_empty() {
            tile = tile.child(
                text(short)
                    .font(mono_style(8.0, 750.0))
                    .color(if active { pal.fg } else { pal.fg_mid }),
            );
        }
        if pal.radii.card > 0.0 {
            tile = tile.continuous_corners();
        }
        tile
    } else if let Some(im) = avatar_img {
        let mut tile = el()
            .size(34.0, 34.0)
            .radius(pal.radii.card)
            .clip_corners([pal.radii.card; 4])
            .opacity(if active { 1.0 } else { 0.82 })
            .pixels_fit(im.pixels(), SurfaceFit::Fill);
        if pal.radii.card > 0.0 {
            tile = tile.continuous_corners();
        }
        tile
    } else {
        let mut tile = el()
            .size(34.0, 34.0)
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
                    .color(if active { accent } else { pal.fg_mid }),
            );
        if pal.radii.card > 0.0 {
            tile = tile.continuous_corners();
        }
        tile
    };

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

