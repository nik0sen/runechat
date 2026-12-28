// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::audio::build_audio_body;
use super::cards::{build_file_body, build_location_body, build_poll_body};
use super::video::build_video_body;

use std::rc::Rc;

use chat_state::{
    MessageKind, TimelineMessage, format_bytes, strip_bridge_suffix,
};
use rune::{
    Color, DragItem, El, SurfaceFit, Tx,
    col, el, row, spacer, text,
};
use rune_kit::{Kit, Markdown, Spinner};

use crate::icons::{self, ui_icon};
use crate::state::{
    UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_BODY, TYPE_META, TYPE_SUB, mono_style, ui_style,
};

fn is_plain_fast_text(s: &str) -> bool {
    if s.is_empty() || s.len() > 280 {
        return false;
    }
    !s.bytes().any(|b| {
        matches!(
            b,
            b'\n' | b'\r' | b'*' | b'_' | b'`' | b'[' | b']' | b'<' | b'>' | b'#' | b'~' | b'$' | b'\\'
        )
    }) && !s.contains("http://")
        && !s.contains("https://")
        && !s.starts_with("- ")
        && !s.starts_with("+ ")
        && !s.starts_with("1. ")
}


pub(super) fn build_markdown_block(
    s: &UiState,
    key_prefix: &str,
    md: &str,
    pal: &Palette,
    kit: &Rc<Kit>,
) -> El {
    let mut builder = Markdown::new(md)
        .key(format!("md-{key_prefix}"))
        .selectable(true)
        .wrap_anywhere(true)
        .scroll_wide(true)
        .on_link(|st: &mut UiState, url: &str| {
            st.emit(UiAction::OpenExternalUrl(url.to_owned()));
        });

    if md.contains("```") {
        let pal_copy = *pal;
        let event_id_prefix = key_prefix.to_owned();
        let copied_for_msg = s
            .copied_key
            .as_deref()
            .filter(|k| k.starts_with(key_prefix))
            .map(str::to_owned);
        let copied_for_closure = copied_for_msg.clone();
        builder = builder
            .code_frame_key((s.theme_ver, key_prefix, copied_for_msg))
            .code_frame(move |card, c| {
                let lang = c.language.filter(|l| !l.is_empty()).unwrap_or("code");
                let src = c.source.to_owned();
                let btn_key = format!("{}-code-{}", event_id_prefix, c.index);
                let was_copied = copied_for_closure.as_deref() == Some(btn_key.as_str());
                col()
                    .w_full()
                    .max_w(780.0)
                    .radius(pal_copy.radii.card)
                    .clip_corners([pal_copy.radii.card; 4])
                    .border(1.0, pal_copy.border_subtle)
                    .fill(pal_copy.bg_sidebar)
                    .child(
                        row()
                            .w_full()
                            .px(10.0)
                            .py(4.0)
                            .center_y()
                            .border_sides([0.0, 0.0, 1.0, 0.0], pal_copy.border_subtle)
                            .child(text(lang).font(mono_style(10.5, 550.0)).color(pal_copy.fg_muted))
                            .child(spacer())
                            .child(
                                row()
                                    .px(7.0)
                                    .py(2.0)
                                    .gap(4.0)
                                    .center_y()
                                    .radius(pal_copy.radii.micro)
                                    .fill(pal_copy.bg_mid)
                                    .hover_fill(pal_copy.bg_elevated)
                                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                                        tx.copy(src.clone());
                                        st.copied_key = Some(btn_key.clone());
                                    })
                                    .child(ui_icon(
                                        if was_copied {
                                            &icons::CHECK
                                        } else {
                                            &icons::COPY
                                        },
                                        11.0,
                                        if was_copied {
                                            pal_copy.green
                                        } else {
                                            pal_copy.fg_mid
                                        },
                                    ))
                                    .child(
                                        text(if was_copied { "Copied" } else { "Copy" })
                                            .font(mono_style(10.5, 550.0))
                                            .color(if was_copied {
                                                pal_copy.green
                                            } else {
                                                pal_copy.fg_mid
                                            }),
                                    ),
                            ),
                    )
                    .child(card)
            });
    }

    // Clear Markdown's internal selection_group so plain-text and Markdown messages
    // participate in the single parent `chat-scroll` selection group (enables cross-message drag-select & Ctrl+A!).
    builder
        .build(kit)
        .selection_group(false)
        .max_w(if md.contains("```") { 780.0 } else { 720.0 })
}

pub(super) fn build_message_body(
    s: &UiState,
    room_id: &str,
    msg: &TimelineMessage,
    pal: &Palette,
    kit: &Rc<Kit>,
) -> El {
    match msg.kind {
        MessageKind::Redacted => text("Message deleted").font(TYPE_SUB).color(pal.fg_muted),
        MessageKind::DecryptionError => {
            let rid = room_id.to_owned();
            let sid = msg.decryption_session_id.clone();
            let sender = msg.sender.clone();
            let mut r = row()
                .px(10.0)
                .py(7.0)
                .gap(10.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(pal.tint(pal.orange, 0.12))
                .border(1.0, pal.tint(pal.orange, 0.35))
                .child(
                    text(
                        msg.decryption_error
                            .as_deref()
                            .unwrap_or("Unable to decrypt message"),
                    )
                    .font(TYPE_SUB)
                    .color(pal.orange)
                    .selectable(true)
                    .selection_color(pal.selection_color()),
                );
            if let Some(session_id) = sid {
                r = r.child(
                    el().px(8.0)
                        .py(3.0)
                        .radius(pal.radii.control)
                        .fill(pal.tint(pal.orange, 0.22))
                        .hover_fill(pal.tint(pal.orange, 0.35))
                        .on_press(move |st: &mut UiState| {
                            st.emit(UiAction::RerequestSession {
                                room_id: rid.clone(),
                                session_id: session_id.clone(),
                                sender: sender.clone(),
                            });
                        })
                        .child(text("Request keys").font(TYPE_BADGE).color(pal.orange)),
                );
            }
            r
        }
        MessageKind::Image | MessageKind::Sticker => build_image_body(s, msg, pal, kit),
        MessageKind::Audio => build_audio_body(s, msg, pal, kit),
        MessageKind::Video => build_video_body(s, msg, pal, kit),
        MessageKind::File => build_file_body(s, msg, pal, kit),
        MessageKind::Location => build_location_body(msg, pal),
        MessageKind::Poll => build_poll_body(room_id, msg, pal),
        MessageKind::CallNotice => {
            let is_missed = msg.body.starts_with("Missed");
            row()
                .px(9.0)
                .py(4.0)
                .gap(6.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(pal.tint(pal.bg_mid, 0.72))
                .border(1.0, pal.border_subtle)
                .child(ui_icon(
                    &icons::PHONE,
                    12.5,
                    if is_missed {
                        pal.tint(pal.red, 0.82)
                    } else {
                        pal.fg_muted
                    },
                ))
                .child(
                    text(&msg.body)
                        .font(TYPE_SUB)
                        .color(pal.fg_muted)
                        .selectable(true)
                        .selection_color(pal.selection_color()),
                )
        }
        MessageKind::Emote => {
            let (room_bridge, _) = s.chat.effective_bridge_for_room(room_id);
            let clean_sender = strip_bridge_suffix(&msg.sender_name, room_bridge.as_ref());
            text(format!("* {clean_sender} {}", msg.body))
                .font(TYPE_BODY)
                .color(pal.fg_mid)
                .max_w(720.0)
                .wrap_anywhere()
                .selectable(true)
                .selection_color(pal.selection_color())
        }
        MessageKind::Text | MessageKind::Notice | MessageKind::StateSummary => {
            if msg.is_big_emoji {
                return text(&msg.body)
                    .font(ui_style(30.0, 400.0))
                    .color(pal.fg)
                    .selectable(true)
                    .selection_color(pal.selection_color());
            }
            if is_plain_fast_text(&msg.markdown_body) {
                return text(&msg.markdown_body)
                    .font(TYPE_BODY)
                    .color(pal.fg)
                    .max_w(720.0)
                    .wrap_anywhere()
                    .selectable(true)
                    .selection_color(pal.selection_color());
            }
            build_markdown_block(s, &msg.event_id, &msg.markdown_body, pal, kit)
        }
    }
}

fn build_image_body(s: &UiState, msg: &TimelineMessage, pal: &Palette, kit: &Rc<Kit>) -> El {
    let is_sticker = matches!(msg.kind, MessageKind::Sticker);
    let max_w: f32 = if is_sticker { 160.0 } else { 440.0 };
    let max_h: f32 = if is_sticker { 160.0 } else { 340.0 };

    let Some(mxc) = msg.media_mxc.as_deref() else {
        return text(&msg.body)
            .font(TYPE_SUB)
            .color(pal.fg_muted)
            .selectable(true)
            .selection_color(pal.selection_color());
    };

    let cache_key = UiState::media_cache_key(mxc, false);
    let cached_img = s.loaded_images.get(&cache_key);
    let decode_failed = cached_img.is_some_and(|im| im.error().is_some());
    let is_failed = s.failed_media.contains(&cache_key) || decode_failed;

    // Prefer real decoded image dimensions when Matrix metadata omitted w/h (eliminates letterboxing!)
    let effective_dims = msg
        .media_dims
        .filter(|&(w, h)| w > 0 && h > 0)
        .or_else(|| {
            cached_img
                .and_then(|im| im.size())
                .map(|[w, h]| (w, h))
                .filter(|&(w, h)| w > 0 && h > 0)
        });
    let (disp_w, disp_h) = if let Some((w, h)) = effective_dims {
        let scale = (max_w / w as f32).min(max_h / h as f32).min(1.0);
        if is_sticker {
            ((w as f32 * scale).max(64.0), (h as f32 * scale).max(64.0))
        } else {
            ((w as f32 * scale).max(80.0), (h as f32 * scale).max(60.0))
        }
    } else if is_sticker {
        (144.0, 144.0)
    } else {
        (240.0, 160.0)
    };

    let mxc_open = mxc.to_owned();
    let enc = msg.media_encrypted;
    let keys = msg.media_keys.clone();
    let filename = msg
        .media_filename
        .clone()
        .unwrap_or_else(|| "image.png".to_owned());
    let caption_opt = msg.media_caption.clone();
    let dims = effective_dims;

    let image_el = if let Some(img) = cached_img
        && !decode_failed
    {
        // Always mount `img.pixels()` once loaded (even while background decode is running)
        // so Rune subscribes to the image's live wake source and paints immediately on decode!
        let drag_key = cache_key.clone();
        let decoded = img.size().is_some();
        let mut frame = el()
            .size(disp_w, disp_h)
            .drag_out(move |st: &UiState| {
                st.media_disk_paths
                    .get(&drag_key)
                    .map(|p| DragItem::new().file(p))
            })
            .on_press(move |st: &mut UiState| {
                st.open_lightbox(
                    mxc_open.clone(),
                    enc,
                    keys.clone(),
                    filename.clone(),
                    caption_opt.clone(),
                    dims,
                );
            })
            .pixels_fit(img.pixels(), SurfaceFit::Fit);

        if is_sticker && decoded {
            // Transparent stickers float cleanly on the timeline canvas without a dark box frame
            frame = frame.fill(Color::TRANSPARENT);
        } else if is_sticker {
            frame = frame
                .radius(pal.radii.card)
                .clip_corners([pal.radii.card; 4])
                .fill(pal.tint(pal.bg_mid, 0.5));
        } else {
            frame = frame
                .radius(pal.radii.card)
                .clip_corners([pal.radii.card; 4])
                .fill(pal.bg_mid)
                .border(1.0, pal.border_subtle);
        }

        if img.size().is_none() {
            frame = frame.child(
                col()
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .center()
                    .gap(6.0)
                    .child(Spinner::new().size(18.0).color(pal.accent).build(kit))
                    .child(text("Decoding photo…").font(TYPE_META).color(pal.fg_muted)),
            );
        } else if msg.media_mimetype.as_deref() == Some("image/gif")
            || msg
                .media_filename
                .as_deref()
                .is_some_and(|f| f.to_ascii_lowercase().ends_with(".gif"))
        {
            frame = frame.child(
                el().pin(Some(7.0), None, None, Some(7.0))
                    .px(5.0)
                    .py(2.0)
                    .radius(pal.radii.micro)
                    .fill(pal.tint(Color::BLACK, 0.7))
                    .child(text("GIF").font(TYPE_BADGE).color(Color::WHITE)),
            );
        }
        frame
    } else {
        let is_loading = !is_failed && s.pending_media.contains(&cache_key);
        let meta_info = match (msg.media_dims, msg.media_size) {
            (Some((w, h)), Some(sz)) => Some(format!("{w}×{h} · {}", format_bytes(sz))),
            (Some((w, h)), None) => Some(format!("{w}×{h}")),
            (None, Some(sz)) => Some(format_bytes(sz)),
            (None, None) => None,
        };
        let mut inner = col()
            .center()
            .gap(6.0)
            .child(ui_icon(
                if is_failed {
                    &icons::IMAGE_OFF
                } else {
                    &icons::IMAGE
                },
                22.0,
                if is_failed {
                    pal.red
                } else {
                    pal.tint(pal.fg_muted, 0.55)
                },
            ))
            .child(
                text(if is_loading {
                    "Loading photo…"
                } else if is_failed {
                    "Couldn't load photo"
                } else {
                    "Click to load photo"
                })
                .font(TYPE_META)
                .color(if is_failed { pal.red } else { pal.fg_muted }),
            );
        if let Some(meta) = meta_info {
            inner = inner.child(
                text(meta)
                    .font(TYPE_BADGE)
                    .color(pal.tint(pal.fg_muted, 0.7)),
            );
        }
        if is_failed {
            inner = inner.child(
                row()
                    .mt(2.0)
                    .px(9.0)
                    .py(3.0)
                    .gap(4.0)
                    .center_y()
                    .radius(pal.radii.control)
                    .fill(pal.bg_elevated)
                    .child(ui_icon(&icons::REFRESH_CW, 11.0, pal.fg_mid))
                    .child(text("Retry").font(TYPE_BADGE).color(pal.fg_mid)),
            );
        }
        el().size(disp_w, disp_h)
            .center()
            .radius(pal.radii.card)
            .fill(pal.bg_mid)
            .border(
                1.0,
                if is_failed {
                    pal.tint(pal.red, 0.45)
                } else {
                    pal.border_subtle
                },
            )
            .on_press(move |st: &mut UiState| {
                st.retry_media(&mxc_open, enc, false, keys.clone());
            })
            .child(inner)
    };

    let mut out = col().w_full().min_w(0.0).gap(5.0).child(image_el);
    if let Some(cap_md) = &msg.media_caption_markdown {
        out = out.child(build_markdown_block(
            s,
            &format!("{}-cap", msg.event_id),
            cap_md,
            pal,
            kit,
        ));
    }
    out
}

