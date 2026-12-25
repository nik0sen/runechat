// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::modal_shell;

use rune::{
    Color, El, Key, KeyEvent, ScrollSpec, SurfaceFit, Tx, col, el, row, spacer, text, text_input,
};
use rune_kit::{Kit, ScrollBar, Spinner};

use crate::icons::{self, ui_icon};
use crate::state::{
    GifTab, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_BODY, TYPE_SUB,
};


const GIF_QUICK_CATEGORIES: [&str; 9] = [
    "Reactions",
    "Celebrate",
    "Laugh",
    "Thumbs Up",
    "Fire",
    "Mind Blown",
    "Yes",
    "No",
    "Love",
];

pub(super) fn build_gif_picker(s: &UiState, pal: &Palette, kit: &Kit) -> El {
    let tab = s.gif_picker.tab;
    let has_query = !s.gif_search_edit.text.trim().is_empty();

    let mut search_bar = row()
        .w_full()
        .px(10.0)
        .py(7.0)
        .gap(8.0)
        .center_y()
        .radius(pal.radii.control)
        .fill(pal.bg)
        .border(1.0, pal.border_subtle)
        .focus_within_ring(1.0, 0.0, pal.tint(pal.accent, 0.55))
        .child(ui_icon(&icons::SEARCH, 15.0, pal.fg_muted))
        .child(
            text_input(&s.gif_search_edit, TYPE_BODY)
                .key("gif-search-input")
                .single_line()
                .grow(1.0)
                .min_w(0.0)
                .color(pal.fg)
                .placeholder("Search GIFs (celebrate, thumbs up, cat…)", pal.fg_muted)
                .caret(pal.accent, pal.tint(pal.accent, 0.25))
                .on_edit(|st: &mut UiState| &mut st.gif_search_edit)
                .on_input_change(|st: &mut UiState, tx: &mut Tx| {
                    let q = st.gif_search_edit.text.clone();
                    st.schedule_gif_search_debounce(q, tx);
                })
                .on_input_key(|st: &mut UiState, ev: &KeyEvent, tx: &mut Tx| {
                    let len = match st.gif_picker.tab {
                        GifTab::Favorites => st.gif_picker.favorites.len(),
                        GifTab::Trending | GifTab::Search => st.gif_picker.results.len(),
                    };
                    if len == 0 {
                        return false;
                    }
                    match ev.key {
                        Key::Down => {
                            st.gif_picker.selected_idx =
                                (st.gif_picker.selected_idx + 3).min(len - 1);
                            true
                        }
                        Key::Up => {
                            st.gif_picker.selected_idx =
                                st.gif_picker.selected_idx.saturating_sub(3);
                            true
                        }
                        Key::Right if st.gif_search_edit.focus == st.gif_search_edit.text.len() => {
                            st.gif_picker.selected_idx = (st.gif_picker.selected_idx + 1) % len;
                            true
                        }
                        Key::Left if st.gif_search_edit.focus == 0 => {
                            st.gif_picker.selected_idx = if st.gif_picker.selected_idx == 0 {
                                len - 1
                            } else {
                                st.gif_picker.selected_idx - 1
                            };
                            true
                        }
                        Key::Enter if ev.mods.ctrl || ev.mods.cmd => {
                            let idx = st.gif_picker.selected_idx.min(len - 1);
                            let picked = match st.gif_picker.tab {
                                GifTab::Favorites => st.gif_picker.favorites.get(idx).cloned(),
                                GifTab::Trending | GifTab::Search => {
                                    st.gif_picker.results.get(idx).cloned()
                                }
                            };
                            if let Some(gif) = picked {
                                st.send_gif(gif, tx);
                            }
                            true
                        }
                        _ => false,
                    }
                })
                .on_submit(|st: &mut UiState, _tx: &mut Tx| {
                    st.gif_picker.debounce_deadline = None;
                    st.gif_picker.pending_debounce_query = None;
                    let q = st.gif_search_edit.text.clone();
                    st.search_gifs(q);
                }),
        );

    if has_query {
        search_bar = search_bar.child(
            el().size(22.0, 22.0)
                .center()
                .radius(pal.radii.micro)
                .hover_fill(pal.bg_mid)
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.gif_search_edit.replace_text(String::new());
                    st.search_gifs(String::new());
                    tx.focus("gif-search-input", false);
                })
                .child(ui_icon(&icons::X, 13.0, pal.fg_muted)),
        );
    }

    search_bar = search_bar.child(
        el().px(9.0)
            .py(4.0)
            .radius(pal.radii.micro)
            .fill(pal.accent)
            .hover_fill(pal.yellow)
            .on_press(|st: &mut UiState| {
                let q = st.gif_search_edit.text.clone();
                st.search_gifs(q);
            })
            .child(text("Search").font(TYPE_BADGE).color(pal.on_accent())),
    );

    // Quick category + Favorites strip
    let mut cats = row().w_full().flex_wrap().gap(5.0).center_y();
    let trending_active = tab == GifTab::Trending;
    cats = cats.child(
        row()
            .px(8.0)
            .py(4.0)
            .gap(4.0)
            .center_y()
            .radius(pal.radii.pill)
            .fill(if trending_active {
                pal.tint(pal.accent, 0.18)
            } else {
                pal.bg_mid
            })
            .hover_fill(pal.bg_elevated)
            .border(
                1.0,
                if trending_active {
                    pal.accent
                } else {
                    pal.border_subtle
                },
            )
            .on_press(|st: &mut UiState| {
                st.gif_search_edit.replace_text(String::new());
                st.search_gifs(String::new());
            })
            .child(ui_icon(
                &icons::FLAME,
                11.0,
                if trending_active { pal.accent } else { pal.fg_muted },
            ))
            .child(
                text("Trending")
                    .font(TYPE_BADGE)
                    .color(if trending_active { pal.accent } else { pal.fg_mid }),
            ),
    );

    let fav_active = tab == GifTab::Favorites;
    let fav_count = s.gif_picker.favorites.len();
    cats = cats.child(
        row()
            .px(8.0)
            .py(4.0)
            .gap(4.0)
            .center_y()
            .radius(pal.radii.pill)
            .fill(if fav_active {
                pal.tint(pal.yellow, 0.18)
            } else {
                pal.bg_mid
            })
            .hover_fill(pal.bg_elevated)
            .border(
                1.0,
                if fav_active {
                    pal.yellow
                } else {
                    pal.border_subtle
                },
            )
            .on_press(|st: &mut UiState| {
                st.gif_picker.tab = GifTab::Favorites;
                st.gif_picker.selected_idx = 0;
                st.gif_picker.error = None;
                st.clear_gif_previews();
                st.queue_gif_previews();
            })
            .child(ui_icon(
                if fav_active {
                    &icons::STAR_FILLED
                } else {
                    &icons::STAR
                },
                11.0,
                if fav_active { pal.yellow } else { pal.fg_muted },
            ))
            .child(
                text(if fav_count > 0 {
                    format!("Favorites ({fav_count})")
                } else {
                    "Favorites".to_owned()
                })
                .font(TYPE_BADGE)
                .color(if fav_active { pal.yellow } else { pal.fg_mid }),
            ),
    );

    for cat in GIF_QUICK_CATEGORIES {
        let is_cat = tab == GifTab::Search && s.gif_picker.query.eq_ignore_ascii_case(cat);
        let q_cat = cat.to_owned();
        cats = cats.child(
            el().px(8.0)
                .py(4.0)
                .radius(pal.radii.pill)
                .fill(if is_cat {
                    pal.tint(pal.accent2, 0.18)
                } else {
                    pal.bg_mid
                })
                .hover_fill(pal.bg_elevated)
                .border(
                    1.0,
                    if is_cat {
                        pal.accent2
                    } else {
                        pal.border_subtle
                    },
                )
                .on_press(move |st: &mut UiState| {
                    st.gif_search_edit.replace_text(q_cat.clone());
                    st.search_gifs(q_cat.clone());
                })
                .child(
                    text(cat)
                        .font(TYPE_BADGE)
                        .color(if is_cat { pal.accent2 } else { pal.fg_muted }),
                ),
        );
    }

    let items = match tab {
        GifTab::Favorites => &s.gif_picker.favorites,
        GifTab::Trending | GifTab::Search => &s.gif_picker.results,
    };

    let mut body = col()
        .key("gif-grid-scroll")
        .w_full()
        .h(370.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default());

    if s.gif_picker.loading && tab != GifTab::Favorites {
        body = body.child(
            col()
                .w_full()
                .h(260.0)
                .center()
                .gap(10.0)
                .child(Spinner::new().size(22.0).color(pal.accent).build(kit))
                .child(
                    text(if s.gif_picker.query.is_empty() {
                        "Loading trending GIFs…".to_owned()
                    } else {
                        format!("Searching \"{}\"…", s.gif_picker.query)
                    })
                    .font(TYPE_SUB)
                    .color(pal.fg_muted),
                ),
        );
    } else if let Some(err) = &s.gif_picker.error
        && tab != GifTab::Favorites
    {
        let retry_q = s.gif_picker.query.clone();
        body = body.child(
            col()
                .w_full()
                .h(220.0)
                .center()
                .gap(10.0)
                .child(ui_icon(&icons::IMAGE_OFF, 22.0, pal.red))
                .child(text(err).font(TYPE_SUB).color(pal.fg_muted))
                .child(
                    row()
                        .px(10.0)
                        .py(5.0)
                        .gap(5.0)
                        .center_y()
                        .radius(pal.radii.control)
                        .fill(pal.bg_elevated)
                        .hover_fill(pal.border_subtle)
                        .on_press(move |st: &mut UiState| {
                            st.search_gifs(retry_q.clone());
                        })
                        .child(ui_icon(&icons::REFRESH_CW, 12.0, pal.accent))
                        .child(text("Retry").font(TYPE_BADGE).color(pal.accent)),
                ),
        );
    } else if items.is_empty() {
        body = body.child(
            col()
                .w_full()
                .h(220.0)
                .center()
                .gap(8.0)
                .child(ui_icon(
                    if tab == GifTab::Favorites {
                        &icons::STAR
                    } else {
                        &icons::SPARKLES
                    },
                    22.0,
                    pal.fg_muted,
                ))
                .child(
                    text(if tab == GifTab::Favorites {
                        "Star any GIF to save it here for instant access"
                    } else {
                        "No GIFs found — try another search"
                    })
                    .font(TYPE_SUB)
                    .color(pal.fg_muted),
                ),
        );
    } else {
        let sel_idx = s.gif_picker.selected_idx.min(items.len().saturating_sub(1));
        let mut grid = row().w_full().flex_wrap().gap(8.0);
        for (idx, gif) in items.iter().enumerate() {
            let is_fav = s.gif_picker.favorites.iter().any(|f| f.id == gif.id);
            let is_sel = idx == sel_idx;
            let gif_send = gif.clone();
            let gif_fav = gif.clone();
            let preview_img = s
                .gif_previews
                .get(&gif.id)
                .filter(|im| im.error().is_none());

            let mut tile = el()
                .key(format!("gif-tile-{}", gif.id))
                .size(170.0, 114.0)
                .radius(pal.radii.card)
                .clip_corners([pal.radii.card; 4])
                .fill(pal.bg_mid)
                .border(
                    if is_sel { 1.5 } else { 1.0 },
                    if is_sel { pal.accent } else { pal.border_subtle },
                )
                .hover_group()
                .press_scale(0.98)
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    st.send_gif(gif_send.clone(), tx);
                });

            if let Some(im) = preview_img {
                tile = tile.pixels_fit(im.pixels(), SurfaceFit::Fill);
            } else {
                tile = tile.center().child(
                    col()
                        .center()
                        .gap(6.0)
                        .child(Spinner::new().size(14.0).color(pal.fg_muted).build(kit))
                        .child(
                            text(&gif.title)
                                .font(TYPE_BADGE)
                                .color(pal.fg_muted)
                                .truncate(),
                        ),
                );
            }

            // Top-right favorite star button (always visible if favorited, hover-revealed otherwise)
            tile = tile
                .child(
                    el().pin(None, Some(5.0), Some(5.0), None)
                        .size(24.0, 24.0)
                        .center()
                        .radius(12.0)
                        .fill(pal.tint(Color::BLACK, 0.62))
                        .hover_fill(pal.tint(Color::BLACK, 0.85))
                        .group_opacity(if is_fav { 1.0 } else { 0.0 }, 1.0)
                        .on_press(move |st: &mut UiState| {
                            st.toggle_gif_favorite(gif_fav.clone());
                        })
                        .child(ui_icon(
                            if is_fav {
                                &icons::STAR_FILLED
                            } else {
                                &icons::STAR
                            },
                            12.0,
                            if is_fav { pal.yellow } else { Color::WHITE },
                        )),
                )
                .child(
                    el().pin(Some(0.0), None, Some(0.0), Some(0.0))
                        .px(7.0)
                        .py(4.0)
                        .fill(pal.tint(Color::BLACK, 0.68))
                        .group_opacity(0.0, 1.0)
                        .child(
                            text(&gif.title)
                                .font(TYPE_BADGE)
                                .color(Color::WHITE)
                                .truncate(),
                        ),
                );

            grid = grid.child(tile);
        }
        body = body.child(grid);
    }

    modal_shell("gif-picker-modal", 564.0, "GIFs", pal)
        .child(search_bar)
        .child(cats)
        .child(body.scroll_bar(kit))
        .child(
            row()
                .w_full()
                .px(2.0)
                .center_y()
                .child(
                    text("Click or Ctrl+Enter to send · ↑/↓ select · Star favorites · Ctrl+G")
                        .font(TYPE_BADGE)
                        .color(pal.fg_muted),
                )
                .child(spacer())
                .child(text("Tenor").font(TYPE_BADGE).color(pal.fg_muted)),
        )
}

