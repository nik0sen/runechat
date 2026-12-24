// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use chat_state::{
    ComposerTarget, RoomState, format_bytes, format_duration_ms, strip_bridge_suffix,
};
use rune::tok::motion;
use rune::{
    BackdropBlur, ClipboardContent, Color, El, FileDialogOptions, Key, KeyEvent, LoopSpec,
    SurfaceFit, Transition, Tx, auto_grow, col, el, row, spacer, text, text_input,
};

use crate::icons::{self, ui_icon};
use crate::shaders::voice_record_wave_shader;
use crate::sidebar::build_avatar;
use crate::state::{EmojiPickerTarget, UiAction, UiState};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_BODY, TYPE_META, TYPE_SUB, glass_card_accent, ui_style,
};

#[derive(Clone)]
struct AutocompleteCandidate {
    /// If `Some(prefix)`, replaces the trailing token starting with `prefix`; otherwise replaces full composer text.
    replace_prefix: Option<char>,
    replacement: String,
    primary: String,
    secondary: String,
    avatar_mxc: Option<String>,
    avatar_seed: String,
    is_room_ping: bool,
    emoji_glyph: Option<&'static str>,
}

struct AutocompleteState {
    is_emoji_strip: bool,
    accent_green: bool,
    items: Vec<AutocompleteCandidate>,
}

fn resolve_autocomplete(s: &UiState, room: &RoomState) -> Option<AutocompleteState> {
    let txt = s.composer_edit.text.as_str();
    if txt.is_empty() {
        return None;
    }
    if s.autocomplete_dismissed_text.as_deref() == Some(txt) {
        return None;
    }

    // 1. Slash commands when text starts with `/` (single token)
    if txt.starts_with('/') && !txt.contains(' ') {
        let q = txt.to_ascii_lowercase();
        let items: Vec<AutocompleteCandidate> = SLASH_COMMANDS
            .iter()
            .filter(|(cmd, _, _)| cmd.starts_with(&q))
            .take(6)
            .map(|&(insert, syntax, desc)| AutocompleteCandidate {
                replace_prefix: None,
                replacement: insert.to_owned(),
                primary: syntax.to_owned(),
                secondary: desc.to_owned(),
                avatar_mxc: None,
                avatar_seed: String::new(),
                is_room_ping: false,
                emoji_glyph: None,
            })
            .collect();
        if !items.is_empty() {
            return Some(AutocompleteState {
                is_emoji_strip: false,
                accent_green: false,
                items,
            });
        }
    }

    // 2. `!wa` WhatsApp bridge commands
    if txt.starts_with("!wa") && room.is_whatsapp_room() {
        let q = txt.to_ascii_lowercase();
        let items: Vec<AutocompleteCandidate> = WA_BOT_COMMANDS
            .iter()
            .filter(|(cmd, _, _)| cmd.starts_with(&q) || q == "!wa")
            .take(6)
            .map(|&(insert, syntax, desc)| AutocompleteCandidate {
                replace_prefix: None,
                replacement: insert.to_owned(),
                primary: syntax.to_owned(),
                secondary: desc.to_owned(),
                avatar_mxc: None,
                avatar_seed: String::new(),
                is_room_ping: false,
                emoji_glyph: None,
            })
            .collect();
        if !items.is_empty() {
            return Some(AutocompleteState {
                is_emoji_strip: false,
                accent_green: true,
                items,
            });
        }
    }

    let last_word = txt.rsplit(|c: char| c.is_whitespace()).next().unwrap_or("");

    // 3. `@mention` completion (filters BEFORE sorting to stay O(M) fast on huge rooms!)
    if let Some(query) = last_word.strip_prefix('@') {
        let q = query.to_ascii_lowercase();
        let mut matched: Vec<(&String, String, Option<String>, i64)> = room
            .members
            .iter()
            .filter_map(|(uid, prof)| {
                let dn = prof
                    .displayname
                    .clone()
                    .unwrap_or_else(|| room.resolve_member_name(uid));
                let matches = q.is_empty()
                    || dn.to_ascii_lowercase().contains(&q)
                    || uid.to_ascii_lowercase().contains(&q);
                if matches {
                    let pl = room
                        .member_power_levels
                        .get(uid)
                        .copied()
                        .unwrap_or(room.default_power_level);
                    Some((uid, dn, prof.avatar_url.clone(), pl))
                } else {
                    None
                }
            })
            .collect();
        matched.sort_by(|a, b| {
            b.3.cmp(&a.3)
                .then_with(|| a.1.to_ascii_lowercase().cmp(&b.1.to_ascii_lowercase()))
        });
        matched.truncate(6);

        let include_room = q.is_empty() || "room".starts_with(&q);
        if !matched.is_empty() || include_room {
            let mut items = Vec::with_capacity(matched.len() + usize::from(include_room));
            if include_room {
                items.push(AutocompleteCandidate {
                    replace_prefix: Some('@'),
                    replacement: "@room ".to_owned(),
                    primary: "@room".to_owned(),
                    secondary: "Notify everyone in room".to_owned(),
                    avatar_mxc: None,
                    avatar_seed: String::new(),
                    is_room_ping: true,
                    emoji_glyph: None,
                });
            }
            for (uid, dn, av, _) in matched {
                items.push(AutocompleteCandidate {
                    replace_prefix: Some('@'),
                    replacement: format!("@{dn} "),
                    primary: dn,
                    secondary: uid.clone(),
                    avatar_mxc: av,
                    avatar_seed: uid.clone(),
                    is_room_ping: false,
                    emoji_glyph: None,
                });
            }
            return Some(AutocompleteState {
                is_emoji_strip: false,
                accent_green: false,
                items,
            });
        }
    }

    // 4. `:emoji` shortcode completion
    if let Some(query) = last_word.strip_prefix(':')
        && query.len() >= 2
        && !query.contains(':')
    {
        let q = query.to_ascii_lowercase();
        let items: Vec<AutocompleteCandidate> = EMOJI_SHORTCODES
            .iter()
            .filter(|(code, _)| code.contains(&q))
            .take(8)
            .map(|&(code, em)| AutocompleteCandidate {
                replace_prefix: Some(':'),
                replacement: format!("{em} "),
                primary: format!(":{code}:"),
                secondary: String::new(),
                avatar_mxc: None,
                avatar_seed: String::new(),
                is_room_ping: false,
                emoji_glyph: Some(em),
            })
            .collect();
        if !items.is_empty() {
            return Some(AutocompleteState {
                is_emoji_strip: true,
                accent_green: false,
                items,
            });
        }
    }

    None
}

fn apply_autocomplete_candidate(st: &mut UiState, cand: &AutocompleteCandidate, tx: &mut Tx) {
    if let Some(prefix) = cand.replace_prefix {
        st.replace_composer_last_token(prefix, &cand.replacement, tx);
    } else {
        let len = cand.replacement.len();
        st.composer_edit.replace_text(cand.replacement.clone());
        st.composer_edit.anchor = len;
        st.composer_edit.focus = len;
        st.autocomplete_idx = 0;
        st.autocomplete_dismissed_text = None;
        tx.focus("composer-input", false);
    }
}

pub fn dismiss_autocomplete_if_open(s: &mut UiState) -> bool {
    let Some(room) = s.chat.selected_room() else {
        return false;
    };
    if resolve_autocomplete(s, room).is_some() {
        s.autocomplete_dismissed_text = Some(s.composer_edit.text.clone());
        s.autocomplete_idx = 0;
        return true;
    }
    false
}

const SLASH_COMMANDS: [(&str, &str, &str); 17] = [
    ("/gif ", "/gif <search>", "Search and send an animated GIF"),
    ("/me ", "/me <action>", "Send an emote action"),
    ("/spoiler ", "/spoiler <text>", "Send hidden spoiler text"),
    ("/poll ", "/poll Q | Opt1 | Opt2", "Create an interactive poll"),
    ("/topic ", "/topic <text>", "Set room topic"),
    ("/roomname ", "/roomname <name>", "Change room name"),
    ("/invite ", "/invite @user:server", "Invite user to room"),
    ("/kick ", "/kick @user:server", "Kick user from room"),
    ("/ban ", "/ban @user:server", "Ban user from room"),
    ("/unban ", "/unban @user:server", "Unban user from room"),
    ("/join ", "/join #alias:server", "Join room or alias"),
    ("/leave", "/leave", "Leave current room"),
    ("/nick ", "/nick <name>", "Change your display name"),
    ("/notice ", "/notice <text>", "Send a notice message"),
    ("/shrug", "/shrug", "Send ¯\\_(ツ)_/¯"),
    ("/tableflip", "/tableflip", "Send (╯°□°)╯︵ ┻━┻"),
    ("/plain ", "/plain <text>", "Send unformatted plain text"),
];

const WA_BOT_COMMANDS: [(&str, &str, &str); 9] = [
    ("!wa help", "!wa help", "Show all mautrix-whatsapp commands"),
    ("!wa ping", "!wa ping", "Check WhatsApp bridge connection"),
    ("!wa list-logins", "!wa list-logins", "List linked WhatsApp accounts"),
    ("!wa sync", "!wa sync", "Sync contacts & WhatsApp chats"),
    ("!wa login", "!wa login", "Link a WhatsApp account (QR/code)"),
    ("!wa pm ", "!wa pm <phone>", "Start DM with phone number"),
    ("!wa search ", "!wa search <query>", "Search WhatsApp contacts"),
    ("!wa open ", "!wa open <phone>", "Open existing portal chat"),
    ("!wa set-relay", "!wa set-relay", "Configure bridge relay mode"),
];

const EMOJI_SHORTCODES: [(&str, &str); 32] = [
    ("thumbsup", "👍"),
    ("thumbsdown", "👎"),
    ("heart", "❤️"),
    ("fire", "🔥"),
    ("joy", "😂"),
    ("rofl", "🤣"),
    ("smile", "😊"),
    ("wink", "😉"),
    ("thinking", "🤔"),
    ("eyes", "👀"),
    ("clap", "👏"),
    ("pray", "🙏"),
    ("100", "💯"),
    ("rocket", "🚀"),
    ("tada", "🎉"),
    ("check", "✅"),
    ("x", "❌"),
    ("warning", "⚠️"),
    ("sob", "😭"),
    ("angry", "😡"),
    ("mindblown", "🤯"),
    ("sunglasses", "😎"),
    ("shrug", "🤷"),
    ("wave", "👋"),
    ("ok", "👌"),
    ("muscle", "💪"),
    ("sparkles", "✨"),
    ("star", "⭐"),
    ("bug", "🐛"),
    ("coffee", "☕"),
    ("pin", "📌"),
    ("lock", "🔒"),
];

pub fn build_composer(s: &UiState, room: &RoomState, pal: &Palette) -> El {
    let mut wrap = col()
        .key("composer-wrap")
        .w_full()
        .px(14.0)
        .pt(6.0)
        .pb(12.0)
        .gap(6.0)
        .fill(pal.bg);

    // Contextual autocomplete popup: @mentions, :emoji, /slash, or !wa bridge commands
    if let Some(popup) = build_autocomplete_popup(s, room, pal) {
        wrap = wrap.child(popup);
    }

    // mautrix-whatsapp bot quick-actions strip when in WhatsApp bridge bot room
    if room.is_whatsapp_bot_room() {
        let mut wa_bar = row()
            .w_full()
            .flex_wrap()
            .gap(5.0)
            .center_y()
            .child(text("MAUTRIX WA:").font(TYPE_BADGE).color(pal.green));
        for &(cmd, label, _desc) in WA_BOT_COMMANDS.iter().take(7) {
            let cmd_str = cmd.to_owned();
            wa_bar = wa_bar.child(
                el().px(7.0)
                    .py(3.0)
                    .radius(pal.radii.control)
                    .fill(pal.tint(pal.green, 0.14))
                    .hover_fill(pal.tint(pal.green, 0.26))
                    .border(1.0, pal.tint(pal.green, 0.35))
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        st.send_quick_bot_command(&cmd_str, tx);
                    })
                    .child(text(label).font(TYPE_BADGE).color(pal.green)),
            );
        }
        wrap = wrap.child(wa_bar);
    }

    // Live typing indicator bar
    if !room.typing_users.is_empty() {
        let label = if room.typing_users.len() == 1 {
            format!(
                "{} is typing…",
                room.resolve_member_name(&room.typing_users[0])
            )
        } else if room.typing_users.len() == 2 {
            format!(
                "{} and {} are typing…",
                room.resolve_member_name(&room.typing_users[0]),
                room.resolve_member_name(&room.typing_users[1])
            )
        } else {
            format!("{} people are typing…", room.typing_users.len())
        };
        wrap = wrap.child(
            row()
                .px(4.0)
                .child(text(label).font(TYPE_META).color(pal.blue)),
        );
    }

    // Reply or Edit target banner
    match &s.chat.composer_target {
        ComposerTarget::Normal => {}
        ComposerTarget::Reply {
            sender_name,
            preview,
            ..
        } => {
            wrap = wrap.child(
                row()
                    .w_full()
                    .px(10.0)
                    .py(6.0)
                    .gap(8.0)
                    .center_y()
                    .radius(pal.radii.control)
                    .fill(pal.bg_mid)
                    .border_sides([0.0, 0.0, 0.0, 3.0], pal.blue)
                    .child(
                        text(format!("Replying to {sender_name}:"))
                            .font(TYPE_META)
                            .color(pal.blue),
                    )
                    .child(
                        text(preview)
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
                            .on_press(|st: &mut UiState| {
                                st.cancel_composer_target();
                            })
                            .child(ui_icon(&icons::X, 13.0, pal.fg_muted)),
                    ),
            );
        }
        ComposerTarget::Edit {
            original_preview, ..
        } => {
            wrap = wrap.child(
                row()
                    .w_full()
                    .px(10.0)
                    .py(6.0)
                    .gap(8.0)
                    .center_y()
                    .radius(pal.radii.control)
                    .fill(pal.bg_mid)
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
                            .on_press(|st: &mut UiState| {
                                st.cancel_composer_target();
                            })
                            .child(ui_icon(&icons::X, 13.0, pal.fg_muted)),
                    ),
            );
        }
    }

    // Staged attachments strip (with live image thumbnail previews!)
    if !s.chat.staged_attachments.is_empty() {
        let mut att_row = row().w_full().flex_wrap().gap(6.0);
        for att in &s.chat.staged_attachments {
            let att_id = att.id;
            let sz = format_bytes(att.bytes.len() as u64);
            let mut chip = row()
                .px(7.0)
                .py(5.0)
                .gap(7.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(pal.bg_mid)
                .border(1.0, pal.accent2);
            if let Some(im) = s.staged_thumbs.get(&att_id)
                && im.size().is_some()
            {
                chip = chip.child(
                    el().size(36.0, 36.0)
                        .radius(pal.radii.micro)
                        .clip_corners([pal.radii.micro; 4])
                        .pixels_fit(im.pixels(), SurfaceFit::Fill),
                );
            }
            chip = chip
                .child(
                    col()
                        .gap(1.0)
                        .child(text(&att.filename).font(TYPE_META).color(pal.fg))
                        .child(text(sz).font(TYPE_BADGE).color(pal.fg_muted)),
                )
                .child(
                    el().size(20.0, 20.0)
                        .center()
                        .radius(pal.radii.micro)
                        .hover_fill(pal.bg_elevated)
                        .on_press(move |st: &mut UiState| {
                            st.remove_staged_attachment(att_id);
                        })
                        .child(ui_icon(&icons::X, 12.0, pal.red)),
                );
            att_row = att_row.child(chip);
        }
        wrap = wrap.child(att_row);
    }

    // Optional Markdown formatting bar (wraps selection or inserts at caret!)
    if s.show_format_bar {
        wrap = wrap.child(
            row()
                .w_full()
                .gap(5.0)
                .center_y()
                .px(2.0)
                .child(fmt_wrap_btn("B", "**", "**", "bold", pal))
                .child(fmt_wrap_btn("I", "*", "*", "italic", pal))
                .child(fmt_wrap_btn("S", "~~", "~~", "strike", pal))
                .child(fmt_wrap_btn("`code`", "`", "`", "code", pal))
                .child(fmt_wrap_btn("```", "```\n", "\n```", "code", pal))
                .child(fmt_btn("> Quote", "> ", pal))
                .child(fmt_btn("Spoiler", "/spoiler ", pal))
                .child(spacer())
                .child(
                    row()
                        .px(8.0)
                        .py(3.5)
                        .gap(5.0)
                        .center_y()
                        .radius(pal.radii.micro)
                        .fill(pal.bg_mid)
                        .hover_fill(pal.bg_elevated)
                        .on_press(|st: &mut UiState, tx: &mut Tx| {
                            if let Some(rid) = st.chat.selected_room_id.clone() {
                                st.open_create_poll(rid, tx);
                            }
                        })
                        .child(ui_icon(&icons::BAR_CHART_2, 12.0, pal.accent))
                        .child(text("Poll").font(TYPE_BADGE).color(pal.accent)),
                ),
        );
    }

    // Voice recording live bar (specular glass + animated GPU acoustic spectrum)
    if s.voice_rec.active || s.voice_rec.encoding {
        let rid_send = room.meta.room_id.clone();
        let rec_inner = row()
            .key("voice-rec-bar")
            .w_full()
            .px(12.0)
            .py(9.0)
            .gap(10.0)
            .center_y()
            .transition(Transition::scale(0.98).combined(Transition::opacity()))
            .child(
                el().size(9.0, 9.0)
                    .radius(4.5)
                    .fill(pal.red)
                    .looping(LoopSpec::opacity(1.1, 0.0, 0.25, 1.0)),
            )
            .child(
                text(if s.voice_rec.encoding {
                    "Encoding…"
                } else {
                    "Recording"
                })
                .font(TYPE_META)
                .color(pal.red),
            )
            .child(
                text(format_duration_ms(s.voice_rec.elapsed_ms))
                    .font(ui_style(14.0, 700.0))
                    .color(pal.fg)
                    .live_text(&s.voice_rec_time_live),
            )
            .child(
                el().grow(1.0)
                    .min_w(80.0)
                    .h(26.0)
                    .fill(Color::TRANSPARENT)
                    .shader(voice_record_wave_shader(s.voice_rec.encoding, pal)),
            )
            .child(
                el().px(10.0)
                    .py(5.0)
                    .radius(pal.radii.control)
                    .fill(pal.bg_mid)
                    .border(1.0, pal.border_subtle)
                    .hover_fill(pal.bg_elevated)
                    .press_scale(0.95)
                    .motion(motion::SNAP)
                    .on_press(|st: &mut UiState| st.emit(UiAction::CancelVoiceRecording))
                    .child(text("Cancel").font(TYPE_META).color(pal.fg_mid)),
            )
            .child(
                row()
                    .px(12.0)
                    .py(5.0)
                    .gap(6.0)
                    .center_y()
                    .radius(pal.radii.control)
                    .fill(pal.green)
                    .hover_fill(pal.tint(pal.green, 0.88))
                    .press_scale(0.95)
                    .motion(motion::SNAP)
                    .on_press(move |st: &mut UiState| {
                        if !st.voice_rec.encoding {
                            st.emit(UiAction::StopAndSendVoiceRecording {
                                room_id: rid_send.clone(),
                            });
                        }
                    })
                    .child(ui_icon(&icons::SEND_HORIZONTAL, 13.0, pal.on_accent()))
                    .child(
                        text("Send Voice")
                            .font(ui_style(12.5, 700.0))
                            .color(pal.on_accent()),
                    ),
            );
        let rec_bar = glass_card_accent(rec_inner, pal, pal.red, pal.radii.panel, true);
        return wrap.child(rec_bar);
    }

    let raw_room_name = room.display_name();
    let clean_room_name = strip_bridge_suffix(&raw_room_name, room.bridge.as_ref());
    let placeholder = if !s.chat.staged_attachments.is_empty() {
        "Add a caption…".to_owned()
    } else if room.is_whatsapp_bot_room() {
        "Send a !wa command (e.g. !wa help, !wa ping, !wa pm <phone>)…".to_owned()
    } else {
        format!("Message {clean_room_name}…")
    };

    let field = text_input(&s.composer_edit, TYPE_BODY)
        .key("composer-input")
        .label("Message composer")
        .w_full()
        .min_w(0.0)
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
            // Keyboard navigation for active @ / / : / !wa autocomplete popup
            let ac = st
                .chat
                .selected_room()
                .and_then(|r| resolve_autocomplete(st, r));
            if let Some(ac) = ac {
                let n = ac.items.len();
                match ev.key {
                    Key::Up => {
                        st.autocomplete_idx = if st.autocomplete_idx == 0 {
                            n - 1
                        } else {
                            st.autocomplete_idx - 1
                        };
                        return true;
                    }
                    Key::Down => {
                        st.autocomplete_idx = (st.autocomplete_idx + 1) % n;
                        return true;
                    }
                    Key::Tab | Key::Enter if !ev.mods.shift => {
                        let idx = st.autocomplete_idx.min(n - 1);
                        let cand = ac.items[idx].clone();
                        apply_autocomplete_candidate(st, &cand, tx);
                        return true;
                    }
                    Key::Escape => {
                        st.autocomplete_dismissed_text = Some(st.composer_edit.text.clone());
                        st.autocomplete_idx = 0;
                        return true;
                    }
                    _ => {}
                }
            }
            if ev.key == Key::Up && st.composer_edit.text.is_empty() {
                return st.start_edit_last_own_message(tx);
            }
            false
        })
        .on_input_paste(
            |st: &mut UiState, content: &ClipboardContent, _tx: &mut Tx| {
                if let Some(img) = content.image() {
                    let png_bytes = img.png().to_vec();
                    let (w, h) = img.size();
                    st.stage_pasted_image(png_bytes, w, h);
                    return true;
                }
                if !content.files().is_empty() {
                    st.stage_attachment_paths(content.files());
                    return true;
                }
                false
            },
        )
        .on_submit(|st: &mut UiState, tx: &mut Tx| {
            st.send_current_message(tx);
        });

    let can_send =
        !s.composer_edit.text.trim().is_empty() || !s.chat.staged_attachments.is_empty();

    let bar = row()
        .w_full()
        .min_w(0.0)
        .px(7.0)
        .py(6.0)
        .gap(4.0)
        .items_end()
        .radius(pal.radii.card)
        .fill(pal.bg_mid)
        .border(1.0, pal.border_subtle)
        .focus_within_ring(1.0, 0.0, pal.tint(pal.accent, 0.55))
        .child(
            el().key("attach-file-btn")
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
                .child(ui_icon(&icons::PAPERCLIP, 16.0, pal.fg_muted)),
        )
        .child(
            el().key("format-bar-toggle")
                .size(28.0, 28.0)
                .center()
                .radius(pal.radii.control)
                .fill(if s.show_format_bar {
                    pal.tint(pal.accent, 0.16)
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.bg_elevated)
                .help("Formatting & Poll toolbar")
                .on_press(|st: &mut UiState| st.show_format_bar = !st.show_format_bar)
                .child(
                    text("Aa")
                        .font(ui_style(12.0, 650.0))
                        .color(if s.show_format_bar {
                            pal.accent
                        } else {
                            pal.fg_muted
                        }),
                ),
        )
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .min_h(28.0)
                .px(4.0)
                .center_y()
                .child(auto_grow(field, 1, 7).grow(1.0).min_w(0.0)),
        )
        .child(
            el().key("composer-gif-btn")
                .h(28.0)
                .px(6.0)
                .center()
                .radius(pal.radii.control)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.bg_elevated)
                .help("Send an animated GIF")
                .help_keys(["Ctrl", "G"])
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.open_gif_picker(None, tx);
                })
                .child(
                    el().px(4.5)
                        .py(1.5)
                        .radius(pal.radii.micro)
                        .border(1.2, pal.fg_muted)
                        .child(text("GIF").font(TYPE_BADGE).color(pal.fg_mid)),
                ),
        )
        .child(
            el().key("composer-emoji-btn")
                .size(28.0, 28.0)
                .center()
                .radius(pal.radii.control)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.bg_elevated)
                .help("Insert emoji")
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.open_emoji_picker(EmojiPickerTarget::Composer, tx);
                })
                .child(ui_icon(&icons::SMILE, 16.0, pal.fg_muted)),
        )
        .child(
            el().key("voice-record-btn")
                .size(28.0, 28.0)
                .center()
                .radius(pal.radii.control)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.tint(pal.red, 0.2))
                .help("Record voice note")
                .on_press(|st: &mut UiState| st.emit(UiAction::StartVoiceRecording))
                .child(ui_icon(&icons::MIC, 16.0, pal.fg_muted)),
        )
        .child(
            el().key("send-msg-btn")
                .size(30.0, 28.0)
                .center()
                .radius(pal.radii.control)
                .fill(if can_send {
                    pal.accent
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(if can_send {
                    pal.yellow
                } else {
                    pal.bg_elevated
                })
                .press_scale(0.95)
                .help("Send message")
                .help_keys(["Enter"])
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.send_current_message(tx);
                })
                .child(ui_icon(
                    &icons::SEND_HORIZONTAL,
                    15.0,
                    if can_send {
                        pal.on_accent()
                    } else {
                        pal.fg_muted
                    },
                )),
        );

    let mut out = wrap.child(bar);
    if let Some(err) = &s.voice_rec.error {
        out = out.child(text(err).font(TYPE_META).color(pal.red));
    }
    out
}

fn fmt_wrap_btn(
    label: &str,
    prefix: &'static str,
    suffix: &'static str,
    placeholder: &'static str,
    pal: &Palette,
) -> El {
    el().px(7.0)
        .py(3.0)
        .radius(pal.radii.micro)
        .fill(pal.bg_mid)
        .hover_fill(pal.bg_elevated)
        .border(1.0, pal.border_subtle)
        .on_press(move |st: &mut UiState, tx: &mut Tx| {
            st.wrap_composer_selection(prefix, suffix, placeholder, tx);
        })
        .child(text(label).font(TYPE_BADGE).color(pal.fg_mid))
}

fn fmt_btn(label: &str, snippet: &str, pal: &Palette) -> El {
    let sn = snippet.to_owned();
    el().px(7.0)
        .py(3.0)
        .radius(pal.radii.micro)
        .fill(pal.bg_mid)
        .hover_fill(pal.bg_elevated)
        .border(1.0, pal.border_subtle)
        .on_press(move |st: &mut UiState, tx: &mut Tx| {
            st.insert_composer_text(&sn, tx);
        })
        .child(text(label).font(TYPE_BADGE).color(pal.fg_mid))
}

fn build_autocomplete_popup(s: &UiState, room: &RoomState, pal: &Palette) -> Option<El> {
    let ac = resolve_autocomplete(s, room)?;
    let active_idx = s.autocomplete_idx.min(ac.items.len().saturating_sub(1));

    if ac.is_emoji_strip {
        let mut strip = row()
            .key("composer-ac-emoji")
            .w_full()
            .flex_wrap()
            .padding(6.0)
            .gap(5.0)
            .radius(pal.radii.card)
            .backdrop_blur(BackdropBlur::new(12.0).saturate(1.2))
            .fill(pal.tint(pal.bg_elevated, 0.92))
            .border(1.0, pal.border_strong)
            .transition(Transition::offset(0.0, 6.0).combined(Transition::opacity()));
        for (i, cand) in ac.items.into_iter().enumerate() {
            let selected = i == active_idx;
            let em = cand.emoji_glyph.unwrap_or("");
            let code = cand.primary.clone();
            let c_click = cand;
            strip = strip.child(
                row()
                    .px(8.0)
                    .py(4.0)
                    .gap(5.0)
                    .center_y()
                    .radius(pal.radii.micro)
                    .fill(if selected {
                        pal.tint(pal.accent, 0.18)
                    } else {
                        pal.bg_mid
                    })
                    .hover_fill(pal.border_subtle)
                    .border(
                        1.0,
                        if selected {
                            pal.accent
                        } else {
                            Color::TRANSPARENT
                        },
                    )
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        apply_autocomplete_candidate(st, &c_click, tx);
                    })
                    .child(text(em).font(ui_style(14.0, 500.0)).color(pal.fg))
                    .child(
                        text(code)
                            .font(TYPE_BADGE)
                            .color(if selected { pal.accent } else { pal.fg_muted }),
                    ),
            );
        }
        return Some(strip);
    }

    let border_col = if ac.accent_green {
        pal.green
    } else {
        pal.border_strong
    };
    let mut list = col()
        .key("composer-ac-list")
        .w_full()
        .padding(6.0)
        .gap(3.0)
        .radius(pal.radii.card)
        .backdrop_blur(BackdropBlur::new(12.0).saturate(1.2))
        .fill(pal.tint(pal.bg_elevated, 0.92))
        .border(1.0, border_col)
        .transition(Transition::offset(0.0, 6.0).combined(Transition::opacity()));

    for (i, cand) in ac.items.into_iter().enumerate() {
        let selected = i == active_idx;
        let primary_color = if cand.is_room_ping {
            pal.orange
        } else if ac.accent_green {
            pal.green
        } else if cand.replace_prefix == Some('@') {
            pal.fg
        } else {
            pal.accent
        };
        let mut r = row()
            .w_full()
            .px(8.0)
            .py(5.0)
            .gap(8.0)
            .center_y()
            .radius(pal.radii.micro)
            .fill(if selected {
                pal.bg_mid
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(pal.bg_mid)
            .border(
                1.0,
                if selected {
                    pal.tint(pal.accent, 0.45)
                } else {
                    Color::TRANSPARENT
                },
            );
        if cand.replace_prefix == Some('@') && !cand.is_room_ping {
            r = r.child(build_avatar(
                s,
                cand.avatar_mxc.as_deref(),
                &cand.primary,
                &cand.avatar_seed,
                20.0,
                pal,
            ));
        }
        r = r
            .child(
                text(&cand.primary)
                    .font(if cand.replace_prefix == Some('@') && !cand.is_room_ping {
                        TYPE_BODY
                    } else {
                        TYPE_META
                    })
                    .color(primary_color),
            )
            .child(
                text(&cand.secondary)
                    .font(if cand.replace_prefix == Some('@') && !cand.is_room_ping {
                        TYPE_BADGE
                    } else {
                        TYPE_SUB
                    })
                    .color(pal.fg_muted)
                    .truncate()
                    .grow(1.0)
                    .min_w(0.0),
            );
        if selected {
            r = r.child(text("Tab ↵").font(TYPE_BADGE).color(pal.fg_muted));
        }
        let c_click = cand;
        list = list.child(r.on_press(move |st: &mut UiState, tx: &mut Tx| {
            apply_autocomplete_candidate(st, &c_click, tx);
        }));
    }
    Some(list)
}
