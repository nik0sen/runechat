// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use chat_state::BridgeKind;
use rune::tok::motion;
use rune::{
    ClipboardContent, Color, Cursor, Cx, El, Key, KeyEvent, MotionIntent, OverlaySupport,
    PointerButton, Transition, Tx, Vec2, auto_grow, col, el,
    row, text, text_input,
};
use rune_kit::Kit;

use super::rail::build_overlay_avatar;
use super::{
    CARD_HEIGHT, CARD_SHADOW_BLEED, CARD_WIDTH, BubbleCardMode,
    BubbleCardState, BubbleChatSnapshot, BubbleEdge,
};
use crate::icons::{self, ui_icon};
use crate::theme::{Palette, glass_panel, ui_style};

const QUICK_EMOJIS: &[&str] = &["👍", "❤️", "😂", "🔥", "🎉", "👀", "🙏", "✨"];

use super::card_menu::build_context_menu;
use super::card_messages::build_card_timeline;

/// Collapses the expanded PiP card or context menu on `Esc` (or clears reply target first).
pub(super) fn card_on_key(s: &mut BubbleCardState, ev: &KeyEvent, _tx: &mut Tx) -> bool {
    if ev.key == Key::Escape {
        if let BubbleCardMode::Chat(ref chat) = s.mode {
            if chat.reply_to.is_some() {
                if let Some(ref main) = s.main_handle {
                    main.update(|st, _| {
                        st.bubbles.reply_to = None;
                        st.bubbles.bump();
                        st.sync_bubble_overlays(false);
                    });
                }
                return true;
            }
            if chat.pinned_open {
                // Pinned-open card releases keyboard focus back to underlying app without closing.
                if let Some(ref card) = s.self_handle {
                    card.release_keys();
                }
                return true;
            }
        }
        if let Some(ref main) = s.main_handle {
            main.update(|st, _| st.collapse_bubble_card());
        }
        return true;
    }
    false
}

/// Wayland outside-press catcher callback: collapses any unpinned card or context menu.
pub(super) fn card_on_outside_press(
    s: &mut BubbleCardState,
    _btn: PointerButton,
    _tx: &mut Tx,
) {
    if let BubbleCardMode::Chat(ref chat) = s.mode
        && chat.pinned_open
    {
        return;
    }
    if let Some(ref main) = s.main_handle {
        main.update(|st, _| st.collapse_bubble_card());
    }
}

/// Syncs card keyboard focus back to `UiState` (for strict read-receipt gating and
/// non-Wayland click-away dismissal).
pub(super) fn card_on_focus(s: &mut BubbleCardState, focused: bool, _tx: &mut Tx) {
    let had_focus = s.was_focused;
    s.was_focused = focused;

    let is_pinned = matches!(s.mode, BubbleCardMode::Chat(ref c) if c.pinned_open);
    let outside_supported = s
        .self_handle
        .as_ref()
        .is_some_and(|h| h.capabilities().outside == OverlaySupport::Supported);

    if let Some(ref main) = s.main_handle {
        main.update_if(move |st, _| {
            st.bubbles.card_focused = focused;
            if focused
                && !st.bubbles.card_scrolled_up
                && let Some(rid) = st.bubbles.expanded_room_id.clone()
                && st
                    .chat
                    .rooms
                    .get(&rid)
                    .is_some_and(|r| r.initial_paginated && r.has_numeric_unread())
            {
                st.mark_room_read(&rid, None);
                return true;
            }
            false
        });
    }

    // If the user switched focus away (e.g., Super+Tab on Hyprland, or click-away on macOS/Win),
    // collapse unpinned cards cleanly so no invisible catcher blocks the newly focused window.
    if !focused
        && had_focus
        && !is_pinned
        && (!outside_supported
            || matches!(s.mode, BubbleCardMode::Chat(_) | BubbleCardMode::Menu(_)))
        && let Some(ref main) = s.main_handle
    {
        main.update(|st, _| st.collapse_bubble_card());
    }
}

/// Requests an XDG activation token from this overlay BEFORE hiding it so Wayland/macOS/Windows
/// raise RuneChat, and also emits `UiAction::FocusMainWindow` so compositors with
/// `focus_on_activate = false` or special scratchpad workspaces (e.g. Hyprland) reliably reveal
/// and focus the main window on `room_id`.
pub(super) fn jump_to_main_window(s: &BubbleCardState, room_id: String) {
    let Some(main) = s.main_handle.clone() else {
        return;
    };
    let rid_sel = room_id.clone();
    if let Some(ref card) = s.self_handle {
        let main_act = main.clone();
        card.activation_token(move |token| {
            if let Some(tok) = token {
                main_act.activate(tok);
            } else {
                main_act.open();
            }
        });
    } else {
        main.open();
    }
    main.update(move |st, tx| {
        st.collapse_bubble_card();
        st.select_room(&rid_sel, tx);
        st.emit(crate::state::UiAction::FocusMainWindow);
    });
}

pub(super) fn card_view(s: &BubbleCardState, _cx: &mut Cx<BubbleCardState>) -> El {
    let pal = s.theme.palette();
    let kit = pal.cached_kit(s.theme);

    match &s.mode {
        BubbleCardMode::Hidden => el().w_full().h_full(),
        BubbleCardMode::Menu(menu) => build_context_menu(s, menu, &pal),
        BubbleCardMode::Chat(chat) => build_mini_chat(s, chat, &pal, &kit),
    }
}

// ─── Mode A: Compact PiP Mini-Chat Card (352 × 464 pt) ────────────────────────

fn build_mini_chat(
    s: &BubbleCardState,
    chat: &BubbleChatSnapshot,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let is_right = s.edge == BubbleEdge::Right;
    let edge_sign = if is_right { 1.0 } else { -1.0 };
    let edge_x = if is_right { 1.0 } else { 0.0 };

    let header = rune::memo("bb-card-header", (s.revision, s.edge), || {
        build_card_header(chat, is_right, pal)
    });
    let timeline = build_card_timeline(s, chat, pal, kit);
    let composer = build_card_composer(s, chat, pal);

    let inner = col()
        .w(CARD_WIDTH)
        .h(CARD_HEIGHT)
        .clip_corners([pal.radii.panel; 4])
        .radius(pal.radii.panel)
        .child(header)
        .child(timeline)
        .child(composer);

    let card = glass_panel(inner, pal, pal.radii.panel, pal.tint(pal.bg_sidebar, 0.97))
        .key("bubble-chat-card-shell")
        .hit()
        .shadow(
            4.0,
            12.0,
            pal.tint(Color::BLACK, if pal.dark { 0.42 } else { 0.14 }),
        )
        .shadow(
            18.0,
            44.0,
            pal.tint(Color::BLACK, if pal.dark { 0.56 } else { 0.22 }),
        )
        .transition(
            Transition::scale_anchor(0.94, Vec2::new(edge_x, 0.5))
                .combined(Transition::offset(edge_sign * 14.0, 0.0))
                .combined(Transition::opacity()),
        )
        .transition_motion(motion::MORPH, motion::SNAP_EXIT)
        .motion_intent(MotionIntent::OVERSHOOT);

    el().w_full()
        .h_full()
        .padding(CARD_SHADOW_BLEED)
        .child(card)
}

fn build_card_header(chat: &BubbleChatSnapshot, is_right: bool, pal: &Palette) -> El {
    let base_av = build_overlay_avatar(
        chat.avatar.as_ref(),
        &chat.clean_name,
        &chat.room_id,
        28.0,
        pal,
    );
    let avatar = if let Some(ref bridge) = chat.bridge {
        let bc = pal.bridge_account_color(bridge, chat.bridge_account.as_ref());
        let brand_ic = match bridge {
            BridgeKind::WhatsApp => &icons::BRAND_WHATSAPP,
            BridgeKind::Telegram => &icons::BRAND_TELEGRAM,
            BridgeKind::Signal => &icons::BRAND_SIGNAL,
            _ => &icons::BRAND_BRIDGE,
        };
        el().size(30.0, 30.0)
            .min_w(30.0)
            .min_h(30.0)
            .center()
            .child(base_av)
            .child(
                el().pin(None, None, Some(0.0), Some(0.0))
                    .size(13.0, 13.0)
                    .center()
                    .radius(6.5)
                    .fill(bc)
                    .border(1.5, pal.bg)
                    .child(ui_icon(brand_ic, 8.0, pal.on_accent())),
            )
    } else {
        base_av
    };

    let mut sub_row = row().w_full().min_w(0.0).gap(4.0).center_y();
    if let Some(ref typ) = chat.typing_text {
        sub_row = sub_row.child(
            text(typ)
                .font(ui_style(11.0, 600.0))
                .color(pal.blue)
                .truncate()
                .min_w(0.0),
        );
    } else {
        sub_row = sub_row.child(
            text(&chat.subtitle)
                .font(ui_style(11.0, 500.0))
                .color(pal.fg_muted)
                .truncate()
                .min_w(0.0),
        );
        if chat.is_encrypted {
            sub_row = sub_row.child(ui_icon(&icons::LOCK, 10.0, pal.green));
        }
    }

    let rid_open = chat.room_id.clone();
    let rid_unpin = chat.room_id.clone();
    let collapse_ic = if is_right {
        &icons::CHEVRON_RIGHT
    } else {
        &icons::CHEVRON_LEFT
    };

    row()
        .w_full()
        .h(46.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .fill(pal.bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border_subtle)
        .child(avatar)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(
                    text(&chat.clean_name)
                        .font(ui_style(13.5, 650.0).tracking(-0.1))
                        .color(pal.fg)
                        .truncate()
                        .min_w(0.0),
                )
                .child(sub_row),
        )
        .child(
            row()
                .gap(2.0)
                .center_y()
                .child(
                    card_header_btn(
                        "bb-pin-open-btn",
                        if chat.pinned_open {
                            &icons::PIN_OFF
                        } else {
                            &icons::PIN
                        },
                        chat.pinned_open,
                        false,
                        pal,
                        |cs: &mut BubbleCardState| {
                            if let Some(ref main) = cs.main_handle {
                                main.update(|st, _| st.toggle_bubble_pin_open());
                            }
                        },
                    )
                    .help(if chat.pinned_open {
                        "Unpin card (collapse on outside click)"
                    } else {
                        "Keep mini-chat parked open"
                    }),
                )
                .child(
                    card_header_btn(
                        "bb-open-main-btn",
                        &icons::MAXIMIZE_2,
                        false,
                        false,
                        pal,
                        move |cs: &mut BubbleCardState| {
                            jump_to_main_window(cs, rid_open.clone());
                        },
                    )
                    .help("Open in RuneChat"),
                )
                .child(
                    card_header_btn(
                        "bb-collapse-btn",
                        collapse_ic,
                        false,
                        false,
                        pal,
                        |cs: &mut BubbleCardState| {
                            if let Some(ref main) = cs.main_handle {
                                main.update(|st, _| st.collapse_bubble_card());
                            }
                        },
                    )
                    .help("Collapse to bubble")
                    .help_keys(["Esc"]),
                )
                .child(
                    card_header_btn(
                        "bb-remove-btn",
                        &icons::X,
                        false,
                        true,
                        pal,
                        move |cs: &mut BubbleCardState| {
                            if let Some(ref main) = cs.main_handle {
                                let rid = rid_unpin.clone();
                                main.update(move |st, tx| st.unbubble_room(&rid, Some(tx)));
                            }
                        },
                    )
                    .help("Remove floating bubble"),
                ),
        )
}

fn card_header_btn(
    key: &'static str,
    ic: &'static rune::Icon,
    active: bool,
    danger: bool,
    pal: &Palette,
    on_press: impl Fn(&mut BubbleCardState) + 'static,
) -> El {
    let fg = if active {
        pal.accent
    } else if danger {
        pal.fg_muted
    } else {
        pal.fg_mid
    };
    let fill = if active {
        pal.tint(pal.accent, 0.16)
    } else {
        Color::TRANSPARENT
    };
    let hfill = if danger {
        pal.tint(pal.red, 0.16)
    } else {
        pal.bg_elevated
    };
    el().key(key)
        .size(26.0, 26.0)
        .center()
        .radius(pal.radii.control)
        .fill(fill)
        .hover_fill(hfill)
        .press_scale(0.92)
        .motion(motion::INSTANT)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(ui_icon(ic, 14.0, fg))
}


fn build_card_composer(
    s: &BubbleCardState,
    chat: &BubbleChatSnapshot,
    pal: &Palette,
) -> El {
    let mut footer = col()
        .w_full()
        .px(8.0)
        .py(7.0)
        .gap(5.0)
        .fill(pal.bg_sidebar)
        .border_sides([1.0, 0.0, 0.0, 0.0], pal.border_subtle);

    // Optional reply banner
    if let Some((_, ref snd, ref prev)) = chat.reply_to {
        footer = footer.child(
            row()
                .w_full()
                .h(24.0)
                .px(8.0)
                .gap(6.0)
                .center_y()
                .radius(pal.radii.micro)
                .fill(pal.bg_mid)
                .border_sides([0.0, 0.0, 0.0, 2.5], pal.blue)
                .child(
                    text(format!("Replying to {snd}: {prev}"))
                        .font(ui_style(11.0, 500.0))
                        .color(pal.fg_mid)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(
                    el().size(18.0, 18.0)
                        .center()
                        .radius(pal.radii.micro)
                        .hover_fill(pal.bg_elevated)
                        .cursor(Cursor::Pointer)
                        .on_press(|cs: &mut BubbleCardState| {
                            if let Some(ref main) = cs.main_handle {
                                main.update(|st, _| {
                                    st.bubbles.reply_to = None;
                                    st.bubbles.bump();
                                    st.sync_bubble_overlays(false);
                                });
                            }
                        })
                        .child(ui_icon(&icons::X, 11.0, pal.fg_muted)),
                ),
        );
    }

    // Optional 1-row quick emoji strip
    if chat.quick_emoji_open {
        let mut strip = row()
            .w_full()
            .px(4.0)
            .py(3.0)
            .gap(4.0)
            .center_y()
            .radius(pal.radii.control)
            .fill(pal.bg_mid)
            .border(1.0, pal.border_subtle);
        for &emo in QUICK_EMOJIS {
            let rid_e = chat.room_id.clone();
            strip = strip.child(
                el().grow(1.0)
                    .h(26.0)
                    .center()
                    .radius(pal.radii.micro)
                    .hover_fill(pal.bg_elevated)
                    .cursor(Cursor::Pointer)
                    .on_press(move |cs: &mut BubbleCardState, tx: &mut Tx| {
                        cs.composer_edit.text.push_str(emo);
                        let new_txt = cs.composer_edit.text.clone();
                        tx.focus("bubble-composer", false);
                        if let Some(ref main) = cs.main_handle {
                            let rid = rid_e.clone();
                            main.update(move |st, _| {
                                st.bubbles.quick_emoji_open = false;
                                st.update_bubble_draft(&rid, new_txt);
                                st.bubbles.bump();
                                st.sync_bubble_overlays(false);
                            });
                        }
                    })
                    .child(text(emo).font(ui_style(14.5, 500.0))),
            );
        }
        footer = footer.child(strip);
    }

    let rid_change = chat.room_id.clone();
    let rid_submit = chat.room_id.clone();
    let rid_send = chat.room_id.clone();
    let rid_paste = chat.room_id.clone();
    let pinned_open = chat.pinned_open;

    let field = text_input(&s.composer_edit, ui_style(13.0, 450.0))
        .key("bubble-composer")
        .label("Quick reply")
        .w_full()
        .min_w(0.0)
        .color(pal.fg)
        .placeholder(format!("Message {}…", chat.clean_name), pal.fg_muted)
        .caret(pal.accent, pal.tint(pal.accent, 0.25))
        .on_edit(|cs: &mut BubbleCardState| &mut cs.composer_edit)
        .on_input_change(move |cs: &mut BubbleCardState, _tx: &mut Tx| {
            let draft = cs.composer_edit.text.clone();
            if let Some(ref main) = cs.main_handle {
                let rid = rid_change.clone();
                main.update_if(move |st, _| {
                    st.update_bubble_draft(&rid, draft);
                    false
                });
            }
        })
        .on_input_paste(
            move |cs: &mut BubbleCardState, content: &ClipboardContent, _tx: &mut Tx| {
                if let Some(img) = content.image() {
                    let png = img.png().to_vec();
                    let (w, h) = img.size();
                    if let Some(ref main) = cs.main_handle {
                        let rid = rid_paste.clone();
                        main.update(move |st, _| {
                            st.send_bubble_pasted_image(&rid, png, w, h);
                        });
                    }
                    return true;
                }
                false
            },
        )
        .on_submit(move |cs: &mut BubbleCardState, _tx: &mut Tx| {
            let txt = cs.composer_edit.text.clone();
            if txt.trim().is_empty() {
                return;
            }
            cs.composer_edit.replace_text(String::new());
            if let Some(ref main) = cs.main_handle {
                let rid = rid_submit.clone();
                main.update(move |st, _| st.send_bubble_message(&rid, txt));
            }
        });

    let can_send = !s.composer_edit.text.trim().is_empty();

    let mut input_pill = row()
        .w_full()
        .min_w(0.0)
        .px(7.0)
        .py(4.5)
        .gap(4.0)
        .items_end()
        .radius(pal.radii.control)
        .fill(pal.bg)
        .border(1.0, pal.border_subtle)
        .focus_within_ring(1.0, 0.0, pal.tint(pal.accent, 0.55));

    // When pinned open (keys released), clicking the input pill re-requests exclusive keys.
    if pinned_open {
        input_pill = input_pill.on_press(|cs: &mut BubbleCardState, tx: &mut Tx| {
            if let Some(ref card) = cs.self_handle {
                card.request_keys();
            }
            tx.focus("bubble-composer", false);
        });
    }

    input_pill = input_pill
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .min_h(26.0)
                .px(2.0)
                .center_y()
                .child(auto_grow(field, 1, 4).grow(1.0).min_w(0.0)),
        )
        .child(
            el().key("bb-emoji-btn")
                .size(26.0, 26.0)
                .center()
                .radius(pal.radii.control)
                .fill(if chat.quick_emoji_open {
                    pal.tint(pal.accent, 0.16)
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.bg_elevated)
                .cursor(Cursor::Pointer)
                .help("Quick emoji")
                .on_press(|cs: &mut BubbleCardState| {
                    if let Some(ref main) = cs.main_handle {
                        main.update(|st, _| {
                            st.bubbles.quick_emoji_open = !st.bubbles.quick_emoji_open;
                            st.bubbles.bump();
                            st.sync_bubble_overlays(false);
                        });
                    }
                })
                .child(ui_icon(
                    &icons::SMILE,
                    15.0,
                    if chat.quick_emoji_open {
                        pal.accent
                    } else {
                        pal.fg_muted
                    },
                )),
        )
        .child(
            el().key("bb-send-btn")
                .size(26.0, 26.0)
                .center()
                .radius(pal.radii.control)
                .fill(if can_send {
                    pal.accent
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(if can_send {
                    pal.tint(pal.accent, 0.88)
                } else {
                    pal.bg_elevated
                })
                .press_scale(0.92)
                .motion(motion::INSTANT)
                .cursor(Cursor::Pointer)
                .on_press(move |cs: &mut BubbleCardState| {
                    let txt = cs.composer_edit.text.clone();
                    if txt.trim().is_empty() {
                        return;
                    }
                    cs.composer_edit.replace_text(String::new());
                    if let Some(ref main) = cs.main_handle {
                        let rid = rid_send.clone();
                        main.update(move |st, _| st.send_bubble_message(&rid, txt));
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
                )),
        );

    footer.child(input_pill)
}

// ─── Mode B: Bubble Context Menu (228 × 258 pt) ───────────────────────────────

