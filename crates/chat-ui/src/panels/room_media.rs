// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::scope_chip;


use chat_state::{MessageKind, format_bytes};
use rune::{
    Color, El, FileDialogOptions,
    ScrollSpec, SurfaceFit, Tx, col, el, row, spacer,
    text,
};
use rune_kit::{Kit, ScrollBar, Skeleton, Spinner};

use crate::icons::{self, ui_icon};
use crate::sidebar::build_avatar;
use crate::state::{
    MediaFilter, UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_SUB, ui_style,
};


pub(super) fn build_room_media_tab(
    s: &UiState,
    room: &chat_state::RoomState,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let all_items = room.media_gallery_items();
    let filter = s.media_filter;

    let photo_count = all_items
        .iter()
        .filter(|m| matches!(m.kind, MessageKind::Image))
        .count();
    let video_count = all_items
        .iter()
        .filter(|m| matches!(m.kind, MessageKind::Video))
        .count();
    let file_count = all_items
        .iter()
        .filter(|m| matches!(m.kind, MessageKind::File))
        .count();
    let audio_count = all_items
        .iter()
        .filter(|m| matches!(m.kind, MessageKind::Audio))
        .count();

    let filter_bar = row()
        .w_full()
        .flex_wrap()
        .px(10.0)
        .pt(8.0)
        .pb(4.0)
        .gap(5.0)
        .child(scope_chip(
            &format!("Photos ({photo_count})"),
            filter == MediaFilter::Photos,
            pal,
            |st| st.media_filter = MediaFilter::Photos,
        ))
        .child(scope_chip(
            &format!("Videos ({video_count})"),
            filter == MediaFilter::Videos,
            pal,
            |st| st.media_filter = MediaFilter::Videos,
        ))
        .child(scope_chip(
            &format!("Files ({file_count})"),
            filter == MediaFilter::Files,
            pal,
            |st| st.media_filter = MediaFilter::Files,
        ))
        .child(scope_chip(
            &format!("Audio ({audio_count})"),
            filter == MediaFilter::Audio,
            pal,
            |st| st.media_filter = MediaFilter::Audio,
        ));

    let filtered: Vec<chat_state::MediaGalleryItem> = all_items
        .into_iter()
        .filter(|m| match filter {
            MediaFilter::Photos => matches!(m.kind, MessageKind::Image),
            MediaFilter::Videos => matches!(m.kind, MessageKind::Video),
            MediaFilter::Files => matches!(m.kind, MessageKind::File),
            MediaFilter::Audio => matches!(m.kind, MessageKind::Audio),
        })
        .collect();

    let mut list = col()
        .key("media-gallery-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(10.0)
        .py(8.0)
        .gap(6.0)
        .scroll(ScrollSpec::default());

    if filtered.is_empty() {
        let empty_label = match filter {
            MediaFilter::Photos => "No photos in loaded history",
            MediaFilter::Videos => "No videos in loaded history",
            MediaFilter::Files => "No files in loaded history",
            MediaFilter::Audio => "No voice notes or audio in loaded history",
        };
        list = list.child(
            el().w_full()
                .py(28.0)
                .center()
                .child(text(empty_label).font(TYPE_SUB).color(pal.fg_muted)),
        );
    } else if matches!(filter, MediaFilter::Photos | MediaFilter::Videos) {
        // 3-column crisp photo/video grid!
        let mut grid = row().w_full().flex_wrap().gap(6.0);
        for msg in filtered.into_iter().take(90) {
            let fname = msg
                .media_filename
                .clone()
                .unwrap_or_else(|| msg.body.clone());
            let is_img = matches!(msg.kind, MessageKind::Image);
            let mxc_opt = msg.media_mxc.clone();
            let thumb_mxc = if is_img {
                msg.media_mxc.as_deref()
            } else {
                msg.media_thumb_mxc.as_deref()
            };
            let enc = msg.media_encrypted;
            let keys = msg.media_keys.clone();
            let cap = msg.media_caption.clone();
            let dims = msg.media_dims;
            let eid_click = msg.event_id.clone();
            let mime_click = msg.media_mimetype.clone();
            let dur_click = msg.audio_duration_ms;
            let sz_click = msg.media_size;
            let fname_click = fname.clone();

            let mut tile = el()
                .key(format!("mg-{}", msg.event_id))
                .size(100.0, 100.0)
                .min_w(100.0)
                .min_h(100.0)
                .max_w(100.0)
                .max_h(100.0)
                .radius(pal.radii.control)
                .clip_corners([pal.radii.control; 4])
                .fill(pal.bg_mid)
                .border(1.0, pal.border_subtle)
                .help(&fname)
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    if let Some(m) = mxc_opt.clone() {
                        if is_img {
                            st.open_lightbox_event(
                                Some(eid_click.clone()),
                                m,
                                enc,
                                keys.clone(),
                                fname_click.clone(),
                                cap.clone(),
                                dims,
                            );
                        } else {
                            st.request_inline_video(
                                eid_click.clone(),
                                m,
                                enc,
                                keys.clone(),
                                fname_click.clone(),
                                mime_click.clone(),
                                dims,
                                dur_click,
                                sz_click,
                                cap.clone(),
                                true,
                                tx,
                            );
                        }
                    }
                });

            if let Some(tm) = thumb_mxc
                && let Some(im) = s.loaded_images.get(&UiState::media_cache_key(tm, false))
                && im.error().is_none()
            {
                tile = tile.pixels_fit(im.pixels(), SurfaceFit::Fill);
            } else {
                tile = tile.center().child(ui_icon(
                    if is_img { &icons::IMAGE } else { &icons::FILM },
                    22.0,
                    if is_img { pal.blue } else { pal.purple },
                ));
            }

            if !is_img {
                tile = tile.child(
                    el().pin(None, None, Some(6.0), Some(6.0))
                        .size(24.0, 24.0)
                        .center()
                        .radius(12.0)
                        .fill(pal.tint(Color::BLACK, 0.72))
                        .child(ui_icon(&icons::PLAY_FILLED, 11.0, Color::WHITE)),
                );
            }

            grid = grid.child(tile);
        }
        list = list.child(grid);
    } else {
        for msg in filtered.into_iter().take(90) {
            let fname = msg
                .media_filename
                .clone()
                .unwrap_or_else(|| msg.body.clone());
            let mxc_opt = msg.media_mxc.clone();
            let mxc_save = msg.media_mxc.clone();
            let enc = msg.media_encrypted;
            let keys = msg.media_keys.clone();
            let keys_save = msg.media_keys.clone();
            let fname_click = fname.clone();
            let fname_save = fname.clone();
            let (ic, ic_col) = match msg.kind {
                MessageKind::Audio => (&icons::MIC, pal.accent2),
                _ => (&icons::FILE_TEXT, pal.accent),
            };
            let meta = format!(
                "{} · {}{}",
                msg.sender_name,
                msg.time_label,
                msg.media_size
                    .map(|sz| format!(" · {}", format_bytes(sz)))
                    .unwrap_or_default()
            );

            list = list.child(
                row()
                    .key(format!("mg-{}", msg.event_id))
                    .w_full()
                    .px(8.0)
                    .py(6.0)
                    .gap(9.0)
                    .center_y()
                    .radius(pal.radii.card)
                    .fill(pal.bg_mid)
                    .hover_fill(pal.bg_elevated)
                    .border(1.0, pal.border_subtle)
                    .on_press(move |st: &mut UiState| {
                        if let Some(m) = mxc_opt.clone() {
                            st.emit(UiAction::OpenMediaExternally {
                                mxc: m,
                                encrypted: enc,
                                keys: keys.clone(),
                                filename: fname_click.clone(),
                            });
                        }
                    })
                    .child(
                        el().size(36.0, 36.0)
                            .center()
                            .radius(pal.radii.control)
                            .fill(pal.bg_elevated)
                            .child(ui_icon(ic, 16.0, ic_col)),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(
                                text(&fname)
                                    .font(TYPE_SUB)
                                    .color(pal.fg)
                                    .truncate_middle()
                                    .help_when_truncated(&fname),
                            )
                            .child(text(meta).font(TYPE_BADGE).color(pal.fg_muted).truncate()),
                    )
                    .child(
                        el().size(26.0, 26.0)
                            .center()
                            .radius(pal.radii.micro)
                            .hover_fill(pal.border_subtle)
                            .help("Save")
                            .on_press(move |_: &mut UiState, tx: &mut Tx| {
                                let Some(mxc_val) = mxc_save.clone() else {
                                    return;
                                };
                                let k_cb = keys_save.clone();
                                tx.save_file(
                                    FileDialogOptions {
                                        title: "Save file".into(),
                                        file_name: Some(fname_save.clone()),
                                        ..Default::default()
                                    },
                                    move |st: &mut UiState, res, _| {
                                        if let Ok(Some(dest)) = res {
                                            st.emit(UiAction::SaveMediaToPath {
                                                mxc: mxc_val,
                                                encrypted: enc,
                                                keys: k_cb,
                                                dest,
                                            });
                                        }
                                    },
                                );
                            })
                            .child(ui_icon(&icons::DOWNLOAD, 13.0, pal.fg_mid)),
                    ),
            );
        }
    }

    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(filter_bar)
        .child(list.scroll_bar(kit))
}

pub(super) fn build_room_pinned_tab(
    s: &UiState,
    room: &chat_state::RoomState,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let rid = room.meta.room_id.clone();
    let mut list = col()
        .key("pinned-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(10.0)
        .py(8.0)
        .gap(8.0)
        .scroll(ScrollSpec::default());

    if room.pinned_event_ids.is_empty() {
        return list.child(
            col()
                .w_full()
                .py(28.0)
                .gap(8.0)
                .center()
                .child(ui_icon(&icons::PIN, 22.0, pal.tint(pal.fg_muted, 0.5)))
                .child(text("No pinned messages").font(TYPE_SUB).color(pal.fg_muted)),
        );
    }

    for eid in room.pinned_event_ids.iter().rev() {
        let eid_jump = eid.clone();
        let eid_unpin = eid.clone();
        let rid_unpin = rid.clone();

        if let Some(pin) = room.resolve_pinned_item(eid) {
            let sender_col = pal.sender_color(&pin.sender);
            let when = if pin.date_label.is_empty() {
                pin.time_label.clone()
            } else {
                format!("{} · {}", pin.date_label, pin.time_label)
            };

            let header = row()
                .w_full()
                .min_w(0.0)
                .gap(7.0)
                .center_y()
                .child(build_avatar(
                    s,
                    pin.sender_avatar.as_deref(),
                    &pin.sender_name,
                    &pin.sender,
                    22.0,
                    pal,
                ))
                .child(
                    text(&pin.sender_name)
                        .font(ui_style(12.5, 650.0))
                        .color(sender_col)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(text(when).font(TYPE_BADGE).color(pal.fg_muted));

            let mut body_row = row().w_full().min_w(0.0).gap(8.0).center_y();
            if let Some(mxc) = pin.media_mxc.as_deref()
                && let Some(im) = s.loaded_images.get(&UiState::media_cache_key(mxc, false))
                && im.error().is_none()
            {
                body_row = body_row.child(
                    el().size(40.0, 40.0)
                        .radius(pal.radii.control)
                        .clip_corners([pal.radii.control; 4])
                        .fill(pal.bg_elevated)
                        .pixels_fit(im.pixels(), SurfaceFit::Fill),
                );
            }

            let mut text_col = col().grow(1.0).min_w(0.0).gap(3.0);
            if let Some(ml) = &pin.media_label {
                let (mic, mcol) = match pin.kind {
                    MessageKind::Image | MessageKind::Sticker => (&icons::IMAGE, pal.blue),
                    MessageKind::Video => (&icons::FILM, pal.purple),
                    MessageKind::Audio => (&icons::MIC, pal.accent2),
                    MessageKind::Poll => (&icons::BAR_CHART_2, pal.accent),
                    MessageKind::Location => (&icons::MAP_PIN, pal.green),
                    _ => (&icons::FILE_TEXT, pal.fg_mid),
                };
                text_col = text_col.child(
                    row()
                        .gap(4.0)
                        .center_y()
                        .child(ui_icon(mic, 12.0, mcol))
                        .child(text(ml).font(TYPE_BADGE).color(mcol)),
                );
            }
            if !pin.body_excerpt.is_empty() {
                text_col = text_col.child(
                    text(&pin.body_excerpt)
                        .font(TYPE_SUB)
                        .color(if pin.is_redacted {
                            pal.fg_muted
                        } else {
                            pal.fg
                        })
                        .wrap_anywhere()
                        .max_lines(3),
                );
            }
            body_row = body_row.child(text_col);

            let in_tl = pin.in_loaded_timeline;
            let eid_card = eid_jump.clone();
            let mut footer = row().w_full().gap(6.0).center_y().child(spacer());
            if !pin.is_redacted {
                footer = footer.child(
                    row()
                        .px(8.0)
                        .py(4.0)
                        .gap(4.0)
                        .center_y()
                        .radius(pal.radii.control)
                        .fill(pal.bg_elevated)
                        .hover_fill(pal.border_subtle)
                        .on_press(move |st: &mut UiState, tx: &mut Tx| {
                            if in_tl {
                                tx.scroll_into_view(eid_jump.clone());
                            } else {
                                st.request_older_messages();
                                st.set_toast("Loading older history to reach pinned message…");
                            }
                        })
                        .child(ui_icon(&icons::ARROW_UP_RIGHT, 12.0, pal.accent))
                        .child(text("Jump").font(TYPE_BADGE).color(pal.fg_mid)),
                );
            }
            footer = footer.child(
                row()
                    .px(8.0)
                    .py(4.0)
                    .gap(4.0)
                    .center_y()
                    .radius(pal.radii.control)
                    .fill(Color::TRANSPARENT)
                    .hover_fill(pal.tint(pal.red, 0.14))
                    .on_press(move |st: &mut UiState| {
                        st.emit(UiAction::TogglePinEvent {
                            room_id: rid_unpin.clone(),
                            event_id: eid_unpin.clone(),
                            pin: false,
                        });
                    })
                    .child(ui_icon(&icons::PIN_OFF, 12.0, pal.fg_muted))
                    .child(text("Unpin").font(TYPE_BADGE).color(pal.fg_muted)),
            );

            list = list.child(
                col()
                    .key(format!("pin-{eid}"))
                    .w_full()
                    .padding(10.0)
                    .gap(8.0)
                    .radius(pal.radii.card)
                    .fill(pal.bg_mid)
                    .hover_fill(pal.tint(pal.bg_elevated, 0.72))
                    .border(1.0, pal.border_subtle)
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        if in_tl {
                            tx.scroll_into_view(eid_card.clone());
                        } else {
                            st.request_older_messages();
                            st.set_toast("Loading older history to reach pinned message…");
                        }
                    })
                    .child(header)
                    .child(body_row)
                    .child(footer),
            );
        } else if s.failed_event_ids.contains(eid) {
            let rid_retry = rid.clone();
            let eid_retry = eid.clone();
            list = list.child(
                col()
                    .key(format!("pin-{eid}"))
                    .w_full()
                    .padding(10.0)
                    .gap(7.0)
                    .radius(pal.radii.card)
                    .fill(pal.bg_mid)
                    .border(1.0, pal.border_subtle)
                    .child(
                        text("Unable to load pinned message")
                            .font(TYPE_SUB)
                            .color(pal.fg_muted),
                    )
                    .child(
                        row()
                            .gap(6.0)
                            .child(spacer())
                            .child(
                                row()
                                    .px(8.0)
                                    .py(4.0)
                                    .gap(4.0)
                                    .center_y()
                                    .radius(pal.radii.control)
                                    .fill(pal.bg_elevated)
                                    .hover_fill(pal.border_subtle)
                                    .on_press(move |st: &mut UiState| {
                                        st.failed_event_ids.remove(&eid_retry);
                                        st.fetched_reply_ids.insert(eid_retry.clone());
                                        st.emit(UiAction::FetchEvent {
                                            room_id: rid_retry.clone(),
                                            event_id: eid_retry.clone(),
                                        });
                                    })
                                    .child(ui_icon(&icons::REFRESH_CW, 11.0, pal.fg_mid))
                                    .child(text("Retry").font(TYPE_BADGE).color(pal.fg_mid)),
                            )
                            .child(
                                row()
                                    .px(8.0)
                                    .py(4.0)
                                    .gap(4.0)
                                    .center_y()
                                    .radius(pal.radii.control)
                                    .hover_fill(pal.tint(pal.red, 0.14))
                                    .on_press(move |st: &mut UiState| {
                                        st.emit(UiAction::TogglePinEvent {
                                            room_id: rid_unpin.clone(),
                                            event_id: eid_unpin.clone(),
                                            pin: false,
                                        });
                                    })
                                    .child(ui_icon(&icons::PIN_OFF, 11.0, pal.red))
                                    .child(text("Unpin").font(TYPE_BADGE).color(pal.red)),
                            ),
                    ),
            );
        } else {
            // GPU-driven animated loading skeleton — never dump raw `$event_id` hashes!
            list = list.child(
                col()
                    .key(format!("pin-{eid}"))
                    .w_full()
                    .padding(10.0)
                    .gap(8.0)
                    .radius(pal.radii.card)
                    .fill(pal.bg_mid)
                    .border(1.0, pal.border_subtle)
                    .child(
                        row()
                            .gap(8.0)
                            .center_y()
                            .child(Skeleton::new().width(22.0).height(22.0).radius(11.0).build(kit))
                            .child(Skeleton::new().width(104.0).height(10.0).build(kit)),
                    )
                    .child(Skeleton::new().width(210.0).height(10.0).build(kit))
                    .child(
                        row()
                            .gap(6.0)
                            .center_y()
                            .child(Spinner::new().size(11.0).color(pal.fg_muted).build(kit))
                            .child(
                                text("Loading pinned message…")
                                    .font(TYPE_BADGE)
                                    .color(pal.fg_muted),
                            ),
                    ),
            );
        }
    }
    list.scroll_bar(kit)
}

