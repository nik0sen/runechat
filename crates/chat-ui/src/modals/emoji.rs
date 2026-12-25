// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::modal_shell;

use rune::{
    El, ScrollSpec, Tx, col, el, row, text, text_input,
};
use rune_kit::{Kit, ScrollBar};

use crate::state::{
    EmojiPickerTarget, UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BODY, ui_style,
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


pub(super) fn build_emoji_picker(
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

