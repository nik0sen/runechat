// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE


use chat_state::initials_for;
use rune::{
    El,
    SurfaceFit, el, text,
};

use crate::state::UiState;
use crate::theme::{
    Palette, ui_style,
};


/// Renders a circular contact/room avatar directly from an optional pre-resolved `rune::Image`
/// (shared by both the main window and floating overlay snapshots).
pub fn build_avatar_from_image(
    img: Option<&rune::Image>,
    name: &str,
    seed: &str,
    size: f32,
    pal: &Palette,
) -> El {
    let r = size * 0.5;
    if let Some(im) = img
        && im.error().is_none()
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
            .pixels_fit(im.pixels(), SurfaceFit::Fill);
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

pub fn build_avatar(
    s: &UiState,
    mxc: Option<&str>,
    name: &str,
    seed: &str,
    size: f32,
    pal: &Palette,
) -> El {
    let img = mxc.and_then(|m| s.loaded_images.get(&UiState::media_cache_key(m, true)));
    build_avatar_from_image(img, name, seed, size, pal)
}
