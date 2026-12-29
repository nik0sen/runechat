// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::drawer_header;

use std::rc::Rc;

use rune::{
    ClipboardContent, Color, El, KeyEvent, ScrollFade, ScrollSpec, Tx, auto_grow, col, el, memo,
    row, text, text_input,
};
use rune_kit::{Kit, ScrollBar, Spinner};

use crate::icons::{self, ui_icon};
use crate::state::{
    DRAWER_WIDTH, UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BODY, TYPE_CAPTION,
};
use crate::timeline::{build_message_row, message_row_memo_key};


pub fn build_thread_panel(s: &UiState, pal: &Palette, kit: &Rc<Kit>) -> El {
    let mut scroll = col()
        .key("thread-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(8.0)
        .pt(8.0)
        .pb(12.0)
        .selection_group(true)
        .freeze_while_selected(true)
        .scroll(ScrollSpec::stick_bottom())
        .scroll_margin(20.0)
        .scroll_fade(ScrollFade::strength(12.0));

    if let Some(nb) = s.chat.thread.next_batch.clone() {
        let rid = s.chat.thread.room_id.clone();
        let root_id = s.chat.thread.root_event_id.clone();
        scroll = scroll.child(
            el().w_full()
                .py(6.0)
                .center()
                .radius(pal.radii.control)
                .fill(pal.bg_mid)
                .hover_fill(pal.bg_elevated)
                .on_press(move |st: &mut UiState| {
                    st.emit(UiAction::LoadMoreThread {
                        room_id: rid.clone(),
                        root_event_id: root_id.clone(),
                        next_batch: nb.clone(),
                    });
                })
                .child(
                    text("Load older thread replies")
                        .font(TYPE_CAPTION)
                        .color(pal.blue),
                ),
        );
    }

    if s.chat.thread.loading && s.chat.thread.messages.is_empty() {
        scroll = scroll.child(
            row()
                .w_full()
                .py(20.0)
                .gap(8.0)
                .center()
                .child(Spinner::new().size(13.0).color(pal.accent).build(kit))
                .child(text("Loading thread…").font(TYPE_CAPTION).color(pal.fg_muted)),
        );
    }

    let rid = s.chat.thread.room_id.clone();
    let theme_ver = s.theme_ver;
    let compact = s.chat.compact_mode;
    let reply_count = s.chat.thread.messages.len().saturating_sub(1);
    for (idx, msg) in s.chat.thread.messages.iter().enumerate() {
        if idx == 1 {
            let div_label = if reply_count == 1 {
                "1 reply".to_owned()
            } else {
                format!("{reply_count} replies")
            };
            scroll = scroll.child(
                row()
                    .w_full()
                    .py(8.0)
                    .px(6.0)
                    .gap(8.0)
                    .center_y()
                    .child(text(div_label).font(TYPE_CAPTION).color(pal.fg_muted))
                    .child(el().grow(1.0).h(1.0).fill(pal.border_subtle)),
            );
        }
        let rev = message_row_memo_key(s, msg, theme_ver, compact, true, false, false, false);
        scroll = scroll.child(memo(format!("th-row-{}", msg.row_key), rev, || {
            build_message_row(s, &rid, msg, pal, kit, true)
        }));
    }

    let thread_spans = s.thread_markdown_spans(pal);
    let mut field = text_input(&s.thread_composer_edit, TYPE_BODY)
        .key("thread-composer")
        .label("Thread reply composer")
        .w_full()
        .min_w(0.0)
        .color(pal.fg)
        .placeholder("Reply in thread…", pal.fg_muted)
        .caret(pal.accent, pal.tint(pal.accent, 0.25))
        .spellcheck(true)
        .on_edit(|st: &mut UiState| &mut st.thread_composer_edit)
        .on_input_key(|st: &mut UiState, ev: &KeyEvent, tx: &mut Tx| {
            crate::composer::handle_thread_composer_key(st, ev, tx)
        })
        .on_input_paste(
            |st: &mut UiState, content: &ClipboardContent, _tx: &mut Tx| {
                !content.text().is_empty()
                    && crate::composer::try_paste_url_over_selection(
                        &mut st.thread_composer_edit,
                        content.text(),
                    )
            },
        )
        .on_submit(|st: &mut UiState, tx: &mut Tx| {
            st.send_thread_message(tx);
        });
    if !thread_spans.spans.is_empty() {
        field = field.spans_shared(thread_spans.spans);
    }
    if !thread_spans.strikes.is_empty() {
        field = field.strikes(thread_spans.strikes.iter().copied());
    }

    let can_send_thread = !s.thread_composer_edit.text.trim().is_empty();
    let composer = el()
        .w_full()
        .px(10.0)
        .py(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], pal.border_subtle)
        .child(
            row()
                .w_full()
                .min_w(0.0)
                .px(7.0)
                .py(5.0)
                .gap(4.0)
                .items_end()
                .radius(pal.radii.card)
                .fill(pal.bg_mid)
                .border(1.0, pal.border_subtle)
                .focus_within_ring(1.0, -1.0, pal.border_strong)
                .child(
                    row()
                        .grow(1.0)
                        .min_w(0.0)
                        .min_h(26.0)
                        .px(4.0)
                        .center_y()
                        .child(auto_grow(field, 1, 5).grow(1.0).min_w(0.0)),
                )
                .child(
                    el().size(28.0, 26.0)
                        .center()
                        .radius(pal.radii.control)
                        .fill(if can_send_thread {
                            pal.accent
                        } else {
                            Color::TRANSPARENT
                        })
                        .hover_fill(if can_send_thread {
                            pal.yellow
                        } else {
                            pal.bg_elevated
                        })
                        .on_press(|st: &mut UiState, tx: &mut Tx| st.send_thread_message(tx))
                        .child(ui_icon(
                            &icons::SEND_HORIZONTAL,
                            14.0,
                            if can_send_thread {
                                pal.on_accent()
                            } else {
                                pal.fg_muted
                            },
                        )),
                ),
        );

    col()
        .key("thread-panel")
        .w(DRAWER_WIDTH)
        .h_full()
        .min_h(0.0)
        .fill(pal.bg_sidebar)
        .border_sides([0.0, 0.0, 0.0, 1.0], pal.border_subtle)
        .child(drawer_header("Thread", pal, |st| st.close_thread()))
        .child(scroll.scroll_bar(kit))
        .child(composer)
}

