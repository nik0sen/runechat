// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE


use rune::{
    BackdropBlur, Color, DragItem, El, FileDialogOptions, Key, KeyEvent, Tx, col, el, row,
    text,
};
use rune_kit::{Kit, Preview, Spinner};

use crate::icons::{self, ui_icon};
use crate::state::{
    LightboxState, UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_META, TYPE_SUB,
};


#[allow(clippy::too_many_arguments)]
pub fn build_lightbox(
    s: &UiState,
    lb: &LightboxState,
    pal: &Palette,
    kit: &Kit,
    win_w: f32,
    win_h: f32,
    reduced_motion: bool,
) -> El {
    let img = s.loaded_images.get(&lb.cache_key);
    let mxc_save = lb.mxc.clone();
    let mxc_open = lb.mxc.clone();
    let enc = lb.encrypted;
    let keys_save = lb.keys.clone();
    let keys_open = lb.keys.clone();
    let fname = lb.filename.clone();
    let fname_open = lb.filename.clone();
    let img_for_copy = img.cloned();
    let drag_key = lb.cache_key.clone();

    let dims_label = img
        .and_then(|im| im.size())
        .map(|[w, h]| format!("{w}×{h}"))
        .or_else(|| lb.dims.map(|(w, h)| format!("{w}×{h}")));

    // Leading pill: filename + dimensions + gallery prev/next buttons
    let mut leading = row()
        .px(10.0)
        .py(5.0)
        .gap(8.0)
        .center_y()
        .radius(pal.radii.pill)
        .backdrop_blur(BackdropBlur::new(14.0).saturate(1.25))
        .fill(pal.tint(pal.bg_sidebar, 0.88))
        .border(1.0, pal.border_subtle)
        .child(
            el().size(22.0, 22.0)
                .center()
                .radius(11.0)
                .hover_fill(pal.bg_elevated)
                .help("Previous photo (←)")
                .on_press(|st: &mut UiState| {
                    st.step_lightbox(-1);
                })
                .child(ui_icon(&icons::CHEVRON_LEFT, 14.0, pal.fg_mid)),
        )
        .child(
            el().size(22.0, 22.0)
                .center()
                .radius(11.0)
                .hover_fill(pal.bg_elevated)
                .help("Next photo (→)")
                .on_press(|st: &mut UiState| {
                    st.step_lightbox(1);
                })
                .child(ui_icon(&icons::CHEVRON_RIGHT, 14.0, pal.fg_mid)),
        );
    if let Some((cur, total)) = lb.album_counter {
        leading = leading.child(
            text(format!("{cur} / {total}"))
                .font(TYPE_META)
                .color(pal.fg_mid),
        );
    }
    leading = leading.child(
            text(&lb.filename)
                .font(TYPE_META)
                .color(pal.fg)
                .max_w(220.0)
                .truncate_middle(),
        );
    if let Some(dl) = dims_label {
        leading = leading.child(text(dl).font(TYPE_BADGE).color(pal.fg_muted));
    }

    // Trailing pill: Copy Image, Open, Save
    let mut trailing = row()
        .px(8.0)
        .py(4.0)
        .gap(6.0)
        .center_y()
        .radius(pal.radii.pill)
        .backdrop_blur(BackdropBlur::new(14.0).saturate(1.25))
        .fill(pal.tint(pal.bg_sidebar, 0.88))
        .border(1.0, pal.border_subtle);
    if let Some(im_copy) = img_for_copy {
        trailing = trailing.child(
            row()
                .px(8.0)
                .py(4.0)
                .gap(5.0)
                .center_y()
                .radius(pal.radii.control)
                .hover_fill(pal.bg_elevated)
                .help("Copy image to clipboard")
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    tx.copy_image(&im_copy);
                    st.set_toast_tx("Copied image to clipboard", tx);
                })
                .child(ui_icon(&icons::COPY, 13.0, pal.fg_mid))
                .child(text("Copy").font(TYPE_META).color(pal.fg)),
        );
    }
    trailing = trailing
        .child(
            row()
                .px(8.0)
                .py(4.0)
                .gap(5.0)
                .center_y()
                .radius(pal.radii.control)
                .hover_fill(pal.bg_elevated)
                .help("Open externally")
                .on_press(move |st: &mut UiState| {
                    st.emit(UiAction::OpenMediaExternally {
                        mxc: mxc_open.clone(),
                        encrypted: enc,
                        keys: keys_open.clone(),
                        filename: fname_open.clone(),
                    });
                })
                .child(ui_icon(&icons::ARROW_UP_RIGHT, 13.0, pal.fg_mid))
                .child(text("Open").font(TYPE_META).color(pal.fg_mid)),
        )
        .child(
            row()
                .px(9.0)
                .py(4.0)
                .gap(5.0)
                .center_y()
                .radius(pal.radii.pill)
                .fill(pal.accent)
                .help("Save to disk")
                .on_press(move |_: &mut UiState, tx: &mut Tx| {
                    let mxc_cb = mxc_save.clone();
                    let k_cb = keys_save.clone();
                    tx.save_file(
                        FileDialogOptions {
                            title: "Save image".into(),
                            file_name: Some(fname.clone()),
                            ..Default::default()
                        },
                        move |st: &mut UiState, res, _| {
                            if let Ok(Some(dest)) = res {
                                st.emit(UiAction::SaveMediaToPath {
                                    mxc: mxc_cb,
                                    encrypted: enc,
                                    keys: k_cb,
                                    dest,
                                });
                            }
                        },
                    );
                })
                .child(ui_icon(&icons::DOWNLOAD, 13.0, pal.on_accent()))
                .child(text("Save").font(TYPE_META).color(pal.on_accent())),
        );

    // When decoded & ready, power the lightbox with Rune's native pan/zoom/pinch `Preview`!
    if let Some(im) = img
        && im.error().is_none()
        && let Some([nw, nh]) = im.size()
        && nw > 0
        && nh > 0
    {
        let image_el = el()
            .key(format!("lb-img-{}", lb.cache_key))
            .pixels(im.pixels())
            .drag_out(move |st: &UiState| {
                st.media_disk_paths
                    .get(&drag_key)
                    .map(|p| DragItem::new().file(p))
            });

        let preview = Preview::new(
            |st: &mut UiState| &mut st.lightbox_zoom,
            [nw as f32, nh as f32],
            image_el,
        )
        .leading(leading)
        .trailing(trailing)
        .icons(&icons::MINUS, &icons::PLUS)
        .focus_return("composer-input")
        .on_key(|st: &mut UiState, ev: &KeyEvent, _tx: &mut Tx| match ev.key {
            Key::Left => st.step_lightbox(-1),
            Key::Right => st.step_lightbox(1),
            _ => false,
        })
        .on_close(|st: &mut UiState, tx: &mut Tx| {
            st.close_lightbox(tx);
        });

        let mut overlay = el()
            .key("lightbox-backdrop")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .backdrop_blur(BackdropBlur::new(10.0))
            .fill(pal.tint(Color::BLACK, 0.80))
            .raise()
            .child(if win_w > 0.0 && win_h > 0.0 {
                preview.build(&s.lightbox_zoom, kit, [win_w, win_h], reduced_motion)
            } else {
                preview.build_auto(&s.lightbox_zoom, kit, reduced_motion)
            });

        if let Some(cap) = &lb.caption {
            let cap_max_w = if win_w > 0.0 {
                (win_w - 112.0).clamp(240.0, 680.0)
            } else {
                680.0
            };
            overlay = overlay.child(
                el().pin(Some(40.0), None, Some(40.0), Some(68.0))
                    .center()
                    .child(
                        el().px(12.0)
                            .py(6.0)
                            .radius(pal.radii.control)
                            .backdrop_blur(BackdropBlur::new(14.0))
                            .fill(pal.tint(pal.bg_sidebar, 0.88))
                            .border(1.0, pal.border_subtle)
                            .child(
                                text(cap)
                                    .font(TYPE_SUB)
                                    .color(pal.fg)
                                    .max_w(cap_max_w)
                                    .wrap()
                                    .max_lines(4)
                                    .selectable(true)
                                    .selection_color(pal.selection_color()),
                            ),
                    ),
            );
        }
        return overlay;
    }

    // Fallback card while loading or if decode failed
    let fallback_body = if img.is_some_and(|im| im.error().is_some()) {
        col()
            .size(400.0, 220.0)
            .center()
            .gap(8.0)
            .radius(pal.radii.card)
            .fill(pal.bg_mid)
            .child(ui_icon(&icons::IMAGE_OFF, 26.0, pal.red))
            .child(text("Couldn't decode image").font(TYPE_META).color(pal.red))
    } else {
        col()
            .size(400.0, 220.0)
            .center()
            .gap(10.0)
            .radius(pal.radii.card)
            .fill(pal.bg_mid)
            .child(Spinner::new().size(22.0).color(pal.accent).build(kit))
            .child(text("Loading image…").font(TYPE_META).color(pal.fg_muted))
    };

    el().key("lightbox-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .backdrop_blur(BackdropBlur::new(10.0))
        .fill(pal.tint(Color::BLACK, 0.80))
        .center()
        .raise()
        .on_press(|st: &mut UiState, tx: &mut Tx| st.close_lightbox(tx))
        .child(
            col()
                .padding(16.0)
                .gap(12.0)
                .radius(pal.radii.panel)
                .fill(pal.bg_sidebar)
                .border(1.0, pal.border_strong)
                .on_press(|_: &mut UiState| {})
                .child(row().gap(12.0).center_y().child(leading).child(trailing))
                .child(fallback_body),
        )
}

