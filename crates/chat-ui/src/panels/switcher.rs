// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE


use rune::{
    BackdropBlur, Color, El, Key, KeyEvent,
    ScrollSpec, Shadow, Transition, Tx, col, el, row,
    text, text_input,
};
use rune_kit::{Kit, ScrollBar};

use crate::icons::{self, ui_icon};
use crate::sidebar::build_avatar;
use crate::state::UiState;
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_META, TYPE_ROOM, TYPE_SUB, ui_style,
};


pub fn build_quick_switcher(s: &UiState, pal: &Palette, kit: &Kit) -> El {
    let matches = s.chat.quick_switcher_matches();
    let selected = s.chat.switcher.selected.min(matches.len().saturating_sub(1));

    let input = text_input(&s.switcher_edit, ui_style(15.0, 500.0))
        .key("switcher-input")
        .single_line()
        .w_full()
        .color(pal.fg)
        .placeholder("Jump to room, DM, or space…", pal.fg_muted)
        .caret(pal.accent, pal.tint(pal.accent, 0.25))
        .on_edit(|st: &mut UiState| &mut st.switcher_edit)
        .on_input_change(|st: &mut UiState, _tx: &mut Tx| {
            st.chat.switcher.query = st.switcher_edit.text.clone();
            st.chat.switcher.selected = 0;
        })
        .on_input_key(|st: &mut UiState, ev: &KeyEvent, tx: &mut Tx| match &ev.key {
            Key::Down => {
                st.step_quick_switcher(1, tx);
                true
            }
            Key::Up => {
                st.step_quick_switcher(-1, tx);
                true
            }
            Key::Tab => {
                st.step_quick_switcher(if ev.mods.shift { -1 } else { 1 }, tx);
                true
            }
            Key::Command('n') => {
                st.step_quick_switcher(1, tx);
                true
            }
            Key::Command('p') => {
                st.step_quick_switcher(-1, tx);
                true
            }
            Key::Escape => {
                st.close_quick_switcher(tx);
                true
            }
            _ => false,
        })
        .on_submit(|st: &mut UiState, tx: &mut Tx| {
            st.confirm_quick_switcher(tx);
        });

    let mut list = col()
        .key("switcher-list")
        .w_full()
        .max_h(360.0)
        .min_h(0.0)
        .gap(3.0)
        .scroll(ScrollSpec::default());

    if matches.is_empty() {
        list = list.child(
            el().w_full()
                .py(22.0)
                .center()
                .child(
                    text("No matching rooms or spaces")
                        .font(TYPE_SUB)
                        .color(pal.fg_muted),
                ),
        );
    }

    for (idx, item) in matches.iter().enumerate() {
        let is_sel = idx == selected;
        let rid = item.room_id.clone();
        let is_space = item.is_space;
        let av_mxc = s
            .chat
            .rooms
            .get(&item.room_id)
            .and_then(|r| r.meta.avatar.as_deref());
        let mut r = row()
            .key(format!("sw-{}", item.room_id))
            .w_full()
            .px(10.0)
            .py(7.0)
            .gap(8.0)
            .center_y()
            .radius(pal.radii.control)
            .fill(if is_sel {
                pal.bg_elevated
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(if is_sel { pal.bg_elevated } else { pal.bg_mid })
            .border(
                1.0,
                if is_sel {
                    pal.accent
                } else {
                    Color::TRANSPARENT
                },
            )
            .on_press(move |st: &mut UiState, tx: &mut Tx| {
                st.chat.switcher.open = false;
                if is_space {
                    st.chat.active_space = chat_state::SpaceFilter::Space(rid.clone());
                    st.sidebar_collapsed = false;
                    st.chat.bump();
                    st.queue_visible_media();
                    tx.focus(st.composer_input_key(), false);
                } else {
                    st.select_room(&rid, tx);
                }
            })
            .child(build_avatar(s, av_mxc, &item.name, &item.room_id, 26.0, pal))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(1.0)
                    .child(text(&item.name).font(TYPE_ROOM).color(pal.fg).truncate())
                    .child(
                        text(&item.subtitle)
                            .font(TYPE_META)
                            .color(pal.fg_muted)
                            .truncate(),
                    ),
            );
        if is_space {
            r = r.child(
                el().px(5.0)
                    .py(1.0)
                    .radius(pal.radii.micro)
                    .fill(pal.tint(pal.purple, 0.16))
                    .child(text("SPACE").font(TYPE_BADGE).color(pal.purple)),
            );
        }
        if item.highlights > 0 {
            r = r.child(
                el().px(6.0)
                    .py(1.0)
                    .radius(pal.radii.pill)
                    .fill(pal.red)
                    .child(
                        text(item.highlights.to_string())
                            .font(TYPE_BADGE)
                            .color(pal.on_accent()),
                    ),
            );
        } else if item.unread > 0 {
            r = r.child(
                el().px(6.0)
                    .py(1.0)
                    .radius(pal.radii.pill)
                    .fill(pal.blue)
                    .child(
                        text(item.unread.to_string())
                            .font(TYPE_BADGE)
                            .color(pal.on_accent()),
                    ),
            );
        }
        list = list.child(r);
    }

    el().key("quick-switcher-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(pal.tint(Color::BLACK, 0.58))
        .center()
        .raise()
        .on_press(|st: &mut UiState, tx: &mut Tx| {
            st.close_quick_switcher(tx);
        })
        .child(
            col()
                .key("quick-switcher-modal")
                .w(520.0)
                .padding(14.0)
                .gap(10.0)
                .radius(pal.radii.panel)
                .backdrop_blur(BackdropBlur::new(16.0).saturate(1.3))
                .fill(pal.tint(pal.bg_sidebar, 0.92))
                .border(1.0, pal.border_strong)
                .transition(Transition::scale(0.97).combined(Transition::opacity()))
                .box_shadow(Shadow {
                    x: 0.0,
                    y: 16.0,
                    blur: 40.0,
                    spread: 0.0,
                    color: pal.tint(Color::BLACK, 0.5),
                    inset: false,
                })
                .on_press(|_: &mut UiState| {})
                .child(
                    row()
                        .w_full()
                        .px(10.0)
                        .py(8.0)
                        .gap(8.0)
                        .center_y()
                        .radius(pal.radii.control)
                        .fill(pal.bg)
                        .border(1.0, pal.accent)
                        .child(ui_icon(&icons::SEARCH, 15.0, pal.fg_muted))
                        .child(input.grow(1.0).min_w(0.0)),
                )
                .child(list.scroll_bar(kit))
                .child(
                    row().w_full().px(4.0).child(
                        text("↑/↓ or Tab navigate · Enter open · Esc close")
                            .font(TYPE_BADGE)
                            .color(pal.fg_muted),
                    ),
                ),
        )
}

