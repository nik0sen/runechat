// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::sync::{Arc, Mutex};

use gomuks_client::{
    ClientState, ConnectionStatus, MatrixEvent, RoomMeta, SyncComplete, SyncRoom, TimelineTuple,
};
use rune::{Env, Key, KeyEvent, Mods, Runtime, TextEdit};
use serde_json::json;

use crate::composer::editing::{
    LinePrefixKind, handle_composer_key, indent_list_lines_edit, smart_backspace_edit,
    smart_newline_edit, toggle_line_prefix_edit, toggle_wrap_edit, try_paste_url_over_selection,
    try_wrap_selection_delimiter,
};
use crate::composer::markdown_spans::{
    has_wa_unsupported_markdown, parse_composer_markdown_spans,
};
use crate::theme::{Palette, ThemeConfig};
use crate::{FocusComposerMode, UiAction, UiState, handle_key_capture, view};

fn test_palette() -> Palette {
    Palette::from_config(ThemeConfig::default())
}

#[test]
fn live_markdown_spans_style_rich_constructs_and_ignore_snake_case() {
    let pal = test_palette();

    // Plain 1-line text takes zero-alloc fast path
    let plain = parse_composer_markdown_spans("Hello team", &pal);
    assert!(plain.spans.is_empty());
    assert!(plain.strikes.is_empty());

    // snake_case_ident must never italicize
    let snake = parse_composer_markdown_spans("check snake_case_ident now", &pal);
    assert!(snake.spans.iter().all(|sp| !sp.italic));

    // Structured message with heading, bold, italic, code, strike, list, quote, link, mention
    let doc = "# Summary\nHello **bold** *ital* ~~old~~ `code` [docs](https://example.test) @alice\n- item one\n> quoted line\n```rust\nlet x = 1;\n```";
    let parsed = parse_composer_markdown_spans(doc, &pal);
    assert!(!parsed.spans.is_empty());
    assert!(parsed.spans.iter().any(|sp| sp.weight == Some(700.0))); // bold
    assert!(parsed.spans.iter().any(|sp| sp.italic)); // italic + quote
    assert!(parsed.spans.iter().any(|sp| sp.mono)); // code + fence + list marker
    assert!(parsed.spans.iter().any(|sp| sp.underline.is_some())); // link
    assert_eq!(parsed.strikes.len(), 1);
    let (s0, s1, _) = parsed.strikes[0];
    assert_eq!(&doc[s0..s1], "old");

    // Escaped multi-byte UTF-8 chars (`\ñ`, `\😀`, `\é`) must never panic on char boundaries
    let escaped_utf8 = "1. \\ñ *\\😀* **\\é** ~~\\ü~~\r\n> quote\r\n| a | b |\r\n| - | - |";
    let escaped_parsed = parse_composer_markdown_spans(escaped_utf8, &pal);
    assert!(!escaped_parsed.spans.is_empty());
    assert!(has_wa_unsupported_markdown(escaped_utf8));
}

#[test]
fn wa_unsupported_markdown_detects_headings_and_tables_outside_fences() {
    assert!(!has_wa_unsupported_markdown(
        "Hello **bold** and *italic*\n- bullet 1\n- bullet 2\n> quote"
    ));
    assert!(has_wa_unsupported_markdown("# Release Notes\n- item"));
    assert!(has_wa_unsupported_markdown(
        "| Col A | Col B |\n| --- | --- |\n| 1 | 2 |"
    ));
    assert!(!has_wa_unsupported_markdown(
        "```md\n# Heading inside code\n| A | B |\n| --- | --- |\n```"
    ));
}

#[test]
fn toggle_wrap_handles_unwrap_word_expansion_and_centered_caret() {
    let mut edit = TextEdit::new("hello world");
    // Caret inside "world" with empty selection expands to word
    edit.anchor = 8;
    edit.focus = 8;
    toggle_wrap_edit(&mut edit, "**", "**");
    assert_eq!(edit.text, "hello **world**");

    // Repeating toggle cleanly unwraps back to plain text
    toggle_wrap_edit(&mut edit, "**", "**");
    assert_eq!(edit.text, "hello world");

    // Italic inside **bold** upgrades to ***bold*** instead of downgrading to *bold*
    let mut bold_edit = TextEdit::new("**world**");
    bold_edit.anchor = 2;
    bold_edit.focus = 7;
    toggle_wrap_edit(&mut bold_edit, "*", "*");
    assert_eq!(bold_edit.text, "***world***");

    // Caret in empty whitespace inserts centered markers without junk placeholder text
    let mut empty_edit = TextEdit::new("hello  world");
    empty_edit.anchor = 6;
    empty_edit.focus = 6;
    toggle_wrap_edit(&mut empty_edit, "`", "`");
    assert_eq!(empty_edit.text, "hello `` world");
    assert_eq!(empty_edit.anchor, 7);
    assert_eq!(empty_edit.focus, 7);
}

#[test]
fn smart_newline_backspace_and_tab_handle_lists_and_quotes() {
    // Bullet continuation + empty-item exit
    let mut edit = TextEdit::new("- first item");
    edit.anchor = edit.text.len();
    edit.focus = edit.text.len();
    assert!(smart_newline_edit(&mut edit));
    assert_eq!(edit.text, "- first item\n- ");

    // Pressing newline again on empty bullet cleanly exits the list
    assert!(smart_newline_edit(&mut edit));
    assert_eq!(edit.text, "- first item\n");

    // Numbered list increments automatically
    let mut num_edit = TextEdit::new("1. step one");
    num_edit.anchor = num_edit.text.len();
    num_edit.focus = num_edit.text.len();
    assert!(smart_newline_edit(&mut num_edit));
    assert_eq!(num_edit.text, "1. step one\n2. ");

    // Smart Backspace removes the auto-inserted `2. ` in one keystroke
    assert!(smart_backspace_edit(&mut num_edit));
    assert_eq!(num_edit.text, "1. step one\n");

    // Tab / Shift+Tab indents & dedents list lines
    let mut tab_edit = TextEdit::new("- nested");
    tab_edit.anchor = tab_edit.text.len();
    tab_edit.focus = tab_edit.text.len();
    assert!(indent_list_lines_edit(&mut tab_edit, false));
    assert_eq!(tab_edit.text, "  - nested");
    assert!(indent_list_lines_edit(&mut tab_edit, true));
    assert_eq!(tab_edit.text, "- nested");

    // Line-prefix toggle applies and removes bullets across multi-line selection
    let mut multi = TextEdit::new("alpha\nbeta");
    multi.anchor = 0;
    multi.focus = multi.text.len();
    toggle_line_prefix_edit(&mut multi, LinePrefixKind::Bullet);
    assert_eq!(multi.text, "- alpha\n- beta");
    toggle_line_prefix_edit(&mut multi, LinePrefixKind::Bullet);
    assert_eq!(multi.text, "alpha\nbeta");
}

#[test]
fn delimiter_wrap_and_paste_url_over_selection_work_cleanly() {
    let mut edit = TextEdit::new("make this pop");
    edit.anchor = 5;
    edit.focus = 9; // "this"
    assert!(try_wrap_selection_delimiter(&mut edit, "*"));
    assert_eq!(edit.text, "make *this* pop");
    // Second `*` upgrades italic to bold seamlessly!
    assert!(try_wrap_selection_delimiter(&mut edit, "*"));
    assert_eq!(edit.text, "make **this** pop");

    let mut link_edit = TextEdit::new("read the guide now");
    link_edit.anchor = 9;
    link_edit.focus = 14; // "guide"
    assert!(try_paste_url_over_selection(
        &mut link_edit,
        "https://example.test/docs"
    ));
    assert_eq!(
        link_edit.text,
        "read the [guide](https://example.test/docs) now"
    );
}

fn build_demo_room_state(is_whatsapp: bool) -> (UiState, Arc<Mutex<Vec<UiAction>>>) {
    let actions: Arc<Mutex<Vec<UiAction>>> = Arc::new(Mutex::new(Vec::new()));
    let sink_ref = Arc::clone(&actions);

    let mut st = UiState::new("https://matrix.example.org");
    st.action_sink = Some(Arc::new(move |act| {
        sink_ref.lock().unwrap().push(act);
    }));
    st.chat.set_connection(ConnectionStatus::Connected);
    st.chat.set_client_state(ClientState {
        user_id: "@me:example.org".into(),
        is_logged_in: true,
        is_verified: true,
        is_initialized: true,
        ..Default::default()
    });

    let mut sync = SyncComplete::default();
    let mut events = vec![
        MatrixEvent {
            rowid: 1,
            event_id: "$msg1".into(),
            room_id: "!room1:example.org".into(),
            sender: "@alice:example.org".into(),
            event_type: "m.room.message".into(),
            timestamp: 1_700_000_000_000,
            content: json!({
                "msgtype": "m.text",
                "body": "Can you share the full release summary?"
            }),
            ..Default::default()
        },
        MatrixEvent {
            rowid: 2,
            event_id: "$mem1".into(),
            room_id: "!room1:example.org".into(),
            sender: "@alice:example.org".into(),
            event_type: "m.room.member".into(),
            state_key: Some("@alice:example.org".into()),
            timestamp: 1_700_000_000_000,
            content: json!({
                "membership": "join",
                "displayname": "Alice"
            }),
            ..Default::default()
        },
    ];
    let mut state_map: std::collections::HashMap<String, std::collections::HashMap<String, i64>> =
        std::collections::HashMap::new();
    state_map
        .entry("m.room.member".into())
        .or_default()
        .insert("@alice:example.org".into(), 2);

    if is_whatsapp {
        events.push(MatrixEvent {
            rowid: 3,
            event_id: "$bridge1".into(),
            room_id: "!room1:example.org".into(),
            sender: "@whatsappbot:example.org".into(),
            event_type: "m.bridge".into(),
            state_key: Some("whatsapp".into()),
            timestamp: 1_700_000_000_000,
            content: json!({
                "protocol": { "id": "whatsapp", "displayname": "WhatsApp" }
            }),
            ..Default::default()
        });
        state_map
            .entry("m.bridge".into())
            .or_default()
            .insert("whatsapp".into(), 3);
    }

    sync.rooms.insert(
        "!room1:example.org".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!room1:example.org".into(),
                name: Some("Project Updates".into()),
                ..Default::default()
            }),
            timeline: vec![TimelineTuple {
                event_rowid: 1,
                timeline_rowid: 1,
            }],
            state: state_map,
            events,
            ..Default::default()
        },
    );
    st.chat.apply_sync_complete(sync);
    (st, actions)
}

#[test]
fn focus_composer_sheet_lifecycle_split_preview_shortcuts_and_caret_autocomplete() {
    let (st, actions) = build_demo_room_state(true);
    let env = Env::new(true, 1.0);
    let mut rt = Runtime::new(st, view, (1280.0, 820.0), env);
    rt.frame(0.0);

    // 0. Clicking & typing into inline composer-input works cleanly
    let inline_rect = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("composer-input"))
        .expect("composer-input must render")
        .rect;
    rt.pointer_move(inline_rect[0] + 12.0, inline_rect[1] + 8.0);
    rt.pointer_down(inline_rect[0] + 12.0, inline_rect[1] + 8.0);
    rt.pointer_up(inline_rect[0] + 12.0, inline_rect[1] + 8.0);
    rt.frame(0.01);
    rt.key(KeyEvent {
        key: Key::Text("Q".into()),
        mods: Mods::default(),
    });
    rt.frame(0.02);
    assert_eq!(rt.state.composer_edit.text, "Q");
    rt.update(|st, _| st.composer_edit.replace_text(""));
    rt.frame(0.03);

    // 1. Ctrl+\ toggles sidebar (while Ctrl+B stays free for Bold formatting!)
    let ctrl_backslash = KeyEvent {
        key: Key::Command('\\'),
        mods: Mods {
            ctrl: true,
            ..Default::default()
        },
    };
    let ctrl_b = KeyEvent {
        key: Key::Command('b'),
        mods: Mods {
            ctrl: true,
            ..Default::default()
        },
    };
    rt.update(|st, tx| {
        assert!(!handle_key_capture(st, &ctrl_b, tx));
        assert!(handle_key_capture(st, &ctrl_backslash, tx));
    });
    assert!(rt.state.sidebar_collapsed);
    rt.update(|st, tx| {
        assert!(handle_key_capture(st, &ctrl_backslash, tx));
    });
    assert!(!rt.state.sidebar_collapsed);

    // 2. Caret-aware @mention autocomplete works in paragraph 1 of a multi-line draft
    rt.update(|st, tx| {
        st.composer_edit.replace_text("Ping @al\n\nSecond paragraph");
        st.composer_edit.anchor = 8;
        st.composer_edit.focus = 8;
        let tab = KeyEvent {
            key: Key::Tab,
            mods: Mods::default(),
        };
        assert!(handle_composer_key(st, &tab, tx, false));
    });
    assert_eq!(
        rt.state.composer_edit.text,
        "Ping @Alice \n\nSecond paragraph"
    );

    // 3. Open Focus Composer Sheet via Ctrl+Shift+E with a heading + bullet draft
    rt.update(|st, tx| {
        st.composer_edit
            .replace_text("# Summary\n- first point");
        st.composer_edit.anchor = st.composer_edit.text.len();
        st.composer_edit.focus = st.composer_edit.text.len();
        let ctrl_shift_e = KeyEvent {
            key: Key::Command('e'),
            mods: Mods {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
        };
        assert!(handle_key_capture(st, &ctrl_shift_e, tx));
    });
    assert!(rt.state.focus_composer.open);
    assert_eq!(rt.state.focus_composer.mode, FocusComposerMode::Split);
    rt.frame(1.0 / 60.0);

    let elems = rt.elements();
    let editor_rect = elems
        .iter()
        .find(|e| e.key.as_deref() == Some("focus-editor-pane"))
        .expect("focus-editor-pane must render")
        .rect;
    let preview_rect = elems
        .iter()
        .find(|e| e.key.as_deref() == Some("focus-preview-pane"))
        .expect("focus-preview-pane must render in Split mode")
        .rect;
    assert!(editor_rect[2] > 200.0 && editor_rect[3] > 200.0);
    assert!(preview_rect[2] > 200.0 && preview_rect[3] > 200.0);
    // WhatsApp bridge hint appears for `# Summary` heading in a WA room
    assert!(elems.iter().any(|e| e.key.as_deref() == Some("focus-wa-hint")));

    // 3b. Clicking in the lower empty area of focus-composer-input and typing must insert text
    //     (both in Split mode and after switching to Write mode!)
    rt.frame(0.5);
    let settled_input_rect = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("focus-composer-input"))
        .expect("focus-composer-input must render")
        .rect;
    let cx = settled_input_rect[0] + 24.0;
    let cy = settled_input_rect[1] + settled_input_rect[3] - 32.0;
    rt.pointer_move(cx, cy);
    rt.pointer_down(cx, cy);
    rt.pointer_up(cx, cy);
    rt.frame(0.52);
    rt.key(KeyEvent {
        key: Key::Text("Z".into()),
        mods: Mods::default(),
    });
    rt.frame(0.54);
    assert!(
        rt.state.composer_edit.text.contains('Z'),
        "typing inside focus-composer-input must insert text; got {:?}",
        rt.state.composer_edit.text
    );
    // Switch to Write mode and verify typing still works immediately
    rt.click("focus-mode-write");
    rt.frame(0.56);
    rt.key(KeyEvent {
        key: Key::Text("W".into()),
        mods: Mods::default(),
    });
    rt.frame(0.58);
    assert!(
        rt.state.composer_edit.text.contains('W'),
        "typing in Write mode must work without losing focus; got {:?}",
        rt.state.composer_edit.text
    );
    // Restore Split mode and verify plain Enter inserts a newline on a NORMAL paragraph!
    rt.click("focus-mode-split");
    rt.frame(0.60);
    rt.update(|st, _| {
        st.composer_edit.replace_text("Plain paragraph");
        st.composer_edit.anchor = st.composer_edit.text.len();
        st.composer_edit.focus = st.composer_edit.text.len();
    });
    rt.frame(0.62);
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    rt.frame(0.64);
    assert_eq!(
        rt.state.composer_edit.text, "Plain paragraph\n",
        "plain Enter on a normal paragraph inside Focus Sheet must insert a newline"
    );

    // Restore clean heading + list draft for subsequent assertions
    rt.update(|st, _| {
        st.composer_edit.replace_text("# Summary\n- first point");
        st.composer_edit.anchor = st.composer_edit.text.len();
        st.composer_edit.focus = st.composer_edit.text.len();
    });

    // 4. Plain Enter inside Focus Sheet continues bullet list instead of sending!
    rt.update(|st, tx| {
        let enter = KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        };
        assert!(handle_composer_key(st, &enter, tx, true));
    });
    assert_eq!(rt.state.composer_edit.text, "# Summary\n- first point\n- ");
    assert!(
        !actions
            .lock()
            .unwrap()
            .iter()
            .any(|a| matches!(a, UiAction::SendMessage { .. }))
    );

    // 5. Ctrl+Shift+P cycles Split -> Preview -> Write
    rt.update(|st, tx| {
        let ctrl_shift_p = KeyEvent {
            key: Key::Command('p'),
            mods: Mods {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
        };
        assert!(handle_key_capture(st, &ctrl_shift_p, tx));
    });
    assert_eq!(rt.state.focus_composer.mode, FocusComposerMode::Preview);

    // 6. Esc collapses Focus Sheet cleanly WITHOUT discarding draft
    rt.update(|st, tx| {
        let esc = KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        };
        assert!(handle_key_capture(st, &esc, tx));
    });
    assert!(!rt.state.focus_composer.open);
    assert_eq!(rt.state.composer_edit.text, "# Summary\n- first point\n- ");

    // 7. Re-open in Preview mode and verify Ctrl+Enter sends via handle_key_capture and closes sheet
    rt.update(|st, tx| {
        st.open_focus_composer(tx);
        st.set_focus_composer_mode(FocusComposerMode::Preview, tx);
        let ctrl_enter = KeyEvent {
            key: Key::Enter,
            mods: Mods {
                ctrl: true,
                ..Default::default()
            },
        };
        assert!(handle_key_capture(st, &ctrl_enter, tx));
    });
    assert!(!rt.state.focus_composer.open);
    assert!(rt.state.composer_edit.text.is_empty());
    assert!(actions.lock().unwrap().iter().any(|a| matches!(
        a,
        UiAction::SendMessage { text, .. } if text == "# Summary\n- first point\n-"
    )));

    // 8. Sending a slash command from Focus Sheet closes the sheet cleanly
    rt.update(|st, tx| {
        st.open_focus_composer(tx);
        st.composer_edit.replace_text("/mute");
        let ctrl_enter = KeyEvent {
            key: Key::Enter,
            mods: Mods {
                ctrl: true,
                ..Default::default()
            },
        };
        assert!(handle_composer_key(st, &ctrl_enter, tx, true));
    });
    assert!(!rt.state.focus_composer.open);
    assert!(rt.state.composer_edit.text.is_empty());
}
