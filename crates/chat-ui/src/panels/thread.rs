// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::drawer_header;

use std::rc::Rc;

use rune::{
    El,
    ScrollSpec, Tx, auto_grow, col, el, memo, row,
    text, text_input,
};
use rune_kit::{Kit, ScrollBar, Spinner};

use crate::icons::{self, ui_icon};
use crate::state::{
    UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BODY, TYPE_META,
};
use crate::timeline::build_message_row;


pub fn build_thread_panel(s: &UiState, pal: &Palette, kit: &Rc<Kit>) -> El {
    let mut scroll = col()
        .key("thread-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(10.0)
        .py(8.0)
        .gap(4.0)
        .scroll(ScrollSpec::stick_bottom());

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
                        .font(TYPE_META)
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
                .child(text("Loading thread…").font(TYPE_META).color(pal.fg_muted)),
        );
    }

    let rid = s.chat.thread.room_id.clone();
    let theme_ver = s.theme_ver;
    let compact = s.chat.compact_mode;
    for msg in &s.chat.thread.messages {
        let av_ready = s.is_media_ready(msg.sender_avatar.as_deref(), true);
        let media_ready = s.is_media_ready(msg.media_mxc.as_deref(), false);
        let spoiler_open = s.revealed_spoilers.contains(&msg.event_id);
        let rev = (
            msg.revision,
            theme_ver,
            av_ready,
            media_ready,
            spoiler_open,
            compact,
        );
        scroll = scroll.child(memo(format!("th-row-{}", msg.event_id), rev, || {
            build_message_row(s, &rid, msg, pal, kit, true)
        }));
    }

    let field = text_input(&s.thread_composer_edit, TYPE_BODY)
        .key("thread-composer")
        .w_full()
        .min_w(0.0)
        .color(pal.fg)
        .placeholder("Reply in thread…", pal.fg_muted)
        .caret(pal.accent, pal.tint(pal.accent, 0.25))
        .spellcheck(true)
        .on_edit(|st: &mut UiState| &mut st.thread_composer_edit)
        .on_submit(|st: &mut UiState, tx: &mut Tx| {
            st.send_thread_message(tx);
        });

    let can_send_thread = !s.thread_composer_edit.text.trim().is_empty();
    let composer = row()
        .w_full()
        .px(10.0)
        .py(8.0)
        .gap(6.0)
        .items_end()
        .border_sides([1.0, 0.0, 0.0, 0.0], pal.border_subtle)
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .min_h(30.0)
                .px(8.0)
                .py(4.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(pal.bg)
                .border(1.0, pal.border_subtle)
                .focus_within_ring(1.0, 0.0, pal.tint(pal.accent, 0.55))
                .child(auto_grow(field, 1, 5).grow(1.0).min_w(0.0)),
        )
        .child(
            el().size(30.0, 30.0)
                .center()
                .radius(pal.radii.control)
                .fill(if can_send_thread {
                    pal.accent
                } else {
                    pal.bg_mid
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
        );

    col()
        .key("thread-panel")
        .w(340.0)
        .h_full()
        .min_h(0.0)
        .fill(pal.bg_sidebar)
        .border_sides([0.0, 0.0, 0.0, 1.0], pal.border_subtle)
        .child(drawer_header("Thread", pal, |st| st.close_thread()))
        .child(scroll.scroll_bar(kit))
        .child(composer)
}

