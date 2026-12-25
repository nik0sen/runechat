// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::media::build_markdown_block;

use std::rc::Rc;

use chat_state::{
    TimelineMessage, format_bytes, format_duration_ms,
};
use rune::{
    BackdropBlur, Color, Drag, DragItem, El, FileDialogOptions, Phase,
    PlayerState, Spring, SurfaceFit, Tx,
    col, el, row, text,
};
use rune_kit::{Kit, Spinner};

use crate::icons::{self, ui_icon};
use crate::state::{
    UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_META,
};

pub(super) fn build_video_body(s: &UiState, msg: &TimelineMessage, pal: &Palette, kit: &Rc<Kit>) -> El {
    let fname = msg
        .media_filename
        .clone()
        .unwrap_or_else(|| "video.mp4".to_owned());
    let meta = match (msg.media_size, msg.audio_duration_ms) {
        (Some(sz), Some(dur)) => format!("Video · {} · {}", format_duration_ms(dur), format_bytes(sz)),
        (Some(sz), None) => format!("Video · {}", format_bytes(sz)),
        (None, Some(dur)) => format!("Video · {}", format_duration_ms(dur)),
        (None, None) => "Video".to_owned(),
    };
    let vp_opt = s.video_players.get(&msg.event_id);
    let effective_dims = vp_opt.and_then(|vp| vp.dims).or(msg.media_dims);
    let (vw, vh) = if let Some((w, h)) = effective_dims
        && w > 0
        && h > 0
    {
        let scale = (420.0 / w as f32).min(270.0 / h as f32).min(1.0);
        ((w as f32 * scale).max(240.0), (h as f32 * scale).max(150.0))
    } else {
        (360.0, 210.0)
    };

    let eid = msg.event_id.clone();
    let mxc_opt = msg.media_mxc.clone();
    let enc = msg.media_encrypted;
    let keys = msg.media_keys.clone();
    let mimetype = msg.media_mimetype.clone();
    let duration_ms = msg.audio_duration_ms;
    let file_size = msg.media_size;
    let caption = msg.media_caption.clone();
    let is_expanded = s
        .video_lightbox
        .as_ref()
        .is_some_and(|v| v.event_id == msg.event_id);

    let mut out = col().w_full().min_w(0.0).gap(5.0);

    if let Some(vp) = vp_opt {
        let p_state = vp.player.state();
        let is_playing = vp.player.is_playing();
        let is_muted = vp.player.muted();
        let rate = vp.player.rate();
        let rate_label = if rate > 1.8 {
            "2×"
        } else if rate > 1.2 {
            "1.5×"
        } else {
            "1×"
        };

        if is_expanded {
            // While expanded in Cinema View, keep the GPU surface mounted strictly in the overlay.
            let card = col()
                .key(format!("vid-exp-{}", msg.event_id))
                .size(vw, vh)
                .center()
                .gap(8.0)
                .radius(pal.radii.card)
                .fill(pal.bg_mid)
                .border(1.0, pal.accent)
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.close_video_lightbox(tx);
                })
                .child(ui_icon(&icons::MINIMIZE_2, 22.0, pal.accent))
                .child(
                    text("Playing in expanded view")
                        .font(TYPE_META)
                        .color(pal.fg),
                )
                .child(
                    text("Click to return inline")
                        .font(TYPE_BADGE)
                        .color(pal.fg_muted),
                );
            out = out.child(card);
        } else if let PlayerState::Failed(ref err_msg) = p_state {
            let mxc_ext = mxc_opt.clone();
            let keys_ext = keys.clone();
            let fname_ext = fname.clone();
            let mxc_sv = mxc_opt.clone();
            let keys_sv = keys.clone();
            let fname_sv = fname.clone();
            let err_caption = if err_msg.is_empty() {
                "Couldn't decode video inline".to_owned()
            } else {
                format!("Video playback error: {err_msg}")
            };
            let card = col()
                .key(format!("vid-err-{}", msg.event_id))
                .size(vw, vh)
                .center()
                .gap(8.0)
                .px(14.0)
                .radius(pal.radii.card)
                .fill(pal.bg_mid)
                .border(1.0, pal.tint(pal.red, 0.45))
                .child(ui_icon(&icons::FILM, 22.0, pal.red))
                .child(
                    text(err_caption)
                        .font(TYPE_META)
                        .color(pal.red)
                        .max_w(vw - 28.0)
                        .truncate(),
                )
                .child(
                    row()
                        .gap(8.0)
                        .child(
                            row()
                                .px(10.0)
                                .py(5.0)
                                .gap(5.0)
                                .center_y()
                                .radius(pal.radii.control)
                                .fill(pal.tint(pal.accent, 0.2))
                                .hover_fill(pal.tint(pal.accent, 0.34))
                                .on_press(move |st: &mut UiState| {
                                    if let Some(m) = mxc_ext.clone() {
                                        st.emit(UiAction::OpenMediaExternally {
                                            mxc: m,
                                            encrypted: enc,
                                            keys: keys_ext.clone(),
                                            filename: fname_ext.clone(),
                                        });
                                    }
                                })
                                .child(ui_icon(&icons::ARROW_UP_RIGHT, 12.0, pal.accent))
                                .child(text("Open externally").font(TYPE_BADGE).color(pal.accent)),
                        )
                        .child(
                            row()
                                .px(10.0)
                                .py(5.0)
                                .gap(5.0)
                                .center_y()
                                .radius(pal.radii.control)
                                .fill(pal.bg_elevated)
                                .hover_fill(pal.border_subtle)
                                .on_press(move |_: &mut UiState, tx: &mut Tx| {
                                    let Some(m) = mxc_sv.clone() else { return };
                                    let k = keys_sv.clone();
                                    tx.save_file(
                                        FileDialogOptions {
                                            title: "Save video".into(),
                                            file_name: Some(fname_sv.clone()),
                                            ..Default::default()
                                        },
                                        move |st: &mut UiState, res, _| {
                                            if let Ok(Some(dest)) = res {
                                                st.emit(UiAction::SaveMediaToPath {
                                                    mxc: m,
                                                    encrypted: enc,
                                                    keys: k,
                                                    dest,
                                                });
                                            }
                                        },
                                    );
                                })
                                .child(ui_icon(&icons::DOWNLOAD, 12.0, pal.fg_mid))
                                .child(text("Save").font(TYPE_BADGE).color(pal.fg_mid)),
                        ),
                );
            out = out.child(card);
        } else {
            // Native GPU-accelerated inline video frame!
            let eid_toggle = eid.clone();
            let eid_dbl = eid.clone();
            let eid_play_btn = eid.clone();
            let eid_scrub = eid.clone();
            let eid_mute = eid.clone();
            let eid_speed = eid.clone();
            let eid_expand = eid.clone();
            let eid_expand_top = eid.clone();
            let drag_path = vp.disk_path.clone();
            let mxc_sv = mxc_opt.clone();
            let keys_sv = keys.clone();
            let fname_sv = fname.clone();

            let controls_base_opacity = if is_playing { 0.0 } else { 1.0 };

            let video_surface = el()
                .key(format!("vid-surf-{}", msg.event_id))
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .video(&vp.player, SurfaceFit::Fit)
                .drag_out(move |_st: &UiState| Some(DragItem::new().file(&drag_path)))
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    st.toggle_inline_video(&eid_toggle, tx);
                })
                .on_double_press(move |st: &mut UiState| {
                    st.expand_loaded_video(&eid_dbl);
                });

            let scrub_bar = el()
                .key(format!("vid-scrub-{}", msg.event_id))
                .grow(1.0)
                .min_w(40.0)
                .h(16.0)
                .center_y()
                .on_drag(move |st: &mut UiState, d: &mut Drag, tx: &mut Tx| {
                    let frac = if d.w > 1.0 {
                        (d.x / d.w).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    match d.phase {
                        Phase::Down | Phase::Move => st.seek_video(&eid_scrub, frac, false, tx),
                        Phase::Up if !d.cancelled && !d.escaped => {
                            st.seek_video(&eid_scrub, frac, true, tx);
                        }
                        _ => {}
                    }
                })
                .child(
                    el().w_full()
                        .h(4.0)
                        .radius(2.0)
                        .fill(pal.tint(Color::WHITE, 0.24))
                        .child(
                            el().w_full()
                                .h(4.0)
                                .radius(2.0)
                                .origin(0.0, 0.5)
                                .fill(pal.accent)
                                .live_w_frac(vp.progress_live.smooth(Spring::new(0.12, 0.0))),
                        ),
                );

            let transport_bar = row()
                .pin(Some(8.0), None, Some(8.0), Some(8.0))
                .px(8.0)
                .py(5.0)
                .gap(7.0)
                .center_y()
                .radius(pal.radii.control)
                .backdrop_blur(BackdropBlur::new(14.0).saturate(1.25))
                .fill(pal.tint(Color::BLACK, 0.72))
                .border(1.0, pal.tint(Color::WHITE, 0.14))
                .group_opacity(controls_base_opacity, 1.0)
                .on_press(|_: &mut UiState| {})
                .child(
                    el().size(24.0, 24.0)
                        .center()
                        .radius(12.0)
                        .fill(pal.accent)
                        .hover_fill(pal.tint(pal.accent, 0.85))
                        .help(if is_playing { "Pause" } else { "Play" })
                        .on_press(move |st: &mut UiState, tx: &mut Tx| {
                            st.toggle_inline_video(&eid_play_btn, tx);
                        })
                        .child(ui_icon(
                            if is_playing {
                                &icons::PAUSE_FILLED
                            } else {
                                &icons::PLAY_FILLED
                            },
                            11.0,
                            pal.on_accent(),
                        )),
                )
                .child(scrub_bar)
                .child(
                    text("0:00 / 0:00")
                        .font(TYPE_BADGE)
                        .color(Color::WHITE)
                        .live_text(&vp.time_live),
                )
                .child(
                    el().size(22.0, 22.0)
                        .center()
                        .radius(pal.radii.micro)
                        .hover_fill(pal.tint(Color::WHITE, 0.14))
                        .help(if is_muted { "Unmute" } else { "Mute" })
                        .on_press(move |st: &mut UiState| {
                            st.toggle_video_mute(&eid_mute);
                        })
                        .child(ui_icon(
                            if is_muted {
                                &icons::VOLUME_X
                            } else {
                                &icons::VOLUME_2
                            },
                            13.0,
                            if is_muted { pal.red } else { Color::WHITE },
                        )),
                )
                .child(
                    el().px(5.0)
                        .py(2.0)
                        .radius(pal.radii.micro)
                        .hover_fill(pal.tint(Color::WHITE, 0.14))
                        .help("Playback speed")
                        .on_press(move |st: &mut UiState| {
                            st.cycle_video_speed(&eid_speed);
                        })
                        .child(text(rate_label).font(TYPE_BADGE).color(Color::WHITE)),
                )
                .child(
                    el().size(22.0, 22.0)
                        .center()
                        .radius(pal.radii.micro)
                        .hover_fill(pal.tint(Color::WHITE, 0.14))
                        .help("Expand video (double-click)")
                        .on_press(move |st: &mut UiState| {
                            st.expand_loaded_video(&eid_expand);
                        })
                        .child(ui_icon(&icons::MAXIMIZE_2, 13.0, Color::WHITE)),
                );

            let top_actions = row()
                .pin(None, Some(8.0), Some(8.0), None)
                .gap(5.0)
                .group_opacity(controls_base_opacity, 1.0)
                .child(
                    el().size(26.0, 26.0)
                        .center()
                        .radius(pal.radii.micro)
                        .backdrop_blur(BackdropBlur::new(10.0))
                        .fill(pal.tint(Color::BLACK, 0.68))
                        .hover_fill(pal.tint(Color::BLACK, 0.88))
                        .help("Expand video")
                        .on_press(move |st: &mut UiState| {
                            st.expand_loaded_video(&eid_expand_top);
                        })
                        .child(ui_icon(&icons::MAXIMIZE_2, 13.0, Color::WHITE)),
                )
                .child(
                    el().size(26.0, 26.0)
                        .center()
                        .radius(pal.radii.micro)
                        .backdrop_blur(BackdropBlur::new(10.0))
                        .fill(pal.tint(Color::BLACK, 0.68))
                        .hover_fill(pal.tint(Color::BLACK, 0.88))
                        .help("Save video")
                        .on_press(move |_: &mut UiState, tx: &mut Tx| {
                            let Some(m) = mxc_sv.clone() else { return };
                            let k = keys_sv.clone();
                            tx.save_file(
                                FileDialogOptions {
                                    title: "Save video".into(),
                                    file_name: Some(fname_sv.clone()),
                                    ..Default::default()
                                },
                                move |st: &mut UiState, res, _| {
                                    if let Ok(Some(dest)) = res {
                                        st.emit(UiAction::SaveMediaToPath {
                                            mxc: m,
                                            encrypted: enc,
                                            keys: k,
                                            dest,
                                        });
                                    }
                                },
                            );
                        })
                        .child(ui_icon(&icons::DOWNLOAD, 13.0, Color::WHITE)),
                );

            let mut frame = el()
                .key(format!("vid-frame-{}", msg.event_id))
                .size(vw, vh)
                .radius(pal.radii.card)
                .clip_corners([pal.radii.card; 4])
                .fill(Color::BLACK)
                .border(1.0, pal.border_strong)
                .hover_group()
                .child(video_surface);

            if p_state == PlayerState::Loading {
                frame = frame.child(
                    el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                        .center()
                        .child(
                            row()
                                .px(12.0)
                                .py(7.0)
                                .gap(8.0)
                                .center_y()
                                .radius(pal.radii.pill)
                                .fill(pal.tint(Color::BLACK, 0.72))
                                .child(Spinner::new().size(15.0).color(pal.accent).build(kit))
                                .child(text("Starting video…").font(TYPE_META).color(Color::WHITE)),
                        ),
                );
            } else if !is_playing {
                let eid_center = eid.clone();
                frame = frame.child(
                    el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                        .center()
                        .on_press(move |st: &mut UiState, tx: &mut Tx| {
                            st.toggle_inline_video(&eid_center, tx);
                        })
                        .child(
                            el().size(48.0, 48.0)
                                .center()
                                .radius(24.0)
                                .backdrop_blur(BackdropBlur::new(10.0))
                                .fill(pal.tint(Color::BLACK, 0.65))
                                .border(1.5, pal.accent)
                                .pl(2.0)
                                .child(ui_icon(&icons::PLAY_FILLED, 20.0, pal.accent)),
                        ),
                );
            }

            frame = frame.child(top_actions).child(transport_bar);
            out = out.child(frame);
        }
    } else {
        // Idle / Loading / Failed pre-playback video frame (works with or without a Matrix thumbnail!)
        let is_loading = s.loading_videos.contains(&msg.event_id);
        let failed_err = s.failed_videos.get(&msg.event_id);
        let thumb_img = msg
            .media_thumb_mxc
            .as_deref()
            .and_then(|tmxc| s.loaded_images.get(&UiState::media_cache_key(tmxc, false)))
            .filter(|im| im.error().is_none());

        let eid_play = eid.clone();
        let mxc_play = mxc_opt.clone();
        let keys_play = keys.clone();
        let fname_play = fname.clone();
        let mime_play = mimetype.clone();
        let cap_play = caption.clone();

        let eid_exp = eid.clone();
        let mxc_exp = mxc_opt.clone();
        let keys_exp = keys.clone();
        let fname_exp = fname.clone();
        let mime_exp = mimetype.clone();
        let cap_exp = caption.clone();

        let mxc_sv = mxc_opt.clone();
        let keys_sv = keys.clone();
        let fname_sv = fname.clone();

        let mut frame = el()
            .key(format!("vid-idle-{}", msg.event_id))
            .size(vw, vh)
            .radius(pal.radii.card)
            .clip_corners([pal.radii.card; 4])
            .fill(pal.bg_mid)
            .border(
                1.0,
                if failed_err.is_some() {
                    pal.tint(pal.red, 0.45)
                } else {
                    pal.border_subtle
                },
            )
            .on_press(move |st: &mut UiState, tx: &mut Tx| {
                if let Some(m) = mxc_play.clone() {
                    st.request_inline_video(
                        eid_play.clone(),
                        m,
                        enc,
                        keys_play.clone(),
                        fname_play.clone(),
                        mime_play.clone(),
                        effective_dims,
                        duration_ms,
                        file_size,
                        cap_play.clone(),
                        false,
                        tx,
                    );
                }
            });

        if let Some(img) = thumb_img {
            frame = frame.pixels_fit(img.pixels(), SurfaceFit::Fill);
        }

        let center_overlay = if is_loading {
            col()
                .center()
                .gap(8.0)
                .px(14.0)
                .py(10.0)
                .radius(pal.radii.card)
                .backdrop_blur(BackdropBlur::new(10.0))
                .fill(pal.tint(Color::BLACK, 0.7))
                .child(Spinner::new().size(20.0).color(pal.accent).build(kit))
                .child(text("Loading video…").font(TYPE_META).color(Color::WHITE))
        } else if let Some(err) = failed_err {
            let mxc_ext = mxc_opt.clone();
            let keys_ext = keys.clone();
            let fname_ext = fname.clone();
            col()
                .center()
                .gap(6.0)
                .px(14.0)
                .py(10.0)
                .radius(pal.radii.card)
                .fill(pal.tint(Color::BLACK, 0.78))
                .child(ui_icon(&icons::FILM, 20.0, pal.red))
                .child(
                    text(err)
                        .font(TYPE_BADGE)
                        .color(pal.red)
                        .max_w(vw - 40.0)
                        .truncate(),
                )
                .child(
                    row()
                        .gap(6.0)
                        .child(text("Click to retry").font(TYPE_BADGE).color(pal.fg_mid))
                        .child(
                            el().px(7.0)
                                .py(3.0)
                                .radius(pal.radii.micro)
                                .fill(pal.bg_elevated)
                                .hover_fill(pal.border_subtle)
                                .on_press(move |st: &mut UiState| {
                                    if let Some(m) = mxc_ext.clone() {
                                        st.emit(UiAction::OpenMediaExternally {
                                            mxc: m,
                                            encrypted: enc,
                                            keys: keys_ext.clone(),
                                            filename: fname_ext.clone(),
                                        });
                                    }
                                })
                                .child(text("Open externally").font(TYPE_BADGE).color(pal.accent)),
                        ),
                )
        } else {
            let mut inner = col().center().gap(6.0).child(
                el().size(48.0, 48.0)
                    .center()
                    .radius(24.0)
                    .backdrop_blur(BackdropBlur::new(10.0))
                    .fill(pal.tint(Color::BLACK, 0.65))
                    .hover_fill(pal.tint(Color::BLACK, 0.82))
                    .border(1.5, pal.accent)
                    .pl(2.0)
                    .child(ui_icon(&icons::PLAY_FILLED, 20.0, pal.accent)),
            );
            if thumb_img.is_none() {
                inner = inner.child(
                    text(&fname)
                        .font(TYPE_META)
                        .color(pal.fg_mid)
                        .max_w(vw - 48.0)
                        .truncate_middle(),
                );
            }
            inner
        };

        frame = frame
            .child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .center()
                    .child(center_overlay),
            )
            .child(
                el().pin(None, Some(8.0), Some(8.0), None)
                    .size(26.0, 26.0)
                    .center()
                    .radius(pal.radii.micro)
                    .backdrop_blur(BackdropBlur::new(10.0))
                    .fill(pal.tint(Color::BLACK, 0.68))
                    .hover_fill(pal.tint(Color::BLACK, 0.88))
                    .help("Play expanded")
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        if let Some(m) = mxc_exp.clone() {
                            st.request_inline_video(
                                eid_exp.clone(),
                                m,
                                enc,
                                keys_exp.clone(),
                                fname_exp.clone(),
                                mime_exp.clone(),
                                effective_dims,
                                duration_ms,
                                file_size,
                                cap_exp.clone(),
                                true,
                                tx,
                            );
                        }
                    })
                    .child(ui_icon(&icons::MAXIMIZE_2, 13.0, Color::WHITE)),
            )
            .child(
                el().pin(Some(8.0), None, None, Some(8.0))
                    .px(7.0)
                    .py(3.0)
                    .radius(pal.radii.micro)
                    .fill(pal.tint(Color::BLACK, 0.72))
                    .child(text(&meta).font(TYPE_BADGE).color(Color::WHITE)),
            )
            .child(
                el().pin(None, None, Some(8.0), Some(8.0))
                    .size(26.0, 26.0)
                    .center()
                    .radius(pal.radii.micro)
                    .fill(pal.tint(Color::BLACK, 0.72))
                    .hover_fill(pal.tint(Color::BLACK, 0.88))
                    .help("Save video")
                    .on_press(move |_: &mut UiState, tx: &mut Tx| {
                        let Some(mxc_val) = mxc_sv.clone() else {
                            return;
                        };
                        let keys_cb = keys_sv.clone();
                        tx.save_file(
                            FileDialogOptions {
                                title: "Save video".into(),
                                file_name: Some(fname_sv.clone()),
                                ..Default::default()
                            },
                            move |st: &mut UiState, res, _| {
                                if let Ok(Some(dest)) = res {
                                    st.emit(UiAction::SaveMediaToPath {
                                        mxc: mxc_val,
                                        encrypted: enc,
                                        keys: keys_cb,
                                        dest,
                                    });
                                }
                            },
                        );
                    })
                    .child(ui_icon(&icons::DOWNLOAD, 13.0, Color::WHITE)),
            );
        out = out.child(frame);
    }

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

