// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use chat_state::RoomState;
use rune::{
    BackdropBlur, Color, El, Key, KeyEvent, Transition, Tx, col, row, text,
};

use crate::sidebar::build_avatar;
use crate::state::UiState;
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_BODY, TYPE_META, TYPE_SUB, ui_style,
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

pub(super) const WA_BOT_COMMANDS: [(&str, &str, &str); 9] = [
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


pub(super) fn handle_autocomplete_key(st: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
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
                // Allow Enter to submit exact zero-arg commands (`/shrug`, `!wa help`, etc.)
                // instead of trapping the user in an infinite autocomplete loop.
                if ev.key == Key::Enter
                    && cand.replace_prefix.is_none()
                    && st.composer_edit.text.trim() == cand.replacement.trim()
                {
                    st.autocomplete_dismissed_text = Some(st.composer_edit.text.clone());
                    st.autocomplete_idx = 0;
                    return false;
                }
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
    false
}

pub(super) fn build_autocomplete_popup(s: &UiState, room: &RoomState, pal: &Palette) -> Option<El> {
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
