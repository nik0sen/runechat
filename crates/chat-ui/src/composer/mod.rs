// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

//! Message composer module: full-width two-row inline composer with live inline Markdown
//! styling, smart list/formatting editing, contextual autocomplete, and Focus Composer Sheet.

mod attachments;
mod autocomplete;
pub mod editing;
mod focus_sheet;
pub mod markdown_spans;
mod selection_bar;
#[cfg(test)]
mod tests;
mod toolbar;

pub use autocomplete::dismiss_autocomplete_if_open;
pub use editing::{
    LinePrefixKind, handle_composer_key, handle_thread_composer_key, try_paste_url_over_selection,
};
pub use focus_sheet::{FocusComposerMode, FocusComposerState, build_focus_composer_sheet};
pub use markdown_spans::{
    ComposerMarkdownSpans, MarkdownSpanCache, has_wa_unsupported_markdown,
    parse_composer_markdown_spans,
};

use std::rc::Rc;

use chat_state::{ComposerTarget, RoomState, strip_bridge_suffix};
use rune::{
    ClipboardContent, Color, El, FileDialogOptions, KeyEvent, Tx, auto_grow, col, el, row, spacer,
    text, text_input,
};
use rune_kit::{Kit, Spinner};

use crate::icons::{self, ui_icon};
use crate::state::{EmojiPickerTarget, UiAction, UiState};
use crate::theme::{Palette, TYPE_BADGE, TYPE_BODY, TYPE_CAPTION, TYPE_META, TYPE_SUB, mono_style, ui_style};

use self::attachments::build_staged_attachments_tray;
use self::autocomplete::{WA_BOT_COMMANDS, build_autocomplete_popup};
use self::selection_bar::{build_selection_bar, build_voice_rec_bar};
use self::toolbar::build_format_toolbar;

pub fn build_composer(
    s: &UiState,
    room: &RoomState,
    pal: &Palette,
    kit: &Rc<Kit>,
    win_h: f32,
) -> El {
    let mut wrap = col()
        .key("composer-wrap")
        .w_full()
        .px(14.0)
        .pt(6.0)
        .pb(12.0)
        .gap(6.0)
        .fill(pal.bg);

    // Contextual autocomplete popup (suppressed while Focus Sheet, selection bar, or voice rec is active)
    if !s.focus_composer.open
        && !s.is_selecting_room(&room.meta.room_id)
        && !s.voice_rec.active
        && !s.voice_rec.encoding
        && let Some(popup) = build_autocomplete_popup(s, room, pal)
    {
        wrap = wrap.child(popup);
    }

    // mautrix-whatsapp bot quick-actions strip when in WhatsApp bridge bot room
    if room.is_whatsapp_bot_room() {
        wrap = wrap.child(build_wa_bot_bar(pal));
    }

    let (room_bridge, _) = s.chat.effective_bridge_for_room(&room.meta.room_id);

    // Live typing indicator bar
    if let Some(typing_bar) = build_typing_bar(room, room_bridge.as_ref(), pal) {
        wrap = wrap.child(typing_bar);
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

    // Multi-message selection action bar (replaces composer in-place while preserving drafts)
    if s.is_selecting_room(&room.meta.room_id) {
        return wrap.child(build_selection_bar(s, room, pal));
    }

    // Reply or Edit target banner
    if let Some(banner) = build_target_banner(s, room_bridge.as_ref(), pal) {
        wrap = wrap.child(banner);
    }

    // Voice recording live bar (specular glass + animated GPU acoustic spectrum)
    if s.voice_rec.active || s.voice_rec.encoding {
        return wrap.child(build_voice_rec_bar(s, room, pal));
    }

    let can_send =
        !s.composer_edit.text.trim().is_empty() || !s.chat.staged_attachments.is_empty();
    let has_staged = !s.chat.staged_attachments.is_empty();

    let mut composer_frame = col()
        .key("composer-frame")
        .w_full()
        .min_w(0.0)
        .radius(pal.radii.card)
        .fill(pal.bg_mid)
        .border(1.0, pal.border_subtle)
        .focus_within_ring(1.0, -1.0, pal.border_strong);

    // 1. Optional staged attachments tray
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

    // 2. Optional integrated Markdown formatting strip (toggled by `Aa`)
    if s.show_format_bar {
        composer_frame = composer_frame
            .child(build_format_toolbar(s, room, pal, false))
            .child(
                el().key("format-bar-divider")
                    .w_full()
                    .h(1.0)
                    .fill(pal.border_subtle),
            );
    }

    // 3. Full-width auto-growing text field (1..=12 lines, viewport-clamped).
    // When Focus Composer Sheet is open, avoid mounting a second live `text_input` bound
    // to the same `&mut st.composer_edit` behind the modal sheet (Rune enforces single-owner edit focus).
    let editor_child = if s.focus_composer.open {
        el().key("composer-input-placeholder")
            .w_full()
            .h(24.0)
            .child(
                text("Editing in Focus Composer…")
                    .font(TYPE_SUB)
                    .color(pal.fg_muted),
            )
    } else {
        let placeholder = composer_placeholder(s, room);
        let md_spans = s.composer_markdown_spans(pal);
        let max_lines = compute_inline_max_lines(win_h);
        let mut field = text_input(&s.composer_edit, TYPE_BODY)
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
                if st.autocomplete_dismissed_text.as_deref() != Some(st.composer_edit.text.as_str())
                {
                    st.autocomplete_dismissed_text = None;
                }
                st.notify_typing_activity();
            })
            .on_input_key(|st: &mut UiState, ev: &KeyEvent, tx: &mut Tx| {
                handle_composer_key(st, ev, tx, false)
            })
            .on_input_paste(handle_composer_paste)
            .on_submit(|st: &mut UiState, tx: &mut Tx| {
                st.send_current_message(tx);
            });

        if !md_spans.spans.is_empty() {
            field = field.spans_shared(md_spans.spans);
        }
        if !md_spans.strikes.is_empty() {
            field = field.strikes(md_spans.strikes.iter().copied());
        }
        auto_grow(field, 1, max_lines).w_full().min_w(0.0)
    };
    composer_frame = composer_frame.child(
        el().key("composer-editor-slot")
            .w_full()
            .min_w(0.0)
            .px(12.0)
            .pt(9.0)
            .pb(4.0)
            .child(editor_child),
    );

    // 4. Whisper-quiet bottom utility bar
    composer_frame = composer_frame.child(build_inline_utility_bar(s, can_send, pal));

    let mut out = wrap.child(composer_frame);
    if let Some(err) = &s.voice_rec.error {
        out = out.child(text(err).font(TYPE_META).color(pal.red));
    }
    out
}

pub(super) fn composer_placeholder(s: &UiState, room: &RoomState) -> String {
    let raw_room_name = room.display_name();
    let clean_room_name = strip_bridge_suffix(&raw_room_name, room.bridge.as_ref());
    let has_staged = !s.chat.staged_attachments.is_empty();
    let all_staged_images = has_staged
        && s.chat
            .staged_attachments
            .iter()
            .all(|a| a.mime.starts_with("image/"));
    if has_staged {
        if s.chat.staged_attachments.len() >= 2 && !all_staged_images {
            "Add a message…".to_owned()
        } else {
            "Add a caption…".to_owned()
        }
    } else if room.is_whatsapp_bot_room() {
        "Send a !wa command (e.g. !wa help, !wa ping, !wa pm <phone>)…".to_owned()
    } else {
        format!("Message {clean_room_name}…")
    }
}

pub(super) fn handle_composer_paste(
    st: &mut UiState,
    content: &ClipboardContent,
    _tx: &mut Tx,
) -> bool {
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
    if !content.text().is_empty()
        && try_paste_url_over_selection(&mut st.composer_edit, content.text())
    {
        st.notify_typing_activity();
        return true;
    }
    false
}

fn compute_inline_max_lines(win_h: f32) -> usize {
    if win_h <= 0.0 {
        return 12;
    }
    let line_px = TYPE_BODY.line_px().max(18.0);
    let max_px = (win_h * 0.30).max(line_px * 5.0);
    (max_px / line_px).floor().clamp(5.0, 12.0) as usize
}

fn build_inline_utility_bar(s: &UiState, can_send: bool, pal: &Palette) -> El {
    row()
        .key("composer-utility-bar")
        .w_full()
        .min_w(0.0)
        .px(7.0)
        .pt(2.0)
        .pb(6.0)
        .gap(3.0)
        .center_y()
        .child(
            el().key("attach-file-btn")
                .size(28.0, 26.0)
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
                .child(ui_icon(&icons::PAPERCLIP, 15.0, pal.fg_muted)),
        )
        .child(
            el().key("format-bar-toggle")
                .size(28.0, 26.0)
                .center()
                .radius(pal.radii.control)
                .fill(if s.show_format_bar {
                    pal.tint(pal.accent, 0.16)
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.bg_elevated)
                .help("Formatting & Poll toolbar")
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.show_format_bar = !st.show_format_bar;
                    tx.focus(st.composer_input_key(), false);
                })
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
            el().key("composer-emoji-btn")
                .size(28.0, 26.0)
                .center()
                .radius(pal.radii.control)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.bg_elevated)
                .help("Insert emoji")
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.open_emoji_picker(EmojiPickerTarget::Composer, tx);
                })
                .child(ui_icon(&icons::SMILE, 15.0, pal.fg_muted)),
        )
        .child(
            el().key("composer-gif-btn")
                .h(26.0)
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
                .child(text("GIF").font(mono_style(10.5, 700.0)).color(pal.fg_muted)),
        )
        .child(
            el().key("voice-record-btn")
                .size(28.0, 26.0)
                .center()
                .radius(pal.radii.control)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.tint(pal.red, 0.2))
                .help("Record voice note")
                .on_press(|st: &mut UiState| st.emit(UiAction::StartVoiceRecording))
                .child(ui_icon(&icons::MIC, 15.0, pal.fg_muted)),
        )
        .child(spacer())
        .child(
            el().key("composer-expand-btn")
                .size(28.0, 26.0)
                .center()
                .radius(pal.radii.control)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.bg_elevated)
                .help("Focus composer & live preview")
                .help_keys(["Ctrl", "Shift", "E"])
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.open_focus_composer(tx);
                })
                .child(ui_icon(&icons::MAXIMIZE_2, 13.5, pal.fg_muted)),
        )
        .child(
            el().key("send-msg-btn")
                .size(30.0, 26.0)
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
                    14.5,
                    if can_send {
                        pal.on_accent()
                    } else {
                        pal.fg_muted
                    },
                )),
        )
}

fn build_wa_bot_bar(pal: &Palette) -> El {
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
    wa_bar
}

fn build_typing_bar(
    room: &RoomState,
    room_bridge: Option<&chat_state::BridgeKind>,
    pal: &Palette,
) -> Option<El> {
    if room.typing_users.is_empty() {
        return None;
    }
    let label = if room.typing_users.len() == 1 {
        let n = room.resolve_member_name(&room.typing_users[0]);
        format!("{} is typing…", strip_bridge_suffix(&n, room_bridge))
    } else if room.typing_users.len() == 2 {
        let n1 = room.resolve_member_name(&room.typing_users[0]);
        let n2 = room.resolve_member_name(&room.typing_users[1]);
        format!(
            "{} and {} are typing…",
            strip_bridge_suffix(&n1, room_bridge),
            strip_bridge_suffix(&n2, room_bridge)
        )
    } else {
        format!("{} people are typing…", room.typing_users.len())
    };
    Some(
        row()
            .key("composer-typing-bar")
            .px(4.0)
            .child(text(label).font(TYPE_CAPTION).color(pal.fg_muted)),
    )
}

fn build_target_banner(
    s: &UiState,
    room_bridge: Option<&chat_state::BridgeKind>,
    pal: &Palette,
) -> Option<El> {
    match &s.chat.composer_target {
        ComposerTarget::Normal => None,
        ComposerTarget::Reply {
            sender_name,
            preview,
            ..
        } => {
            let clean_reply_name = strip_bridge_suffix(sender_name, room_bridge);
            Some(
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
                                tx.focus(st.composer_input_key(), false);
                            })
                            .child(ui_icon(&icons::X, 13.0, pal.fg_muted)),
                    ),
            )
        }
        ComposerTarget::Edit {
            original_preview, ..
        } => Some(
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
                            tx.focus(st.composer_input_key(), false);
                        })
                        .child(ui_icon(&icons::X, 13.0, pal.fg_muted)),
                ),
        ),
    }
}
