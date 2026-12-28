// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE


use chat_state::format_bytes;
use rune::{
    BackdropBlur, Color, Drag, DragItem, El, FileDialogOptions, Phase, PlayerState, Shadow, Spring, SurfaceFit, Transition, Tx, col, el, row,
    text,
};
use rune_kit::{Kit, Spinner};

use crate::icons::{self, ui_icon};
use crate::state::{
    UiAction, UiState, VideoLightboxState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_META, TYPE_SUB,
};


pub fn build_video_lightbox(
    s: &UiState,
    vlb: &VideoLightboxState,
    pal: &Palette,
    kit: &Kit,
    win_w: f32,
    win_h: f32,
) -> El {
    let vp_opt = s.video_players.get(&vlb.event_id);
    let is_loading = s.loading_videos.contains(&vlb.event_id);
    let failed_err = s.failed_videos.get(&vlb.event_id);

    let effective_dims = vp_opt.and_then(|vp| vp.dims).or(vlb.dims);
    let max_w = if win_w > 0.0 {
        (win_w - 84.0).clamp(420.0, 1280.0)
    } else {
        920.0
    };
    let max_h = if win_h > 0.0 {
        (win_h - 190.0).clamp(260.0, 780.0)
    } else {
        560.0
    };
    let (stage_w, stage_h) = if let Some((w, h)) = effective_dims
        && w > 0
        && h > 0
    {
        let scale = (max_w / w as f32).min(max_h / h as f32);
        (
            (w as f32 * scale).clamp(320.0, max_w),
            (h as f32 * scale).clamp(220.0, max_h),
        )
    } else {
        (max_w.min(860.0), max_h.min(500.0))
    };

    let mut meta_parts = Vec::new();
    if let Some((w, h)) = effective_dims {
        meta_parts.push(format!("{w}×{h}"));
    }
    if let Some(sz) = vlb.file_size {
        meta_parts.push(format_bytes(sz));
    }
    let meta_str = meta_parts.join(" · ");

    let mxc_open = vlb.mxc.clone();
    let mxc_save = vlb.mxc.clone();
    let enc = vlb.encrypted;
    let keys_open = vlb.keys.clone();
    let keys_save = vlb.keys.clone();
    let fname_open = vlb.filename.clone();
    let fname_save = vlb.filename.clone();

    let mut top_left = row()
        .px(12.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .radius(pal.radii.pill)
        .backdrop_blur(BackdropBlur::new(14.0).saturate(1.25))
        .fill(pal.tint(pal.bg_sidebar, 0.88))
        .border(1.0, pal.border_subtle)
        .child(ui_icon(&icons::FILM, 14.0, pal.purple))
        .child(
            text(&vlb.filename)
                .font(TYPE_META)
                .color(pal.fg)
                .max_w(280.0)
                .truncate_middle(),
        );
    if !meta_str.is_empty() {
        top_left = top_left.child(text(meta_str).font(TYPE_BADGE).color(pal.fg_muted));
    }

    let top_right = row()
        .px(8.0)
        .py(4.0)
        .gap(6.0)
        .center_y()
        .radius(pal.radii.pill)
        .backdrop_blur(BackdropBlur::new(14.0).saturate(1.25))
        .fill(pal.tint(pal.bg_sidebar, 0.88))
        .border(1.0, pal.border_subtle)
        .child(
            row()
                .px(8.0)
                .py(4.0)
                .gap(5.0)
                .center_y()
                .radius(pal.radii.control)
                .hover_fill(pal.bg_elevated)
                .help("Open in external player")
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
                .help("Save video to disk")
                .on_press(move |_: &mut UiState, tx: &mut Tx| {
                    let mxc_cb = mxc_save.clone();
                    let k_cb = keys_save.clone();
                    tx.save_file(
                        FileDialogOptions {
                            title: "Save video".into(),
                            file_name: Some(fname_save.clone()),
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
        )
        .child(
            row()
                .px(8.0)
                .py(4.0)
                .gap(5.0)
                .center_y()
                .radius(pal.radii.control)
                .hover_fill(pal.bg_elevated)
                .help("Return to inline player (Esc)")
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.close_video_lightbox(tx);
                })
                .child(ui_icon(&icons::MINIMIZE_2, 13.0, pal.fg_mid))
                .child(text("Inline").font(TYPE_META).color(pal.fg_mid)),
        )
        .child(
            el().size(26.0, 26.0)
                .center()
                .radius(13.0)
                .hover_fill(pal.bg_elevated)
                .help("Close (Esc)")
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.close_video_lightbox(tx);
                })
                .child(ui_icon(&icons::X, 14.0, pal.fg_mid)),
        );

    let top_bar = row()
        .w(stage_w.max(520.0).min(max_w))
        .center_y()
        .justify_between()
        .on_press(|_: &mut UiState| {})
        .child(top_left)
        .child(top_right);

    let stage_and_controls = if let Some(vp) = vp_opt {
        let p_state = vp.player.state();
        let is_playing = vp.player.is_playing();
        let is_muted = vp.player.muted();
        let is_looping = vp.player.looping();
        let rate = vp.player.rate();
        let rate_label = if rate > 1.8 {
            "2×"
        } else if rate > 1.2 {
            "1.5×"
        } else {
            "1×"
        };
        let eid = vlb.event_id.clone();
        let eid_toggle = eid.clone();
        let eid_play = eid.clone();
        let eid_scrub = eid.clone();
        let eid_mute = eid.clone();
        let eid_speed = eid.clone();
        let eid_loop = eid.clone();
        let drag_path = vp.disk_path.clone();

        let mut video_box = el()
            .key(format!("vlb-stage-{}", vlb.event_id))
            .size(stage_w, stage_h)
            .radius(pal.radii.panel)
            .clip_corners([pal.radii.panel; 4])
            .fill(Color::BLACK)
            .border(1.0, pal.border_strong)
            .box_shadow(Shadow {
                x: 0.0,
                y: 20.0,
                blur: 48.0,
                spread: 0.0,
                color: pal.tint(Color::BLACK, 0.65),
                inset: false,
            })
            .on_press(|_: &mut UiState| {})
            .child(
                el().key(format!("vlb-surf-{}", vlb.event_id))
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .video(&vp.player, SurfaceFit::Fit)
                    .drag_out(move |_st: &UiState| Some(DragItem::new().file(&drag_path)))
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        st.toggle_inline_video(&eid_toggle, tx);
                    })
                    .on_double_press(|st: &mut UiState, tx: &mut Tx| {
                        st.close_video_lightbox(tx);
                    }),
            );

        if p_state == PlayerState::Loading {
            video_box = video_box.child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .center()
                    .child(
                        row()
                            .px(14.0)
                            .py(8.0)
                            .gap(9.0)
                            .center_y()
                            .radius(pal.radii.pill)
                            .fill(pal.tint(Color::BLACK, 0.75))
                            .child(Spinner::new().size(18.0).color(pal.accent).build(kit))
                            .child(text("Starting video…").font(TYPE_META).color(Color::WHITE)),
                    ),
            );
        } else if let PlayerState::Failed(ref err_msg) = p_state {
            let err_label = if err_msg.is_empty() {
                "Couldn't decode video inline — use Open above for external player".to_owned()
            } else {
                format!("Playback error: {err_msg}")
            };
            video_box = video_box.child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .center()
                    .child(
                        col()
                            .center()
                            .gap(8.0)
                            .px(18.0)
                            .py(14.0)
                            .radius(pal.radii.card)
                            .fill(pal.tint(Color::BLACK, 0.82))
                            .child(ui_icon(&icons::FILM, 26.0, pal.red))
                            .child(
                                text(err_label)
                                    .font(TYPE_META)
                                    .color(pal.red)
                                    .max_w(stage_w - 64.0)
                                    .wrap(),
                            ),
                    ),
            );
        } else if !is_playing {
            let eid_center = eid.clone();
            video_box = video_box.child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .center()
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        st.toggle_inline_video(&eid_center, tx);
                    })
                    .child(
                        el().size(64.0, 64.0)
                            .center()
                            .radius(32.0)
                            .backdrop_blur(BackdropBlur::new(12.0))
                            .fill(pal.tint(Color::BLACK, 0.65))
                            .border(2.0, pal.accent)
                            .pl(3.0)
                            .child(ui_icon(&icons::PLAY_FILLED, 26.0, pal.accent)),
                    ),
            );
        }

        let scrub = el()
            .key(format!("vlb-scrub-{}", vlb.event_id))
            .grow(1.0)
            .min_w(120.0)
            .h(20.0)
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
                    .h(5.0)
                    .radius(2.5)
                    .fill(pal.tint(Color::WHITE, 0.22))
                    .child(
                        el().w_full()
                            .h(5.0)
                            .radius(2.5)
                            .origin(0.0, 0.5)
                            .fill(pal.accent)
                            .live_w_frac(vp.progress_live.smooth(Spring::new(0.12, 0.0))),
                    ),
            );

        let control_bar = row()
            .w(stage_w.max(520.0).min(max_w))
            .px(12.0)
            .py(8.0)
            .gap(10.0)
            .center_y()
            .radius(pal.radii.pill)
            .backdrop_blur(BackdropBlur::new(16.0).saturate(1.3))
            .fill(pal.tint(pal.bg_sidebar, 0.90))
            .border(1.0, pal.border_strong)
            .on_press(|_: &mut UiState| {})
            .child(
                el().size(30.0, 30.0)
                    .center()
                    .radius(15.0)
                    .fill(pal.accent)
                    .hover_fill(pal.tint(pal.accent, 0.85))
                    .help(if is_playing { "Pause (Space)" } else { "Play (Space)" })
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        st.toggle_inline_video(&eid_play, tx);
                    })
                    .child(ui_icon(
                        if is_playing {
                            &icons::PAUSE_FILLED
                        } else {
                            &icons::PLAY_FILLED
                        },
                        13.0,
                        pal.on_accent(),
                    )),
            )
            .child(scrub)
            .child(
                text("0:00 / 0:00")
                    .font(TYPE_META)
                    .color(pal.fg)
                    .live_text(&vp.time_live),
            )
            .child(
                el().size(28.0, 28.0)
                    .center()
                    .radius(pal.radii.control)
                    .hover_fill(pal.bg_elevated)
                    .help(if is_muted { "Unmute (M)" } else { "Mute (M)" })
                    .on_press(move |st: &mut UiState| {
                        st.toggle_video_mute(&eid_mute);
                    })
                    .child(ui_icon(
                        if is_muted {
                            &icons::VOLUME_X
                        } else {
                            &icons::VOLUME_2
                        },
                        15.0,
                        if is_muted { pal.red } else { pal.fg },
                    )),
            )
            .child(
                el().px(7.0)
                    .py(4.0)
                    .radius(pal.radii.control)
                    .hover_fill(pal.bg_elevated)
                    .help("Cycle playback speed")
                    .on_press(move |st: &mut UiState| {
                        st.cycle_video_speed(&eid_speed);
                    })
                    .child(text(rate_label).font(TYPE_META).color(pal.fg)),
            )
            .child(
                el().size(28.0, 28.0)
                    .center()
                    .radius(pal.radii.control)
                    .fill(if is_looping {
                        pal.tint(pal.accent, 0.2)
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover_fill(pal.bg_elevated)
                    .help(if is_looping { "Looping on" } else { "Loop video" })
                    .on_press(move |st: &mut UiState| {
                        st.toggle_video_loop(&eid_loop);
                    })
                    .child(ui_icon(
                        &icons::REPEAT,
                        14.0,
                        if is_looping { pal.accent } else { pal.fg_muted },
                    )),
            );

        let mut stack = col().center().gap(10.0).child(video_box).child(control_bar);
        if let Some(cap) = &vlb.caption {
            stack = stack.child(
                el().max_w(stage_w)
                    .px(12.0)
                    .py(6.0)
                    .radius(pal.radii.control)
                    .backdrop_blur(BackdropBlur::new(14.0))
                    .fill(pal.tint(pal.bg_sidebar, 0.86))
                    .border(1.0, pal.border_subtle)
                    .child(text(cap).font(TYPE_SUB).color(pal.fg).wrap().max_lines(2)),
            );
        }
        stack.child(
            text("Space play/pause · ←/→ seek ±5s · M mute · Double-click or Esc to return inline")
                .font(TYPE_BADGE)
                .color(pal.tint(Color::WHITE, 0.55)),
        )
    } else {
        // Still downloading/decrypting before Player mounts
        let body = if let Some(err) = failed_err {
            col()
                .size(440.0, 240.0)
                .center()
                .gap(8.0)
                .radius(pal.radii.panel)
                .fill(pal.bg_mid)
                .border(1.0, pal.tint(pal.red, 0.45))
                .child(ui_icon(&icons::FILM, 26.0, pal.red))
                .child(text(err).font(TYPE_META).color(pal.red))
        } else {
            col()
                .size(440.0, 240.0)
                .center()
                .gap(10.0)
                .radius(pal.radii.panel)
                .fill(pal.bg_mid)
                .border(1.0, pal.border_subtle)
                .child(Spinner::new().size(24.0).color(pal.accent).build(kit))
                .child(
                    text(if is_loading {
                        "Downloading & decrypting video…"
                    } else {
                        "Preparing video…"
                    })
                    .font(TYPE_META)
                    .color(pal.fg_muted),
                )
        };
        body.on_press(|_: &mut UiState| {})
    };

    el().key("video-lightbox-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .backdrop_blur(BackdropBlur::new(10.0))
        .fill(pal.tint(Color::BLACK, 0.84))
        .center()
        .transition(Transition::opacity())
        .raise()
        .on_press(|st: &mut UiState, tx: &mut Tx| {
            st.close_video_lightbox(tx);
        })
        .child(
            col()
                .center()
                .gap(12.0)
                .child(top_bar)
                .child(stage_and_controls),
        )
}

