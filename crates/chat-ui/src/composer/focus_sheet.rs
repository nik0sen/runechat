// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

//! In-window Focus Composer Sheet: spacious writing canvas with `Write | Split | Preview`,
//! pixel-exact timeline Markdown rendering, pinned full reply context, and `Enter = newline`
//! / `Ctrl+Enter = Send` semantics.

use std::rc::Rc;

use chat_state::{BridgeKind, ComposerTarget, RoomState, strip_bridge_suffix};
use rune::tok::motion;
use rune::{
    BackdropBlur, Color, Curve, Easing, El, FileDialogOptions, KeyEvent, ScrollFade, ScrollSpec,
    Shadow, Transition, Tx, col, el, row, spacer, text, text_input,
};
use rune_kit::{Kit, ScrollBar};

use crate::icons::{self, ui_icon};
use crate::sidebar::build_avatar;
use crate::state::{EmojiPickerTarget, UiState};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_BODY, TYPE_CAPTION, TYPE_META, TYPE_SUB, TYPE_TIME, glass_panel,
    mono_style, ui_style,
};
use crate::timeline::build_markdown_block;

use super::attachments::build_staged_attachments_tray;
use super::autocomplete::build_autocomplete_popup;
use super::editing::handle_composer_key;
use super::markdown_spans::has_wa_unsupported_markdown;
use super::toolbar::build_format_toolbar;
use super::{composer_placeholder, handle_composer_paste};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FocusComposerMode {
    Write,
    #[default]
    Split,
    Preview,
}

impl FocusComposerMode {
    /// Cycles between `Write` ↔ `Split` ↔ `Preview` on `Ctrl+Shift+P`.
    pub fn toggle_preview(self) -> Self {
        match self {
            Self::Write => Self::Split,
            Self::Split => Self::Preview,
            Self::Preview => Self::Write,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct FocusComposerState {
    pub open: bool,
    pub mode: FocusComposerMode,
}

pub fn build_focus_composer_sheet(
    s: &UiState,
    pal: &Palette,
    kit: &Rc<Kit>,
    win_w: f32,
    win_h: f32,
) -> Option<El> {
    if !s.focus_composer.open {
        return None;
    }
    let room = s.chat.selected_room()?;

    let vw = if win_w > 0.0 { win_w } else { s.window_width.max(960.0) };
    let vh = if win_h > 0.0 { win_h } else { 820.0 };

    let allow_split = vw >= 760.0;
    // Narrow viewports gracefully collapse Split -> Write so neither pane is squeezed
    let effective_mode = if s.focus_composer.mode == FocusComposerMode::Split && !allow_split {
        FocusComposerMode::Write
    } else {
        s.focus_composer.mode
    };

    let target_w = match effective_mode {
        FocusComposerMode::Split => 1080.0_f32.min((vw - 48.0).max(620.0)),
        FocusComposerMode::Write | FocusComposerMode::Preview => {
            780.0_f32.min((vw - 48.0).max(420.0))
        }
    };
    let target_h = (vh * 0.78).clamp(400.0, 760.0).min((vh - 36.0).max(340.0));

    let (room_bridge, _) = s.chat.effective_bridge_for_room(&room.meta.room_id);
    let raw_name = room.display_name();
    let clean_name = strip_bridge_suffix(&raw_name, room_bridge.as_ref());

    let header = build_sheet_header(s, room, clean_name, effective_mode, allow_split, pal);
    let target_card = build_sheet_target_card(s, room, room_bridge.as_ref(), pal);
    let format_bar = build_format_toolbar(s, room, pal, true);

    let mut body_row = row()
        .key("focus-composer-body")
        .w_full()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0);

    let min_editor_h = (target_h - 165.0).max(240.0);
    if matches!(
        effective_mode,
        FocusComposerMode::Write | FocusComposerMode::Split
    ) {
        body_row = body_row.child(build_editor_pane(s, room, min_editor_h, pal, kit));
    }

    if effective_mode == FocusComposerMode::Split {
        body_row = body_row.child(el().w(1.0).h_full().fill(pal.border_subtle));
    }

    if matches!(
        effective_mode,
        FocusComposerMode::Split | FocusComposerMode::Preview
    ) {
        body_row = body_row.child(build_preview_pane(s, room, pal, kit));
    }

    let can_send =
        !s.composer_edit.text.trim().is_empty() || !s.chat.staged_attachments.is_empty();
    let has_staged = !s.chat.staged_attachments.is_empty();

    let mut sheet = col()
        .key("focus-composer-sheet")
        .w(target_w)
        .h(target_h)
        .min_w(0.0)
        .min_h(0.0)
        .backdrop_blur(BackdropBlur::new(18.0).saturate(1.25))
        .transition(Transition::scale(0.97).combined(Transition::opacity()))
        .transition_motion(
            Curve::tween(0.15, Easing::EASE_OUT),
            Curve::tween(0.10, Easing::EASE_IN),
        )
        .on_press(|_: &mut UiState| {})
        .child(header)
        .child(el().w_full().h(1.0).fill(pal.border_subtle));

    if let Some(card) = target_card {
        sheet = sheet
            .child(card)
            .child(el().w_full().h(1.0).fill(pal.border_subtle));
    }

    if effective_mode != FocusComposerMode::Preview {
        sheet = sheet
            .child(format_bar)
            .child(el().w_full().h(1.0).fill(pal.border_subtle));
    }

    // Contextual autocomplete popup inside the Focus Sheet (above the editor body)
    if effective_mode != FocusComposerMode::Preview
        && let Some(popup) = build_autocomplete_popup(s, room, pal)
    {
        sheet = sheet.child(el().w_full().px(12.0).pt(8.0).child(popup));
    }

    sheet = sheet.child(body_row);

    if has_staged {
        sheet = sheet
            .child(el().w_full().h(1.0).fill(pal.border_subtle))
            .child(build_staged_attachments_tray(s, pal));
    }

    sheet = sheet
        .child(el().w_full().h(1.0).fill(pal.border_subtle))
        .child(build_sheet_footer(s, can_send, pal));

    let framed = glass_panel(sheet, pal, pal.radii.panel, pal.tint(pal.bg_sidebar, 0.96))
        .box_shadow(Shadow {
            x: 0.0,
            y: 20.0,
            blur: 48.0,
            spread: 0.0,
            color: pal.tint(Color::BLACK, 0.58),
            inset: false,
        });

    Some(
        el().key("focus-composer-backdrop")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(pal.tint(Color::BLACK, 0.58))
            .transition(Transition::opacity())
            .transition_motion(
                Curve::tween(0.15, Easing::EASE_OUT),
                Curve::tween(0.10, Easing::EASE_IN),
            )
            .center()
            .raise()
            .on_press(|st: &mut UiState, tx: &mut Tx| {
                st.close_focus_composer(tx);
            })
            .child(framed),
    )
}

fn build_sheet_header(
    s: &UiState,
    room: &RoomState,
    clean_name: &str,
    active_mode: FocusComposerMode,
    allow_split: bool,
    pal: &Palette,
) -> El {
    let context_label = match &s.chat.composer_target {
        ComposerTarget::Edit { .. } => format!("Editing in {clean_name}"),
        ComposerTarget::Reply { .. } => format!("Replying in {clean_name}"),
        ComposerTarget::Normal => format!("Drafting in {clean_name}"),
    };

    let mut mode_toggle = row()
        .key("focus-mode-toggle")
        .padding(3.0)
        .gap(2.0)
        .radius(pal.radii.control)
        .fill(pal.bg)
        .border(1.0, pal.border_subtle)
        .child(mode_pill(
            "focus-mode-write",
            "Write",
            active_mode == FocusComposerMode::Write,
            FocusComposerMode::Write,
            pal,
        ));
    if allow_split {
        mode_toggle = mode_toggle.child(mode_pill(
            "focus-mode-split",
            "Split",
            active_mode == FocusComposerMode::Split,
            FocusComposerMode::Split,
            pal,
        ));
    }
    mode_toggle = mode_toggle.child(mode_pill(
        "focus-mode-preview",
        "Preview",
        active_mode == FocusComposerMode::Preview,
        FocusComposerMode::Preview,
        pal,
    ));

    row()
        .w_full()
        .px(14.0)
        .py(10.0)
        .gap(10.0)
        .center_y()
        .child(build_avatar(
            s,
            room.meta.avatar.as_deref(),
            clean_name,
            &room.meta.room_id,
            22.0,
            pal,
        ))
        .child(
            text(context_label)
                .font(ui_style(13.5, 650.0))
                .color(pal.fg)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(mode_toggle)
        .child(
            el().key("focus-composer-close")
                .size(28.0, 28.0)
                .center()
                .radius(pal.radii.control)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.bg_elevated)
                .press_scale(0.94)
                .motion(motion::SNAP)
                .help("Collapse to inline composer (keeps draft)")
                .help_keys(["Esc"])
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.close_focus_composer(tx);
                })
                .child(ui_icon(&icons::MINIMIZE_2, 14.0, pal.fg_muted)),
        )
}

fn mode_pill(
    key: &'static str,
    label: &'static str,
    active: bool,
    mode: FocusComposerMode,
    pal: &Palette,
) -> El {
    el().key(key)
        .px(9.0)
        .py(3.5)
        .radius(pal.radii.micro)
        .fill(if active {
            pal.bg_elevated
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if active { pal.bg_elevated } else { pal.bg_mid })
        .help("Switch view")
        .help_keys(["Ctrl", "Shift", "P"])
        .on_press(move |st: &mut UiState, tx: &mut Tx| {
            st.set_focus_composer_mode(mode, tx);
        })
        .child(
            text(label)
                .font(ui_style(11.5, if active { 650.0 } else { 500.0 }))
                .color(if active { pal.fg } else { pal.fg_muted }),
        )
}

fn build_sheet_target_card(
    s: &UiState,
    room: &RoomState,
    room_bridge: Option<&chat_state::BridgeKind>,
    pal: &Palette,
) -> Option<El> {
    match &s.chat.composer_target {
        ComposerTarget::Normal => None,
        ComposerTarget::Reply {
            event_id,
            sender_name,
            preview,
        } => {
            let clean_sender = strip_bridge_suffix(sender_name, room_bridge);
            // Resolve the full message body from the room timeline when available
            let full_body = room
                .projected
                .iter()
                .find(|m| m.event_id == *event_id)
                .map(|m| m.body.as_str())
                .filter(|b| !b.trim().is_empty())
                .unwrap_or(preview.as_str());

            Some(
                row()
                    .w_full()
                    .px(14.0)
                    .py(8.0)
                    .gap(10.0)
                    .items_start()
                    .fill(pal.tint(pal.blue, 0.06))
                    .border_sides([0.0, 0.0, 0.0, 3.0], pal.blue)
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .max_h(96.0)
                            .gap(2.0)
                            .scroll(ScrollSpec { stick_bottom: false })
                            .child(
                                text(format!("Replying to {clean_sender}"))
                                    .font(TYPE_META)
                                    .color(pal.blue),
                            )
                            .child(
                                text(full_body)
                                    .font(TYPE_SUB)
                                    .color(pal.fg_mid)
                                    .w_full()
                                    .min_w(0.0)
                                    .wrap(),
                            ),
                    )
                    .child(
                        el().size(22.0, 22.0)
                            .center()
                            .radius(pal.radii.micro)
                            .hover_fill(pal.bg_elevated)
                            .help("Cancel reply")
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
                .px(14.0)
                .py(7.0)
                .gap(8.0)
                .center_y()
                .fill(pal.tint(pal.yellow, 0.06))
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
                        .help("Cancel edit")
                        .on_press(|st: &mut UiState, tx: &mut Tx| {
                            st.cancel_composer_target();
                            tx.focus(st.composer_input_key(), false);
                        })
                        .child(ui_icon(&icons::X, 13.0, pal.fg_muted)),
                ),
        ),
    }
}

fn build_editor_pane(
    s: &UiState,
    room: &RoomState,
    min_editor_h: f32,
    pal: &Palette,
    kit: &Rc<Kit>,
) -> El {
    let placeholder = composer_placeholder(s, room);
    let md_spans = s.composer_markdown_spans(pal);

    // Note: intentionally NO `.on_submit(...)` — in Focus Sheet, plain Enter inserts a newline
    // (with smart list continuation) and `Ctrl+Enter` sends!
    let mut field = text_input(&s.composer_edit, TYPE_BODY)
        .key("focus-composer-input")
        .label("Focus message composer")
        .w_full()
        .min_w(0.0)
        .min_h(min_editor_h)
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
            handle_composer_key(st, ev, tx, true)
        })
        .on_input_paste(handle_composer_paste);

    if !md_spans.spans.is_empty() {
        field = field.spans_shared(md_spans.spans);
    }
    if !md_spans.strikes.is_empty() {
        field = field.strikes(md_spans.strikes.iter().copied());
    }

    let scroll = col()
        .key("focus-editor-scroll")
        .w_full()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .px(16.0)
        .py(14.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_fade(ScrollFade::strength(10.0))
        .child(field)
        .scroll_bar(kit);

    col()
        .key("focus-editor-pane")
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(pal.bg)
        .child(scroll)
}

fn build_preview_pane(s: &UiState, room: &RoomState, pal: &Palette, kit: &Rc<Kit>) -> El {
    let draft = s.composer_edit.text.trim();
    let (bridge, _) = s.chat.effective_bridge_for_room(&room.meta.room_id);
    let is_wa = room.is_whatsapp_room() || matches!(bridge, Some(BridgeKind::WhatsApp));
    let show_wa_hint = is_wa && has_wa_unsupported_markdown(draft);

    let mut preview_scroll = col()
        .key("focus-preview-scroll")
        .w_full()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .px(18.0)
        .py(14.0)
        .gap(8.0)
        .selection_group(true)
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_fade(ScrollFade::strength(10.0));

    preview_scroll = preview_scroll.child(
        text("PREVIEW")
            .font(mono_style(10.0, 650.0))
            .color(pal.fg_muted),
    );

    if draft.is_empty() {
        preview_scroll = preview_scroll.child(
            text("Live Markdown preview appears as you write…")
                .font(TYPE_SUB)
                .color(pal.fg_muted),
        );
    } else {
        preview_scroll = preview_scroll.child(build_markdown_block(
            s,
            "focus-preview",
            draft,
            pal,
            kit,
        ));
    }

    let mut pane = col()
        .key("focus-preview-pane")
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(pal.tint(pal.bg_mid, 0.55))
        .child(preview_scroll.scroll_bar(kit));

    if show_wa_hint {
        pane = pane.child(
            row()
                .key("focus-wa-hint")
                .w_full()
                .px(14.0)
                .py(6.0)
                .border_sides([1.0, 0.0, 0.0, 0.0], pal.border_subtle)
                .child(
                    text("WhatsApp renders headings and tables as plain text.")
                        .font(TYPE_CAPTION)
                        .color(pal.fg_muted),
                ),
        );
    }

    pane
}

fn build_sheet_footer(s: &UiState, can_send: bool, pal: &Palette) -> El {
    let char_count = s.composer_edit.text.chars().count();
    let line_count = if s.composer_edit.text.is_empty() {
        0
    } else {
        s.composer_edit.text.split('\n').count()
    };
    let stats_text = (char_count > 0).then(|| {
        let l_noun = if line_count == 1 { "line" } else { "lines" };
        format!("{line_count} {l_noun} · {char_count} chars")
    });

    row()
        .key("focus-composer-footer")
        .w_full()
        .px(12.0)
        .py(9.0)
        .gap(6.0)
        .center_y()
        .child(
            el().key("focus-attach-btn")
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
                .child(ui_icon(&icons::PAPERCLIP, 15.0, pal.fg_muted)),
        )
        .child(
            el().key("focus-emoji-btn")
                .size(28.0, 28.0)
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
            el().key("focus-gif-btn")
                .h(28.0)
                .px(7.0)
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
        .children(stats_text.map(|st_lbl| {
            text(st_lbl)
                .font(TYPE_TIME)
                .color(pal.fg_muted)
                .pl(6.0)
        }))
        .child(spacer())
        .child(
            text("Enter for newline")
                .font(TYPE_CAPTION)
                .color(pal.fg_muted)
                .pr(4.0),
        )
        .child(
            row()
                .key("focus-send-btn")
                .px(13.0)
                .py(6.0)
                .gap(7.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(if can_send {
                    pal.accent
                } else {
                    pal.bg_elevated
                })
                .hover_fill(if can_send {
                    pal.yellow
                } else {
                    pal.bg_elevated
                })
                .press_scale(if can_send { 0.96 } else { 1.0 })
                .motion(motion::SNAP)
                .help("Send message")
                .help_keys(["Ctrl", "Enter"])
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    if can_send {
                        st.send_current_message(tx);
                    }
                })
                .child(ui_icon(
                    &icons::SEND_HORIZONTAL,
                    14.0,
                    if can_send {
                        pal.on_accent()
                    } else {
                        pal.fg_muted
                    },
                ))
                .child(
                    text("Send")
                        .font(ui_style(12.5, 700.0))
                        .color(if can_send {
                            pal.on_accent()
                        } else {
                            pal.fg_muted
                        }),
                )
                .child(
                    text("Ctrl+↵")
                        .font(TYPE_BADGE)
                        .color(if can_send {
                            pal.tint(pal.on_accent(), 0.72)
                        } else {
                            pal.fg_muted
                        }),
                ),
        )
}
