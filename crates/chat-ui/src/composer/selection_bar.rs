// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

//! Alternate composer bars: multi-message selection action bar and live voice recording bar.

use chat_state::{RoomState, format_duration_ms};
use rune::tok::motion;
use rune::{Color, El, LoopSpec, Transition, Tx, el, row, spacer, text};

use crate::icons::{self, ui_icon};
use crate::shaders::voice_record_wave_shader;
use crate::state::{UiAction, UiState};
use crate::theme::{Palette, TYPE_CAPTION, TYPE_META, glass_card_accent, ui_style};

pub(super) fn build_selection_bar(s: &UiState, room: &RoomState, pal: &Palette) -> El {
    let stats = s.selected_messages_stats(&room.meta.room_id);
    let count_label = if stats.row_count == 0 {
        "Select messages".to_owned()
    } else {
        format!("{} selected", stats.row_count)
    };
    let extra_items =
        (stats.event_count > stats.row_count).then(|| format!("· {} items", stats.event_count));
    let can_forward = stats.event_count > 0;

    let mut bar = row()
        .key("composer-selection-bar")
        .w_full()
        .min_h(44.0)
        .px(10.0)
        .py(7.0)
        .gap(8.0)
        .center_y()
        .radius(pal.radii.card)
        .fill(pal.bg_mid)
        .border(1.0, pal.border_strong)
        .transition(Transition::scale(0.98).combined(Transition::opacity()))
        .child(
            el().key("selection-cancel-btn")
                .size(28.0, 28.0)
                .center()
                .radius(pal.radii.control)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.bg_elevated)
                .help("Cancel selection")
                .help_keys(["Esc"])
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.exit_message_selection(Some(tx));
                })
                .child(ui_icon(&icons::X, 15.0, pal.fg_mid)),
        )
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(
                    text(count_label)
                        .font(ui_style(13.0, 600.0))
                        .color(pal.fg),
                )
                .children(
                    extra_items.map(|extra| text(extra).font(TYPE_CAPTION).color(pal.fg_muted)),
                ),
        )
        .child(spacer());

    if stats.media_count >= 1 {
        let dl_label = if stats.media_count == 1 {
            "Download".to_owned()
        } else {
            format!("Download ({})", stats.media_count)
        };
        bar = bar.child(
            row()
                .key("selection-download-btn")
                .px(10.0)
                .py(6.0)
                .gap(6.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.bg_elevated)
                .border(1.0, pal.border_subtle)
                .press_scale(0.96)
                .motion(motion::SNAP)
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.download_selected_messages(tx);
                })
                .child(ui_icon(&icons::DOWNLOAD, 13.5, pal.fg_mid))
                .child(text(dl_label).font(TYPE_META).color(pal.fg_mid)),
        );
    }

    if stats.has_copyable {
        bar = bar.child(
            row()
                .key("selection-copy-btn")
                .px(10.0)
                .py(6.0)
                .gap(6.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.bg_elevated)
                .border(1.0, pal.border_subtle)
                .press_scale(0.96)
                .motion(motion::SNAP)
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.copy_selected_messages(tx);
                })
                .child(ui_icon(&icons::COPY, 13.5, pal.fg_mid))
                .child(text("Copy").font(TYPE_META).color(pal.fg_mid)),
        );
    }

    if stats.all_own && stats.event_count > 0 {
        bar = bar.child(
            row()
                .key("selection-delete-btn")
                .px(10.0)
                .py(6.0)
                .gap(6.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.tint(pal.red, 0.16))
                .border(1.0, pal.tint(pal.red, 0.30))
                .press_scale(0.96)
                .motion(motion::SNAP)
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.request_delete_selected_messages(tx);
                })
                .child(ui_icon(&icons::TRASH_2, 13.5, pal.red))
                .child(text("Delete").font(TYPE_META).color(pal.red)),
        );
    }

    bar.child(
        row()
            .key("selection-forward-btn")
            .px(13.0)
            .py(6.0)
            .gap(6.0)
            .center_y()
            .radius(pal.radii.control)
            .fill(if can_forward {
                pal.accent
            } else {
                pal.bg_elevated
            })
            .hover_fill(if can_forward {
                pal.yellow
            } else {
                pal.bg_elevated
            })
            .press_scale(if can_forward { 0.96 } else { 1.0 })
            .motion(motion::SNAP)
            .on_press(move |st: &mut UiState, tx: &mut Tx| {
                if can_forward {
                    st.open_forward_for_selection(tx);
                }
            })
            .child(ui_icon(
                &icons::FORWARD,
                14.0,
                if can_forward {
                    pal.on_accent()
                } else {
                    pal.fg_muted
                },
            ))
            .child(
                text("Forward")
                    .font(ui_style(12.5, 700.0))
                    .color(if can_forward {
                        pal.on_accent()
                    } else {
                        pal.fg_muted
                    }),
            ),
    )
}

pub(super) fn build_voice_rec_bar(s: &UiState, room: &RoomState, pal: &Palette) -> El {
    let rid_send = room.meta.room_id.clone();
    let rec_inner = row()
        .key("voice-rec-bar")
        .w_full()
        .px(12.0)
        .py(9.0)
        .gap(10.0)
        .center_y()
        .transition(Transition::scale(0.98).combined(Transition::opacity()))
        .child(
            el().size(9.0, 9.0)
                .radius(4.5)
                .fill(pal.red)
                .looping(LoopSpec::opacity(1.1, 0.0, 0.25, 1.0)),
        )
        .child(
            text(if s.voice_rec.encoding {
                "Encoding…"
            } else {
                "Recording"
            })
            .font(TYPE_META)
            .color(pal.red),
        )
        .child(
            text(format_duration_ms(s.voice_rec.elapsed_ms))
                .font(ui_style(14.0, 700.0))
                .color(pal.fg)
                .live_text(&s.voice_rec_time_live),
        )
        .child(
            el().grow(1.0)
                .min_w(80.0)
                .h(26.0)
                .fill(Color::TRANSPARENT)
                .shader(voice_record_wave_shader(s.voice_rec.encoding, pal)),
        )
        .child(
            el().px(10.0)
                .py(5.0)
                .radius(pal.radii.control)
                .fill(pal.bg_mid)
                .border(1.0, pal.border_subtle)
                .hover_fill(pal.bg_elevated)
                .press_scale(0.95)
                .motion(motion::SNAP)
                .on_press(|st: &mut UiState| st.emit(UiAction::CancelVoiceRecording))
                .child(text("Cancel").font(TYPE_META).color(pal.fg_mid)),
        )
        .child(
            row()
                .px(12.0)
                .py(5.0)
                .gap(6.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(pal.green)
                .hover_fill(pal.tint(pal.green, 0.88))
                .press_scale(0.95)
                .motion(motion::SNAP)
                .on_press(move |st: &mut UiState| {
                    if !st.voice_rec.encoding {
                        st.emit(UiAction::StopAndSendVoiceRecording {
                            room_id: rid_send.clone(),
                        });
                    }
                })
                .child(ui_icon(&icons::SEND_HORIZONTAL, 13.0, pal.on_accent()))
                .child(
                    text("Send Voice")
                        .font(ui_style(12.5, 700.0))
                        .color(pal.on_accent()),
                ),
        );
    glass_card_accent(rec_inner, pal, pal.red, pal.radii.panel, true)
}
