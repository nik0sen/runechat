// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

mod lightbox;
mod mentions;
mod room_info;
mod room_media;
mod search;
mod switcher;
mod thread;
mod video_lightbox;

pub use lightbox::build_lightbox;
pub use mentions::build_mentions_panel;
pub use room_info::build_room_info_panel;
pub use search::build_search_panel;
pub use switcher::build_quick_switcher;
pub use thread::build_thread_panel;
pub use video_lightbox::build_video_lightbox;


use rune::{
    BackdropBlur, Color, El, Transition, col, el, row, spacer,
    text,
};

use crate::icons::{self, ui_icon};
use crate::state::UiState;
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_SUB, TYPE_TITLE, ui_style,
};


fn drawer_tab(
    label: &str,
    count: Option<usize>,
    active: bool,
    pal: &Palette,
    on_click: impl Fn(&mut UiState) + 'static,
) -> El {
    let mut tab = row()
        .grow(1.0)
        .min_w(0.0)
        .h(26.0)
        .px(4.0)
        .gap(4.0)
        .center()
        .radius(pal.radii.micro)
        .fill(if active {
            pal.bg_elevated
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if active {
            pal.bg_elevated
        } else {
            pal.tint(pal.bg_mid, 0.7)
        })
        .on_press(on_click)
        .child(
            text(label)
                .font(ui_style(11.5, if active { 600.0 } else { 500.0 }))
                .color(if active { pal.fg } else { pal.fg_muted }),
        );
    if let Some(c) = count {
        tab = tab.child(
            text(c.to_string())
                .font(TYPE_BADGE)
                .color(if active { pal.accent } else { pal.fg_muted }),
        );
    }
    if active {
        tab = tab.matched("room-info-tab").matched_in_place();
    }
    tab
}

fn drawer_header(title: &str, pal: &Palette, on_close: impl Fn(&mut UiState) + 'static) -> El {
    row()
        .w_full()
        .h(52.0)
        .px(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border_subtle)
        .child(text(title).font(TYPE_TITLE).color(pal.fg))
        .child(spacer())
        .child(
            el().size(28.0, 28.0)
                .center()
                .radius(pal.radii.control)
                .hover_fill(pal.bg_mid)
                .on_press(on_close)
                .child(ui_icon(&icons::X, 15.0, pal.fg_muted)),
        )
}

fn scope_chip(
    label: &str,
    active: bool,
    pal: &Palette,
    on_click: impl Fn(&mut UiState) + 'static,
) -> El {
    el().px(8.0)
        .py(3.5)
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


pub fn build_drop_overlay(pal: &Palette) -> El {
    el().key("drop-overlay")
        .pin(Some(12.0), Some(12.0), Some(12.0), Some(12.0))
        .center()
        .radius(pal.radii.panel)
        .backdrop_blur(BackdropBlur::new(14.0).saturate(1.2))
        .fill(pal.tint(pal.bg_sidebar, 0.84))
        .border(2.0, pal.accent)
        .transition(Transition::scale(0.97).combined(Transition::opacity()))
        .raise()
        .child(
            col()
                .center()
                .gap(6.0)
                .child(
                    text("Drop files to attach")
                        .font(ui_style(18.0, 700.0))
                        .color(pal.accent),
                )
                .child(
                    text("Encrypted automatically in E2EE rooms")
                        .font(TYPE_SUB)
                        .color(pal.fg_muted),
                ),
        )
}
