// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

mod autocomplete;

pub use autocomplete::dismiss_autocomplete_if_open;

use self::autocomplete::{WA_BOT_COMMANDS, build_autocomplete_popup, handle_autocomplete_key};

use std::rc::Rc;

use chat_state::{
    ComposerTarget, RoomState, format_bytes, format_duration_ms, strip_bridge_suffix,
};
use rune::tok::motion;
use rune::{
    ClipboardContent, Color, El, FileDialogOptions, Key, KeyEvent, LoopSpec,
    SurfaceFit, Transition, Tx, auto_grow, col, el, row, spacer, text, text_input,
};
use rune_kit::{Kit, Spinner};

use crate::icons::{self, ui_icon};
use crate::shaders::voice_record_wave_shader;
use crate::state::{EmojiPickerTarget, UiAction, UiState};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_BODY, TYPE_CAPTION, TYPE_META, TYPE_SUB, TYPE_TIME,
    glass_card_accent, mono_style, ui_style,
};
use crate::timeline::{file_type_icon, friendly_file_type};


pub fn build_composer(s: &UiState, room: &RoomState, pal: &Palette, kit: &Rc<Kit>) -> El {
    let mut wrap = col()
        .key("composer-wrap")
        .w_full()
        .px(14.0)
        .pt(6.0)
        .pb(12.0)
        .gap(6.0)
        .fill(pal.bg);

    // Contextual autocomplete popup: @mentions, :emoji, /slash, or !wa bridge commands
    if let Some(popup) = build_autocomplete_popup(s, room, pal) {
        wrap = wrap.child(popup);
    }

    // mautrix-whatsapp bot quick-actions strip when in WhatsApp bridge bot room
    if room.is_whatsapp_bot_room() {
        let mut wa_bar = row()
            .w_full()
            .flex_wrap()
            .gap(5.0)
            .center_y()
            .child(text("MAUTRIX WA:").font(TYPE_BADGE).color(pal.green));
        for &(cmd, label, _desc) in WA_BOT_COMMANDS.iter().take(7) {
            let cmd_str = cmd.to_owned();
            wa_bar = wa_bar.child(
                el().px(7.0)
                    .py(3.0)
                    .radius(pal.radii.control)
                    .fill(pal.tint(pal.green, 0.14))
                    .hover_fill(pal.tint(pal.green, 0.26))
                    .border(1.0, pal.tint(pal.green, 0.35))
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        st.send_quick_bot_command(&cmd_str, tx);
                    })
                    .child(text(label).font(TYPE_BADGE).color(pal.green)),
            );
        }
        wrap = wrap.child(wa_bar);
    }

    let (room_bridge, _) = s.chat.effective_bridge_for_room(&room.meta.room_id);

    // Live typing indicator bar
    if !room.typing_users.is_empty() {
        let label = if room.typing_users.len() == 1 {
            let n = room.resolve_member_name(&room.typing_users[0]);
            format!("{} is typing…", strip_bridge_suffix(&n, room_bridge.as_ref()))
        } else if room.typing_users.len() == 2 {
            let n1 = room.resolve_member_name(&room.typing_users[0]);
            let n2 = room.resolve_member_name(&room.typing_users[1]);
            format!(
                "{} and {} are typing…",
                strip_bridge_suffix(&n1, room_bridge.as_ref()),
                strip_bridge_suffix(&n2, room_bridge.as_ref())
            )
        } else {
            format!("{} people are typing…", room.typing_users.len())
        };
        wrap = wrap.child(
            row()
                .key("composer-typing-bar")
                .px(4.0)
                .child(text(label).font(TYPE_CAPTION).color(pal.fg_muted)),
        );
    }

    // Quiet inline upload/send progress while attachments or videos are uploading
    if let Some(upload_label) = s.room_upload_label(&room.meta.room_id) {
        wrap = wrap.child(
            row()
                .key("composer-upload-bar")
                .px(4.0)
                .gap(6.0)
                .center_y()
                .child(Spinner::new().size(11.0).color(pal.accent).build(kit))
                .child(text(upload_label).font(TYPE_CAPTION).color(pal.fg_mid)),
        );
    }

    // Multi-message selection action bar (replaces composer in-place while preserving drafts!)
    if s.is_selecting_room(&room.meta.room_id) {
        let stats = s.selected_messages_stats(&room.meta.room_id);
        let count_label = if stats.row_count == 0 {
            "Select messages".to_owned()
        } else {
            format!("{} selected", stats.row_count)
        };
        let extra_items = (stats.event_count > stats.row_count)
            .then(|| format!("· {} items", stats.event_count));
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
                    .children(extra_items.map(|extra| {
                        text(extra).font(TYPE_CAPTION).color(pal.fg_muted)
                    })),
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

        bar = bar.child(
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
        );

        return wrap.child(bar);
    }

    // Reply or Edit target banner
    match &s.chat.composer_target {
        ComposerTarget::Normal => {}
        ComposerTarget::Reply {
            sender_name,
            preview,
            ..
        } => {
            let clean_reply_name = strip_bridge_suffix(sender_name, room_bridge.as_ref());
            wrap = wrap.child(
                row()
                    .w_full()
                    .px(10.0)
                    .py(6.0)
                    .gap(8.0)
                    .center_y()
                    .radius(pal.radii.control)
                    .fill(pal.bg_mid)
                    .border_sides([0.0, 0.0, 0.0, 3.0], pal.blue)
                    .child(
                        text(format!("Replying to {clean_reply_name}:"))
                            .font(TYPE_META)
                            .color(pal.blue),
                    )
                    .child(
                        text(preview)
                            .font(TYPE_SUB)
                            .color(pal.fg_muted)
                            .truncate()
                            .grow(1.0)
                            .min_w(0.0),
                    )
                    .child(
                        el().size(22.0, 22.0)
                            .center()
                            .radius(pal.radii.micro)
                            .hover_fill(pal.bg_elevated)
                            .on_press(|st: &mut UiState, tx: &mut Tx| {
                                st.cancel_composer_target();
                                tx.focus("composer-input", false);
                            })
                            .child(ui_icon(&icons::X, 13.0, pal.fg_muted)),
                    ),
            );
        }
        ComposerTarget::Edit {
            original_preview, ..
        } => {
            wrap = wrap.child(
                row()
                    .w_full()
                    .px(10.0)
                    .py(6.0)
                    .gap(8.0)
                    .center_y()
                    .radius(pal.radii.control)
                    .fill(pal.bg_mid)
                    .border_sides([0.0, 0.0, 0.0, 3.0], pal.yellow)
                    .child(text("Editing message:").font(TYPE_META).color(pal.yellow))
                    .child(
                        text(original_preview)
                            .font(TYPE_SUB)
                            .color(pal.fg_muted)
                            .truncate()
                            .grow(1.0)
                            .min_w(0.0),
                    )
                    .child(
                        el().size(22.0, 22.0)
                            .center()
                            .radius(pal.radii.micro)
                            .hover_fill(pal.bg_elevated)
                            .on_press(|st: &mut UiState, tx: &mut Tx| {
                                st.cancel_composer_target();
                                tx.focus("composer-input", false);
                            })
                            .child(ui_icon(&icons::X, 13.0, pal.fg_muted)),
                    ),
            );
        }
    }

    // Optional Markdown formatting bar (wraps selection or inserts at caret!)
    if s.show_format_bar {
        wrap = wrap.child(
            row()
                .w_full()
                .gap(5.0)
                .center_y()
                .px(2.0)
                .child(fmt_wrap_btn("B", "**", "**", "bold", pal))
                .child(fmt_wrap_btn("I", "*", "*", "italic", pal))
                .child(fmt_wrap_btn("S", "~~", "~~", "strike", pal))
                .child(fmt_wrap_btn("`code`", "`", "`", "code", pal))
                .child(fmt_wrap_btn("```", "```\n", "\n```", "code", pal))
                .child(fmt_btn("> Quote", "> ", pal))
                .child(fmt_btn("Spoiler", "/spoiler ", pal))
                .child(spacer())
                .child(
                    row()
                        .px(8.0)
                        .py(3.5)
                        .gap(5.0)
                        .center_y()
                        .radius(pal.radii.micro)
                        .fill(pal.bg_mid)
                        .hover_fill(pal.bg_elevated)
                        .on_press(|st: &mut UiState, tx: &mut Tx| {
                            if let Some(rid) = st.chat.selected_room_id.clone() {
                                st.open_create_poll(rid, tx);
                            }
                        })
                        .child(ui_icon(&icons::BAR_CHART_2, 12.0, pal.accent))
                        .child(text("Poll").font(TYPE_BADGE).color(pal.accent)),
                ),
        );
    }

    // Voice recording live bar (specular glass + animated GPU acoustic spectrum)
    if s.voice_rec.active || s.voice_rec.encoding {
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
        let rec_bar = glass_card_accent(rec_inner, pal, pal.red, pal.radii.panel, true);
        return wrap.child(rec_bar);
    }

    let raw_room_name = room.display_name();
    let clean_room_name = strip_bridge_suffix(&raw_room_name, room.bridge.as_ref());
    let has_staged = !s.chat.staged_attachments.is_empty();
    let all_staged_images = has_staged
        && s.chat
            .staged_attachments
            .iter()
            .all(|a| a.mime.starts_with("image/"));
    let placeholder = if has_staged {
        if s.chat.staged_attachments.len() >= 2 && !all_staged_images {
            "Add a message…".to_owned()
        } else {
            "Add a caption…".to_owned()
        }
    } else if room.is_whatsapp_bot_room() {
        "Send a !wa command (e.g. !wa help, !wa ping, !wa pm <phone>)…".to_owned()
    } else {
        format!("Message {clean_room_name}…")
    };

    let field = text_input(&s.composer_edit, TYPE_BODY)
        .key("composer-input")
        .label("Message composer")
        .w_full()
        .min_w(0.0)
        .color(pal.fg)
        .placeholder(&placeholder, pal.fg_muted)
        .caret(pal.accent, pal.tint(pal.accent, 0.25))
        .spellcheck(true)
        .on_edit(|st: &mut UiState| &mut st.composer_edit)
        .on_input_change(|st: &mut UiState, _tx: &mut Tx| {
            st.autocomplete_idx = 0;
            if st.autocomplete_dismissed_text.as_deref() != Some(st.composer_edit.text.as_str()) {
                st.autocomplete_dismissed_text = None;
            }
            st.notify_typing_activity();
        })
        .on_input_key(|st: &mut UiState, ev: &KeyEvent, tx: &mut Tx| {
            // Keyboard navigation for active @ / / : / !wa autocomplete popup
            if handle_autocomplete_key(st, ev, tx) {
                return true;
            }
            if ev.key == Key::Up && st.composer_edit.text.is_empty() {
                return st.start_edit_last_own_message(tx);
            }
            false
        })
        .on_input_paste(
            |st: &mut UiState, content: &ClipboardContent, _tx: &mut Tx| {
                if let Some(img) = content.image() {
                    let png_bytes = img.png().to_vec();
                    let (w, h) = img.size();
                    st.stage_pasted_image(png_bytes, w, h);
                    return true;
                }
                if !content.files().is_empty() {
                    st.stage_attachment_paths(content.files());
                    return true;
                }
                false
            },
        )
        .on_submit(|st: &mut UiState, tx: &mut Tx| {
            st.send_current_message(tx);
        });

    let can_send =
        !s.composer_edit.text.trim().is_empty() || !s.chat.staged_attachments.is_empty();

    let input_row = row()
        .key("composer-input-row")
        .w_full()
        .min_w(0.0)
        .px(7.0)
        .py(6.0)
        .gap(4.0)
        .items_end()
        .child(
            el().key("attach-file-btn")
                .size(28.0, 28.0)
                .center()
                .radius(pal.radii.control)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.bg_elevated)
                .help("Attach files")
                .on_press(|_: &mut UiState, tx: &mut Tx| {
                    let opts = FileDialogOptions {
                        title: "Attach files".into(),
                        ..Default::default()
                    }
                    .confirm_label("Attach");
                    tx.open_files(opts, |st: &mut UiState, res, _| {
                        if let Ok(Some(paths)) = res {
                            st.stage_attachment_paths(&paths);
                        }
                    });
                })
                .child(ui_icon(&icons::PAPERCLIP, 16.0, pal.fg_muted)),
        )
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .min_h(28.0)
                .px(4.0)
                .center_y()
                .child(auto_grow(field, 1, 7).grow(1.0).min_w(0.0)),
        )
        .child(
            el().key("format-bar-toggle")
                .size(28.0, 28.0)
                .center()
                .radius(pal.radii.control)
                .fill(if s.show_format_bar {
                    pal.tint(pal.accent, 0.16)
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.bg_elevated)
                .help("Formatting & Poll toolbar")
                .on_press(|st: &mut UiState| st.show_format_bar = !st.show_format_bar)
                .child(
                    text("Aa")
                        .font(ui_style(12.0, 650.0))
                        .color(if s.show_format_bar {
                            pal.accent
                        } else {
                            pal.fg_muted
                        }),
                ),
        )
        .child(
            el().key("composer-gif-btn")
                .h(28.0)
                .px(6.0)
                .center()
                .radius(pal.radii.control)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.bg_elevated)
                .help("Send an animated GIF")
                .help_keys(["Ctrl", "G"])
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.open_gif_picker(None, tx);
                })
                .child(
                    text("GIF")
                        .font(mono_style(10.5, 700.0))
                        .color(pal.fg_muted),
                ),
        )
        .child(
            el().key("composer-emoji-btn")
                .size(28.0, 28.0)
                .center()
                .radius(pal.radii.control)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.bg_elevated)
                .help("Insert emoji")
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.open_emoji_picker(EmojiPickerTarget::Composer, tx);
                })
                .child(ui_icon(&icons::SMILE, 16.0, pal.fg_muted)),
        )
        .child(
            el().key("voice-record-btn")
                .size(28.0, 28.0)
                .center()
                .radius(pal.radii.control)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.tint(pal.red, 0.2))
                .help("Record voice note")
                .on_press(|st: &mut UiState| st.emit(UiAction::StartVoiceRecording))
                .child(ui_icon(&icons::MIC, 16.0, pal.fg_muted)),
        )
        .child(
            el().key("send-msg-btn")
                .size(30.0, 28.0)
                .center()
                .radius(pal.radii.control)
                .fill(if can_send {
                    pal.accent
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(if can_send {
                    pal.yellow
                } else {
                    pal.bg_elevated
                })
                .press_scale(0.95)
                .help("Send message")
                .help_keys(["Enter"])
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.send_current_message(tx);
                })
                .child(ui_icon(
                    &icons::SEND_HORIZONTAL,
                    15.0,
                    if can_send {
                        pal.on_accent()
                    } else {
                        pal.fg_muted
                    },
                )),
        );

    let mut composer_frame = col()
        .key("composer-frame")
        .w_full()
        .min_w(0.0)
        .radius(pal.radii.card)
        .fill(pal.bg_mid)
        .border(1.0, pal.border_subtle)
        .focus_within_ring(1.0, -1.0, pal.border_strong);

    if has_staged {
        composer_frame = composer_frame
            .child(build_staged_attachments_tray(s, pal))
            .child(
                el().key("staged-attachments-divider")
                    .w_full()
                    .h(1.0)
                    .fill(pal.border_subtle),
            );
    }

    composer_frame = composer_frame.child(input_row);

    let mut out = wrap.child(composer_frame);
    if let Some(err) = &s.voice_rec.error {
        out = out.child(text(err).font(TYPE_META).color(pal.red));
    }
    out
}

fn build_staged_attachments_tray(s: &UiState, pal: &Palette) -> El {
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

fn fmt_wrap_btn(
    label: &str,
    prefix: &'static str,
    suffix: &'static str,
    placeholder: &'static str,
    pal: &Palette,
) -> El {
    el().px(7.0)
        .py(3.0)
        .radius(pal.radii.micro)
        .fill(pal.bg_mid)
        .hover_fill(pal.bg_elevated)
        .border(1.0, pal.border_subtle)
        .on_press(move |st: &mut UiState, tx: &mut Tx| {
            st.wrap_composer_selection(prefix, suffix, placeholder, tx);
        })
        .child(text(label).font(TYPE_BADGE).color(pal.fg_mid))
}

fn fmt_btn(label: &str, snippet: &str, pal: &Palette) -> El {
    let sn = snippet.to_owned();
    el().px(7.0)
        .py(3.0)
        .radius(pal.radii.micro)
        .fill(pal.bg_mid)
        .hover_fill(pal.bg_elevated)
        .border(1.0, pal.border_subtle)
        .on_press(move |st: &mut UiState, tx: &mut Tx| {
            st.insert_composer_text(&sn, tx);
        })
        .child(text(label).font(TYPE_BADGE).color(pal.fg_mid))
}

