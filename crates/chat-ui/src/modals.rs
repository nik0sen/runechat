// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use chat_state::MessageKind;
use rune::tok::motion;
use rune::{
    BackdropBlur, Color, Curve, Easing, El, Key, KeyEvent, ScrollSpec, Shadow, SurfaceFit,
    Transition, Tx, col, el, row, spacer, text, text_input,
};
use rune_kit::{Kit, ScrollBar, Spinner};

use crate::icons::{self, checkbox, menu_divider, menu_row, ui_icon};
use crate::sidebar::build_avatar;
use crate::state::{
    ActiveModal, EmojiPickerTarget, GifTab, MemberInspectState, NewChatTab, OrganizeTab,
    RoomInfoSection, SettingsTab, UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_BODY, TYPE_META, TYPE_ROOM, TYPE_SUB, TYPE_TITLE, glass_panel,
    mono_style, ui_style,
};

const EMOJI_CATALOG: [(&str, &str); 72] = [
    ("👍", "thumbsup yes ok like"),
    ("👎", "thumbsdown no dislike"),
    ("❤️", "heart love red"),
    ("🔥", "fire hot lit"),
    ("😂", "joy laugh funny"),
    ("🤣", "rofl laugh"),
    ("😊", "smile happy"),
    ("😍", "heart_eyes love"),
    ("🥰", "smiling_hearts love"),
    ("😎", "sunglasses cool"),
    ("🤔", "thinking hmm"),
    ("🤨", "raised_eyebrow"),
    ("🙄", "rolling_eyes"),
    ("😮", "open_mouth surprised"),
    ("🤯", "exploding_head mindblown"),
    ("😢", "cry sad"),
    ("😭", "sob cry"),
    ("😡", "rage angry mad"),
    ("😱", "scream shocked"),
    ("🥳", "party celebrate"),
    ("😴", "sleep tired"),
    ("🤢", "nauseated sick"),
    ("👀", "eyes look"),
    ("👏", "clap applause"),
    ("🙌", "raised_hands yay"),
    ("🙏", "pray please thanks"),
    ("🤝", "handshake deal"),
    ("💪", "muscle strong"),
    ("👌", "ok_hand"),
    ("✌️", "victory peace"),
    ("👋", "wave hello hi bye"),
    ("🤷", "shrug idk"),
    ("🤦", "facepalm"),
    ("💯", "100 perfect"),
    ("✅", "white_check_mark done yes"),
    ("❌", "x no cancel"),
    ("⚠️", "warning alert"),
    ("❗", "exclamation"),
    ("❓", "question"),
    ("💡", "bulb idea"),
    ("🚀", "rocket launch ship"),
    ("🎉", "tada party celebrate"),
    ("✨", "sparkles magic"),
    ("⭐", "star favorite"),
    ("🏆", "trophy win"),
    ("🎯", "dart target"),
    ("📌", "pushpin pin"),
    ("🔒", "lock secure e2ee"),
    ("🔑", "key"),
    ("📎", "paperclip attach"),
    ("📝", "memo note"),
    ("💻", "laptop code dev"),
    ("🐛", "bug issue"),
    ("🔧", "wrench fix tool"),
    ("⚡", "zap fast lightning"),
    ("☕", "coffee"),
    ("🍕", "pizza food"),
    ("🍺", "beer drink"),
    ("🥂", "champagne cheers"),
    ("🎵", "music note"),
    ("🎤", "microphone voice"),
    ("📸", "camera photo"),
    ("📞", "phone call"),
    ("📍", "pin location map"),
    ("🏠", "house home"),
    ("✈️", "airplane travel"),
    ("🚗", "car"),
    ("⏰", "alarm clock time"),
    ("📅", "calendar date"),
    ("💰", "money bag"),
    ("📈", "chart up"),
    ("📉", "chart down"),
];

pub fn build_active_modal(s: &UiState, modal: &ActiveModal, pal: &Palette, kit: &Kit) -> El {
    let is_context_menu = matches!(
        modal,
        ActiveModal::MessageMenu { .. }
            | ActiveModal::RoomMenu { .. }
            | ActiveModal::SpaceMenu { .. }
    );
    let card = match modal {
        ActiveModal::EmojiPicker { target } => build_emoji_picker(s, target, pal, kit),
        ActiveModal::GifPicker => build_gif_picker(s, pal, kit),
        ActiveModal::MessageMenu { room_id, event_id } => {
            build_message_menu(s, room_id, event_id, pal)
        }
        ActiveModal::RoomMenu { room_id } => build_room_menu(s, room_id, pal),
        ActiveModal::ForwardMessage {
            from_room_id,
            event_id,
            preview,
        } => build_forward_modal(s, from_room_id, event_id, preview, pal, kit),
        ActiveModal::EventSource { event_id, json } => build_event_source(event_id, json, pal, kit),
        ActiveModal::EditHistory { room_id, event_id } => {
            build_edit_history(s, room_id, event_id, pal)
        }
        ActiveModal::CreatePoll { room_id } => build_create_poll(s, room_id, pal),
        ActiveModal::NewChat {
            tab,
            preview,
            preview_error,
            busy,
        } => build_new_chat(s, *tab, preview.as_ref(), preview_error.as_deref(), *busy, pal),
        ActiveModal::Settings {
            tab,
            devices,
            loading_devices,
        } => build_settings(s, *tab, devices.as_ref(), *loading_devices, pal, kit),
        ActiveModal::MemberProfile(info) => build_member_profile(s, info, pal),
        ActiveModal::ConfirmLeave { room_id, room_name } => {
            build_confirm_leave(s, room_id, room_name, pal)
        }
        ActiveModal::ManageFolders { tab } => build_organize_modal(s, *tab, pal, kit),
        ActiveModal::EditFolderRooms { tag, name } => {
            build_edit_folder_rooms(s, tag, name, pal, kit)
        }
        ActiveModal::SpaceMenu { space_id } => build_space_menu(s, space_id, pal),
        ActiveModal::EditSpaceRooms { space_id, name } => {
            build_edit_space_rooms(s, space_id, name, pal, kit)
        }
    };

    // Anchor right-click context menus near the pointer (clamped safely inside the viewport)
    if is_context_menu && let Some([ax, ay]) = s.context_anchor {
        let left = (ax).clamp(12.0, (s.window_width - 330.0).max(12.0));
        let top = (ay).clamp(12.0, 320.0);
        return el()
            .key("active-modal-backdrop")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(pal.tint(Color::BLACK, 0.14))
            .transition(Transition::opacity())
            .transition_motion(
                Curve::tween(0.14, Easing::EASE_OUT),
                Curve::tween(0.10, Easing::EASE_IN),
            )
            .raise()
            .on_press(|st: &mut UiState, tx: &mut Tx| st.close_active_modal(tx))
            .child(card.pin(Some(left), Some(top), None, None));
    }

    el().key("active-modal-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(pal.tint(Color::BLACK, 0.62))
        .transition(Transition::opacity())
        .transition_motion(
            Curve::tween(0.16, Easing::EASE_OUT),
            Curve::tween(0.11, Easing::EASE_IN),
        )
        .center()
        .raise()
        .on_press(|st: &mut UiState, tx: &mut Tx| st.close_active_modal(tx))
        .child(card)
}

fn modal_shell(key: &str, width: f32, title: &str, pal: &Palette) -> El {
    let base = col()
        .key(key)
        .w(width)
        .max_h(640.0)
        .padding(14.0)
        .gap(10.0)
        .backdrop_blur(BackdropBlur::new(16.0).saturate(1.25))
        .transition(Transition::scale(0.96).combined(Transition::opacity()))
        .transition_motion(
            Curve::tween(0.15, Easing::EASE_OUT),
            Curve::tween(0.10, Easing::EASE_IN),
        )
        .on_press(|_: &mut UiState| {})
        .child(
            row()
                .w_full()
                .center_y()
                .child(text(title).font(TYPE_TITLE).color(pal.fg))
                .child(spacer())
                .child(
                    el().size(28.0, 28.0)
                        .center()
                        .radius(pal.radii.control)
                        .hover_fill(pal.bg_mid)
                        .press_scale(0.92)
                        .motion(motion::SNAP)
                        .help("Close")
                        .on_press(|st: &mut UiState, tx: &mut Tx| st.close_active_modal(tx))
                        .child(ui_icon(&icons::X, 15.0, pal.fg_muted)),
                ),
        );
    glass_panel(base, pal, pal.radii.panel, pal.tint(pal.bg_sidebar, 0.94)).box_shadow(Shadow {
        x: 0.0,
        y: 16.0,
        blur: 40.0,
        spread: 0.0,
        color: pal.tint(Color::BLACK, 0.55),
        inset: false,
    })
}

fn build_emoji_picker(
    s: &UiState,
    target: &EmojiPickerTarget,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let q = s.emoji_search_edit.text.trim().to_ascii_lowercase();
    let mut grid = row().w_full().flex_wrap().gap(6.0);
    for &(em, keywords) in &EMOJI_CATALOG {
        if !q.is_empty() && !keywords.contains(&q) && !em.contains(&q) {
            continue;
        }
        let em_s = em.to_owned();
        let target_c = target.clone();
        grid = grid.child(
            el().size(38.0, 38.0)
                .center()
                .radius(pal.radii.control)
                .fill(pal.bg_mid)
                .hover_fill(pal.bg_elevated)
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    st.active_modal = None;
                    match &target_c {
                        EmojiPickerTarget::Reaction { room_id, event_id } => {
                            let own_ev = st
                                .chat
                                .rooms
                                .get(room_id)
                                .and_then(|r| r.projected.iter().find(|m| m.event_id == *event_id))
                                .and_then(|m| {
                                    m.reactions
                                        .iter()
                                        .find(|p| p.key == em_s)
                                        .and_then(|p| p.own_event_id.clone())
                                });
                            st.emit(UiAction::ToggleReaction {
                                room_id: room_id.clone(),
                                target_event_id: event_id.clone(),
                                emoji: em_s.clone(),
                                own_reaction_event_id: own_ev,
                            });
                        }
                        EmojiPickerTarget::Composer => {
                            st.insert_composer_text(&em_s, tx);
                        }
                    }
                })
                .child(text(em).font(ui_style(20.0, 400.0)).color(pal.fg)),
        );
    }

    modal_shell("emoji-picker-modal", 400.0, "Pick Emoji", pal)
        .child(
            el().w_full()
                .px(10.0)
                .py(7.0)
                .radius(pal.radii.control)
                .fill(pal.bg)
                .border(1.0, pal.accent)
                .child(
                    text_input(&s.emoji_search_edit, TYPE_BODY)
                        .key("emoji-search-input")
                        .single_line()
                        .w_full()
                        .color(pal.fg)
                        .placeholder("Search emoji (fire, heart, rocket…)", pal.fg_muted)
                        .caret(pal.accent, pal.tint(pal.accent, 0.25))
                        .on_edit(|st: &mut UiState| &mut st.emoji_search_edit),
                ),
        )
        .child(
            col()
                .w_full()
                .max_h(300.0)
                .scroll(ScrollSpec::default())
                .child(grid)
                .scroll_bar(kit),
        )
}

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

fn build_gif_picker(s: &UiState, pal: &Palette, kit: &Kit) -> El {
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

fn build_message_menu(s: &UiState, room_id: &str, event_id: &str, pal: &Palette) -> El {
    let msg = s
        .chat
        .rooms
        .get(room_id)
        .and_then(|r| r.projected.iter().find(|m| m.event_id == event_id));
    let Some(msg) = msg else {
        return modal_shell("msg-menu-empty", 260.0, "Message", pal);
    };

    let rid = room_id.to_owned();
    let eid = event_id.to_owned();
    let sender = msg.sender_name.clone();
    let preview: String = msg
        .media_caption
        .as_deref()
        .unwrap_or(&msg.body)
        .chars()
        .take(72)
        .collect();
    let copy_text = msg
        .media_caption
        .clone()
        .unwrap_or_else(|| msg.body.clone());
    let link = format!("https://matrix.to/#/{rid}/{eid}");
    let is_pinned = msg.is_pinned;
    let is_own = msg.is_own;
    let is_editable = is_own
        && matches!(
            msg.kind,
            MessageKind::Text | MessageKind::Emote | MessageKind::Notice
        );
    let is_edited = msg.is_edited;
    let edit_src = msg.edit_source.clone();
    let root_id = msg.thread_root.clone().unwrap_or_else(|| eid.clone());

    let mut card = modal_shell("msg-menu-modal", 276.0, "Message Actions", pal)
        .child(menu_row(&icons::REPLY, "Reply", false, pal, {
            let eid = eid.clone();
            let sender = sender.clone();
            let preview = preview.clone();
            move |st, tx| {
                st.active_modal = None;
                st.start_reply(eid.clone(), sender.clone(), preview.clone(), tx);
            }
        }))
        .child(menu_row(&icons::MESSAGE_SQUARE_TEXT, "Open Thread", false, pal, {
            let rid = rid.clone();
            let root = root_id.clone();
            move |st, tx| {
                st.active_modal = None;
                st.open_thread(rid.clone(), root.clone(), tx);
            }
        }))
        .child(menu_row(&icons::SMILE_PLUS, "Add Reaction…", false, pal, {
            let rid = rid.clone();
            let eid = eid.clone();
            move |st, tx| {
                st.open_emoji_picker(
                    EmojiPickerTarget::Reaction {
                        room_id: rid.clone(),
                        event_id: eid.clone(),
                    },
                    tx,
                );
            }
        }))
        .child(menu_row(&icons::FORWARD, "Forward to Room…", false, pal, {
            let rid = rid.clone();
            let eid = eid.clone();
            let preview = preview.clone();
            move |st, tx| {
                st.open_forward_modal(rid.clone(), eid.clone(), preview.clone(), tx);
            }
        }))
        .child(menu_row(
            if is_pinned { &icons::PIN_OFF } else { &icons::PIN },
            if is_pinned { "Unpin Message" } else { "Pin Message" },
            false,
            pal,
            {
                let rid = rid.clone();
                let eid = eid.clone();
                move |st, _| {
                    st.active_modal = None;
                    st.emit(UiAction::TogglePinEvent {
                        room_id: rid.clone(),
                        event_id: eid.clone(),
                        pin: !is_pinned,
                    });
                }
            },
        ));

    if is_editable {
        card = card.child(menu_row(&icons::PENCIL, "Edit Message", false, pal, {
            let eid = eid.clone();
            let src = edit_src.clone();
            move |st, tx| {
                st.close_active_modal(tx);
                st.start_edit(eid.clone(), src.clone(), tx);
            }
        }));
    }

    if is_edited {
        card = card.child(menu_row(&icons::HISTORY, "View Edit History", false, pal, {
            let rid = rid.clone();
            let eid = eid.clone();
            move |st, _| {
                st.active_modal = Some(ActiveModal::EditHistory {
                    room_id: rid.clone(),
                    event_id: eid.clone(),
                });
            }
        }));
    }

    card = card
        .child(menu_divider(pal))
        .child(menu_row(&icons::COPY, "Copy Text", false, pal, move |st, tx| {
            tx.copy(copy_text.clone());
            st.set_toast("Copied message text");
            st.active_modal = None;
        }))
        .child(menu_row(&icons::LINK, "Copy Matrix Link", false, pal, move |st, tx| {
            tx.copy(link.clone());
            st.set_toast("Copied matrix.to link");
            st.active_modal = None;
        }))
        .child(menu_row(&icons::CODE, "View Event Source", false, pal, {
            let rid = rid.clone();
            let eid = eid.clone();
            move |st, _| {
                let json = st
                    .chat
                    .rooms
                    .get(&rid)
                    .and_then(|r| r.raw_event_json(&eid))
                    .unwrap_or_else(|| "{}".to_owned());
                st.active_modal = Some(ActiveModal::EventSource {
                    event_id: eid.clone(),
                    json,
                });
            }
        }));

    if is_own {
        card = card
            .child(menu_divider(pal))
            .child(menu_row(&icons::TRASH_2, "Delete / Redact", true, pal, move |st, _| {
                st.active_modal = None;
                st.emit(UiAction::RedactEvent {
                    room_id: rid.clone(),
                    event_id: eid.clone(),
                });
            }));
    }

    card
}

fn build_room_menu(s: &UiState, room_id: &str, pal: &Palette) -> El {
    let Some(room) = s.chat.rooms.get(room_id) else {
        return modal_shell("room-menu-empty", 260.0, "Chat", pal);
    };
    let room_bridge_acc = s.chat.bridge_account_for_room(room_id);
    let effective_bridge = room
        .bridge
        .as_ref()
        .or_else(|| room_bridge_acc.as_ref().map(|(b, _)| b));
    let raw_name = room.display_name();
    let clean_name = chat_state::strip_bridge_suffix(&raw_name, effective_bridge).to_owned();
    let rid = room_id.to_owned();
    let is_dm = room.meta.dm_partner().is_some();
    let is_bridged = effective_bridge.is_some();
    let is_fav = room.is_favourite;
    let is_lp = room.is_low_priority;
    let is_muted = room.is_muted;
    let is_unread = room.has_any_unread();

    let (mute_label, unmute_label, info_label, leave_label) = if is_dm {
        ("Mute Chat", "Unmute Chat", "Contact Info & Media", "Close Chat…")
    } else if is_bridged {
        ("Mute Group", "Unmute Group", "Group Info & Media", "Leave Group…")
    } else {
        ("Mute Room", "Unmute Room", "Room Info & Media", "Leave Room…")
    };

    let mut card = modal_shell("room-menu-modal", 272.0, &clean_name, pal);

    // Subtle context subtitle (e.g. "WhatsApp · Work · Direct" vs "Group" vs "Matrix Room")
    let kind_label = match effective_bridge {
        Some(b) => {
            let acc_suffix = room_bridge_acc
                .as_ref()
                .filter(|(_, a)| a.account_count > 1)
                .map(|(_, a)| format!(" · {}", a.label))
                .unwrap_or_default();
            format!(
                "{}{} · {}",
                b.label(),
                acc_suffix,
                if is_dm { "Direct" } else { "Group" }
            )
        }
        None => {
            if is_dm {
                "Direct Message".to_owned()
            } else {
                "Matrix Room".to_owned()
            }
        }
    };
    card = card.child(
        text(kind_label)
            .font(TYPE_META)
            .color(pal.fg_muted)
            .px(10.0),
    );

    // 1. Single mutually exclusive Read / Unread toggle based on current state
    if is_unread {
        let rid_r = rid.clone();
        card = card.child(menu_row(
            &icons::CHECK_CHECK,
            "Mark as Read",
            false,
            pal,
            move |st, tx| {
                st.active_modal = None;
                st.mark_room_read(&rid_r, Some(tx));
            },
        ));
    } else {
        let rid_u = rid.clone();
        card = card.child(menu_row(
            &icons::MAIL_UNREAD,
            "Mark as Unread",
            false,
            pal,
            move |st, tx| {
                st.active_modal = None;
                st.set_room_marked_unread(&rid_u, true, Some(tx));
            },
        ));
    }

    // 2. Notifications & Priority
    card = card
        .child(menu_row(
            if is_muted {
                &icons::BELL
            } else {
                &icons::BELL_OFF
            },
            if is_muted { unmute_label } else { mute_label },
            false,
            pal,
            {
                let rid_m = rid.clone();
                move |st, _| {
                    st.active_modal = None;
                    st.emit(UiAction::ToggleMute {
                        room_id: rid_m.clone(),
                        muted: !is_muted,
                    });
                }
            },
        ))
        .child(menu_row(
            if is_fav {
                &icons::STAR_FILLED
            } else {
                &icons::STAR
            },
            if is_fav {
                "Remove from Favourites"
            } else {
                "Add to Favourites"
            },
            false,
            pal,
            {
                let rid_f = rid.clone();
                move |st, _| {
                    st.active_modal = None;
                    st.emit(UiAction::SetRoomTag {
                        room_id: rid_f.clone(),
                        favourite: !is_fav,
                        low_priority: false,
                    });
                }
            },
        ))
        .child(menu_row(
            if is_lp {
                &icons::ARROW_UP
            } else {
                &icons::ARROW_DOWN
            },
            if is_lp {
                "Remove Low Priority"
            } else {
                "Move to Low Priority"
            },
            false,
            pal,
            {
                let rid_l = rid.clone();
                move |st, _| {
                    st.active_modal = None;
                    st.emit(UiAction::SetRoomTag {
                        room_id: rid_l.clone(),
                        favourite: false,
                        low_priority: !is_lp,
                    });
                }
            },
        ));

    // 3. Inline custom folder chips (Element-compatible)
    if !s.chat.custom_folders.is_empty() {
        let mut fld_chips = row().w_full().flex_wrap().gap(5.0).px(6.0).py(4.0);
        for f in &s.chat.custom_folders {
            let in_fld = room.custom_tags.contains(&f.tag);
            let rid_f = rid.clone();
            let tag_f = f.tag.clone();
            fld_chips = fld_chips.child(
                row()
                    .px(8.0)
                    .py(4.0)
                    .gap(5.0)
                    .center_y()
                    .radius(pal.radii.control)
                    .fill(if in_fld {
                        pal.tint(pal.accent, 0.18)
                    } else {
                        pal.bg_mid
                    })
                    .hover_fill(pal.bg_elevated)
                    .border(
                        1.0,
                        if in_fld {
                            pal.accent
                        } else {
                            pal.border_subtle
                        },
                    )
                    .on_press(move |st: &mut UiState| {
                        st.toggle_room_in_folder(&rid_f, &tag_f);
                    })
                    .child(ui_icon(
                        if in_fld { &icons::CHECK } else { &icons::PLUS },
                        11.0,
                        if in_fld { pal.accent } else { pal.fg_muted },
                    ))
                    .child(
                        text(&f.name)
                            .font(TYPE_BADGE)
                            .color(if in_fld { pal.accent } else { pal.fg_mid }),
                    ),
            );
        }
        card = card
            .child(menu_divider(pal))
            .child(
                text("FOLDERS")
                    .font(TYPE_BADGE)
                    .color(pal.fg_muted)
                    .px(10.0),
            )
            .child(fld_chips);
    }

    // 4. Inspect & Destructive
    card = card
        .child(menu_divider(pal))
        .child(menu_row(&icons::INFO, info_label, false, pal, {
            let rid_i = rid.clone();
            move |st, tx| {
                st.close_active_modal(tx);
                st.select_room(&rid_i, tx);
                st.open_room_info(RoomInfoSection::Overview);
            }
        }))
        .child(menu_divider(pal))
        .child(menu_row(&icons::LOG_OUT, leave_label, true, pal, move |st, _| {
            st.active_modal = Some(ActiveModal::ConfirmLeave {
                room_id: rid.clone(),
                room_name: clean_name.clone(),
            });
        }));

    card
}

fn build_forward_modal(
    s: &UiState,
    from_room_id: &str,
    event_id: &str,
    preview: &str,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let q = s.forward_filter_edit.text.trim().to_ascii_lowercase();
    let mut rooms = s.chat.visible_sidebar_rooms();
    if !q.is_empty() {
        rooms.retain(|r| r.name.to_ascii_lowercase().contains(&q));
    }
    rooms.truncate(20);

    let mut list = col()
        .w_full()
        .max_h(300.0)
        .gap(3.0)
        .scroll(ScrollSpec::default());

    for r in rooms {
        let from_rid = from_room_id.to_owned();
        let eid = event_id.to_owned();
        let to_rid = r.room_id.clone();
        let to_name = r.name.clone();
        list = list.child(
            row()
                .key(format!("fwd-{}", r.room_id))
                .w_full()
                .px(8.0)
                .py(6.0)
                .gap(8.0)
                .center_y()
                .radius(pal.radii.control)
                .hover_fill(pal.bg_mid)
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    st.close_active_modal(tx);
                    st.emit(UiAction::ForwardMessage {
                        from_room_id: from_rid.clone(),
                        event_id: eid.clone(),
                        to_room_id: to_rid.clone(),
                    });
                    st.set_toast_tx(format!("Forwarded to {to_name}"), tx);
                })
                .child(build_avatar(
                    s,
                    r.avatar_mxc.as_deref(),
                    &r.name,
                    &r.room_id,
                    26.0,
                    pal,
                ))
                .child(text(&r.name).font(TYPE_ROOM).color(pal.fg).truncate()),
        );
    }

    modal_shell("forward-modal", 440.0, "Forward Message", pal)
        .child(
            el().w_full()
                .px(9.0)
                .py(6.0)
                .radius(pal.radii.control)
                .fill(pal.bg_mid)
                .child(text(preview).font(TYPE_SUB).color(pal.fg_muted).truncate()),
        )
        .child(
            el().w_full()
                .px(10.0)
                .py(7.0)
                .radius(pal.radii.control)
                .fill(pal.bg)
                .border(1.0, pal.accent)
                .child(
                    text_input(&s.forward_filter_edit, TYPE_BODY)
                        .key("forward-filter-input")
                        .single_line()
                        .w_full()
                        .color(pal.fg)
                        .placeholder("Search target room…", pal.fg_muted)
                        .caret(pal.accent, pal.tint(pal.accent, 0.25))
                        .on_edit(|st: &mut UiState| &mut st.forward_filter_edit),
                ),
        )
        .child(list.scroll_bar(kit))
}

fn build_event_source(event_id: &str, json: &str, pal: &Palette, kit: &Kit) -> El {
    let json_copy = json.to_owned();
    modal_shell("event-source-modal", 620.0, "Event Source (Decrypted JSON)", pal)
        .child(
            row()
                .w_full()
                .center_y()
                .child(text(event_id).font(TYPE_BADGE).color(pal.fg_muted).truncate())
                .child(spacer())
                .child(
                    el().px(9.0)
                        .py(4.0)
                        .radius(pal.radii.control)
                        .fill(pal.accent)
                        .on_press(move |st: &mut UiState, tx: &mut Tx| {
                            tx.copy(json_copy.clone());
                            st.set_toast_tx("Copied event JSON", tx);
                        })
                        .child(text("Copy JSON").font(TYPE_BADGE).color(pal.on_accent())),
                ),
        )
        .child(
            col()
                .w_full()
                .max_h(440.0)
                .padding(10.0)
                .radius(pal.radii.control)
                .fill(pal.bg)
                .border(1.0, pal.border_subtle)
                .scroll(ScrollSpec::default())
                .child(
                    text(json)
                        .font(mono_style(11.0, 450.0))
                        .color(pal.fg_mid)
                        .wrap_anywhere(),
                )
                .scroll_bar(kit),
        )
}

fn build_edit_history(s: &UiState, room_id: &str, event_id: &str, pal: &Palette) -> El {
    let revs = s
        .chat
        .rooms
        .get(room_id)
        .map(|r| r.edit_history_for(event_id))
        .unwrap_or_default();

    let mut list = col()
        .w_full()
        .max_h(360.0)
        .gap(8.0)
        .scroll(ScrollSpec::default());

    for (idx, rev) in revs.iter().enumerate() {
        let tag = if idx == 0 {
            "Original".to_owned()
        } else {
            format!("Edit #{idx}")
        };
        list = list.child(
            col()
                .w_full()
                .padding(9.0)
                .gap(4.0)
                .radius(pal.radii.control)
                .fill(pal.bg_mid)
                .border(1.0, pal.border_subtle)
                .child(
                    row()
                        .w_full()
                        .child(text(tag).font(TYPE_BADGE).color(pal.yellow))
                        .child(spacer())
                        .child(text(&rev.time_label).font(TYPE_BADGE).color(pal.fg_muted)),
                )
                .child(text(&rev.body).font(TYPE_BODY).color(pal.fg).wrap_anywhere()),
        );
    }

    modal_shell("edit-history-modal", 460.0, "Edit History", pal).child(list)
}

fn build_create_poll(s: &UiState, room_id: &str, pal: &Palette) -> El {
    let rid = room_id.to_owned();
    modal_shell("create-poll-modal", 440.0, "Create Poll", pal)
        .child(labeled_input(
            "Question",
            "poll-question-input",
            &s.poll_question_edit,
            "What should we do?",
            pal,
            |st| &mut st.poll_question_edit,
        ))
        .child(labeled_input(
            "Option 1",
            "poll-opt1-input",
            &s.poll_opt1_edit,
            "First choice",
            pal,
            |st| &mut st.poll_opt1_edit,
        ))
        .child(labeled_input(
            "Option 2",
            "poll-opt2-input",
            &s.poll_opt2_edit,
            "Second choice",
            pal,
            |st| &mut st.poll_opt2_edit,
        ))
        .child(labeled_input(
            "Option 3 (optional)",
            "poll-opt3-input",
            &s.poll_opt3_edit,
            "Third choice",
            pal,
            |st| &mut st.poll_opt3_edit,
        ))
        .child(labeled_input(
            "Option 4 (optional)",
            "poll-opt4-input",
            &s.poll_opt4_edit,
            "Fourth choice",
            pal,
            |st| &mut st.poll_opt4_edit,
        ))
        .child(
            row()
                .w_full()
                .child(spacer())
                .child(
                    el().px(14.0)
                        .py(8.0)
                        .radius(pal.radii.control)
                        .fill(pal.accent)
                        .on_press(move |st: &mut UiState| {
                            let q = st.poll_question_edit.text.trim().to_owned();
                            let answers: Vec<String> = [
                                st.poll_opt1_edit.text.trim(),
                                st.poll_opt2_edit.text.trim(),
                                st.poll_opt3_edit.text.trim(),
                                st.poll_opt4_edit.text.trim(),
                            ]
                            .into_iter()
                            .filter(|x| !x.is_empty())
                            .map(str::to_owned)
                            .collect();
                            if q.is_empty() || answers.len() < 2 {
                                st.set_toast("Enter a question and at least 2 options");
                                return;
                            }
                            st.active_modal = None;
                            st.emit(UiAction::SendPoll {
                                room_id: rid.clone(),
                                question: q,
                                answers,
                            });
                        })
                        .child(
                            text("Send Poll")
                                .font(ui_style(12.5, 700.0))
                                .color(pal.on_accent()),
                        ),
                ),
        )
}

fn build_new_chat(
    s: &UiState,
    tab: NewChatTab,
    preview: Option<&gomuks_client::RoomSummaryResponse>,
    preview_error: Option<&str>,
    busy: bool,
    pal: &Palette,
) -> El {
    let tabs = row()
        .gap(6.0)
        .child(tab_chip(
            "Direct Message",
            tab == NewChatTab::DirectMessage,
            pal,
            |st| {
                if let Some(ActiveModal::NewChat { tab, .. }) = &mut st.active_modal {
                    *tab = NewChatTab::DirectMessage;
                }
            },
        ))
        .child(tab_chip(
            "Create Room",
            tab == NewChatTab::CreateRoom,
            pal,
            |st| {
                if let Some(ActiveModal::NewChat { tab, .. }) = &mut st.active_modal {
                    *tab = NewChatTab::CreateRoom;
                }
            },
        ))
        .child(tab_chip("Join Room", tab == NewChatTab::JoinRoom, pal, |st| {
            if let Some(ActiveModal::NewChat { tab, .. }) = &mut st.active_modal {
                *tab = NewChatTab::JoinRoom;
            }
        }));

    let mut card = modal_shell("new-chat-modal", 460.0, "New Chat / Join Room", pal).child(tabs);

    match tab {
        NewChatTab::DirectMessage => {
            card = card
                .child(labeled_input(
                    "Matrix User ID",
                    "new-chat-input",
                    &s.new_chat_target_edit,
                    "@user:matrix.org",
                    pal,
                    |st| &mut st.new_chat_target_edit,
                ))
                .child(
                    text("Starts an encrypted direct message room. For WhatsApp contacts, use !wa pm <phone> in WhatsApp bridge bot.")
                        .font(TYPE_SUB)
                        .color(pal.fg_muted)
                        .wrap(),
                )
                .child(
                    row().w_full().child(spacer()).child(
                        el().px(14.0)
                            .py(8.0)
                            .radius(pal.radii.control)
                            .fill(pal.accent)
                            .on_press(move |st: &mut UiState, tx: &mut Tx| {
                                if busy {
                                    return;
                                }
                                let target = st.new_chat_target_edit.text.trim().to_owned();
                                if !target.starts_with('@') {
                                    st.set_toast_tx("Enter a full Matrix ID (@user:server)", tx);
                                    return;
                                }
                                st.close_active_modal(tx);
                                if let Some(existing) = st.chat.find_existing_dm_room(&target) {
                                    st.select_room(&existing, tx);
                                } else {
                                    st.emit(UiAction::CreateRoom {
                                        name: None,
                                        topic: None,
                                        invite: vec![target],
                                        is_direct: true,
                                        encrypted: true,
                                    });
                                }
                            })
                            .child(
                                text("Start DM")
                                    .font(ui_style(12.5, 700.0))
                                    .color(pal.on_accent()),
                            ),
                    ),
                );
        }
        NewChatTab::CreateRoom => {
            let enc = s.new_room_encrypted;
            card = card
                .child(labeled_input(
                    "Room Name",
                    "new-chat-input",
                    &s.new_room_name_edit,
                    "Engineering",
                    pal,
                    |st| &mut st.new_room_name_edit,
                ))
                .child(labeled_input(
                    "Topic (optional)",
                    "new-room-topic-input",
                    &s.new_room_topic_edit,
                    "Daily sync & releases",
                    pal,
                    |st| &mut st.new_room_topic_edit,
                ))
                .child(labeled_input(
                    "Invite MXIDs (comma separated, optional)",
                    "new-room-invite-input",
                    &s.new_chat_target_edit,
                    "@alice:server, @bob:server",
                    pal,
                    |st| &mut st.new_chat_target_edit,
                ))
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(
                            row()
                                .px(9.0)
                                .py(5.0)
                                .gap(5.0)
                                .center_y()
                                .radius(pal.radii.control)
                                .fill(if enc {
                                    pal.tint(pal.green, 0.16)
                                } else {
                                    pal.bg_mid
                                })
                                .hover_fill(pal.bg_elevated)
                                .border(
                                    1.0,
                                    if enc {
                                        pal.tint(pal.green, 0.5)
                                    } else {
                                        pal.border_subtle
                                    },
                                )
                                .on_press(|st: &mut UiState| {
                                    st.new_room_encrypted = !st.new_room_encrypted;
                                })
                                .child(ui_icon(
                                    if enc { &icons::LOCK } else { &icons::LOCK_OPEN },
                                    13.0,
                                    if enc { pal.green } else { pal.fg_muted },
                                ))
                                .child(
                                    text(if enc {
                                        "End-to-end encrypted: ON"
                                    } else {
                                        "End-to-end encrypted: OFF"
                                    })
                                    .font(TYPE_BADGE)
                                    .color(if enc { pal.green } else { pal.fg_muted }),
                                ),
                        )
                        .child(spacer())
                        .child(
                            el().px(14.0)
                                .py(8.0)
                                .radius(pal.radii.control)
                                .fill(pal.accent)
                                .on_press(|st: &mut UiState| {
                                    let name = st.new_room_name_edit.text.trim().to_owned();
                                    if name.is_empty() {
                                        st.set_toast("Enter a room name");
                                        return;
                                    }
                                    let topic = st.new_room_topic_edit.text.trim().to_owned();
                                    let invites: Vec<String> = st
                                        .new_chat_target_edit
                                        .text
                                        .split(',')
                                        .map(|x| x.trim().to_owned())
                                        .filter(|x| x.starts_with('@'))
                                        .collect();
                                    let encrypted = st.new_room_encrypted;
                                    st.active_modal = None;
                                    st.emit(UiAction::CreateRoom {
                                        name: Some(name),
                                        topic: (!topic.is_empty()).then_some(topic),
                                        invite: invites,
                                        is_direct: false,
                                        encrypted,
                                    });
                                })
                                .child(
                                    text("Create Room")
                                        .font(ui_style(12.5, 700.0))
                                        .color(pal.on_accent()),
                                ),
                        ),
                );
        }
        NewChatTab::JoinRoom => {
            card = card.child(labeled_input(
                "Room Alias or ID",
                "new-chat-input",
                &s.new_chat_target_edit,
                "#room:matrix.org or !roomid:server",
                pal,
                |st| &mut st.new_chat_target_edit,
            ));
            if let Some(p) = preview {
                card = card.child(
                    col()
                        .w_full()
                        .padding(10.0)
                        .gap(4.0)
                        .radius(pal.radii.card)
                        .fill(pal.bg_mid)
                        .border(1.0, pal.green)
                        .child(
                            text(p.name.as_deref().unwrap_or(&p.room_id))
                                .font(TYPE_ROOM)
                                .color(pal.fg),
                        )
                        .child(
                            text(format!(
                                "{} members{}",
                                p.num_joined_members,
                                p.topic
                                    .as_deref()
                                    .filter(|t| !t.is_empty())
                                    .map(|t| format!(" · {t}"))
                                    .unwrap_or_default()
                            ))
                            .font(TYPE_SUB)
                            .color(pal.fg_muted)
                            .wrap(),
                        ),
                );
            }
            if let Some(err) = preview_error {
                card = card.child(text(err).font(TYPE_META).color(pal.red).wrap());
            }
            card = card.child(
                row()
                    .w_full()
                    .gap(8.0)
                    .child(spacer())
                    .child(
                        el().px(12.0)
                            .py(8.0)
                            .radius(pal.radii.control)
                            .fill(pal.bg_mid)
                            .hover_fill(pal.bg_elevated)
                            .on_press(|st: &mut UiState| {
                                let target = st.new_chat_target_edit.text.trim().to_owned();
                                if !target.is_empty() {
                                    st.emit(UiAction::PreviewRoom {
                                        room_id_or_alias: target,
                                    });
                                }
                            })
                            .child(text("Preview").font(TYPE_META).color(pal.fg_mid)),
                    )
                    .child(
                        el().px(14.0)
                            .py(8.0)
                            .radius(pal.radii.control)
                            .fill(pal.accent)
                            .on_press(|st: &mut UiState| {
                                let target = st.new_chat_target_edit.text.trim().to_owned();
                                if !target.is_empty() {
                                    st.active_modal = None;
                                    st.emit(UiAction::JoinRoom {
                                        room_id: target,
                                        from_invite: false,
                                    });
                                }
                            })
                            .child(
                                text("Join Room")
                                    .font(ui_style(12.5, 700.0))
                                    .color(pal.on_accent()),
                            ),
                    ),
            );
        }
    }

    card
}

fn build_settings(
    s: &UiState,
    tab: SettingsTab,
    devices: Option<&gomuks_client::GetOwnDevicesResponse>,
    loading_devices: bool,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let tabs = row()
        .gap(6.0)
        .child(tab_chip("Account", tab == SettingsTab::Account, pal, |st| {
            if let Some(ActiveModal::Settings { tab, .. }) = &mut st.active_modal {
                *tab = SettingsTab::Account;
            }
        }))
        .child(tab_chip(
            "Security & Devices",
            tab == SettingsTab::Security,
            pal,
            |st| {
                if let Some(ActiveModal::Settings { tab, .. }) = &mut st.active_modal {
                    *tab = SettingsTab::Security;
                }
            },
        ))
        .child(tab_chip(
            "Preferences",
            tab == SettingsTab::Preferences,
            pal,
            |st| {
                if let Some(ActiveModal::Settings { tab, .. }) = &mut st.active_modal {
                    *tab = SettingsTab::Preferences;
                }
            },
        ));

    let mut card = modal_shell("settings-modal", 540.0, "RuneChat Settings", pal).child(tabs);

    match tab {
        SettingsTab::Account => {
            let cs = &s.chat.client_state;
            card = card
                .child(
                    col()
                        .w_full()
                        .padding(10.0)
                        .gap(5.0)
                        .radius(pal.radii.card)
                        .fill(pal.bg_mid)
                        .child(kv_row("Matrix ID", &cs.user_id, pal))
                        .child(kv_row("Homeserver", &cs.homeserver_url, pal))
                        .child(kv_row("Device ID", &cs.device_id, pal))
                        .child(kv_row(
                            "Sync Status",
                            &format!(
                                "{} · {} rooms loaded",
                                if s.chat.sync_status.kind.is_empty() {
                                    "ok"
                                } else {
                                    &s.chat.sync_status.kind
                                },
                                s.chat.rooms.len()
                            ),
                            pal,
                        )),
                )
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .items_end()
                        .child(
                            el().grow(1.0).min_w(0.0).child(labeled_input(
                                "Display Name",
                                "profile-name-input",
                                &s.profile_name_edit,
                                "Your name",
                                pal,
                                |st| &mut st.profile_name_edit,
                            )),
                        )
                        .child(
                            el().px(12.0)
                                .py(8.0)
                                .radius(pal.radii.control)
                                .fill(pal.accent)
                                .on_press(|st: &mut UiState| {
                                    let name = st.profile_name_edit.text.trim().to_owned();
                                    if !name.is_empty() {
                                        st.emit(UiAction::SetDisplayName { name });
                                    }
                                })
                                .child(
                                    text("Save")
                                        .font(TYPE_BADGE)
                                        .color(pal.on_accent()),
                                ),
                        ),
                )
                .child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .child(action_pill("Resume Sync", pal.green, pal, |st| {
                            st.emit(UiAction::ResumeSync)
                        }))
                        .child(action_pill("Pause Sync", pal.yellow, pal, |st| {
                            st.emit(UiAction::PauseSync)
                        }))
                        .child(action_pill("Reset Network", pal.blue, pal, |st| {
                            st.emit(UiAction::ResetNetwork)
                        }))
                        .child(spacer())
                        .child(action_pill("Log Out", pal.red, pal, |st| {
                            st.active_modal = None;
                            st.emit(UiAction::Logout);
                        })),
                );
        }
        SettingsTab::Security => {
            let mut list = col()
                .w_full()
                .max_h(340.0)
                .gap(6.0)
                .scroll(ScrollSpec::default());
            if loading_devices {
                list = list.child(text("Loading devices…").font(TYPE_META).color(pal.fg_muted));
            } else if let Some(d) = devices {
                for dev in &d.devices {
                    let is_curr = dev.device_id == s.chat.client_state.device_id;
                    let name = dev
                        .display_name
                        .as_deref()
                        .filter(|x| !x.is_empty())
                        .unwrap_or(&dev.device_id);
                    list = list.child(
                        row()
                            .w_full()
                            .px(10.0)
                            .py(7.0)
                            .gap(8.0)
                            .center_y()
                            .radius(pal.radii.control)
                            .fill(pal.bg_mid)
                            .border(
                                1.0,
                                if is_curr {
                                    pal.green
                                } else {
                                    pal.border_subtle
                                },
                            )
                            .child(
                                col()
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .gap(1.0)
                                    .child(text(name).font(TYPE_ROOM).color(pal.fg).truncate())
                                    .child(
                                        text(format!(
                                            "{}{}",
                                            dev.device_id,
                                            dev.last_seen_ip
                                                .as_deref()
                                                .map(|ip| format!(" · {ip}"))
                                                .unwrap_or_default()
                                        ))
                                        .font(TYPE_BADGE)
                                        .color(pal.fg_muted),
                                    ),
                            )
                            .child(
                                text(if is_curr { "This device" } else { "Signed in" })
                                    .font(TYPE_BADGE)
                                    .color(if is_curr { pal.green } else { pal.fg_muted }),
                            ),
                    );
                }
            }
            card = card
                .child(
                    row()
                        .gap(6.0)
                        .center_y()
                        .child(ui_icon(
                            &icons::SHIELD_CHECK,
                            15.0,
                            if s.chat.client_state.is_verified {
                                pal.green
                            } else {
                                pal.orange
                            },
                        ))
                        .child(
                            text(if s.chat.client_state.is_verified {
                                "Device verified with cross-signing & SSSS key backup active"
                            } else {
                                "Device not verified"
                            })
                            .font(TYPE_META)
                            .color(if s.chat.client_state.is_verified {
                                pal.green
                            } else {
                                pal.orange
                            }),
                        ),
                )
                .child(list.scroll_bar(kit));
        }
        SettingsTab::Preferences => {
            let compact = s.chat.compact_mode;
            let show_state = s.chat.show_state_events;
            let notifs = s.chat.notifications_enabled;
            let cur_sort = s.chat.sidebar_sort;
            let mut sort_pills = row().gap(6.0);
            for ord in [
                chat_state::SidebarSortOrder::UnreadFirst,
                chat_state::SidebarSortOrder::RecentActivity,
                chat_state::SidebarSortOrder::Alphabetical,
            ] {
                let active = cur_sort == ord;
                sort_pills = sort_pills.child(
                    el().px(9.0)
                        .py(5.0)
                        .radius(pal.radii.control)
                        .fill(if active {
                            pal.tint(pal.accent, 0.2)
                        } else {
                            pal.bg_elevated
                        })
                        .hover_fill(pal.bg_elevated)
                        .border(
                            1.0,
                            if active {
                                pal.accent
                            } else {
                                pal.border_subtle
                            },
                        )
                        .on_press(move |st: &mut UiState, tx: &mut Tx| {
                            st.set_sidebar_sort(ord, Some(tx));
                        })
                        .child(
                            text(ord.label())
                                .font(TYPE_META)
                                .color(if active { pal.accent } else { pal.fg_mid }),
                        ),
                );
            }
            card = card
                .child(
                    col()
                        .w_full()
                        .padding(10.0)
                        .gap(8.0)
                        .radius(pal.radii.card)
                        .fill(pal.bg_mid)
                        .border(1.0, pal.border_subtle)
                        .child(
                            text("Chat list sort order")
                                .font(ui_style(13.0, 600.0))
                                .color(pal.fg),
                        )
                        .child(
                            text("Choose how conversations are ordered inside each folder")
                                .font(TYPE_SUB)
                                .color(pal.fg_muted),
                        )
                        .child(sort_pills),
                )
                .child(toggle_row(
                    "Compact timeline density",
                    "Tighter message spacing and smaller avatars",
                    compact,
                    pal,
                    |st| {
                        st.chat.compact_mode = !st.chat.compact_mode;
                        st.timeline_key_ver = st.timeline_key_ver.wrapping_add(1);
                        let payload = st.chat.build_runechat_preferences_payload();
                        st.emit(UiAction::SaveRunechatPrefs { payload });
                    },
                ))
                .child(toggle_row(
                    "Show room state events",
                    "Display room name & topic changes inline",
                    show_state,
                    pal,
                    |st| {
                        st.chat.show_state_events = !st.chat.show_state_events;
                        st.timeline_key_ver = st.timeline_key_ver.wrapping_add(1);
                        let payload = st.chat.build_runechat_preferences_payload();
                        st.emit(UiAction::SaveRunechatPrefs { payload });
                    },
                ))
                .child(toggle_row(
                    "Desktop notifications",
                    "Send Wayland notifications for unfocused rooms",
                    notifs,
                    pal,
                    |st| {
                        st.chat.notifications_enabled = !st.chat.notifications_enabled;
                        let payload = st.chat.build_runechat_preferences_payload();
                        st.emit(UiAction::SaveRunechatPrefs { payload });
                    },
                ))
                .child(
                    col()
                        .w_full()
                        .padding(10.0)
                        .gap(4.0)
                        .radius(pal.radii.card)
                        .fill(pal.bg_mid)
                        .child(text("KEYBOARD SHORTCUTS").font(TYPE_BADGE).color(pal.accent))
                        .child(text("Ctrl+K Quick Switcher · Ctrl+F Search · Ctrl+G GIFs · Ctrl+I Room Info · Ctrl+N New Chat · Ctrl+, Settings · Ctrl+B Sidebar · Ctrl+Shift+M Mute · Alt+↑/↓ Switch Room · Alt+Shift+↑/↓ Next Unread · ↑ Edit Last").font(TYPE_SUB).color(pal.fg_muted).wrap()),
                );
        }
    }

    card
}

fn build_member_profile(s: &UiState, info: &MemberInspectState, pal: &Palette) -> El {
    let uid_dm = info.user_id.clone();
    let uid_kick = info.user_id.clone();
    let uid_ban = info.user_id.clone();
    let rid_kick = info.room_id.clone();
    let rid_ban = info.room_id.clone();

    let mut card = modal_shell("member-profile-modal", 420.0, "User Profile", pal).child(
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(build_avatar(
                s,
                info.avatar_mxc.as_deref(),
                &info.display_name,
                &info.user_id,
                48.0,
                pal,
            ))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(text(&info.display_name).font(TYPE_TITLE).color(pal.fg))
                    .child(text(&info.user_id).font(TYPE_META).color(pal.fg_muted).truncate()),
            ),
    );

    if info.loading {
        card = card.child(
            text("Checking E2EE device keys…")
                .font(TYPE_META)
                .color(pal.fg_muted),
        );
    } else if let Some(enc) = &info.encryption {
        card = card.child(
            col()
                .w_full()
                .padding(9.0)
                .gap(4.0)
                .radius(pal.radii.card)
                .fill(pal.bg_mid)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .child(text("Trust").font(TYPE_META).color(pal.fg_muted))
                        .child(spacer())
                        .child(
                            row()
                                .gap(4.0)
                                .center_y()
                                .child(ui_icon(
                                    &icons::SHIELD_CHECK,
                                    13.0,
                                    if enc.user_trusted {
                                        pal.green
                                    } else {
                                        pal.orange
                                    },
                                ))
                                .child(
                                    text(if enc.user_trusted {
                                        "Verified"
                                    } else {
                                        "Unverified (TOFU)"
                                    })
                                    .font(TYPE_META)
                                    .color(if enc.user_trusted {
                                        pal.green
                                    } else {
                                        pal.fg
                                    }),
                                ),
                        ),
                )
                .child(kv_row("Tracked devices", &enc.devices.len().to_string(), pal)),
        );
    }

    card.child(
        row()
            .w_full()
            .gap(6.0)
            .child(
                el().px(10.0)
                    .py(6.0)
                    .radius(pal.radii.control)
                    .fill(pal.tint(pal.accent, 0.16))
                    .hover_fill(pal.tint(pal.accent, 0.28))
                    .border(1.0, pal.tint(pal.accent, 0.4))
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        st.close_active_modal(tx);
                        if let Some(existing) = st.chat.find_existing_dm_room(&uid_dm) {
                            st.select_room(&existing, tx);
                        } else {
                            st.emit(UiAction::CreateRoom {
                                name: None,
                                topic: None,
                                invite: vec![uid_dm.clone()],
                                is_direct: true,
                                encrypted: true,
                            });
                        }
                    })
                    .child(text("Message (DM)").font(TYPE_BADGE).color(pal.accent)),
            )
            .child(spacer())
            .child(action_pill("Kick", pal.orange, pal, move |st| {
                st.active_modal = None;
                st.emit(UiAction::SetMembership {
                    action: "kick".to_owned(),
                    room_id: rid_kick.clone(),
                    user_id: uid_kick.clone(),
                    reason: String::new(),
                });
            }))
            .child(action_pill("Ban", pal.red, pal, move |st| {
                st.active_modal = None;
                st.emit(UiAction::SetMembership {
                    action: "ban".to_owned(),
                    room_id: rid_ban.clone(),
                    user_id: uid_ban.clone(),
                    reason: String::new(),
                });
            })),
    )
}

fn build_organize_modal(s: &UiState, tab: OrganizeTab, pal: &Palette, kit: &Kit) -> El {
    let tabs = row()
        .gap(6.0)
        .child(
            row()
                .px(10.0)
                .py(5.0)
                .gap(6.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(if tab == OrganizeTab::Folders {
                    pal.tint(pal.accent, 0.16)
                } else {
                    pal.bg_mid
                })
                .hover_fill(pal.bg_elevated)
                .border(
                    1.0,
                    if tab == OrganizeTab::Folders {
                        pal.accent
                    } else {
                        pal.border_subtle
                    },
                )
                .on_press(|st: &mut UiState| {
                    if let Some(ActiveModal::ManageFolders { tab }) = &mut st.active_modal {
                        *tab = OrganizeTab::Folders;
                    }
                })
                .child(ui_icon(
                    &icons::FOLDER,
                    13.0,
                    if tab == OrganizeTab::Folders {
                        pal.accent
                    } else {
                        pal.fg_muted
                    },
                ))
                .child(
                    text(format!("Folders ({})", s.chat.custom_folders.len()))
                        .font(TYPE_BADGE)
                        .color(if tab == OrganizeTab::Folders {
                            pal.accent
                        } else {
                            pal.fg_muted
                        }),
                ),
        )
        .child(
            row()
                .px(10.0)
                .py(5.0)
                .gap(6.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(if tab == OrganizeTab::Spaces {
                    pal.tint(pal.accent, 0.16)
                } else {
                    pal.bg_mid
                })
                .hover_fill(pal.bg_elevated)
                .border(
                    1.0,
                    if tab == OrganizeTab::Spaces {
                        pal.accent
                    } else {
                        pal.border_subtle
                    },
                )
                .on_press(|st: &mut UiState| {
                    if let Some(ActiveModal::ManageFolders { tab }) = &mut st.active_modal {
                        *tab = OrganizeTab::Spaces;
                    }
                })
                .child(ui_icon(
                    &icons::LAYOUT_GRID,
                    13.0,
                    if tab == OrganizeTab::Spaces {
                        pal.accent
                    } else {
                        pal.fg_muted
                    },
                ))
                .child(
                    text(format!("Spaces ({})", s.chat.all_spaces().len()))
                        .font(TYPE_BADGE)
                        .color(if tab == OrganizeTab::Spaces {
                            pal.accent
                        } else {
                            pal.fg_muted
                        }),
                ),
        );

    let mut card = modal_shell("organize-modal", 520.0, "Organize Folders & Spaces", pal).child(tabs);

    match tab {
        OrganizeTab::Folders => {
            card = card
                .child(
                    text("Custom folders sync two-way with Element (im.vector.web.settings + room tags). Create folders like Family, Work, Friends, then add contacts to them.")
                        .font(TYPE_SUB)
                        .color(pal.fg_muted)
                        .wrap(),
                )
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .child(
                            el().grow(1.0)
                                .min_w(0.0)
                                .px(10.0)
                                .py(7.0)
                                .radius(pal.radii.control)
                                .fill(pal.bg)
                                .border(1.0, pal.accent)
                                .child(
                                    text_input(&s.folder_name_edit, TYPE_BODY)
                                        .key("new-folder-name-input")
                                        .single_line()
                                        .w_full()
                                        .color(pal.fg)
                                        .placeholder("New folder name (e.g. Family, Work)…", pal.fg_muted)
                                        .caret(pal.accent, pal.tint(pal.accent, 0.25))
                                        .on_edit(|st: &mut UiState| &mut st.folder_name_edit)
                                        .on_submit(|st: &mut UiState, _tx: &mut Tx| {
                                            let name = st.folder_name_edit.text.clone();
                                            st.create_custom_folder(name);
                                            st.folder_name_edit.replace_text(String::new());
                                        }),
                                ),
                        )
                        .child(
                            el().px(14.0)
                                .py(7.0)
                                .radius(pal.radii.control)
                                .fill(pal.accent)
                                .on_press(|st: &mut UiState| {
                                    let name = st.folder_name_edit.text.clone();
                                    st.create_custom_folder(name);
                                    st.folder_name_edit.replace_text(String::new());
                                })
                                .child(
                                    text("Create")
                                        .font(ui_style(12.5, 700.0))
                                        .color(pal.on_accent()),
                                ),
                        ),
                );

            let mut list = col()
                .w_full()
                .max_h(320.0)
                .gap(6.0)
                .scroll(ScrollSpec::default());

            if s.chat.custom_folders.is_empty() {
                list = list.child(
                    el().w_full()
                        .py(18.0)
                        .center()
                        .child(text("No custom folders yet").font(TYPE_SUB).color(pal.fg_muted)),
                );
            }

            for f in &s.chat.custom_folders {
                let count = s
                    .chat
                    .rooms
                    .values()
                    .filter(|r| r.custom_tags.contains(&f.tag))
                    .count();
                let tag_rooms = f.tag.clone();
                let name_rooms = f.name.clone();
                let tag_up = f.tag.clone();
                let tag_dn = f.tag.clone();
                let tag_del = f.tag.clone();
                list = list.child(
                    row()
                        .key(format!("org-fld-{}", f.tag))
                        .w_full()
                        .px(10.0)
                        .py(8.0)
                        .gap(6.0)
                        .center_y()
                        .radius(pal.radii.card)
                        .fill(pal.bg_mid)
                        .border(1.0, pal.border_subtle)
                        .child(ui_icon(&icons::FOLDER, 15.0, pal.accent2))
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .child(text(&f.name).font(TYPE_ROOM).color(pal.fg).truncate())
                                .child(
                                    text(format!(
                                        "{count} contact{}",
                                        if count == 1 { "" } else { "s" }
                                    ))
                                    .font(TYPE_BADGE)
                                    .color(pal.fg_muted),
                                ),
                        )
                        .child(
                            el().px(9.0)
                                .py(4.5)
                                .radius(pal.radii.control)
                                .fill(pal.tint(pal.accent, 0.16))
                                .hover_fill(pal.tint(pal.accent, 0.28))
                                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                                    st.folder_name_edit.replace_text(name_rooms.clone());
                                    st.folder_room_filter_edit.replace_text(String::new());
                                    st.active_modal = Some(ActiveModal::EditFolderRooms {
                                        tag: tag_rooms.clone(),
                                        name: name_rooms.clone(),
                                    });
                                    tx.focus("folder-room-filter-input", false);
                                })
                                .child(text("Contacts").font(TYPE_BADGE).color(pal.accent)),
                        )
                        .child(
                            el().size(24.0, 24.0)
                                .center()
                                .radius(pal.radii.control)
                                .fill(pal.bg_elevated)
                                .hover_fill(pal.border_subtle)
                                .on_press(move |st: &mut UiState| {
                                    st.move_custom_folder(&tag_up, -1);
                                })
                                .child(ui_icon(&icons::CHEVRON_UP, 14.0, pal.fg_mid)),
                        )
                        .child(
                            el().size(24.0, 24.0)
                                .center()
                                .radius(pal.radii.control)
                                .fill(pal.bg_elevated)
                                .hover_fill(pal.border_subtle)
                                .on_press(move |st: &mut UiState| {
                                    st.move_custom_folder(&tag_dn, 1);
                                })
                                .child(ui_icon(&icons::CHEVRON_DOWN, 14.0, pal.fg_mid)),
                        )
                        .child(
                            el().size(24.0, 24.0)
                                .center()
                                .radius(pal.radii.control)
                                .fill(pal.tint(pal.red, 0.14))
                                .hover_fill(pal.tint(pal.red, 0.26))
                                .on_press(move |st: &mut UiState| {
                                    st.delete_custom_folder(&tag_del);
                                })
                                .child(ui_icon(&icons::TRASH_2, 13.0, pal.red)),
                        ),
                );
            }
            card = card.child(list.scroll_bar(kit));
        }
        OrganizeTab::Spaces => {
            card = card
                .child(
                    text("Create new Matrix Spaces, hide spaces you don't want on the left rail, manage rooms inside a Space, or leave unwanted Spaces.")
                        .font(TYPE_SUB)
                        .color(pal.fg_muted)
                        .wrap(),
                )
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .child(
                            el().grow(1.0)
                                .min_w(0.0)
                                .px(10.0)
                                .py(7.0)
                                .radius(pal.radii.control)
                                .fill(pal.bg)
                                .border(1.0, pal.accent)
                                .child(
                                    text_input(&s.new_space_name_edit, TYPE_BODY)
                                        .key("new-space-name-input")
                                        .single_line()
                                        .w_full()
                                        .color(pal.fg)
                                        .placeholder("Create new Matrix Space…", pal.fg_muted)
                                        .caret(pal.accent, pal.tint(pal.accent, 0.25))
                                        .on_edit(|st: &mut UiState| &mut st.new_space_name_edit)
                                        .on_submit(|st: &mut UiState, _tx: &mut Tx| {
                                            let name =
                                                st.new_space_name_edit.text.trim().to_owned();
                                            if !name.is_empty() {
                                                st.new_space_name_edit.replace_text(String::new());
                                                st.emit(UiAction::CreateSpace {
                                                    name,
                                                    topic: None,
                                                });
                                            }
                                        }),
                                ),
                        )
                        .child(
                            el().px(14.0)
                                .py(7.0)
                                .radius(pal.radii.control)
                                .fill(pal.accent)
                                .on_press(|st: &mut UiState| {
                                    let name = st.new_space_name_edit.text.trim().to_owned();
                                    if !name.is_empty() {
                                        st.new_space_name_edit.replace_text(String::new());
                                        st.emit(UiAction::CreateSpace { name, topic: None });
                                    }
                                })
                                .child(
                                    text("Create Space")
                                        .font(ui_style(12.5, 700.0))
                                        .color(pal.on_accent()),
                                ),
                        ),
                );

            let mut list = col()
                .w_full()
                .max_h(320.0)
                .gap(6.0)
                .scroll(ScrollSpec::default());

            for sp in s.chat.all_spaces() {
                let hidden = s.chat.hidden_spaces.contains(&sp.room_id);
                let child_count = s.chat.space_descendants(&sp.room_id).len();
                let sid_hide = sp.room_id.clone();
                let sid_rooms = sp.room_id.clone();
                let sname_rooms = sp.name.clone();
                let sid_leave = sp.room_id.clone();
                let sname_leave = sp.name.clone();
                list = list.child(
                    row()
                        .key(format!("org-sp-{}", sp.room_id))
                        .w_full()
                        .px(10.0)
                        .py(8.0)
                        .gap(6.0)
                        .center_y()
                        .radius(pal.radii.card)
                        .fill(pal.bg_mid)
                        .border(1.0, pal.border_subtle)
                        .child(build_avatar(
                            s,
                            sp.avatar_mxc.as_deref(),
                            &sp.name,
                            &sp.room_id,
                            28.0,
                            pal,
                        ))
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .child(text(&sp.name).font(TYPE_ROOM).color(if hidden { pal.fg_muted } else { pal.fg }).truncate())
                                .child(
                                    text(format!(
                                        "{child_count} rooms{}",
                                        if hidden { " · Hidden from rail" } else { "" }
                                    ))
                                    .font(TYPE_BADGE)
                                    .color(pal.fg_muted),
                                ),
                        )
                        .child(
                            el().px(10.0)
                                .py(6.0)
                                .radius(pal.radii.control)
                                .fill(pal.tint(pal.accent, 0.16))
                                .hover_fill(pal.tint(pal.accent, 0.28))
                                .border(1.0, pal.tint(pal.accent, 0.4))
                                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                                    st.folder_room_filter_edit.replace_text(String::new());
                                    st.active_modal = Some(ActiveModal::EditSpaceRooms {
                                        space_id: sid_rooms.clone(),
                                        name: sname_rooms.clone(),
                                    });
                                    tx.focus("space-room-filter-input", false);
                                })
                                .child(text("Rooms").font(TYPE_BADGE).color(pal.accent)),
                        )
                        .child(action_pill(
                            if hidden { "Show" } else { "Hide" },
                            if hidden { pal.green } else { pal.yellow },
                            pal,
                            move |st| {
                                st.toggle_space_hidden(&sid_hide);
                            },
                        ))
                        .child(action_pill("Leave", pal.red, pal, move |st| {
                            st.active_modal = Some(ActiveModal::ConfirmLeave {
                                room_id: sid_leave.clone(),
                                room_name: sname_leave.clone(),
                            });
                        })),
                );
            }
            card = card.child(list.scroll_bar(kit));
        }
    }

    card
}

fn build_edit_folder_rooms(
    s: &UiState,
    tag: &str,
    name: &str,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let q = s.folder_room_filter_edit.text.trim().to_ascii_lowercase();
    let mut rooms: Vec<_> = s
        .chat
        .rooms
        .values()
        .filter(|r| !r.meta.is_space())
        .map(|r| {
            (
                r.meta.room_id.clone(),
                r.display_name(),
                r.meta.avatar.clone(),
                r.custom_tags.contains(tag),
                r.meta.sorting_timestamp,
            )
        })
        .collect();
    if !q.is_empty() {
        rooms.retain(|(_, n, _, _, _)| n.to_ascii_lowercase().contains(&q));
    }
    rooms.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| b.4.cmp(&a.4)));
    rooms.truncate(60);

    let mut list = col()
        .w_full()
        .max_h(360.0)
        .gap(3.0)
        .scroll(ScrollSpec::default());

    for (rid, rname, av, in_fld, _) in rooms {
        let tag_c = tag.to_owned();
        let rid_c = rid.clone();
        list = list.child(
            row()
                .key(format!("fr-{rid}"))
                .w_full()
                .px(8.0)
                .py(6.0)
                .gap(8.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(if in_fld {
                    pal.tint(pal.accent, 0.14)
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.bg_mid)
                .on_press(move |st: &mut UiState| {
                    st.toggle_room_in_folder(&rid_c, &tag_c);
                })
                .child(checkbox(in_fld, pal))
                .child(build_avatar(s, av.as_deref(), &rname, &rid, 24.0, pal))
                .child(text(&rname).font(TYPE_ROOM).color(pal.fg).truncate()),
        );
    }

    let tag_ren = tag.to_owned();
    modal_shell("edit-folder-rooms-modal", 480.0, &format!("Folder: {name}"), pal)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(
                    el().grow(1.0)
                        .min_w(0.0)
                        .px(10.0)
                        .py(7.0)
                        .radius(pal.radii.control)
                        .fill(pal.bg)
                        .border(1.0, pal.accent)
                        .child(
                            text_input(&s.folder_room_filter_edit, TYPE_BODY)
                                .key("folder-room-filter-input")
                                .single_line()
                                .w_full()
                                .color(pal.fg)
                                .placeholder("Search contacts/rooms to add or remove…", pal.fg_muted)
                                .caret(pal.accent, pal.tint(pal.accent, 0.25))
                                .on_edit(|st: &mut UiState| &mut st.folder_room_filter_edit),
                        ),
                )
                .child(action_pill("Back", pal.fg_mid, pal, |st| {
                    st.active_modal = Some(ActiveModal::ManageFolders {
                        tab: OrganizeTab::Folders,
                    });
                })),
        )
        .child(list.scroll_bar(kit))
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(
                    el().grow(1.0)
                        .min_w(0.0)
                        .px(9.0)
                        .py(6.0)
                        .radius(pal.radii.control)
                        .fill(pal.bg)
                        .border(1.0, pal.border_subtle)
                        .child(
                            text_input(&s.folder_name_edit, TYPE_SUB)
                                .key("rename-folder-input")
                                .single_line()
                                .w_full()
                                .color(pal.fg)
                                .placeholder("Rename folder…", pal.fg_muted)
                                .caret(pal.accent, pal.tint(pal.accent, 0.25))
                                .on_edit(|st: &mut UiState| &mut st.folder_name_edit)
                                .on_submit({
                                    let tag_sub = tag_ren.clone();
                                    move |st: &mut UiState, _tx: &mut Tx| {
                                        let nn = st.folder_name_edit.text.trim().to_owned();
                                        if !nn.is_empty() {
                                            st.rename_custom_folder(&tag_sub, nn.clone());
                                            st.folder_name_edit.replace_text(String::new());
                                            if let Some(ActiveModal::EditFolderRooms {
                                                name, ..
                                            }) = &mut st.active_modal
                                            {
                                                *name = nn;
                                            }
                                        }
                                    }
                                }),
                        ),
                )
                .child(action_pill("Rename", pal.yellow, pal, move |st| {
                    let nn = st.folder_name_edit.text.trim().to_owned();
                    if !nn.is_empty() {
                        st.rename_custom_folder(&tag_ren, nn.clone());
                        st.folder_name_edit.replace_text(String::new());
                        if let Some(ActiveModal::EditFolderRooms { name, .. }) =
                            &mut st.active_modal
                        {
                            *name = nn;
                        }
                    }
                })),
        )
}

fn build_space_menu(s: &UiState, space_id: &str, pal: &Palette) -> El {
    let Some(sp) = s.chat.rooms.get(space_id) else {
        return modal_shell("space-menu-empty", 260.0, "Space", pal);
    };
    let name = sp.display_name();
    let sid = space_id.to_owned();
    let hidden = s.chat.hidden_spaces.contains(space_id);

    modal_shell("space-menu-modal", 340.0, &format!("Space: {name}"), pal)
        .child(menu_row(&icons::LIST_CHECKS, "Manage Rooms in Space…", false, pal, {
            let sid = sid.clone();
            let name = name.clone();
            move |st, tx| {
                st.folder_room_filter_edit.replace_text(String::new());
                st.active_modal = Some(ActiveModal::EditSpaceRooms {
                    space_id: sid.clone(),
                    name: name.clone(),
                });
                tx.focus("space-room-filter-input", false);
            }
        }))
        .child(menu_row(
            if hidden { &icons::EYE } else { &icons::EYE_OFF },
            if hidden {
                "Show Space on Rail"
            } else {
                "Hide Space from Rail"
            },
            false,
            pal,
            {
                let sid = sid.clone();
                move |st, _| {
                    st.toggle_space_hidden(&sid);
                    st.active_modal = None;
                }
            },
        ))
        .child(
            row()
                .w_full()
                .px(6.0)
                .gap(6.0)
                .child(
                    el().grow(1.0)
                        .min_w(0.0)
                        .px(9.0)
                        .py(6.0)
                        .radius(pal.radii.control)
                        .fill(pal.bg)
                        .border(1.0, pal.border_subtle)
                        .child(
                            text_input(&s.space_rename_edit, TYPE_SUB)
                                .key("space-rename-input")
                                .single_line()
                                .w_full()
                                .color(pal.fg)
                                .placeholder("New space name…", pal.fg_muted)
                                .caret(pal.accent, pal.tint(pal.accent, 0.25))
                                .on_edit(|st: &mut UiState| &mut st.space_rename_edit)
                                .on_submit({
                                    let sid_sub = sid.clone();
                                    move |st: &mut UiState, _tx: &mut Tx| {
                                        let nn = st.space_rename_edit.text.trim().to_owned();
                                        if !nn.is_empty() {
                                            st.emit(UiAction::SetRoomName {
                                                room_id: sid_sub.clone(),
                                                name: nn,
                                            });
                                            st.active_modal = None;
                                        }
                                    }
                                }),
                        ),
                )
                .child(action_pill("Rename", pal.blue, pal, {
                    let sid = sid.clone();
                    move |st| {
                        let nn = st.space_rename_edit.text.trim().to_owned();
                        if !nn.is_empty() {
                            st.emit(UiAction::SetRoomName {
                                room_id: sid.clone(),
                                name: nn,
                            });
                            st.active_modal = None;
                        }
                    }
                })),
        )
        .child(menu_divider(pal))
        .child(menu_row(&icons::LAYOUT_GRID, "Organize All Spaces & Folders…", false, pal, |st, tx| {
            st.open_organize_modal(OrganizeTab::Spaces, tx);
        }))
        .child(menu_divider(pal))
        .child(menu_row(&icons::TRASH_2, "Leave / Remove Space…", true, pal, move |st, _| {
            st.active_modal = Some(ActiveModal::ConfirmLeave {
                room_id: sid.clone(),
                room_name: name.clone(),
            });
        }))
}

fn build_edit_space_rooms(
    s: &UiState,
    space_id: &str,
    name: &str,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let q = s.folder_room_filter_edit.text.trim().to_ascii_lowercase();
    let current_children = s.chat.space_descendants(space_id);
    let mut rooms: Vec<_> = s
        .chat
        .rooms
        .values()
        .filter(|r| !r.meta.is_space())
        .map(|r| {
            (
                r.meta.room_id.clone(),
                r.display_name(),
                r.meta.avatar.clone(),
                current_children.contains(&r.meta.room_id),
                r.meta.sorting_timestamp,
            )
        })
        .collect();
    if !q.is_empty() {
        rooms.retain(|(_, n, _, _, _)| n.to_ascii_lowercase().contains(&q));
    }
    rooms.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| b.4.cmp(&a.4)));
    rooms.truncate(60);

    let mut list = col()
        .w_full()
        .max_h(380.0)
        .gap(3.0)
        .scroll(ScrollSpec::default());

    for (rid, rname, av, in_space, _) in rooms {
        let sid_c = space_id.to_owned();
        let rid_c = rid.clone();
        list = list.child(
            row()
                .key(format!("sr-{rid}"))
                .w_full()
                .px(8.0)
                .py(6.0)
                .gap(8.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(if in_space {
                    pal.tint(pal.accent, 0.14)
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.bg_mid)
                .on_press(move |st: &mut UiState| {
                    st.emit(UiAction::SetSpaceChild {
                        space_id: sid_c.clone(),
                        child_room_id: rid_c.clone(),
                        add: !in_space,
                    });
                })
                .child(checkbox(in_space, pal))
                .child(build_avatar(s, av.as_deref(), &rname, &rid, 24.0, pal))
                .child(text(&rname).font(TYPE_ROOM).color(pal.fg).truncate()),
        );
    }

    modal_shell("edit-space-rooms-modal", 480.0, &format!("Space Rooms: {name}"), pal)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(
                    el().grow(1.0)
                        .min_w(0.0)
                        .px(10.0)
                        .py(7.0)
                        .radius(pal.radii.control)
                        .fill(pal.bg)
                        .border(1.0, pal.accent)
                        .child(
                            text_input(&s.folder_room_filter_edit, TYPE_BODY)
                                .key("space-room-filter-input")
                                .single_line()
                                .w_full()
                                .color(pal.fg)
                                .placeholder("Search rooms to add/remove from Space…", pal.fg_muted)
                                .caret(pal.accent, pal.tint(pal.accent, 0.25))
                                .on_edit(|st: &mut UiState| &mut st.folder_room_filter_edit),
                        ),
                )
                .child(action_pill("Back", pal.fg_mid, pal, |st| {
                    st.active_modal = Some(ActiveModal::ManageFolders {
                        tab: OrganizeTab::Spaces,
                    });
                })),
        )
        .child(list.scroll_bar(kit))
}

fn build_confirm_leave(s: &UiState, room_id: &str, room_name: &str, pal: &Palette) -> El {
    let rid = room_id.to_owned();
    let room = s.chat.rooms.get(room_id);
    let is_space = room.is_some_and(|r| r.meta.is_space());
    let is_dm = room.is_some_and(|r| r.meta.dm_partner().is_some());
    let is_bridged = room.is_some_and(|r| r.bridge.is_some())
        || s.chat.bridge_account_for_room(room_id).is_some();
    let (title, body, btn) = if is_space {
        (
            "Leave Space?",
            format!(
                "Leave the \"{room_name}\" Space? Your chats inside it won't be deleted, only removed from this Space view."
            ),
            "Leave Space",
        )
    } else if is_dm {
        (
            "Close Chat?",
            format!(
                "Close your chat with \"{room_name}\"? It will reappear automatically if they message you again."
            ),
            "Close Chat",
        )
    } else if is_bridged {
        (
            "Leave Group?",
            format!(
                "Are you sure you want to leave the \"{room_name}\" group?"
            ),
            "Leave Group",
        )
    } else {
        (
            "Leave Room?",
            format!(
                "Are you sure you want to leave \"{room_name}\"? You may need a new invite to rejoin private rooms."
            ),
            "Leave Room",
        )
    };
    modal_shell("confirm-leave-modal", 380.0, title, pal)
        .child(text(body).font(TYPE_BODY).color(pal.fg_mid).wrap())
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(spacer())
                .child(action_pill("Cancel", pal.fg_mid, pal, |st| {
                    st.active_modal = None
                }))
                .child(
                    el().px(14.0)
                        .py(7.0)
                        .radius(pal.radii.control)
                        .fill(pal.red)
                        .on_press(move |st: &mut UiState| {
                            st.active_modal = None;
                            st.emit(UiAction::LeaveRoom {
                                room_id: rid.clone(),
                            });
                        })
                        .child(
                            text(btn)
                                .font(ui_style(12.5, 700.0))
                                .color(pal.on_accent()),
                        ),
                ),
        )
}

fn labeled_input(
    label: &str,
    key: &str,
    edit: &rune::TextEdit,
    placeholder: &str,
    pal: &Palette,
    getter: fn(&mut UiState) -> &mut rune::TextEdit,
) -> El {
    col()
        .w_full()
        .gap(4.0)
        .child(text(label).font(TYPE_BADGE).color(pal.fg_muted))
        .child(
            el().w_full()
                .px(10.0)
                .py(7.0)
                .radius(pal.radii.control)
                .fill(pal.bg)
                .border(1.0, pal.border_strong)
                .child(
                    text_input(edit, TYPE_BODY)
                        .key(key)
                        .single_line()
                        .w_full()
                        .color(pal.fg)
                        .placeholder(placeholder, pal.fg_muted)
                        .caret(pal.accent, pal.tint(pal.accent, 0.25))
                        .on_edit(getter),
                ),
        )
}

fn tab_chip(
    label: &str,
    active: bool,
    pal: &Palette,
    on_click: impl Fn(&mut UiState) + 'static,
) -> El {
    el().px(10.0)
        .py(5.0)
        .radius(pal.radii.control)
        .fill(if active {
            pal.tint(pal.accent, 0.2)
        } else {
            pal.bg_mid
        })
        .border(
            1.0,
            if active {
                pal.accent
            } else {
                pal.border_subtle
            },
        )
        .on_press(on_click)
        .child(
            text(label)
                .font(TYPE_BADGE)
                .color(if active { pal.accent } else { pal.fg_muted }),
        )
}

fn action_pill(
    label: &str,
    color: Color,
    pal: &Palette,
    on_click: impl Fn(&mut UiState) + 'static,
) -> El {
    el().px(10.0)
        .py(6.0)
        .radius(pal.radii.control)
        .fill(pal.tint(color, 0.16))
        .hover_fill(pal.tint(color, 0.28))
        .border(1.0, pal.tint(color, 0.4))
        .on_press(on_click)
        .child(text(label).font(TYPE_META).color(color))
}

fn kv_row(k: &str, v: &str, pal: &Palette) -> El {
    row()
        .w_full()
        .gap(8.0)
        .child(text(k).font(TYPE_META).color(pal.fg_muted))
        .child(spacer())
        .child(text(v).font(TYPE_META).color(pal.fg).truncate())
}

fn toggle_row(
    title: &str,
    subtitle: &str,
    enabled: bool,
    pal: &Palette,
    on_click: impl Fn(&mut UiState) + 'static,
) -> El {
    row()
        .w_full()
        .px(10.0)
        .py(8.0)
        .gap(10.0)
        .center_y()
        .radius(pal.radii.card)
        .fill(pal.bg_mid)
        .hover_fill(pal.bg_elevated)
        .on_press(on_click)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(title).font(TYPE_ROOM).color(pal.fg))
                .child(text(subtitle).font(TYPE_SUB).color(pal.fg_muted)),
        )
        .child(
            el().px(9.0)
                .py(3.5)
                .radius(pal.radii.pill)
                .fill(if enabled {
                    pal.tint(pal.green, 0.25)
                } else {
                    pal.bg
                })
                .border(1.0, if enabled { pal.green } else { pal.border_strong })
                .child(
                    text(if enabled { "ON" } else { "OFF" })
                        .font(TYPE_BADGE)
                        .color(if enabled { pal.green } else { pal.fg_muted }),
                ),
        )
}
