// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::media::build_markdown_block;

use std::rc::Rc;

use chat_state::{
    TimelineMessage, format_duration_ms,
};
use rune::tok::motion;
use rune::{
    Color, Cursor, Drag, El, FileDialogOptions, Phase, PointerEvent, Shadow, Tx,
    col, el, row, text,
};
use rune_kit::{Kit, Spinner};

use crate::icons::{self, ui_icon};
use crate::shaders::{WAVEFORM_BARS, voice_play_orb_shader, voice_waveform_shader};
use crate::state::{
    UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_TIME,
    glass_card_accent,
};

/// Resamples & dynamically normalizes a Matrix `org.matrix.msc1767.audio` waveform
/// (whether 0..100, 0..255, or 0..1024, quiet or loud) into 40 perceptual bar heights.
pub(crate) fn resolve_waveform_bars(s: &UiState, msg: &TimelineMessage) -> [f32; WAVEFORM_BARS] {
    if let Some(decoded) = s.audio_waveforms.get(&msg.event_id) {
        return *decoded;
    }

    let src = &msg.audio_waveform;
    let peak = src.iter().copied().max().unwrap_or(0);
    if !src.is_empty() && peak > 0 {
        let mut out = [0.16f32; WAVEFORM_BARS];
        let mut raw = [0.0f32; WAVEFORM_BARS];
        let mut bucket_max = 0.0f32;
        for (i, slot) in raw.iter_mut().enumerate() {
            let start = (i * src.len()) / WAVEFORM_BARS;
            let end = (((i + 1) * src.len()) / WAVEFORM_BARS)
                .max(start + 1)
                .min(src.len());
            let mut sum = 0.0f32;
            let mut local_peak = 0.0f32;
            for &v in &src[start..end] {
                let vf = f32::from(v);
                sum += vf;
                if vf > local_peak {
                    local_peak = vf;
                }
            }
            let avg = sum / (end - start).max(1) as f32;
            let blended = avg * 0.45 + local_peak * 0.55;
            *slot = blended;
            if blended > bucket_max {
                bucket_max = blended;
            }
        }
        let norm = bucket_max.max(1.0);
        for (dst, &v) in out.iter_mut().zip(raw.iter()) {
            let n = (v / norm).clamp(0.0, 1.0).powf(0.64);
            *dst = (0.14 + n * 0.86).clamp(0.14, 1.0);
        }
        return out;
    }

    // Deterministic organic speech-like silhouette when server omitted waveform metadata
    let mut seed: u64 = 0xcbf2_9ce4_8422_2325;
    for b in msg.event_id.bytes() {
        seed ^= u64::from(b);
        seed = seed.wrapping_mul(0x0100_0000_01b3);
    }
    let mut out = [0.2f32; WAVEFORM_BARS];
    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / (WAVEFORM_BARS - 1) as f32;
        let env = (t * std::f32::consts::PI).sin().powf(0.45);
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let r = ((seed >> 33) as f32) / (u32::MAX as f32);
        let phrase = 0.55 + 0.45 * (t * 14.0 + (seed & 0xff) as f32 * 0.01).sin().abs();
        *slot = (0.16 + env * phrase * (0.35 + 0.65 * r) * 0.78).clamp(0.14, 0.96);
    }
    out
}

pub(super) fn build_audio_body(s: &UiState, msg: &TimelineMessage, pal: &Palette, kit: &Rc<Kit>) -> El {
    let is_active = s.audio.active_event_id.as_deref() == Some(msg.event_id.as_str());
    let is_playing = is_active && s.audio.playing;
    let is_loading = is_active && s.audio.loading;
    let is_hovered_track = s.audio_hover_event_id.as_deref() == Some(msg.event_id.as_str());

    let total_ms = if is_active && s.audio.duration_ms > 0 {
        s.audio.duration_ms
    } else {
        msg.audio_duration_ms.unwrap_or(0)
    };
    let pos_ms = if is_active { s.audio.position_ms } else { 0 };

    let mxc = msg.media_mxc.clone().unwrap_or_default();
    let enc = msg.media_encrypted;
    let keys_play = msg.media_keys.clone();
    let keys_drag = msg.media_keys.clone();
    let keys_save = msg.media_keys.clone();
    let eid_play = msg.event_id.clone();
    let eid_drag = msg.event_id.clone();
    let eid_hover = msg.event_id.clone();
    let eid_move = msg.event_id.clone();
    let mime = msg.media_mimetype.clone();
    let mime_drag = msg.media_mimetype.clone();
    let fname = msg.media_filename.clone();
    let fname_drag = msg.media_filename.clone();
    let mxc_drag = mxc.clone();

    let bars = resolve_waveform_bars(s, msg);
    let accent = pal.accent;
    let crest = pal.orange;

    // Interactive GPU-rendered acoustic waveform (120fps zero-rebuild scrub & playhead bloom)
    let waveform_track = el()
        .key(format!("wave-{}", msg.event_id))
        .grow(1.0)
        .min_w(84.0)
        .h(28.0)
        .cursor(Cursor::Pointer)
        .fill(Color::TRANSPARENT)
        .shader(voice_waveform_shader(
            &bars,
            is_active,
            is_playing,
            &s.audio_progress_live,
            &s.audio_level_live,
            &s.audio_hover_x_live,
            is_hovered_track,
            accent,
            crest,
            pal,
        ))
        .on_hover_change(move |st: &mut UiState, inside: bool, tx: &mut Tx| {
            if inside {
                if st.audio_hover_event_id.as_deref() != Some(eid_hover.as_str()) {
                    st.audio_hover_event_id = Some(eid_hover.clone());
                } else {
                    tx.live_only();
                }
            } else {
                st.audio_hover_x_live.set(-1.0);
                tx.live_only();
            }
        })
        .on_pointer_move_local(move |st: &mut UiState, p: PointerEvent, tx: &mut Tx| {
            let pad_x = 5.0;
            let usable = (p.w - pad_x * 2.0).max(1.0);
            let frac = ((p.x - pad_x) / usable).clamp(0.0, 1.0);
            st.audio_hover_x_live.set(frac);
            if st.audio_hover_event_id.as_deref() != Some(eid_move.as_str()) {
                st.audio_hover_event_id = Some(eid_move.clone());
            } else {
                tx.live_only();
            }
        })
        .on_drag(move |st: &mut UiState, d: &mut Drag, tx: &mut Tx| {
            let pad_x = 5.0;
            let usable = (d.w - pad_x * 2.0).max(1.0);
            let frac = ((d.x - pad_x) / usable).clamp(0.0, 1.0);
            let is_cur = st.audio.active_event_id.as_deref() == Some(eid_drag.as_str());
            match d.phase {
                Phase::Down => {
                    st.audio_hover_x_live.set(frac);
                    if is_cur {
                        st.audio_progress_live.set(frac);
                        st.emit(UiAction::SeekAudio {
                            event_id: eid_drag.clone(),
                            ratio: frac,
                        });
                        tx.live_only();
                    } else if !mxc_drag.is_empty() {
                        st.emit(UiAction::ToggleAudio {
                            event_id: eid_drag.clone(),
                            mxc: mxc_drag.clone(),
                            encrypted: enc,
                            keys: keys_drag.clone(),
                            mimetype: mime_drag.clone(),
                            filename: fname_drag.clone(),
                        });
                    }
                }
                Phase::Move => {
                    st.audio_hover_x_live.set(frac);
                    if is_cur {
                        // Visual scrub at 120fps without flooding SeekAudio on every pointer move;
                        // commit the actual audio seek on release (Phase::Up).
                        st.audio_progress_live.set(frac);
                    }
                    tx.live_only();
                }
                Phase::Up => {
                    if is_cur {
                        st.audio_progress_live.set(frac);
                        st.emit(UiAction::SeekAudio {
                            event_id: eid_drag.clone(),
                            ratio: frac,
                        });
                    }
                    tx.live_only();
                }
            }
        });

    let time_str = if is_active && total_ms > 0 {
        format_duration_ms(pos_ms)
    } else if total_ms > 0 {
        format_duration_ms(total_ms)
    } else {
        "0:00".to_owned()
    };

    let speed_label = if (s.audio.speed - 1.5).abs() < 0.05 {
        "1.5×"
    } else if (s.audio.speed - 2.0).abs() < 0.05 {
        "2×"
    } else {
        "1×"
    };
    let speed_boosted = (s.audio.speed - 1.0).abs() > 0.05;

    let mxc_save = mxc.clone();
    let save_name = msg
        .media_filename
        .clone()
        .unwrap_or_else(|| "voice-note.ogg".to_owned());

    // Luminous acoustic orb play/pause control
    let play_orb = el()
        .key(format!("play-orb-{}", msg.event_id))
        .size(34.0, 34.0)
        .min_w(34.0)
        .min_h(34.0)
        .center()
        .cursor(Cursor::Pointer)
        .press_scale(0.92)
        .motion(motion::SNAP)
        .on_press(move |st: &mut UiState| {
            if !mxc.is_empty() {
                st.emit(UiAction::ToggleAudio {
                    event_id: eid_play.clone(),
                    mxc: mxc.clone(),
                    encrypted: enc,
                    keys: keys_play.clone(),
                    mimetype: mime.clone(),
                    filename: fname.clone(),
                });
            }
        })
        .child(
            el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(Color::TRANSPARENT)
                .shader(voice_play_orb_shader(
                    is_active,
                    is_playing,
                    &s.audio_level_live,
                    accent,
                    crest,
                    pal,
                )),
        )
        .child(if is_loading {
            Spinner::new().size(11.5).color(pal.on_accent()).build(kit)
        } else {
            el().pl(if is_playing { 0.0 } else { 1.5 }).child(ui_icon(
                if is_playing {
                    &icons::PAUSE_FILLED
                } else {
                    &icons::PLAY_FILLED
                },
                11.5,
                pal.on_accent(),
            ))
        });

    let mut speed_btn = el()
        .px(5.5)
        .py(2.5)
        .radius(pal.radii.control)
        .fill(if speed_boosted {
            pal.tint(accent, 0.20)
        } else {
            pal.tint(pal.bg_elevated, 0.85)
        })
        .border(
            1.0,
            if speed_boosted {
                pal.tint(accent, 0.45)
            } else {
                pal.border_subtle
            },
        )
        .hover_fill(if speed_boosted {
            pal.tint(accent, 0.30)
        } else {
            pal.bg_elevated
        })
        .press_scale(0.94)
        .motion(motion::SNAP)
        .help("Playback speed (1× / 1.5× / 2×)")
        .on_press(|st: &mut UiState| st.emit(UiAction::CycleAudioSpeed))
        .child(
            text(speed_label)
                .font(TYPE_BADGE)
                .color(if speed_boosted { accent } else { pal.fg_mid }),
        );
    if pal.radii.control > 0.0 {
        speed_btn = speed_btn.continuous_corners();
    }

    let mut save_btn = el()
        .size(22.0, 22.0)
        .center()
        .radius(pal.radii.control)
        .fill(Color::TRANSPARENT)
        .hover_fill(pal.bg_elevated)
        .press_scale(0.92)
        .motion(motion::SNAP)
        .help("Save voice note")
        .on_press(move |_: &mut UiState, tx: &mut Tx| {
            if mxc_save.is_empty() {
                return;
            }
            let mxc_cb = mxc_save.clone();
            let k_cb = keys_save.clone();
            tx.save_file(
                FileDialogOptions {
                    title: "Save voice note".into(),
                    file_name: Some(save_name.clone()),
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
        .child(ui_icon(&icons::DOWNLOAD, 12.5, pal.fg_muted));
    if pal.radii.control > 0.0 {
        save_btn = save_btn.continuous_corners();
    }

    let time_el = el()
        .min_w(42.0)
        .child(if is_active {
            text(time_str)
                .font(TYPE_TIME)
                .color(if is_playing { pal.fg } else { pal.fg_mid })
                .live_text(&s.audio_time_live)
        } else {
            text(time_str).font(TYPE_TIME).color(pal.fg_muted)
        });

    let mut inner = row()
        .w_full()
        .max_w(356.0)
        .px(8.0)
        .py(5.0)
        .gap(6.0)
        .center_y()
        .motion(motion::SNAP)
        .child(play_orb)
        .child(waveform_track)
        .child(time_el);
    if is_active || speed_boosted {
        inner = inner.child(speed_btn);
    }
    inner = inner.child(save_btn);

    let player_card = if is_active {
        let mut active_card = glass_card_accent(inner, pal, accent, pal.radii.card, true);
        if is_playing {
            active_card = active_card.box_shadow(Shadow {
                x: 0.0,
                y: 6.0,
                blur: 20.0,
                spread: 0.0,
                color: pal.tint(accent, if pal.dark { 0.14 } else { 0.10 }),
                inset: false,
            });
        }
        active_card
    } else {
        // Matte surface matching sibling file/poll/location cards when idle (zero resting drop shadow)
        let mut idle_card = inner
            .radius(pal.radii.card)
            .fill(pal.bg_mid)
            .border(1.0, pal.border_subtle);
        if pal.radii.card > 0.0 {
            idle_card = idle_card.continuous_corners();
        }
        idle_card
    };

    let mut out = col().w_full().min_w(0.0).gap(4.0).child(player_card);
    if is_active
        && let Some(err) = &s.audio.error
    {
        out = out.child(text(err).font(TYPE_BADGE).color(pal.red));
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

