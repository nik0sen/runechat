// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

//! Staged attachments preview tray shared by the inline composer and Focus Composer Sheet.

use chat_state::format_bytes;
use rune::{Color, El, SurfaceFit, col, el, row, spacer, text};

use crate::icons::{self, ui_icon};
use crate::state::UiState;
use crate::theme::{Palette, TYPE_CAPTION, TYPE_SUB, TYPE_TIME};
use crate::timeline::{file_type_icon, friendly_file_type};

pub(super) fn build_staged_attachments_tray(s: &UiState, pal: &Palette) -> El {
    let atts = &s.chat.staged_attachments;
    let mut tray = col()
        .key("staged-attachments-tray")
        .w_full()
        .min_w(0.0)
        .px(10.0)
        .pt(9.0)
        .pb(8.0)
        .gap(7.0);

    if atts.len() >= 2 {
        let total_bytes: u64 = atts.iter().map(|a| a.bytes.len() as u64).sum();
        let all_imgs = atts.iter().all(|a| a.mime.starts_with("image/"));
        let any_imgs = atts.iter().any(|a| a.mime.starts_with("image/"));
        let noun = if all_imgs {
            "photos"
        } else if !any_imgs {
            "files"
        } else {
            "attachments"
        };
        let summary = format!("{} {noun} · {}", atts.len(), format_bytes(total_bytes));
        tray = tray.child(
            row()
                .w_full()
                .center_y()
                .child(text(summary).font(TYPE_TIME).color(pal.fg_muted))
                .child(spacer())
                .child(
                    el().key("staged-clear-all")
                        .px(5.0)
                        .py(1.5)
                        .radius(pal.radii.micro)
                        .hover_fill(pal.bg_elevated)
                        .on_press(|st: &mut UiState| st.clear_staged_attachments())
                        .child(text("Clear all").font(TYPE_CAPTION).color(pal.fg_muted)),
                ),
        );
    }

    let mut items_row = row().w_full().min_w(0.0).flex_wrap().gap(6.0).items_end();
    for att in atts {
        let att_id = att.id;
        let sz = format_bytes(att.bytes.len() as u64);
        if att.mime.starts_with("image/") {
            let mut tile = el()
                .key(format!("staged-img-{att_id}"))
                .size(60.0, 60.0)
                .min_w(60.0)
                .min_h(60.0)
                .radius(pal.radii.control)
                .clip_corners([pal.radii.control; 4])
                .fill(pal.bg_elevated)
                .border(1.0, pal.border_subtle)
                .hover_group()
                .help(format!("{} · {sz}", att.filename));
            if let Some(im) = s.staged_thumbs.get(&att_id)
                && im.size().is_some()
            {
                tile = tile.pixels_fit(im.pixels(), SurfaceFit::Fill);
            } else {
                tile = tile
                    .center()
                    .child(ui_icon(&icons::IMAGE, 20.0, pal.fg_muted));
            }
            tile = tile.child(
                el().pin(None, Some(3.0), Some(3.0), None)
                    .size(18.0, 18.0)
                    .center()
                    .radius(9.0)
                    .fill(pal.tint(Color::BLACK, 0.72))
                    .hover_fill(pal.red)
                    .group_opacity(0.0, 1.0)
                    .help("Remove")
                    .on_press(move |st: &mut UiState| {
                        st.remove_staged_attachment(att_id);
                    })
                    .child(ui_icon(&icons::X, 10.0, Color::WHITE)),
            );
            items_row = items_row.child(tile);
        } else {
            let (short_type, type_color) =
                friendly_file_type(&att.filename, Some(att.mime.as_str()), pal);
            let meta = format!("{short_type} · {sz}");
            let pill = row()
                .key(format!("staged-file-{att_id}"))
                .min_w(120.0)
                .max_w(210.0)
                .px(8.0)
                .py(6.0)
                .gap(8.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(pal.bg_elevated)
                .border(1.0, pal.border_subtle)
                .hover_group()
                .child(
                    el().size(28.0, 28.0)
                        .min_w(28.0)
                        .min_h(28.0)
                        .center()
                        .radius(pal.radii.micro)
                        .fill(pal.tint(type_color, 0.14))
                        .child(ui_icon(file_type_icon(short_type), 14.0, type_color)),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(1.5)
                        .child(
                            text(&att.filename)
                                .font(TYPE_SUB)
                                .color(pal.fg)
                                .truncate_middle()
                                .help_when_truncated(&att.filename),
                        )
                        .child(text(&meta).font(TYPE_TIME).color(pal.fg_muted).truncate()),
                )
                .child(
                    el().size(20.0, 20.0)
                        .min_w(20.0)
                        .center()
                        .radius(pal.radii.micro)
                        .hover_fill(pal.tint(pal.fg, 0.10))
                        .group_opacity(0.55, 1.0)
                        .help("Remove")
                        .on_press(move |st: &mut UiState| {
                            st.remove_staged_attachment(att_id);
                        })
                        .child(ui_icon(&icons::X, 11.5, pal.fg_muted)),
                );
            items_row = items_row.child(pill);
        }
    }

    tray.child(items_row)
}
