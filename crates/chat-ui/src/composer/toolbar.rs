// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

//! Calm, integrated Markdown formatting toolbar shared by the inline composer (`Aa`)
//! and the Focus Composer Sheet.

use chat_state::{BridgeKind, RoomState};
use rune::{Color, El, Icon, Tx, el, row, spacer, text};

use crate::icons::{self, ui_icon};
use crate::state::UiState;
use crate::theme::{Palette, TYPE_BADGE, mono_style, ui_style};

use super::editing::LinePrefixKind;

pub(super) fn build_format_toolbar(
    s: &UiState,
    room: &RoomState,
    pal: &Palette,
    in_focus_sheet: bool,
) -> El {
    let (bridge, _) = s.chat.effective_bridge_for_room(&room.meta.room_id);
    let is_wa = room.is_whatsapp_room() || matches!(bridge, Some(BridgeKind::WhatsApp));

    let mut bar = row()
        .key(if in_focus_sheet {
            "focus-format-bar"
        } else {
            "composer-format-bar"
        })
        .w_full()
        .flex_wrap()
        .px(10.0)
        .py(5.0)
        .gap(2.0)
        .center_y()
        // Inline styles
        .child(fmt_text_btn(
            "B",
            ui_style(12.0, 750.0),
            "Bold",
            &["Ctrl", "B"],
            pal,
            |st, tx| st.toggle_composer_wrap("**", "**", tx),
        ))
        .child(fmt_text_btn(
            "I",
            ui_style(12.0, 500.0).italic(),
            "Italic",
            &["Ctrl", "I"],
            pal,
            |st, tx| st.toggle_composer_wrap("*", "*", tx),
        ))
        .child(fmt_text_btn(
            "S",
            ui_style(12.0, 550.0),
            "Strikethrough",
            &["Ctrl", "Shift", "X"],
            pal,
            |st, tx| st.toggle_composer_wrap("~~", "~~", tx),
        ))
        .child(fmt_icon_btn(
            &icons::CODE,
            13.5,
            "Inline code",
            &["Ctrl", "E"],
            pal,
            |st, tx| st.toggle_composer_wrap("`", "`", tx),
        ))
        .child(fmt_text_btn(
            "```",
            mono_style(10.5, 600.0),
            "Code block",
            &["Ctrl", "Shift", "C"],
            pal,
            |st, tx| st.toggle_composer_wrap("```\n", "\n```", tx),
        ))
        .child(toolbar_divider(pal))
        // Block structure
        .child(fmt_icon_btn(
            &icons::LIST,
            13.5,
            "Bullet list",
            &["Ctrl", "Shift", "8"],
            pal,
            |st, tx| st.toggle_composer_line_prefix(LinePrefixKind::Bullet, tx),
        ))
        .child(fmt_icon_btn(
            &icons::LIST_ORDERED,
            13.5,
            "Numbered list",
            &["Ctrl", "Shift", "7"],
            pal,
            |st, tx| st.toggle_composer_line_prefix(LinePrefixKind::Numbered, tx),
        ))
        .child(fmt_icon_btn(
            &icons::QUOTE,
            13.0,
            "Blockquote",
            &["Ctrl", "Shift", "9"],
            pal,
            |st, tx| st.toggle_composer_line_prefix(LinePrefixKind::Quote, tx),
        ))
        .child(fmt_icon_btn(
            &icons::LINK,
            13.0,
            "Insert link",
            &["Ctrl", "Shift", "U"],
            pal,
            |st, tx| st.insert_composer_link(None, tx),
        ));

    // Native Matrix-only formatting (keep WA rooms faithful and clutter-free)
    if !is_wa {
        bar = bar
            .child(toolbar_divider(pal))
            .child(fmt_text_btn(
                "Spoiler",
                TYPE_BADGE,
                "Insert Matrix spoiler",
                &[],
                pal,
                |st, tx| st.insert_composer_text("/spoiler ", tx),
            ));
    }

    bar = bar.child(spacer());

    if !in_focus_sheet {
        bar = bar.child(
            row()
                .px(7.0)
                .py(3.0)
                .gap(4.5)
                .center_y()
                .radius(pal.radii.micro)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.bg_elevated)
                .help("Create a poll")
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    if let Some(rid) = st.chat.selected_room_id.clone() {
                        st.open_create_poll(rid, tx);
                    }
                })
                .child(ui_icon(&icons::BAR_CHART_2, 12.0, pal.fg_muted))
                .child(text("Poll").font(TYPE_BADGE).color(pal.fg_mid)),
        );
    }

    bar
}

fn toolbar_divider(pal: &Palette) -> El {
    el().w(1.0)
        .h(14.0)
        .mx(4.0)
        .fill(pal.border_subtle)
}

fn fmt_text_btn(
    label: &'static str,
    style: rune::TextStyle,
    tooltip: &'static str,
    keys: &'static [&'static str],
    pal: &Palette,
    action: fn(&mut UiState, &mut Tx),
) -> El {
    let mut btn = el()
        .h(24.0)
        .min_w(24.0)
        .px(6.0)
        .center()
        .radius(pal.radii.micro)
        .fill(Color::TRANSPARENT)
        .hover_fill(pal.bg_elevated)
        .help(tooltip)
        .on_press(move |st: &mut UiState, tx: &mut Tx| action(st, tx))
        .child(text(label).font(style).color(pal.fg_mid));
    if !keys.is_empty() {
        btn = btn.help_keys(keys.iter().copied());
    }
    btn
}

fn fmt_icon_btn(
    icon: &'static Icon,
    size: f32,
    tooltip: &'static str,
    keys: &'static [&'static str],
    pal: &Palette,
    action: fn(&mut UiState, &mut Tx),
) -> El {
    let mut btn = el()
        .size(24.0, 24.0)
        .center()
        .radius(pal.radii.micro)
        .fill(Color::TRANSPARENT)
        .hover_fill(pal.bg_elevated)
        .help(tooltip)
        .on_press(move |st: &mut UiState, tx: &mut Tx| action(st, tx))
        .child(ui_icon(icon, size, pal.fg_mid));
    if !keys.is_empty() {
        btn = btn.help_keys(keys.iter().copied());
    }
    btn
}
