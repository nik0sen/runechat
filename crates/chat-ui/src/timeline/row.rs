// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::media::build_message_body;

use std::rc::Rc;

use chat_state::{
    MessageKind, TimelineMessage, strip_bridge_suffix,
};
use rune::{
    BackdropBlur, Color, El, Icon, Shadow, SurfaceFit, Tx,
    col, el, row, text,
};
use rune_kit::Kit;

use crate::icons::{self, ui_icon};
use crate::sidebar::build_avatar;
use crate::state::{
    ActiveModal, EmojiPickerTarget, UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_CAPTION, TYPE_META, TYPE_SENDER, TYPE_SUB, TYPE_TIME, ui_style,
};

const QUICK_REACTIONS: [&str; 4] = ["👍", "❤️", "😂", "🔥"];


pub fn build_message_row(
    s: &UiState,
    room_id: &str,
    msg: &TimelineMessage,
    pal: &Palette,
    kit: &Rc<Kit>,
    in_thread_panel: bool,
) -> El {
    build_message_row_opts(s, room_id, msg, pal, kit, in_thread_panel, false, false)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_message_row_opts(
    s: &UiState,
    room_id: &str,
    msg: &TimelineMessage,
    pal: &Palette,
    kit: &Rc<Kit>,
    in_thread_panel: bool,
    narrow_chat: bool,
    is_highlighted: bool,
) -> El {
    let compact = s.chat.compact_mode;
    let mut wrapper = col()
        .key(if in_thread_panel {
            format!("th-{}", msg.event_id)
        } else {
            msg.event_id.clone()
        })
        .w_full()
        .arrives_whole();

    if msg.show_date_divider {
        wrapper = wrapper.child(
            row()
                .w_full()
                .pt(if in_thread_panel { 10.0 } else { 16.0 })
                .pb(if in_thread_panel { 6.0 } else { 10.0 })
                .gap(10.0)
                .center_y()
                .child(el().grow(1.0).h(1.0).fill(pal.tint(pal.border_subtle, 0.75)))
                .child(
                    el().px(10.0)
                        .py(3.0)
                        .radius(pal.radii.pill)
                        .fill(pal.tint(pal.bg_mid, 0.65))
                        .border(1.0, pal.border_subtle)
                        .child(text(&msg.date_label).font(TYPE_CAPTION).color(pal.fg_muted)),
                )
                .child(el().grow(1.0).h(1.0).fill(pal.tint(pal.border_subtle, 0.75))),
        );
    }

    if msg.unread_marker_above && !in_thread_panel {
        let line_color = pal.tint(pal.accent, 0.30);
        wrapper = wrapper.child(
            row()
                .w_full()
                .pt(12.0)
                .pb(8.0)
                .gap(8.0)
                .center_y()
                .child(el().grow(1.0).h(1.0).fill(line_color))
                .child(
                    el().px(9.0)
                        .py(2.0)
                        .radius(pal.radii.pill)
                        .fill(pal.tint(pal.accent, 0.12))
                        .border(1.0, pal.tint(pal.accent, 0.32))
                        .child(text("NEW MESSAGES").font(TYPE_BADGE).color(pal.accent)),
                )
                .child(el().grow(1.0).h(1.0).fill(line_color)),
        );
    }

    if matches!(msg.kind, MessageKind::StateSummary) {
        return wrapper.child(
            row()
                .w_full()
                .py(8.0)
                .center()
                .child(
                    text(&msg.body)
                        .font(TYPE_CAPTION)
                        .color(pal.tint(pal.fg_muted, 0.80))
                        .max_w(560.0)
                        .wrap()
                        .selectable(true)
                        .selection_color(pal.selection_color()),
                ),
        );
    }

    let is_dm = s
        .chat
        .rooms
        .get(room_id)
        .is_some_and(|r| r.meta.dm_partner().is_some());
    // In 1:1 DMs, keep sender names calm neutral with a subtle weight + tone step (partner vs own);
    // reserve distinct hues for multi-person group chats.
    let (sender_font, sender_color) = if is_dm {
        if msg.is_own {
            (ui_style(13.5, 550.0), pal.fg_mid)
        } else {
            (TYPE_SENDER, pal.fg)
        }
    } else {
        (TYPE_SENDER, pal.sender_color(&msg.sender))
    };
    let av_size = if in_thread_panel {
        26.0
    } else if compact {
        24.0
    } else {
        32.0
    };
    let gutter_w = if in_thread_panel {
        30.0
    } else if compact {
        32.0
    } else {
        36.0
    };

    let (room_bridge, _) = s.chat.effective_bridge_for_room(room_id);
    let clean_sender_name = strip_bridge_suffix(&msg.sender_name, room_bridge.as_ref());

    let rid_prof = room_id.to_owned();
    let uid_prof = msg.sender.clone();
    let name_prof = clean_sender_name.to_owned();
    let av_prof = msg.sender_avatar.clone();

    let left_col = if msg.grouped_with_prev {
        col()
            .w(gutter_w)
            .pt(4.0)
            .items_center()
            .group_opacity(0.0, 0.80)
            .child(
                text(&msg.time_label)
                    .font(TYPE_TIME)
                    .color(pal.tint(pal.fg_muted, 0.72)),
            )
    } else {
        el().w(gutter_w)
            .pt(2.0)
            .on_press(move |st: &mut UiState| {
                st.open_member_profile(
                    rid_prof.clone(),
                    uid_prof.clone(),
                    name_prof.clone(),
                    av_prof.clone(),
                );
            })
            .child(build_avatar(
                s,
                msg.sender_avatar.as_deref(),
                clean_sender_name,
                &msg.sender,
                av_size,
                pal,
            ))
    };

    let mut content_col = col().grow(1.0).min_w(0.0).gap(3.0);

    if !msg.grouped_with_prev {
        let rid_p2 = room_id.to_owned();
        let uid_p2 = msg.sender.clone();
        let name_p2 = clean_sender_name.to_owned();
        let av_p2 = msg.sender_avatar.clone();
        let mut meta_row = row()
            .gap(7.0)
            .center_y()
            .child(
                el().on_press(move |st: &mut UiState| {
                    st.open_member_profile(
                        rid_p2.clone(),
                        uid_p2.clone(),
                        name_p2.clone(),
                        av_p2.clone(),
                    );
                })
                .child(text(clean_sender_name).font(sender_font).color(sender_color)),
            )
            .child(
                el().pt(1.0).child(
                    text(&msg.time_label)
                        .font(TYPE_TIME)
                        .color(pal.tint(pal.fg_muted, 0.75)),
                ),
            );
        if msg.is_edited {
            let rid_eh = room_id.to_owned();
            let eid_eh = msg.event_id.clone();
            meta_row = meta_row.child(
                el().on_press(move |st: &mut UiState| {
                    st.active_modal = Some(ActiveModal::EditHistory {
                        room_id: rid_eh.clone(),
                        event_id: eid_eh.clone(),
                    });
                })
                .child(text("(edited)").font(TYPE_CAPTION).color(pal.fg_muted)),
            );
        }
        if msg.is_pinned {
            meta_row = meta_row.child(ui_icon(&icons::PIN, 11.0, pal.tint(pal.accent, 0.80)));
        }
        if msg.is_pending {
            meta_row = meta_row.child(text("sending…").font(TYPE_CAPTION).color(pal.fg_muted));
        }
        content_col = content_col.child(meta_row);
    }

    // Quiet inline forwarded metadata (mautrix-whatsapp & Element)
    if msg.is_forwarded {
        content_col = content_col.child(
            row()
                .gap(4.0)
                .center_y()
                .child(ui_icon(&icons::FORWARD, 11.5, pal.fg_muted))
                .child(text("Forwarded").font(TYPE_CAPTION).color(pal.fg_muted)),
        );
    }

    // Reply quote chip (intrinsic width up to 540pt; click centers & highlights target message!)
    if let Some(reply) = &msg.reply_to {
        let rid_rep = room_id.to_owned();
        let target_id = reply.event_id.clone();
        let clean_reply_sender = strip_bridge_suffix(&reply.sender_name, room_bridge.as_ref());
        let reply_bar_col = if is_dm {
            pal.border_strong
        } else {
            pal.tint(pal.accent2, 0.75)
        };
        let reply_sender_col = if is_dm {
            pal.fg_mid
        } else {
            pal.tint(pal.accent2, 0.90)
        };
        content_col = content_col.child(
            row()
                .max_w(540.0)
                .min_w(0.0)
                .px(9.0)
                .py(4.0)
                .gap(6.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(pal.tint(pal.bg_mid, 0.65))
                .hover_fill(pal.bg_mid)
                .border_sides([0.0, 0.0, 0.0, 2.0], reply_bar_col)
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    st.jump_to_event_in_room(&rid_rep, &target_id, tx);
                })
                .child(
                    text(clean_reply_sender)
                        .font(ui_style(11.5, 600.0))
                        .color(reply_sender_col),
                )
                .child(
                    text(&reply.preview)
                        .font(TYPE_SUB)
                        .color(pal.fg_muted)
                        .truncate()
                        .min_w(0.0),
                ),
        );
    }

    // Main message body (with spoiler cover if needed)
    if msg.has_spoiler && !s.revealed_spoilers.contains(&msg.event_id) {
        let eid_sp = msg.event_id.clone();
        content_col = content_col.child(
            row()
                .px(10.0)
                .py(6.0)
                .gap(6.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(pal.bg_mid)
                .hover_fill(pal.bg_elevated)
                .border(1.0, pal.border_subtle)
                .on_press(move |st: &mut UiState| {
                    st.revealed_spoilers.insert(eid_sp.clone());
                })
                .child(ui_icon(&icons::EYE_OFF, 13.0, pal.fg_muted))
                .child(text("Spoiler").font(ui_style(12.0, 550.0)).color(pal.fg_mid))
                .child(text("· Click to reveal").font(TYPE_CAPTION).color(pal.fg_muted)),
        );
    } else {
        content_col = content_col.child(build_message_body(s, room_id, msg, pal, kit));
    }

    // Link previews (unified 440pt card grammar, URL tooltip, OpenExternalUrl)
    for lp in &msg.link_previews {
        let url_open = lp.url.clone();
        let mut lp_text = col().grow(1.0).min_w(0.0).gap(3.0);
        if !lp.site_name.is_empty() {
            lp_text = lp_text.child(text(&lp.site_name).font(TYPE_CAPTION).color(pal.fg_muted));
        }
        if !lp.title.is_empty() {
            lp_text = lp_text.child(
                text(&lp.title)
                    .font(TYPE_SENDER)
                    .color(pal.fg)
                    .wrap()
                    .max_lines(2)
                    .selectable(true)
                    .selection_color(pal.selection_color()),
            );
        }
        if !lp.description.is_empty() {
            lp_text = lp_text.child(
                text(&lp.description)
                    .font(TYPE_SUB)
                    .color(pal.fg_muted)
                    .wrap()
                    .max_lines(2)
                    .selectable(true)
                    .selection_color(pal.selection_color()),
            );
        }
        let mut lp_card = row()
            .max_w(440.0)
            .px(12.0)
            .py(9.0)
            .gap(10.0)
            .center_y()
            .radius(pal.radii.card)
            .fill(pal.bg_mid)
            .hover_fill(pal.bg_elevated)
            .border(1.0, pal.border_subtle)
            .help(&lp.url)
            .on_press(move |st: &mut UiState| {
                st.emit(UiAction::OpenExternalUrl(url_open.clone()));
            })
            .child(
                el().w(2.5)
                    .h(36.0)
                    .radius(1.5)
                    .fill(pal.tint(pal.accent, 0.72)),
            )
            .child(lp_text);

        if let Some(mxc) = lp.image_mxc.as_deref() {
            let k = UiState::media_cache_key(mxc, false);
            if let Some(im) = s.loaded_images.get(&k)
                && im.error().is_none()
            {
                lp_card = lp_card.child(
                    el().size(64.0, 64.0)
                        .min_w(64.0)
                        .min_h(64.0)
                        .radius(pal.radii.control)
                        .clip_corners([pal.radii.control; 4])
                        .fill(pal.bg_elevated)
                        .pixels_fit(im.pixels(), SurfaceFit::Fill),
                );
            }
        }
        content_col = content_col.child(lp_card);
    }

    // Send error + retry
    if let Some(err) = &msg.send_error {
        let txn = msg.transaction_id.clone();
        let mut err_row = row().gap(8.0).center_y().child(
            text(format!("Failed to send: {err}"))
                .font(TYPE_META)
                .color(pal.red)
                .selectable(true)
                .selection_color(pal.selection_color()),
        );
        if let Some(txn_id) = txn {
            err_row = err_row.child(
                el().px(8.0)
                    .py(3.0)
                    .radius(pal.radii.control)
                    .fill(pal.tint(pal.red, 0.2))
                    .hover_fill(pal.tint(pal.red, 0.35))
                    .on_press(move |st: &mut UiState| {
                        st.emit(UiAction::ResendEvent {
                            transaction_id: txn_id.clone(),
                        });
                    })
                    .child(text("Retry").font(TYPE_BADGE).color(pal.red)),
            );
        }
        content_col = content_col.child(err_row);
    }

    // Reactions strip (uniform 23pt pill height; trailing + add-reaction reveals on row hover)
    if !msg.reactions.is_empty() {
        let mut react_row = row().w_full().flex_wrap().gap(5.0).pt(3.0);
        for pill in &msg.reactions {
            let active = pill.own_event_id.is_some();
            let rid = room_id.to_owned();
            let eid = msg.event_id.clone();
            let emoji = pill.key.clone();
            let own_ev = pill.own_event_id.clone();
            react_row = react_row.child(
                row()
                    .h(23.0)
                    .px(7.0)
                    .gap(4.5)
                    .center_y()
                    .radius(pal.radii.pill)
                    .fill(if active {
                        pal.tint(pal.accent, 0.10)
                    } else {
                        pal.bg_mid
                    })
                    .hover_fill(pal.bg_elevated)
                    .border(
                        1.0,
                        if active {
                            pal.tint(pal.accent, 0.38)
                        } else {
                            pal.border_subtle
                        },
                    )
                    .on_press(move |st: &mut UiState| {
                        st.emit(UiAction::ToggleReaction {
                            room_id: rid.clone(),
                            target_event_id: eid.clone(),
                            emoji: emoji.clone(),
                            own_reaction_event_id: own_ev.clone(),
                        });
                    })
                    .child(text(&pill.key).font(ui_style(12.5, 400.0)).color(pal.fg))
                    .child(
                        text(pill.count.to_string())
                            .font(TYPE_TIME)
                            .color(if active { pal.accent } else { pal.fg_muted }),
                    ),
            );
        }
        let rid_add = room_id.to_owned();
        let eid_add = msg.event_id.clone();
        react_row = react_row.child(
            el().size(26.0, 23.0)
                .center()
                .radius(pal.radii.pill)
                .fill(pal.bg_mid)
                .hover_fill(pal.bg_elevated)
                .border(1.0, pal.border_subtle)
                .group_opacity(0.0, 1.0)
                .help("Add Reaction")
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    st.open_emoji_picker(
                        EmojiPickerTarget::Reaction {
                            room_id: rid_add.clone(),
                            event_id: eid_add.clone(),
                        },
                        tx,
                    );
                })
                .child(ui_icon(&icons::SMILE_PLUS, 12.5, pal.fg_muted)),
        );
        content_col = content_col.child(react_row);
    }

    // Thread reply badge (in main timeline only)
    if !in_thread_panel && msg.thread_reply_count > 0 {
        let rid = room_id.to_owned();
        let root_id = msg.event_id.clone();
        let label = if msg.thread_reply_count == 1 {
            "1 reply".to_owned()
        } else {
            format!("{} replies", msg.thread_reply_count)
        };
        content_col = content_col.child(
            row().pt(2.0).child(
                row()
                    .px(9.0)
                    .py(3.5)
                    .gap(5.0)
                    .center_y()
                    .radius(pal.radii.control)
                    .fill(pal.tint(pal.blue, 0.12))
                    .hover_fill(pal.tint(pal.blue, 0.22))
                    .border(1.0, pal.tint(pal.blue, 0.3))
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        st.open_thread(rid.clone(), root_id.clone(), tx);
                    })
                    .child(ui_icon(&icons::MESSAGE_SQUARE_TEXT, 12.0, pal.blue))
                    .child(text(label).font(TYPE_CAPTION).color(pal.blue))
                    .child(ui_icon(&icons::CHEVRON_RIGHT, 12.0, pal.blue)),
            ),
        );
    }

    // Compact read receipt footer inside content_col (never stranded far-right or occluded by hover toolbar!)
    if !in_thread_panel && !msg.read_by.is_empty() {
        let mut names: Vec<String> = msg
            .read_by
            .iter()
            .take(5)
            .map(|r| strip_bridge_suffix(&r.display_name, room_bridge.as_ref()).to_owned())
            .collect();
        if msg.read_by.len() > 5 {
            names.push(format!("+{} more", msg.read_by.len() - 5));
        }
        let seen_tip = format!("Seen by {}", names.join(", "));
        let mut rr_cluster = row().pt(2.0).gap(3.0).center_y().help(seen_tip);
        // In 1:1 DMs, the partner's avatar already communicates "Seen"; keep subtle double-check in groups.
        if msg.is_own && !is_dm {
            rr_cluster = rr_cluster.child(ui_icon(
                &icons::CHECK_CHECK,
                11.5,
                pal.tint(pal.blue, 0.72),
            ));
        }
        for reader in msg.read_by.iter().take(5) {
            rr_cluster = rr_cluster.child(build_avatar(
                s,
                reader.avatar_mxc.as_deref(),
                &reader.display_name,
                &reader.user_id,
                14.0,
                pal,
            ));
        }
        if msg.read_by.len() > 5 {
            rr_cluster = rr_cluster.child(
                text(format!("+{}", msg.read_by.len() - 5))
                    .font(TYPE_TIME)
                    .color(pal.fg_muted),
            );
        }
        content_col = content_col.child(rr_cluster);
    }

    let rid_ctx = room_id.to_owned();
    let eid_ctx = msg.event_id.clone();
    let is_real = !matches!(msg.kind, MessageKind::Redacted) && !msg.event_id.starts_with('~');
    let is_block_card = matches!(
        msg.kind,
        MessageKind::Image
            | MessageKind::Video
            | MessageKind::Audio
            | MessageKind::File
            | MessageKind::Poll
            | MessageKind::Location
            | MessageKind::Sticker
    ) || !msg.link_previews.is_empty();

    let mut msg_row = row()
        .w_full()
        .min_w(0.0)
        .px(if in_thread_panel { 6.0 } else { 8.0 })
        .pt(if msg.grouped_with_prev {
            let base = if compact { 0.5 } else { 1.5 };
            if is_block_card { base + 3.0 } else { base }
        } else if compact {
            7.0
        } else {
            12.0
        })
        .pb(if compact { 1.5 } else { 2.0 })
        .gap(if in_thread_panel { 8.0 } else { 10.0 })
        .radius(pal.radii.card)
        .fill(if is_highlighted {
            pal.tint(pal.accent, 0.16)
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(pal.tint(pal.bg_mid, 0.55))
        .hover_group()
        .on_secondary_press(move |st: &mut UiState, press, tx: &mut Tx| {
            if is_real {
                let selected_text = tx
                    .text_selection()
                    .map(|sel| sel.text().to_owned())
                    .filter(|t| !t.trim().is_empty());
                st.context_anchor = Some([press.x, press.y]);
                st.active_modal = Some(ActiveModal::MessageMenu {
                    room_id: rid_ctx.clone(),
                    event_id: eid_ctx.clone(),
                    selected_text,
                });
            }
        })
        .child(left_col)
        .child(content_col);

    // Compact frosted hover action toolbar pinned cleanly above the message text
    if is_real {
        msg_row = msg_row.child(build_hover_toolbar(
            room_id,
            msg,
            clean_sender_name,
            pal,
            in_thread_panel,
            narrow_chat,
        ));
    }

    wrapper.child(msg_row)
}

fn build_hover_toolbar(
    room_id: &str,
    msg: &TimelineMessage,
    clean_sender_name: &str,
    pal: &Palette,
    in_thread_panel: bool,
    narrow_chat: bool,
) -> El {
    let mut bar = row()
        .pin(
            None,
            Some(if msg.grouped_with_prev { -4.0 } else { -6.0 }),
            Some(6.0),
            None,
        )
        .px(4.0)
        .py(2.0)
        .gap(2.0)
        .center_y()
        .radius(pal.radii.control)
        .backdrop_blur(BackdropBlur::new(12.0).saturate(1.25))
        .fill(pal.tint(pal.bg_elevated, 0.90))
        .border(1.0, pal.border_subtle)
        .box_shadow(Shadow {
            x: 0.0,
            y: 4.0,
            blur: 12.0,
            spread: 0.0,
            color: pal.tint(Color::BLACK, 0.38),
            inset: false,
        })
        .group_opacity(0.0, 1.0)
        .raise();

    let reaction_slice = if narrow_chat || in_thread_panel {
        &QUICK_REACTIONS[..3]
    } else {
        &QUICK_REACTIONS[..]
    };
    for &emoji in reaction_slice {
        let rid = room_id.to_owned();
        let eid = msg.event_id.clone();
        let em = emoji.to_owned();
        let own_ev = msg
            .reactions
            .iter()
            .find(|r| r.key == emoji)
            .and_then(|r| r.own_event_id.clone());
        bar = bar.child(toolbar_emoji_btn(emoji, pal, move |st, _| {
            st.emit(UiAction::ToggleReaction {
                room_id: rid.clone(),
                target_event_id: eid.clone(),
                emoji: em.clone(),
                own_reaction_event_id: own_ev.clone(),
            });
        }));
    }

    // Divider separating emoji reactions from monochrome vector actions
    bar = bar.child(el().w(1.0).h(15.0).mx(3.0).fill(pal.border_subtle));

    // Full emoji picker trigger
    {
        let rid = room_id.to_owned();
        let eid = msg.event_id.clone();
        bar = bar.child(
            toolbar_icon_btn(&icons::SMILE_PLUS, pal.fg_mid, pal, move |st, tx| {
                st.open_emoji_picker(
                    EmojiPickerTarget::Reaction {
                        room_id: rid.clone(),
                        event_id: eid.clone(),
                    },
                    tx,
                );
            })
            .help("Add Reaction"),
        );
    }

    // Reply (only in main timeline; thread panel replies go directly into the thread composer)
    if !in_thread_panel {
        let eid = msg.event_id.clone();
        let sender = clean_sender_name.to_owned();
        let preview: String = msg
            .media_caption
            .as_deref()
            .unwrap_or(&msg.body)
            .chars()
            .take(72)
            .collect();
        bar = bar.child(
            toolbar_icon_btn(&icons::REPLY, pal.fg_mid, pal, move |st, tx| {
                st.start_reply(eid.clone(), sender.clone(), preview.clone(), tx);
            })
            .help("Reply"),
        );
    }

    // Thread
    if !in_thread_panel {
        let rid = room_id.to_owned();
        let root_id = msg
            .thread_root
            .clone()
            .unwrap_or_else(|| msg.event_id.clone());
        bar = bar.child(
            toolbar_icon_btn(
                &icons::MESSAGE_SQUARE_TEXT,
                pal.fg_mid,
                pal,
                move |st, tx| {
                    st.open_thread(rid.clone(), root_id.clone(), tx);
                },
            )
            .help("Reply in Thread"),
        );
    }

    // Edit (own text messages)
    if msg.is_own
        && matches!(
            msg.kind,
            MessageKind::Text | MessageKind::Emote | MessageKind::Notice
        )
    {
        let eid = msg.event_id.clone();
        let src = msg.edit_source.clone();
        bar = bar.child(
            toolbar_icon_btn(&icons::PENCIL, pal.fg_mid, pal, move |st, tx| {
                st.start_edit(eid.clone(), src.clone(), tx);
            })
            .help("Edit Message"),
        );
    }

    // More actions menu (Forward, Pin, Copy, Source, Edit History, Delete)
    {
        let rid = room_id.to_owned();
        let eid = msg.event_id.clone();
        bar = bar.child(
            toolbar_icon_btn(&icons::ELLIPSIS, pal.fg_mid, pal, move |st, tx| {
                let selected_text = tx
                    .text_selection()
                    .map(|sel| sel.text().to_owned())
                    .filter(|t| !t.trim().is_empty());
                st.context_anchor = None;
                st.active_modal = Some(ActiveModal::MessageMenu {
                    room_id: rid.clone(),
                    event_id: eid.clone(),
                    selected_text,
                });
            })
            .help("More Actions"),
        );
    }

    bar
}

fn toolbar_emoji_btn(
    emoji: &str,
    pal: &Palette,
    on_click: impl Fn(&mut UiState, &mut Tx) + 'static,
) -> El {
    el().size(26.0, 26.0)
        .center()
        .radius(pal.radii.micro)
        .hover_fill(pal.bg_mid)
        .on_press(on_click)
        .child(text(emoji).font(ui_style(13.5, 400.0)).color(pal.fg))
}

fn toolbar_icon_btn(
    ic: &'static Icon,
    color: Color,
    pal: &Palette,
    on_click: impl Fn(&mut UiState, &mut Tx) + 'static,
) -> El {
    el().size(26.0, 26.0)
        .center()
        .radius(pal.radii.micro)
        .hover_fill(pal.bg_mid)
        .on_press(on_click)
        .child(ui_icon(ic, 14.5, color))
}

