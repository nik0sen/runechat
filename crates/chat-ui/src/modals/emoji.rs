// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::emoji_catalog::{
    EmojiCategory, EmojiEntry, SKIN_TONE_LABELS, apply_skin_tone, entries_for_category,
    find_entry_by_glyph, frequent_entries, search_emojis,
};
use super::modal_shell;

use rune::{
    Color, El, Key, KeyEvent, ScrollSpec, Tx, col, el, row, spacer, text, text_input,
};
use rune_kit::{Kit, ScrollBar};

use crate::icons::{self, ui_icon};
use crate::state::{EmojiPickerTarget, UiState};
use crate::theme::{Palette, TYPE_BADGE, TYPE_BODY, TYPE_CAPTION, TYPE_META, ui_style};

const GRID_COLS: usize = 9;

fn visible_entries(s: &UiState) -> Vec<&'static EmojiEntry> {
    let q = s.emoji_search_edit.text.trim();
    if !q.is_empty() {
        return search_emojis(q, &s.emoji_picker.frecency, 90);
    }
    match s.emoji_picker.category {
        EmojiCategory::Frequent => {
            let mut list = frequent_entries(&s.emoji_picker.frecency, 18);
            // Append top Smileys below Frequent so opening the picker feels rich immediately
            for entry in entries_for_category(EmojiCategory::Smileys) {
                if !list.iter().any(|e| e.glyph == entry.glyph) {
                    list.push(entry);
                }
            }
            list
        }
        other => entries_for_category(other),
    }
}

pub(super) fn build_emoji_picker(
    s: &UiState,
    target: &EmojiPickerTarget,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let q = s.emoji_search_edit.text.trim();
    let is_searching = !q.is_empty();
    let is_composer = matches!(target, EmojiPickerTarget::Composer);
    let tone = s.emoji_picker.skin_tone;
    let items = visible_entries(s);
    let item_count = items.len();
    let selected_idx = if item_count == 0 {
        0
    } else {
        s.emoji_picker.selected_idx.min(item_count - 1)
    };

    // Category tabs bar (dimmed while actively searching across all categories)
    let mut cat_bar = row().w_full().gap(3.0).center_y();
    for cat in EmojiCategory::ALL {
        let active = !is_searching && s.emoji_picker.category == cat;
        cat_bar = cat_bar.child(
            el().key(format!("emoji-cat-{}", cat.short_label()))
                .grow(1.0)
                .h(26.0)
                .center()
                .focusable(false)
                .radius(pal.radii.control)
                .fill(if active {
                    pal.bg_elevated
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.bg_mid)
                .border(
                    1.0,
                    if active {
                        pal.border_strong
                    } else {
                        Color::TRANSPARENT
                    },
                )
                .help(cat.label())
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    if !st.emoji_search_edit.text.is_empty() {
                        st.emoji_search_edit.replace_text(String::new());
                    }
                    st.emoji_picker.category = cat;
                    st.emoji_picker.selected_idx = 0;
                    st.emoji_picker.hovered_glyph = None;
                    tx.focus("emoji-search-input", false);
                })
                .child(
                    text(cat.short_label())
                        .font(ui_style(10.5, if active { 650.0 } else { 500.0 }))
                        .color(if active { pal.fg } else { pal.fg_muted }),
                ),
        );
    }

    let section_label = if is_searching {
        format!("Search results ({item_count})")
    } else if s.emoji_picker.category == EmojiCategory::Frequent {
        "Frequently Used & Smileys".to_owned()
    } else {
        s.emoji_picker.category.label().to_owned()
    };

    // Emoji grid (9 columns × 40pt cells = crisp alignment inside 432pt modal)
    let grid_content = if items.is_empty() {
        col()
            .w_full()
            .h(160.0)
            .center()
            .gap(6.0)
            .child(
                text(format!("No emojis matching \"{q}\""))
                    .font(TYPE_META)
                    .color(pal.fg_muted),
            )
            .child(
                text("Try English, Spanish, or emoticons like :) <3 fire gracias")
                    .font(TYPE_CAPTION)
                    .color(pal.tint(pal.fg_muted, 0.72)),
            )
    } else {
        let mut grid = row().w_full().flex_wrap().gap(4.0);
        for (idx, entry) in items.iter().enumerate() {
            let rendered = apply_skin_tone(entry, tone);
            let is_sel = idx == selected_idx;
            let em_pick = rendered.clone();
            let em_hover = entry.glyph.to_owned();
            let target_c = target.clone();
            let tip = format!("{} (:{}:)", entry.name, entry.shortcode);
            grid = grid.child(
                el().key(format!("em-{}-{}", entry.shortcode, idx))
                    .size(40.0, 38.0)
                    .center()
                    .radius(pal.radii.control)
                    .fill(if is_sel {
                        pal.bg_elevated
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover_fill(pal.bg_mid)
                    .border(
                        1.0,
                        if is_sel {
                            pal.tint(pal.accent, 0.55)
                        } else {
                            Color::TRANSPARENT
                        },
                    )
                    .help(tip)
                    .on_hover_change(move |st: &mut UiState, over: bool, _tx: &mut Tx| {
                        if over {
                            st.emoji_picker.hovered_glyph = Some(em_hover.clone());
                        } else if st.emoji_picker.hovered_glyph.as_deref()
                            == Some(em_hover.as_str())
                        {
                            st.emoji_picker.hovered_glyph = None;
                        }
                    })
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        st.pick_emoji_for_target(&target_c, em_pick.clone(), false, tx);
                    })
                    .child(text(rendered).font(ui_style(21.0, 400.0)).color(pal.fg)),
            );
        }
        col()
            .w_full()
            .gap(6.0)
            .child(
                text(section_label)
                    .font(TYPE_BADGE)
                    .color(pal.fg_muted)
                    .px(2.0),
            )
            .child(grid)
    };

    // Footer preview (hovered entry takes precedence over keyboard-highlighted entry)
    let preview_entry = s
        .emoji_picker
        .hovered_glyph
        .as_deref()
        .and_then(find_entry_by_glyph)
        .or_else(|| items.get(selected_idx).copied());

    let preview_left = if let Some(entry) = preview_entry {
        let preview_glyph = apply_skin_tone(entry, tone);
        row()
            .gap(8.0)
            .center_y()
            .grow(1.0)
            .min_w(0.0)
            .child(text(preview_glyph).font(ui_style(22.0, 400.0)).color(pal.fg))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(1.0)
                    .child(
                        text(entry.name)
                            .font(ui_style(12.0, 600.0))
                            .color(pal.fg)
                            .truncate(),
                    )
                    .child(
                        text(format!(
                            ":{}:{}",
                            entry.shortcode,
                            if is_composer {
                                " · Shift+Enter keep open"
                            } else {
                                ""
                            }
                        ))
                        .font(TYPE_CAPTION)
                        .color(pal.fg_muted)
                        .truncate(),
                    ),
            )
    } else {
        row().grow(1.0).child(
            text("Type to search · ↑↓←→ navigate · Enter pick")
                .font(TYPE_CAPTION)
                .color(pal.fg_muted),
        )
    };

    // Compact 6-swatch skin-tone switcher
    const TONE_SWATCH_RGB: [u32; 6] = [0xFFD93B, 0xFAD7B8, 0xE2B998, 0xC68E63, 0x9C653D, 0x593A24];
    let mut tone_row = row().gap(4.0).center_y();
    for (idx, &hex) in TONE_SWATCH_RGB.iter().enumerate() {
        let t = idx as u8;
        let selected = tone == t;
        let swatch = Color::srgb(hex);
        tone_row = tone_row.child(
            el().key(format!("emoji-tone-{idx}"))
                .size(16.0, 16.0)
                .center()
                .focusable(false)
                .radius(8.0)
                .fill(swatch)
                .border(
                    if selected { 2.0 } else { 1.0 },
                    if selected {
                        pal.fg
                    } else {
                        pal.border_subtle
                    },
                )
                .help(SKIN_TONE_LABELS[idx])
                .on_press(move |st: &mut UiState| {
                    st.set_emoji_skin_tone(t);
                }),
        );
    }

    let footer = row()
        .w_full()
        .pt(6.0)
        .gap(8.0)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], pal.border_subtle)
        .child(preview_left)
        .child(tone_row);

    // Search bar with live clear button & keyboard navigation (Arrow keys, Enter, Shift+Enter, Tab)
    let target_key = target.clone();
    let has_query = !s.emoji_search_edit.text.is_empty();
    let mut search_bar = row()
        .key("emoji-search-bar")
        .w_full()
        .px(10.0)
        .py(7.0)
        .gap(7.0)
        .center_y()
        .radius(pal.radii.control)
        .fill(pal.bg)
        .border(1.0, pal.border_strong)
        .child(ui_icon(&icons::SEARCH, 13.5, pal.fg_muted))
        .child(
            text_input(&s.emoji_search_edit, TYPE_BODY)
                .key("emoji-search-input")
                .single_line()
                .grow(1.0)
                .min_w(0.0)
                .color(pal.fg)
                .placeholder("Search emoji (fire, gracias, :), <3, rocket…)", pal.fg_muted)
                .caret(pal.accent, pal.tint(pal.accent, 0.25))
                .on_edit(|st: &mut UiState| &mut st.emoji_search_edit)
                .on_input_change(|st: &mut UiState, _tx: &mut Tx| {
                    st.emoji_picker.selected_idx = 0;
                    st.emoji_picker.hovered_glyph = None;
                })
                .on_key(move |st: &mut UiState, ev: &KeyEvent, tx: &mut Tx| {
                    let cur_items = visible_entries(st);
                    let n = cur_items.len();
                    match ev.key {
                        Key::Enter => {
                            if let Some(entry) =
                                cur_items.get(st.emoji_picker.selected_idx.min(n.saturating_sub(1)))
                            {
                                let glyph = apply_skin_tone(entry, st.emoji_picker.skin_tone);
                                let keep_open =
                                    ev.mods.shift && matches!(target_key, EmojiPickerTarget::Composer);
                                st.pick_emoji_for_target(&target_key, glyph, keep_open, tx);
                            }
                            true
                        }
                        Key::Right if n > 0 && st.emoji_search_edit.text.is_empty() => {
                            st.emoji_picker.selected_idx = (st.emoji_picker.selected_idx + 1) % n;
                            true
                        }
                        Key::Left if n > 0 && st.emoji_search_edit.text.is_empty() => {
                            st.emoji_picker.selected_idx =
                                (st.emoji_picker.selected_idx + n - 1) % n;
                            true
                        }
                        Key::Down if n > 0 => {
                            let next = st.emoji_picker.selected_idx + GRID_COLS;
                            st.emoji_picker.selected_idx = if next < n {
                                next
                            } else {
                                (st.emoji_picker.selected_idx + 1) % n
                            };
                            true
                        }
                        Key::Up if n > 0 => {
                            st.emoji_picker.selected_idx = st
                                .emoji_picker
                                .selected_idx
                                .saturating_sub(GRID_COLS);
                            true
                        }
                        Key::Tab if st.emoji_search_edit.text.is_empty() => {
                            let idx = EmojiCategory::ALL
                                .iter()
                                .position(|&c| c == st.emoji_picker.category)
                                .unwrap_or(0);
                            let len = EmojiCategory::ALL.len();
                            let next_idx = if ev.mods.shift {
                                (idx + len - 1) % len
                            } else {
                                (idx + 1) % len
                            };
                            st.emoji_picker.category = EmojiCategory::ALL[next_idx];
                            st.emoji_picker.selected_idx = 0;
                            st.emoji_picker.hovered_glyph = None;
                            true
                        }
                        _ => false,
                    }
                }),
        );
    if has_query {
        search_bar = search_bar.child(
            el().key("emoji-search-clear")
                .size(18.0, 18.0)
                .center()
                .radius(pal.radii.micro)
                .hover_fill(pal.bg_mid)
                .help("Clear search")
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.emoji_search_edit.replace_text(String::new());
                    st.emoji_picker.selected_idx = 0;
                    tx.focus("emoji-search-input", false);
                })
                .child(ui_icon(&icons::X, 12.0, pal.fg_muted)),
        );
    }

    let title = match target {
        EmojiPickerTarget::Reaction { .. } => "Add Reaction",
        EmojiPickerTarget::Composer => "Pick Emoji",
    };

    modal_shell("emoji-picker-modal", 436.0, title, pal)
        .child(search_bar)
        .child(cat_bar)
        .child(
            col()
                .w_full()
                .h(268.0)
                .scroll(ScrollSpec::default())
                .child(grid_content)
                .scroll_bar(kit),
        )
        .child(footer)
        .child(spacer().h(0.0))
}
