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
    let is_context_menu = matches!(
        modal,
        ActiveModal::MessageMenu { .. }
            | ActiveModal::RoomMenu { .. }
            | ActiveModal::SpaceMenu { .. }
    );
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
        ),
        ActiveModal::RoomMenu { room_id } => build_room_menu(s, room_id, pal),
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
        ActiveModal::SpaceMenu { space_id } => build_space_menu(s, space_id, pal),
        ActiveModal::EditSpaceRooms { space_id, name } => {
            build_edit_space_rooms(s, space_id, name, pal, kit)
        }
    };

    // Anchor right-click context menus near the pointer (clamped dynamically to live viewport)
    if is_context_menu && let Some([ax, ay]) = s.context_anchor {
        let vw = if win_w > 0.0 { win_w } else { s.window_width };
        let vh = if win_h > 0.0 { win_h } else { 820.0 };
        let menu_w = 290.0;
        let menu_h = 460.0;
        let left = ax.clamp(12.0, (vw - menu_w - 12.0).max(12.0));
        let top = if ay + menu_h > vh - 12.0 {
            (ay - menu_h).clamp(12.0, (vh - menu_h - 12.0).max(12.0))
        } else {
            ay.clamp(12.0, (vh - menu_h - 12.0).max(12.0))
        };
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
                .center_y()
                .child(text(title).font(TYPE_TITLE).color(pal.fg))
                .child(spacer())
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
