// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::ops::Range;

use chat_state::{MessageKind, format_duration_ms};
use rune::{
    Color, Cursor, El, Link, LinkPaint, ScrollFade, ScrollSpec, Span, SurfaceFit, TextStyle, Tx,
    col, el, row, spacer, text,
};
use rune_kit::{Kit, ScrollBar};

use super::card::jump_to_main_window;
use super::{BubbleCardState, BubbleChatSnapshot, BubbleMessageSnapshot};
use crate::icons::{self, ui_icon};
use crate::sidebar::build_avatar_from_image;
use crate::state::UiAction;
use crate::theme::{Palette, TYPE_BADGE, TYPE_META, mono_style, ui_style};

pub(super) fn build_card_timeline(
    s: &BubbleCardState,
    chat: &BubbleChatSnapshot,
    pal: &Palette,
    kit: &Kit,
) -> El {
    let rows = rune::memo("bb-card-rows", (s.revision, s.edge), || {
        let mut rows = col().w_full().min_w(0.0).pl(10.0).pr(14.0).py(8.0);

        if chat.has_more_history && !chat.messages.is_empty() {
            let rid_more = chat.room_id.clone();
            let oldest = chat.oldest_timeline_id;
            let label = if chat.loading_history {
                "Loading earlier…"
            } else {
                "Load earlier messages"
            };
            rows = rows.child(
                row()
                    .w_full()
                    .pb(8.0)
                    .justify_center()
                    .child(
                        el().px(9.0)
                            .py(3.5)
                            .radius(pal.radii.pill)
                            .fill(pal.bg_mid)
                            .hover_fill(pal.bg_elevated)
                            .border(1.0, pal.border_subtle)
                            .cursor(Cursor::Pointer)
                            .on_press(move |cs: &mut BubbleCardState| {
                                if let Some(max_id) = oldest
                                    && let Some(ref main) = cs.main_handle
                                {
                                    let rid = rid_more.clone();
                                    main.update(move |st, _| {
                                        if let Some(r) = st.chat.rooms.get_mut(&rid)
                                            && !r.loading_history
                                        {
                                            r.loading_history = true;
                                            st.emit(UiAction::LoadOlder {
                                                room_id: rid.clone(),
                                                max_timeline_id: max_id,
                                            });
                                            st.bubbles.bump();
                                            st.sync_bubble_overlays(false);
                                        }
                                    });
                                }
                            })
                            .child(text(label).font(TYPE_BADGE).color(pal.fg_muted)),
                    ),
            );
        }

        if chat.messages.is_empty() {
            rows = rows.child(
                el().w_full()
                    .py(40.0)
                    .center()
                    .child(
                        text(if chat.loading_history {
                            "Loading conversation…"
                        } else {
                            "No messages yet"
                        })
                        .font(TYPE_META)
                        .color(pal.fg_muted),
                    ),
            );
        } else {
            for msg in &chat.messages {
                rows = rows.child(build_compact_message(chat, msg, pal));
            }
        }
        rows
    });

    let scroll = col()
        .key("bubble-chat-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(pal.bg)
        .selection_group(true)
        .freeze_while_selected(true)
        .scroll(ScrollSpec::stick_bottom())
        .scroll_margin(16.0)
        .scroll_fade(ScrollFade::strength(10.0))
        .on_scroll_tail_gap_if(64.0, |cs: &mut BubbleCardState, far: bool| {
            let changed = cs.scrolled_up != far;
            cs.scrolled_up = far;
            if changed && let Some(ref main) = cs.main_handle {
                main.update_if(move |st, _| {
                    st.bubbles.card_scrolled_up = far;
                    if !far
                        && st.bubbles.card_focused
                        && let Some(rid) = st.bubbles.expanded_room_id.clone()
                        && st
                            .chat
                            .rooms
                            .get(&rid)
                            .is_some_and(|r| r.has_numeric_unread())
                    {
                        st.mark_room_read(&rid, None);
                        return true;
                    }
                    false
                });
            }
            changed
        })
        .child(rows)
        .scroll_bar(kit);

    let mut stack = el().w_full().grow(1.0).min_h(0.0).child(scroll);

    if s.scrolled_up {
        let lbl = if chat.unread_below > 0 {
            format!("{} new ↓", chat.unread_below)
        } else {
            "Latest ↓".to_owned()
        };
        stack = stack.child(
            el().pin(None, None, Some(10.0), Some(8.0))
                .px(9.0)
                .py(4.0)
                .radius(pal.radii.pill)
                .fill(pal.accent)
                .cursor(Cursor::Pointer)
                .shadow(3.0, 10.0, pal.tint(Color::BLACK, 0.35))
                .on_press(|cs: &mut BubbleCardState, tx: &mut Tx| {
                    cs.scrolled_up = false;
                    tx.scroll_to_bottom("bubble-chat-scroll");
                    if let Some(ref main) = cs.main_handle {
                        main.update_if(|st, _| {
                            st.bubbles.card_scrolled_up = false;
                            false
                        });
                    }
                })
                .child(text(lbl).font(mono_style(10.5, 750.0)).color(pal.on_accent())),
        );
    }

    stack
}

pub(crate) fn build_compact_message(
    chat: &BubbleChatSnapshot,
    msg: &BubbleMessageSnapshot,
    pal: &Palette,
) -> El {
    let mut wrap = col().w_full().min_w(0.0).key(format!("bb-msg-{}", msg.event_id));

    if let Some(ref date_label) = msg.show_date_divider {
        wrap = wrap.child(
            row()
                .w_full()
                .py(6.0)
                .gap(8.0)
                .center_y()
                .child(el().grow(1.0).h(1.0).fill(pal.border_subtle))
                .child(text(date_label).font(TYPE_BADGE).color(pal.fg_muted))
                .child(el().grow(1.0).h(1.0).fill(pal.border_subtle)),
        );
    }

    let top_gap = if msg.grouped_with_prev { 2.5 } else { 8.0 };
    let r_base = if pal.radii.card <= 0.5 {
        0.0
    } else {
        pal.radii.card.max(8.0)
    };
    let r_tail = if r_base <= 0.5 {
        0.0
    } else if msg.last_in_group {
        2.5
    } else {
        r_base
    };
    let corners = if msg.is_own {
        [r_base, r_base, r_tail, r_base]
    } else {
        [r_base, r_base, r_base, r_tail]
    };

    let (bubble_fill, bubble_border) = if msg.is_own {
        (
            pal.tint(pal.accent, if pal.dark { 0.16 } else { 0.14 }),
            pal.tint(pal.accent, if pal.dark { 0.34 } else { 0.32 }),
        )
    } else {
        (pal.bg_mid, pal.border_subtle)
    };

    // Leave clear horizontal budget for the group avatar (25pt) and hover action pill (~53pt)
    // inside the 352pt card (328pt inner lane after pl(10)/pr(14)).
    let bubble_max_w: f32 = if chat.is_group && !msg.is_own {
        238.0
    } else {
        252.0
    };
    // Interior width inside px(10) * 2 + border(1) * 2 = 22pt horizontal chrome.
    let content_max_w = (bubble_max_w - 22.0).max(120.0);

    let mut content = col().gap(3.0).max_w(content_max_w).min_w(0.0);

    // Optional reply quote strip inside bubble
    if let Some(ref rep) = msg.reply_to {
        let rep_sender = if rep.sender_name.is_empty() {
            "Reply"
        } else {
            rep.sender_name.as_str()
        };
        let rep_body = if rep.preview.is_empty() {
            "Message"
        } else {
            rep.preview.as_str()
        };
        content = content.child(
            col()
                .w_full()
                .max_w(content_max_w)
                .min_w(0.0)
                .pl(7.0)
                .pr(4.0)
                .py(2.0)
                .radius(pal.radii.micro)
                .fill(pal.tint(pal.bg, 0.45))
                .border_sides([0.0, 0.0, 0.0, 2.0], pal.accent2)
                .child(
                    text(format!("{rep_sender}: {rep_body}"))
                        .font(ui_style(11.0, 500.0))
                        .color(pal.fg_muted)
                        .truncate()
                        .min_w(0.0),
                ),
        );
    }

    // Message body by kind
    if msg.is_redacted {
        content = content.child(
            text("Message deleted")
                .font(ui_style(12.5, 450.0).italic())
                .color(pal.fg_muted),
        );
    } else {
        content = content.child(build_compact_message_body(chat, msg, pal, content_max_w));
    }

    // Compact footer meta (time + edited + read ticks)
    let mut meta = row()
        .key(format!("bb-meta-{}", msg.event_id))
        .w_full()
        .gap(4.0)
        .center_y()
        .justify_end();
    if msg.is_edited {
        meta = meta.child(text("edited").font(mono_style(9.5, 500.0)).color(pal.fg_muted));
    }
    if let Some(ref err) = msg.send_error {
        meta = meta.child(
            text("failed")
                .font(mono_style(9.5, 700.0))
                .color(pal.red)
                .help(err.as_str()),
        );
    } else if msg.is_pending_send {
        meta = meta.child(text("…").font(mono_style(9.5, 500.0)).color(pal.fg_muted));
    } else if !msg.time_label.is_empty() {
        meta = meta.child(
            text(&msg.time_label)
                .font(mono_style(9.5, 500.0))
                .color(pal.fg_muted),
        );
    }
    if msg.is_own && !msg.is_pending_send && msg.send_error.is_none() {
        meta = meta.child(ui_icon(
            if msg.is_read_by_other {
                &icons::CHECK_CHECK
            } else {
                &icons::CHECK
            },
            11.0,
            if msg.is_read_by_other {
                pal.blue
            } else {
                pal.fg_muted
            },
        ));
    }
    content = content.child(meta);

    let bubble_el = el()
        .key(format!("bb-bubble-{}", msg.event_id))
        .max_w(bubble_max_w)
        .min_w(0.0)
        .px(10.0)
        .py(6.5)
        .corners(corners)
        .clip_corners(corners)
        .fill(bubble_fill)
        .border(1.0, bubble_border)
        .child(content);

    // Minimal 2-button hover action pill (`👍` quick-react + Reply)
    let rid_react = chat.room_id.clone();
    let eid_react = msg.event_id.clone();
    let own_thumbs_id = msg
        .reactions
        .iter()
        .find(|r| r.key == "👍")
        .and_then(|r| r.own_event_id.clone());
    let eid_reply = msg.event_id.clone();
    let sender_reply = msg.sender_name.clone();
    let preview_reply: String = msg
        .media_caption
        .as_deref()
        .unwrap_or(&msg.body)
        .chars()
        .take(64)
        .collect();

    let hover_actions = if !msg.is_redacted {
        Some(
            row()
                .gap(2.0)
                .px(3.0)
                .py(2.0)
                .radius(pal.radii.control)
                .fill(pal.bg_elevated)
                .border(1.0, pal.border_subtle)
                .group_opacity(0.0, 1.0)
                .child(
                    el().size(20.0, 20.0)
                        .center()
                        .radius(pal.radii.micro)
                        .hover_fill(pal.bg_mid)
                        .cursor(Cursor::Pointer)
                        .on_press(move |cs: &mut BubbleCardState| {
                            if let Some(ref main) = cs.main_handle {
                                let rid = rid_react.clone();
                                let eid = eid_react.clone();
                                let own_id = own_thumbs_id.clone();
                                main.update(move |st, _| {
                                    st.emit(UiAction::ToggleReaction {
                                        room_id: rid,
                                        target_event_id: eid,
                                        emoji: "👍".to_owned(),
                                        own_reaction_event_id: own_id,
                                    });
                                });
                            }
                        })
                        .child(text("👍").font(ui_style(11.0, 500.0))),
                )
                .child(
                    el().size(20.0, 20.0)
                        .center()
                        .radius(pal.radii.micro)
                        .hover_fill(pal.bg_mid)
                        .cursor(Cursor::Pointer)
                        .on_press(move |cs: &mut BubbleCardState, tx: &mut Tx| {
                            tx.focus("bubble-composer", false);
                            if let Some(ref main) = cs.main_handle {
                                let eid = eid_reply.clone();
                                let snd = sender_reply.clone();
                                let prev = preview_reply.clone();
                                main.update(move |st, _| {
                                    st.bubbles.reply_to = Some((eid, snd, prev));
                                    st.bubbles.bump();
                                    st.sync_bubble_overlays(false);
                                });
                            }
                        })
                        .child(ui_icon(&icons::REPLY, 11.5, pal.fg_mid)),
                ),
        )
    } else {
        None
    };

    // Group sender header for non-own messages in group chats
    let mut msg_col = col().w_full().min_w(0.0);
    if chat.is_group && !msg.is_own && !msg.grouped_with_prev {
        msg_col = msg_col.child(
            text(&msg.sender_name)
                .font(ui_style(11.0, 650.0))
                .color(pal.sender_color(&msg.sender))
                .truncate()
                .min_w(0.0)
                .pl(2.0)
                .pb(2.0),
        );
    }

    let mut line = row().w_full().min_w(0.0).gap(5.0).center_y();
    if msg.is_own {
        line = line.child(spacer());
        if let Some(acts) = hover_actions {
            line = line.child(acts);
        }
        line = line.child(bubble_el);
    } else {
        if chat.is_group {
            if !msg.grouped_with_prev {
                line = line.child(build_avatar_from_image(
                    msg.sender_avatar.as_ref(),
                    &msg.sender_name,
                    &msg.sender,
                    20.0,
                    pal,
                ));
            } else {
                line = line.child(el().w(20.0).min_w(20.0));
            }
        }
        line = line.child(bubble_el);
        if let Some(acts) = hover_actions {
            line = line.child(acts);
        }
        line = line.child(spacer());
    }

    msg_col = msg_col.child(line);

    // Compact reaction pills below bubble
    if !msg.reactions.is_empty() {
        let mut rxn_row = row().w_full().flex_wrap().gap(4.0).pt(3.0);
        if msg.is_own {
            rxn_row = rxn_row.justify_end();
        } else if chat.is_group {
            rxn_row = rxn_row.pl(25.0);
        }
        for rxn in &msg.reactions {
            let rid = chat.room_id.clone();
            let eid = msg.event_id.clone();
            let key = rxn.key.clone();
            let own_id = rxn.own_event_id.clone();
            let own_reacted = rxn.own_event_id.is_some();
            rxn_row = rxn_row.child(
                row()
                    .px(5.5)
                    .py(1.5)
                    .gap(3.0)
                    .center_y()
                    .radius(pal.radii.pill)
                    .fill(if own_reacted {
                        pal.tint(pal.accent, 0.18)
                    } else {
                        pal.bg_elevated
                    })
                    .border(
                        1.0,
                        if own_reacted {
                            pal.accent
                        } else {
                            pal.border_subtle
                        },
                    )
                    .cursor(Cursor::Pointer)
                    .on_press(move |cs: &mut BubbleCardState| {
                        if let Some(ref main) = cs.main_handle {
                            let rid = rid.clone();
                            let eid = eid.clone();
                            let key = key.clone();
                            let own_id = own_id.clone();
                            main.update(move |st, _| {
                                st.emit(UiAction::ToggleReaction {
                                    room_id: rid,
                                    target_event_id: eid,
                                    emoji: key,
                                    own_reaction_event_id: own_id,
                                });
                            });
                        }
                    })
                    .child(text(&rxn.key).font(ui_style(11.5, 500.0)))
                    .child(
                        text(rxn.count.to_string())
                            .font(mono_style(9.5, 700.0))
                            .color(if own_reacted {
                                pal.accent
                            } else {
                                pal.fg_mid
                            }),
                    ),
            );
        }
        msg_col = msg_col.child(rxn_row);
    }

    wrap.pt(top_gap).hover_group().child(msg_col)
}

fn build_compact_message_body(
    chat: &BubbleChatSnapshot,
    msg: &BubbleMessageSnapshot,
    pal: &Palette,
    content_max_w: f32,
) -> El {
    let rid_open = chat.room_id.clone();
    match msg.kind {
        MessageKind::Image | MessageKind::Sticker | MessageKind::MediaAlbum => {
            let mut c = col().gap(4.0).max_w(content_max_w).min_w(0.0);
            if let Some(ref im) = msg.media_image
                && let Some([iw, ih]) = im.size()
            {
                let max_w = content_max_w.min(220.0);
                let max_h = 156.0f32;
                let scale = (max_w / iw.max(1) as f32)
                    .min(max_h / ih.max(1) as f32)
                    .min(1.0);
                let dw = (iw as f32 * scale).max(60.0);
                let dh = (ih as f32 * scale).max(48.0);
                let mut frame = el()
                    .size(dw, dh)
                    .radius(pal.radii.control)
                    .clip_corners([pal.radii.control; 4])
                    .fill(pal.bg_elevated)
                    .cursor(Cursor::Pointer)
                    .on_press(move |cs: &mut BubbleCardState| {
                        jump_to_main_window(cs, rid_open.clone());
                    })
                    .pixels_fit(im.pixels(), SurfaceFit::Fit);
                if matches!(msg.kind, MessageKind::MediaAlbum) && msg.bundle_count > 1 {
                    frame = frame.child(
                        el().pin(None, None, Some(5.0), Some(5.0))
                            .px(5.0)
                            .py(2.0)
                            .radius(pal.radii.micro)
                            .fill(pal.tint(Color::BLACK, 0.72))
                            .child(
                                text(format!("+{}", msg.bundle_count - 1))
                                    .font(TYPE_BADGE)
                                    .color(Color::WHITE),
                            ),
                    );
                }
                c = c.child(frame);
            } else {
                let fallback_lbl = if matches!(msg.kind, MessageKind::MediaAlbum)
                    && msg.bundle_count > 1
                {
                    format!("{} photos", msg.bundle_count)
                } else {
                    msg.media_filename
                        .as_deref()
                        .unwrap_or("Photo")
                        .to_owned()
                };
                c = c.child(compact_media_chip(
                    if matches!(msg.kind, MessageKind::Sticker) {
                        &icons::SPARKLES
                    } else {
                        &icons::IMAGE
                    },
                    pal.blue,
                    &fallback_lbl,
                    rid_open,
                    pal,
                    content_max_w,
                ));
            }
            if let Some(ref cap) = msg.media_caption
                && !cap.trim().is_empty()
            {
                c = c.child(build_compact_rich_text(
                    cap,
                    ui_style(12.5, 450.0),
                    pal,
                    content_max_w,
                    None,
                ));
            }
            c
        }
        MessageKind::Audio => {
            let eid = msg.event_id.clone();
            let mxc = msg.media_mxc.clone().unwrap_or_default();
            let enc = msg.media_encrypted;
            let keys = msg.media_keys.clone();
            let mime = msg.media_mimetype.clone();
            let fname = msg.media_filename.clone();
            let dur_txt = msg
                .media_duration_ms
                .map(format_duration_ms)
                .unwrap_or_else(|| "Voice".to_owned());
            row()
                .w(content_max_w.min(214.0))
                .h(34.0)
                .px(8.0)
                .gap(8.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(pal.bg_elevated)
                .border(
                    1.0,
                    if msg.is_audio_active {
                        pal.accent
                    } else {
                        pal.border_subtle
                    },
                )
                .child(
                    el().size(24.0, 24.0)
                        .center()
                        .radius(12.0)
                        .fill(pal.accent)
                        .cursor(Cursor::Pointer)
                        .on_press(move |cs: &mut BubbleCardState| {
                            if !mxc.is_empty()
                                && let Some(ref main) = cs.main_handle
                            {
                                let eid = eid.clone();
                                let mxc = mxc.clone();
                                let keys = keys.clone();
                                let mime = mime.clone();
                                let fname = fname.clone();
                                main.update(move |st, _| {
                                    st.emit(UiAction::ToggleAudio {
                                        event_id: eid,
                                        mxc,
                                        encrypted: enc,
                                        keys,
                                        mimetype: mime,
                                        filename: fname,
                                    });
                                });
                            }
                        })
                        .child(ui_icon(
                            if msg.is_audio_playing {
                                &icons::PAUSE_FILLED
                            } else {
                                &icons::PLAY_FILLED
                            },
                            11.5,
                            pal.on_accent(),
                        )),
                )
                .child(
                    el().grow(1.0)
                        .h(3.0)
                        .radius(1.5)
                        .fill(if msg.is_audio_active {
                            pal.tint(pal.accent, 0.45)
                        } else {
                            pal.border_strong
                        }),
                )
                .child(text(dur_txt).font(mono_style(10.5, 600.0)).color(pal.fg_mid))
        }
        MessageKind::Video => compact_media_chip(
            &icons::FILM,
            pal.purple,
            msg.media_caption
                .as_deref()
                .or(msg.media_filename.as_deref())
                .unwrap_or("Video"),
            rid_open,
            pal,
            content_max_w,
        ),
        MessageKind::File | MessageKind::FileBundle => {
            let mut c = col().gap(4.0).max_w(content_max_w).min_w(0.0);
            let label = if matches!(msg.kind, MessageKind::FileBundle) && msg.bundle_count > 1 {
                format!("{} files", msg.bundle_count)
            } else {
                msg.media_filename
                    .as_deref()
                    .unwrap_or("Attachment")
                    .to_owned()
            };
            c = c.child(compact_media_chip(
                &icons::FILE_TEXT,
                pal.orange,
                &label,
                rid_open,
                pal,
                content_max_w,
            ));
            if let Some(ref cap) = msg.media_caption
                && !cap.trim().is_empty()
            {
                c = c.child(build_compact_rich_text(
                    cap,
                    ui_style(12.5, 450.0),
                    pal,
                    content_max_w,
                    None,
                ));
            }
            c
        }
        MessageKind::Location => compact_media_chip(
            &icons::MAP_PIN,
            pal.red,
            "Shared location",
            rid_open,
            pal,
            content_max_w,
        ),
        MessageKind::Poll => compact_media_chip(
            &icons::BAR_CHART_2,
            pal.accent,
            &msg.body,
            rid_open,
            pal,
            content_max_w,
        ),
        _ => build_compact_rich_text(
            &msg.body,
            ui_style(13.0, 450.0),
            pal,
            content_max_w,
            Some(format!("bb-text-{}", msg.event_id)),
        ),
    }
}

/// Finds `http://` and `https://` URL byte ranges inside `body`, trimming trailing
/// sentence punctuation (`.`, `,`, `;`, `:`, `!`, `?`, quotes, and unmatched closing brackets).
pub(crate) fn extract_url_ranges(body: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let rem = &body[i..];
        let next_pos = match (rem.find("https://"), rem.find("http://")) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let Some(rel) = next_pos else {
            break;
        };
        let start = i + rel;
        let mut end = start;
        for (off, ch) in body[start..].char_indices() {
            if ch.is_whitespace() || matches!(ch, '<' | '>' | '"' | '\'') {
                break;
            }
            end = start + off + ch.len_utf8();
        }
        // Trim trailing punctuation while preserving balanced parentheses inside URLs (e.g. Wikipedia).
        while end > start {
            let Some(last) = body[start..end].chars().next_back() else {
                break;
            };
            let trim = match last {
                '.' | ',' | ';' | ':' | '!' | '?' | ']' | '}' => true,
                ')' => {
                    let slice = &body[start..end];
                    let opens = slice.bytes().filter(|&b| b == b'(').count();
                    let closes = slice.bytes().filter(|&b| b == b')').count();
                    closes > opens
                }
                _ => false,
            };
            if trim {
                end -= last.len_utf8();
            } else {
                break;
            }
        }
        let scheme_len = if body[start..].starts_with("https://") {
            8
        } else {
            7
        };
        if end > start + scheme_len {
            out.push(start..end);
        }
        i = end.max(start + 1);
    }
    out
}

fn build_compact_rich_text(
    body: &str,
    font: TextStyle,
    pal: &Palette,
    content_max_w: f32,
    key: Option<String>,
) -> El {
    let mut t = text(body)
        .font(font)
        .color(pal.fg)
        .max_w(content_max_w)
        .min_w(0.0)
        .wrap()
        .wrap_anywhere()
        .selectable(true)
        .selection_color(pal.selection_color());
    if let Some(k) = key {
        t = t.key(k);
    }
    let urls = extract_url_ranges(body);
    if !urls.is_empty() {
        let link_color = pal.blue;
        let hover_paint = LinkPaint::new().color(pal.accent).underline(pal.accent);
        let mut link_spans = Vec::with_capacity(urls.len());
        for range in urls {
            let url = body[range.clone()].to_owned();
            link_spans.push(Span::new(range.start, range.end).color(link_color));
            t = t.link(Link::new(range, url.clone()).href(url).hover(hover_paint));
        }
        t = t.spans(link_spans).on_link(|cs: &mut BubbleCardState, url: &str, _tx: &mut Tx| {
            let target = url.to_owned();
            if let Some(ref main) = cs.main_handle {
                main.update_if(move |st, _| {
                    st.emit(UiAction::OpenExternalUrl(target));
                    false
                });
            }
        });
    }
    t
}

fn compact_media_chip(
    ic: &'static rune::Icon,
    tint: Color,
    label: &str,
    room_id: String,
    pal: &Palette,
    content_max_w: f32,
) -> El {
    row()
        .w(content_max_w.min(220.0))
        .max_w(content_max_w)
        .min_w(0.0)
        .px(8.0)
        .py(6.0)
        .gap(7.0)
        .center_y()
        .radius(pal.radii.control)
        .fill(pal.bg_elevated)
        .hover_fill(pal.bg_sidebar)
        .border(1.0, pal.border_subtle)
        .cursor(Cursor::Pointer)
        .on_press(move |cs: &mut BubbleCardState| {
            jump_to_main_window(cs, room_id.clone());
        })
        .child(ui_icon(ic, 14.0, tint))
        .child(
            text(label)
                .font(ui_style(12.0, 550.0))
                .color(pal.fg)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(ui_icon(&icons::ARROW_UP_RIGHT, 12.0, pal.fg_muted))
}

