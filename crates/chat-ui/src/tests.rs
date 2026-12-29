// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::*;
use gomuks_client::{
    ClientState, ConnectionStatus, MatrixEvent, RoomMeta, SyncComplete, SyncRoom, TimelineTuple,
};
use rune::{Env, Mods, Runtime};
use serde_json::json;

#[test]
fn renders_auth_screen_before_login() {
    let env = Env {
        system_dark: true,
        scale: 2.0,
    };
    let mut st = UiState::new("https://matrix.example.org");
    st.chat.set_connection(ConnectionStatus::Connected);
    let mut rt = Runtime::new(st, view, (1180.0, 820.0), env);
    rt.frame(0.0);
    let keys: Vec<String> = rt
        .elements()
        .into_iter()
        .filter_map(|e| e.key)
        .collect();
    assert!(keys.iter().any(|k| k == "login-card"));
}

#[test]
fn renders_main_shell_and_opens_quick_switcher_via_wayland_command_key() {
    let env = Env {
        system_dark: true,
        scale: 2.0,
    };
    let mut st = UiState::new("https://matrix.example.org");
    st.chat.set_connection(ConnectionStatus::Connected);
    st.chat.set_client_state(ClientState {
        is_logged_in: true,
        is_verified: true,
        user_id: "@alice:matrix.example.org".to_owned(),
        ..Default::default()
    });
    let mut sync = SyncComplete::default();
    sync.rooms.insert(
        "!room:srv".to_owned(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!room:srv".to_owned(),
                name: Some("Engineering".to_owned()),
                sorting_timestamp: 1_700_000_000_000,
                ..Default::default()
            }),
            timeline: vec![TimelineTuple {
                timeline_rowid: 1,
                event_rowid: 10,
            }],
            events: vec![MatrixEvent {
                rowid: 10,
                timeline_rowid: 1,
                room_id: "!room:srv".to_owned(),
                event_id: "$msg1".to_owned(),
                sender: "@alice:srv".to_owned(),
                event_type: "m.room.message".to_owned(),
                timestamp: 1_700_000_000_000,
                content: json!({"msgtype":"m.text","body":"Hello **RuneChat**!\n```rust\nfn main() {}\n```"}),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    st.chat.apply_sync_complete(sync);

    let mut rt = Runtime::new(st, view, (1180.0, 820.0), env);
    rt.frame(0.0);
    let keys: Vec<String> = rt.elements().into_iter().filter_map(|e| e.key).collect();
    assert!(keys.iter().any(|k| k == "main-shell"));
    assert!(keys.iter().any(|k| k == "chat-scroll"));
    assert!(keys.iter().any(|k| k == "composer-input"));

    let ev = KeyEvent {
        key: Key::Command('k'),
        mods: Mods {
            ctrl: true,
            ..Default::default()
        },
    };
    rt.update(|st, tx| {
        assert!(handle_key_capture(st, &ev, tx));
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.state.chat.switcher.open);
    let keys_after: Vec<String> = rt.elements().into_iter().filter_map(|e| e.key).collect();
    assert!(keys_after.iter().any(|k| k == "quick-switcher-modal"));
}

#[test]
fn parses_runeshell_theme_toml() {
    let cfg = ThemeConfig::parse_toml(
        "schema_version = 1\nvariant = \"spectrum\"\nmode = \"light\"\ncorner_style = \"rounded\"\n",
    );
    assert_eq!(cfg.variant, MonokaiVariant::Spectrum);
    assert!(!cfg.dark);
    assert_eq!(cfg.corners, CornerStyle::Rounded);
}

#[test]
fn renders_room_info_settings_new_chat_and_whatsapp_bot_bar() {
    let env = Env {
        system_dark: true,
        scale: 2.0,
    };
    let mut st = UiState::new("https://matrix.example.org");
    st.chat.set_connection(ConnectionStatus::Connected);
    st.chat.set_client_state(ClientState {
        is_logged_in: true,
        is_verified: true,
        user_id: "@alice:matrix.example.org".to_owned(),
        ..Default::default()
    });
    let mut sync = SyncComplete::default();
    sync.rooms.insert(
        "!wa:srv".to_owned(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!wa:srv".to_owned(),
                name: Some("WhatsApp bridge bot".to_owned()),
                dm_user_id: Some("@whatsappbot:matrix.example.org".to_owned()),
                sorting_timestamp: 1_700_000_000_000,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    st.chat.apply_sync_complete(sync);

    let mut rt = Runtime::new(st, view, (1280.0, 820.0), env);
    rt.frame(0.0);

    // Plain Ctrl+I is freed for Italic formatting inside composers; Room Info uses Ctrl+Shift+I.
    let ctrl_i = KeyEvent {
        key: Key::Command('i'),
        mods: Mods { ctrl: true, ..Default::default() },
    };
    let ctrl_shift_i = KeyEvent {
        key: Key::Command('i'),
        mods: Mods { ctrl: true, shift: true, ..Default::default() },
    };
    rt.update(|st, tx| {
        assert!(!handle_key_capture(st, &ctrl_i, tx));
        assert!(handle_key_capture(st, &ctrl_shift_i, tx));
    });
    rt.frame(1.0 / 60.0);
    let keys: Vec<String> = rt.elements().into_iter().filter_map(|e| e.key).collect();
    assert!(keys.iter().any(|k| k == "room-info-panel"));

    rt.click("sidebar-new-chat-btn");
    rt.frame(2.0 / 60.0);
    let keys: Vec<String> = rt.elements().into_iter().filter_map(|e| e.key).collect();
    assert!(keys.iter().any(|k| k == "new-chat-modal"));

    // Click outside modal (backdrop) dismisses it, then click settings
    rt.click("rail-settings");
    rt.frame(3.0 / 60.0);
    assert!(rt.state.active_modal.is_none());

    rt.click("rail-settings");
    rt.frame(4.0 / 60.0);
    let keys: Vec<String> = rt.elements().into_iter().filter_map(|e| e.key).collect();
    assert!(keys.iter().any(|k| k == "settings-modal"));
}

#[test]
fn sanitize_jpeg_empty_dht_strips_empty_c4_and_preserves_scan_bytes() {
    // SOI + APP0(len=4) + empty DHT(0xFF 0xC4 0x00 0x02) + SOS(len=4) + stuffed 0xFF 0x00 + EOI
    let raw = vec![
        0xFF, 0xD8, // SOI
        0xFF, 0xE0, 0x00, 0x04, 0x01, 0x02, // APP0
        0xFF, 0xC4, 0x00, 0x02, // EMPTY DHT (WhatsApp progressive JPEG bug!)
        0xFF, 0xDA, 0x00, 0x04, 0xAA, 0xBB, // SOS
        0x12, 0xFF, 0x00, 0x34, // entropy scan data with byte-stuffed 0xFF 0x00
        0xFF, 0xC4, 0x00, 0x02, // second EMPTY DHT after scan
        0xFF, 0xD9, // EOI
    ];
    let cleaned = state::sanitize_jpeg_empty_dht(raw);
    let expected = vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x01, 0x02, 0xFF, 0xDA, 0x00, 0x04, 0xAA, 0xBB,
        0x12, 0xFF, 0x00, 0x34, 0xFF, 0xD9,
    ];
    assert_eq!(cleaned, expected);

    // PNG bytes pass through untouched
    let png = b"\x89PNG\r\n\x1a\nhello".to_vec();
    assert_eq!(state::sanitize_jpeg_empty_dht(png.clone()), png);
}

#[test]
fn pinned_tab_never_renders_raw_event_id_while_fetching() {
    let env = Env {
        system_dark: true,
        scale: 2.0,
    };
    let mut st = UiState::new("https://matrix.example.org");
    st.chat.set_connection(ConnectionStatus::Connected);
    st.chat.set_client_state(ClientState {
        is_logged_in: true,
        is_verified: true,
        user_id: "@alice:matrix.example.org".to_owned(),
        ..Default::default()
    });
    let mut sync = SyncComplete::default();
    sync.rooms.insert(
        "!p:srv".to_owned(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!p:srv".to_owned(),
                name: Some("Alice + Bob".to_owned()),
                sorting_timestamp: 1_700_000_000_000,
                ..Default::default()
            }),
            events: vec![serde_json::from_value(json!({
                "rowid": 1,
                "room_id": "!p:srv",
                "event_id": "$pin_state",
                "sender": "@alice:matrix.example.org",
                "type": "m.room.pinned_events",
                "state_key": "",
                "timestamp": 1_700_000_000_000i64,
                "content": { "pinned": ["$example_pinned_event_id_12345"] }
            }))
            .unwrap()],
            ..Default::default()
        },
    );
    st.chat.apply_sync_complete(sync);
    st.toggle_room_info(RoomInfoSection::Pinned);

    let mut rt = Runtime::new(st, view, (1280.0, 820.0), env);
    rt.frame(0.0);
    let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    assert!(
        texts.iter().any(|t| t.contains("Loading pinned message")),
        "expected loading skeleton text, got: {texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t.contains("$example_pinned_event")),
        "raw Matrix event ID must never be rendered in Pins tab"
    );

    // Ctrl+G opens the premium GIF picker modal cleanly
    let ctrl_g = KeyEvent {
        key: Key::Command('g'),
        mods: Mods {
            ctrl: true,
            ..Default::default()
        },
    };
    rt.update(|st, tx| {
        assert!(handle_key_capture(st, &ctrl_g, tx));
    });
    rt.frame(1.0 / 60.0);
    let keys: Vec<String> = rt.elements().into_iter().filter_map(|e| e.key).collect();
    assert!(keys.iter().any(|k| k == "gif-picker-modal"));
}

#[test]
fn staged_attachments_stay_isolated_per_room_and_format_wraps_selection() {
    let mut st = UiState::new("https://matrix.example.org");
    let mut sync = SyncComplete::default();
    for (rid, name) in [("!a:srv", "Room A"), ("!b:srv", "Room B")] {
        sync.rooms.insert(
            rid.to_owned(),
            SyncRoom {
                meta: Some(RoomMeta {
                    room_id: rid.to_owned(),
                    name: Some(name.to_owned()),
                    sorting_timestamp: 1_700_000_000_000,
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
    }
    st.chat.apply_sync_complete(sync);
    let mut tx = Tx::default();
    st.select_room("!a:srv", &mut tx);
    st.push_staged_file(
        "secret.png".to_owned(),
        "image/png".to_owned(),
        vec![1, 2, 3, 4],
        None,
    );
    assert_eq!(st.chat.staged_attachments.len(), 1);

    // Switching to Room B must NOT leak Room A's staged attachment
    st.select_room("!b:srv", &mut tx);
    assert!(st.chat.staged_attachments.is_empty());

    // Switching back to Room A restores Room A's staged attachment
    st.select_room("!a:srv", &mut tx);
    assert_eq!(st.chat.staged_attachments.len(), 1);
    assert_eq!(st.chat.staged_attachments[0].filename, "secret.png");

    // Formatting wraps selected text cleanly instead of appending at end
    st.composer_edit.replace_text("hello world".to_owned());
    st.composer_edit.anchor = 6;
    st.composer_edit.focus = 11;
    st.wrap_composer_selection("**", "**", "bold", &mut tx);
    assert_eq!(st.composer_edit.text, "hello **world**");
}

#[test]
fn sidebar_resizes_snaps_and_video_lightbox_opens_and_closes() {
    let env = Env {
        system_dark: true,
        scale: 2.0,
    };
    let mut st = UiState::new("https://matrix.example.org");
    st.chat.set_connection(ConnectionStatus::Connected);
    st.chat.set_client_state(ClientState {
        is_logged_in: true,
        is_verified: true,
        user_id: "@alice:matrix.example.org".to_owned(),
        ..Default::default()
    });
    let mut sync = SyncComplete::default();
    sync.rooms.insert(
        "!vid:srv".to_owned(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!vid:srv".to_owned(),
                name: Some("Clips".to_owned()),
                sorting_timestamp: 1_700_000_000_000,
                ..Default::default()
            }),
            timeline: vec![TimelineTuple {
                timeline_rowid: 1,
                event_rowid: 10,
            }],
            events: vec![MatrixEvent {
                rowid: 10,
                timeline_rowid: 1,
                room_id: "!vid:srv".to_owned(),
                event_id: "$vid1".to_owned(),
                sender: "@alice:srv".to_owned(),
                event_type: "m.room.message".to_owned(),
                timestamp: 1_700_000_000_000,
                content: json!({
                    "msgtype": "m.video",
                    "body": "demo.mp4",
                    "url": "mxc://srv/vid1",
                    "info": { "mimetype": "video/mp4", "w": 1280, "h": 720, "duration": 15000, "size": 1024000 }
                }),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    st.chat.apply_sync_complete(sync);

    // Sidebar snapping & clamping
    st.set_sidebar_width_live(100.0, 460.0);
    assert_eq!(st.sidebar_width, SIDEBAR_WIDTH_MIN);
    st.set_sidebar_width_live(267.0, 460.0);
    assert_eq!(st.sidebar_width, SIDEBAR_WIDTH_DEFAULT);
    st.set_sidebar_width_live(380.0, 460.0);
    assert_eq!(st.sidebar_width, 380.0);

    let mut rt = Runtime::new(st, view, (1280.0, 820.0), env);
    rt.frame(0.0);
    let keys: Vec<String> = rt.elements().into_iter().filter_map(|e| e.key).collect();
    assert!(keys.iter().any(|k| k == "sidebar-resize-handle"));
    assert!(keys.iter().any(|k| k == "vid-idle-$vid1"));

    // Requesting expanded video opens the Cinema Video Lightbox and Esc returns cleanly
    rt.update(|st, tx| {
        st.request_inline_video(
            "$vid1".to_owned(),
            "mxc://srv/vid1".to_owned(),
            false,
            None,
            "demo.mp4".to_owned(),
            Some("video/mp4".to_owned()),
            Some((1280, 720)),
            Some(15_000),
            Some(1_024_000),
            None,
            true,
            tx,
        );
    });
    rt.frame(1.0 / 60.0);
    let keys_open: Vec<String> = rt.elements().into_iter().filter_map(|e| e.key).collect();
    assert!(keys_open.iter().any(|k| k == "video-lightbox-backdrop"));

    let esc = KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    };
    rt.update(|st, tx| {
        assert!(handle_key_capture(st, &esc, tx));
    });
    assert!(rt.state.video_lightbox.is_none());
}

#[test]
fn voice_note_shader_player_and_waveform_normalization() {
    let env = Env {
        system_dark: true,
        scale: 2.0,
    };
    let mut st = UiState::new("https://matrix.example.org");
    st.chat.set_connection(ConnectionStatus::Connected);
    st.chat.set_client_state(ClientState {
        is_logged_in: true,
        is_verified: true,
        user_id: "@alice:matrix.example.org".to_owned(),
        ..Default::default()
    });
    // Quiet WhatsApp-style waveform (values 0..=95) that previously collapsed to flat dots!
    let wa_wave: Vec<u16> = vec![
        5, 12, 48, 82, 95, 60, 18, 8, 35, 76, 90, 44, 10, 28, 65, 88, 52, 15, 6, 40,
    ];
    let mut sync = SyncComplete::default();
    sync.rooms.insert(
        "!aud:srv".to_owned(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!aud:srv".to_owned(),
                name: Some("Voice (WA)".to_owned()),
                sorting_timestamp: 1_700_000_000_000,
                ..Default::default()
            }),
            timeline: vec![TimelineTuple {
                timeline_rowid: 1,
                event_rowid: 11,
            }],
            events: vec![MatrixEvent {
                rowid: 11,
                timeline_rowid: 1,
                room_id: "!aud:srv".to_owned(),
                event_id: "$aud1".to_owned(),
                sender: "@whatsapp_123:srv".to_owned(),
                event_type: "m.room.message".to_owned(),
                timestamp: 1_700_000_000_000,
                content: json!({
                    "msgtype": "m.audio",
                    "body": "voice.ogg",
                    "url": "mxc://srv/aud1",
                    "info": { "mimetype": "audio/ogg", "duration": 15000 },
                    "org.matrix.msc1767.audio": { "duration": 15000, "waveform": wa_wave },
                    "org.matrix.msc3245.voice": {}
                }),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    st.chat.apply_sync_complete(sync);

    // Verify adaptive normalization gives rich dynamic range (not flat dots!)
    let msg = &st.chat.rooms["!aud:srv"].projected[0];
    let norm_bars = crate::timeline::resolve_waveform_bars(&st, msg);
    let min_b = norm_bars.iter().copied().fold(f32::INFINITY, f32::min);
    let max_b = norm_bars.iter().copied().fold(0.0f32, f32::max);
    assert!(max_b > 0.90, "expected loud peak near 1.0, got {max_b}");
    assert!(max_b - min_b > 0.45, "expected rich dynamic range, got {min_b}..{max_b}");
    assert_eq!(crate::shaders::all_prewarm_shaders().len(), 3);

    // Mount full shell & verify GPU voice waveform + luminous play orb are present
    let mut rt = Runtime::new(st, view, (1280.0, 820.0), env);
    rt.frame(0.0);
    let keys: Vec<String> = rt.elements().into_iter().filter_map(|e| e.key).collect();
    assert!(keys.iter().any(|k| k == "wave-$aud1"));
    assert!(keys.iter().any(|k| k == "play-orb-$aud1"));

    // Verify live playback state renders cleanly with active shader tracks
    rt.update(|st, _| {
        st.audio.active_event_id = Some("$aud1".to_owned());
        st.audio.playing = true;
        st.audio.duration_ms = 15_000;
        st.audio_progress_live.set(0.45);
        st.audio_level_live.set(0.72);
    });
    rt.frame(1.0 / 60.0);
}

#[test]
fn bubble_peek_burst_coalescing_and_max_two_cap() {
    use crate::bubbles::{BubbleManager, BubblePeekKind, BubblePeekSnapshot};
    use std::time::{Duration, Instant};

    let mut mgr = BubbleManager::default();
    let t0 = Instant::now();

    // Burst from same contact coalesces in place and increments burst_count.
    mgr.push_peek(
        BubblePeekSnapshot {
            room_id: "!r1:srv".into(),
            event_id: "$e1".into(),
            sender_name: "Alex".into(),
            sender_seed: "@alex:srv".into(),
            is_group: false,
            body: "First message".into(),
            kind: BubblePeekKind::Text,
            time_label: "10:00".into(),
            highlight: false,
            burst_count: 1,
        },
        t0,
    );
    mgr.push_peek(
        BubblePeekSnapshot {
            room_id: "!r1:srv".into(),
            event_id: "$e2".into(),
            sender_name: "Alex".into(),
            sender_seed: "@alex:srv".into(),
            is_group: false,
            body: "Second message".into(),
            kind: BubblePeekKind::Text,
            time_label: "10:01".into(),
            highlight: true,
            burst_count: 1,
        },
        t0 + Duration::from_secs(1),
    );
    assert_eq!(mgr.peeks.len(), 1);
    assert_eq!(mgr.peeks[0].burst_count, 2);
    assert_eq!(mgr.peeks[0].body, "Second message");
    assert!(mgr.peeks[0].highlight);

    // 2nd and 3rd distinct contacts enforce hard cap of 2 simultaneous peeks (oldest evicted).
    mgr.push_peek(
        BubblePeekSnapshot {
            room_id: "!r2:srv".into(),
            event_id: "$e3".into(),
            sender_name: "Sam".into(),
            sender_seed: "@sam:srv".into(),
            is_group: false,
            body: "Hey".into(),
            kind: BubblePeekKind::Text,
            time_label: "10:02".into(),
            highlight: false,
            burst_count: 1,
        },
        t0 + Duration::from_secs(2),
    );
    mgr.push_peek(
        BubblePeekSnapshot {
            room_id: "!r3:srv".into(),
            event_id: "$e4".into(),
            sender_name: "Pat".into(),
            sender_seed: "@pat:srv".into(),
            is_group: false,
            body: "Ping".into(),
            kind: BubblePeekKind::Text,
            time_label: "10:03".into(),
            highlight: false,
            burst_count: 1,
        },
        t0 + Duration::from_secs(3),
    );
    assert_eq!(mgr.peeks.len(), 2);
    assert!(mgr.peeks.iter().all(|p| p.room_id != "!r1:srv"));

    // Hovered peek resists expiration while non-hovered peek expires cleanly.
    mgr.peeks[0].hovered = true;
    assert!(mgr.expire_peeks(t0 + Duration::from_secs(20)));
    assert_eq!(mgr.peeks.len(), 1);
    assert!(mgr.peeks[0].hovered);
}

#[test]
fn bubble_overflow_promotion_and_outside_area_rail_hole_geometry() {
    use crate::bubbles::{
        BubbleEdge, BubbleManager, CARD_SURFACE_H, CARD_SURFACE_W, compute_card_outside_area,
        compute_card_rect, compute_rail_pos, rail_stack_height,
    };

    let mut mgr = BubbleManager::default();
    mgr.settings.pinned_rooms = (0..7).map(|i| format!("!r{i}:srv")).collect();
    assert!(!mgr.promote_if_overflowed("!r2:srv"));
    assert!(mgr.promote_if_overflowed("!r6:srv"));
    assert_eq!(mgr.settings.pinned_rooms[0], "!r6:srv");

    let stack_h = rail_stack_height(7);

    // Right-side placement: card opens to the left of the bubble rail, hole extends rightward.
    let (rx_right, ry_right) = compute_rail_pos(1920.0, 1080.0, 1.0, 0.5, 7);
    let (cx_right, cy_right, side_right) = compute_card_rect(
        1920.0,
        1080.0,
        rx_right,
        ry_right + 40.0,
        CARD_SURFACE_W,
        CARD_SURFACE_H,
    );
    assert_eq!(side_right, BubbleEdge::Right);
    assert!(cx_right < rx_right);
    let area_right = compute_card_outside_area(
        cx_right,
        cy_right,
        CARD_SURFACE_W,
        CARD_SURFACE_H,
        rx_right,
        ry_right,
        stack_h,
    );
    assert_eq!(area_right.holes.len(), 2);
    assert_eq!(area_right.holes[0], [0.0, 0.0, CARD_SURFACE_W, CARD_SURFACE_H]);
    assert!(area_right.holes[1][0] > 0.0, "right-edge rail hole must sit to the right of card");

    // Left-side / free-dragged left-half placement: card opens to the right, hole extends leftward.
    let (rx_left, ry_left) = compute_rail_pos(1920.0, 1080.0, 0.15, 0.5, 7);
    let (cx_left, cy_left, side_left) = compute_card_rect(
        1920.0,
        1080.0,
        rx_left,
        ry_left + 40.0,
        CARD_SURFACE_W,
        CARD_SURFACE_H,
    );
    assert_eq!(side_left, BubbleEdge::Left);
    assert!(cx_left > rx_left);
    let area_left = compute_card_outside_area(
        cx_left,
        cy_left,
        CARD_SURFACE_W,
        CARD_SURFACE_H,
        rx_left,
        ry_left,
        stack_h,
    );
    assert!(area_left.holes[1][0] < 0.0, "left-side rail hole must extend into negative X");
}

#[test]
fn bubble_expand_does_not_clobber_selected_room_and_respects_notification_suppression() {
    let mut st = UiState::new("https://matrix.example.org");
    st.chat.window_focused = false;
    st.chat.client_state.user_id = "@me:srv".to_owned();
    let mut sync = SyncComplete::default();
    for (rid, name) in [("!main:srv", "Main Room"), ("!pip:srv", "PiP Contact")] {
        sync.rooms.insert(
            rid.to_owned(),
            SyncRoom {
                meta: Some(RoomMeta {
                    room_id: rid.to_owned(),
                    name: Some(name.to_owned()),
                    sorting_timestamp: 1_700_000_000_000,
                    unread_messages: 2,
                    unread_notifications: 2,
                    ..Default::default()
                }),
                timeline: vec![TimelineTuple {
                    timeline_rowid: 1,
                    event_rowid: 10,
                }],
                events: vec![MatrixEvent {
                    rowid: 10,
                    timeline_rowid: 1,
                    room_id: rid.to_owned(),
                    event_id: format!("$ev-{rid}"),
                    sender: "@other:srv".to_owned(),
                    event_type: "m.room.message".to_owned(),
                    timestamp: 1_700_000_000_000,
                    content: json!({ "msgtype": "m.text", "body": "Hello from bubble!" }),
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
    }
    st.chat.apply_sync_complete(sync);
    let mut tx = Tx::default();
    st.select_room("!main:srv", &mut tx);
    st.toggle_bubble_room("!pip:srv", Some(&mut tx));

    // Unfocused with pinned bubble -> rail visible & OS notifications suppressed for !pip:srv
    assert!(st.bubbles.should_show_rail(false));
    assert!(st.should_suppress_os_notification("!pip:srv"));
    assert!(!st.should_suppress_os_notification("!main:srv"));

    // Live sync triggers peek without marking read!
    let auto_mark = st.handle_live_sync_for_bubbles(&["!pip:srv".to_owned()], &mut tx);
    assert!(auto_mark.is_none());
    assert_eq!(st.bubbles.peeks.len(), 1);
    assert!(st.chat.rooms["!pip:srv"].has_numeric_unread());

    // Expanding PiP bubble must NOT clobber selected_room_id in main window!
    st.expand_bubble_room("!pip:srv", Some(0));
    assert_eq!(st.chat.selected_room_id.as_deref(), Some("!main:srv"));
    assert_eq!(st.bubbles.expanded_room_id.as_deref(), Some("!pip:srv"));
    assert!(st.bubbles.peeks.is_empty(), "peeks suppress when card expands");

    // Focusing main window with auto_hide_when_focused ON hides rail & collapses card
    st.chat.window_focused = true;
    st.on_main_window_focus_for_bubbles(true);
    assert!(!st.bubbles.should_show_rail(true));
    assert!(st.bubbles.expanded_room_id.is_none());
}

#[test]
fn bubble_rail_and_card_views_render_in_headless_runtime() {
    let env = Env {
        system_dark: true,
        scale: 2.0,
    };
    let mut st = UiState::new("https://matrix.example.org");
    st.chat.window_focused = false;
    st.chat.client_state.user_id = "@me:srv".to_owned();
    let mut sync = SyncComplete::default();
    sync.rooms.insert(
        "!pip:srv".to_owned(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!pip:srv".to_owned(),
                name: Some("Jordan".to_owned()),
                sorting_timestamp: 1_700_000_000_000,
                unread_messages: 3,
                unread_notifications: 3,
                ..Default::default()
            }),
            timeline: vec![TimelineTuple {
                timeline_rowid: 1,
                event_rowid: 10,
            }],
            events: vec![MatrixEvent {
                rowid: 10,
                timeline_rowid: 1,
                room_id: "!pip:srv".to_owned(),
                event_id: "$msg1".to_owned(),
                sender: "@jordan:srv".to_owned(),
                event_type: "m.room.message".to_owned(),
                timestamp: 1_700_000_000_000,
                content: json!({ "msgtype": "m.text", "body": "Ready for launch?" }),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    st.chat.apply_sync_complete(sync);
    let mut tx = Tx::default();
    st.toggle_bubble_room("!pip:srv", Some(&mut tx));
    st.handle_live_sync_for_bubbles(&["!pip:srv".to_owned()], &mut tx);

    let rail_spec = crate::build_rail_overlay_spec(false);
    let rail_state = crate::BubbleRailState {
        snap: st.build_bubble_rail_snapshot(),
        ..Default::default()
    };
    let mut rail_rt = Runtime::new(rail_state, rail_spec.view, (356.0, 900.0), env);
    rail_rt.frame(0.0);
    let rail_keys: Vec<String> = rail_rt.elements().into_iter().filter_map(|e| e.key).collect();
    assert!(rail_keys.iter().any(|k| k == "bb-disc-!pip:srv"));
    assert!(rail_keys.iter().any(|k| k == "bb-peek-!pip:srv"));

    st.expand_bubble_room("!pip:srv", Some(0));
    let card_spec = crate::build_card_overlay_spec(false);
    let card_state = crate::BubbleCardState {
        theme: st.theme,
        edge: crate::BubbleEdge::Right,
        mode: st.build_bubble_card_mode(),
        ..Default::default()
    };
    let mut card_rt = Runtime::new(card_state, card_spec.view, (384.0, 496.0), env);
    card_rt.frame(0.0);
    let card_keys: Vec<String> = card_rt.elements().into_iter().filter_map(|e| e.key).collect();
    assert!(card_keys.iter().any(|k| k == "bubble-chat-card-shell"));
    assert!(card_keys.iter().any(|k| k == "bubble-composer"));
    assert!(card_keys.iter().any(|k| k == "bb-msg-$msg1"));

    // Context menu mode renders cleanly too
    st.open_bubble_context_menu("!pip:srv", Some(0));
    let menu_mode = st.build_bubble_card_mode();
    card_rt.update(|cs, _| cs.mode = menu_mode);
    card_rt.frame(1.0 / 60.0);
    let menu_keys: Vec<String> = card_rt.elements().into_iter().filter_map(|e| e.key).collect();
    assert!(menu_keys.iter().any(|k| k == "bubble-context-menu-shell"));
}

#[test]
fn sanitize_bubble_settings_dedups_truncates_and_clamps_non_finite() {
    let mut cfg = crate::BubbleSettings {
        pinned_rooms: (0..20)
            .map(|i| format!("!r{i}:ex"))
            .chain(vec!["".to_owned(), "!r0:ex".to_owned(), "!r3:ex".to_owned()])
            .collect(),
        rail_x_ratio: Some(f32::NAN),
        rail_y_ratio: f32::INFINITY,
        ..Default::default()
    };
    crate::bubbles::sanitize_bubble_settings(&mut cfg);
    assert_eq!(cfg.pinned_rooms.len(), crate::bubbles::MAX_PINNED_BUBBLES);
    assert!(cfg.pinned_rooms.iter().all(|r| !r.is_empty()));
    assert_eq!(cfg.rail_x_ratio, None);
    assert!((cfg.rail_y_ratio - 0.42).abs() < 1e-5);

    cfg.rail_x_ratio = Some(1.8);
    cfg.rail_y_ratio = -0.5;
    crate::bubbles::sanitize_bubble_settings(&mut cfg);
    assert_eq!(cfg.rail_x_ratio, Some(1.0));
    assert_eq!(cfg.rail_y_ratio, 0.0);
}

#[test]
fn bubble_rail_drag_tracks_cursor_1_to_1_across_screen_flip_and_non_default_viewport() {
    use crate::bubbles::{
        BubbleEdge, BubbleItemSnapshot, BubblePeekKind, BubblePeekSnapshot, BubbleRailSnapshot,
        BubbleRailState, build_rail_overlay_spec,
    };

    let make_item = |idx: usize, with_peek: bool| BubbleItemSnapshot {
        room_id: format!("!r{idx}:srv"),
        clean_name: format!("Contact {idx}"),
        avatar: None,
        avatar_ready: false,
        bridge: None,
        bridge_account: None,
        unread_count: 0,
        unread_highlights: 0,
        marked_unread: false,
        is_muted: false,
        is_typing: false,
        is_expanded: false,
        is_menu_open: false,
        peek: with_peek.then(|| BubblePeekSnapshot {
            room_id: format!("!r{idx}:srv"),
            event_id: format!("$e{idx}"),
            sender_name: format!("Contact {idx}"),
            sender_seed: format!("@u{idx}:srv"),
            is_group: false,
            body: "Incoming multi-line peek message that wraps onto two lines and must hide cleanly during drag".into(),
            kind: BubblePeekKind::Text,
            time_label: "12:00".into(),
            highlight: false,
            burst_count: 1,
        }),
    };

    // Use a non-default smaller viewport (e.g. 2560x1600 @ 2x = 1280x800, minus 36pt bar = 1280x764)
    // to prove `on_layout` shrinks viewport cleanly with no `.max(1600)` bug.
    let (vp_w, vp_h) = (1280.0_f32, 764.0_f32);
    let spec = build_rail_overlay_spec(false);
    let state = BubbleRailState {
        snap: BubbleRailSnapshot {
            revision: 1,
            edge: BubbleEdge::Right,
            rail_x_ratio: 1.0,
            rail_y_ratio: 0.42,
            items: vec![make_item(0, true), make_item(1, false), make_item(2, false)],
            overflow_items: vec![make_item(3, false)],
            overflow_open: true,
            any_card_open: false,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut rt = Runtime::new(state, spec.view, (vp_w, vp_h), Env::new(true, 1.0));
    rt.frame(0.0);
    // Second frame applies `on_layout` viewport adoption (1280x764).
    rt.frame(1.0 / 60.0);
    assert!((rt.state.viewport_w - vp_w).abs() < 1.0);
    assert!((rt.state.viewport_h - vp_h).abs() < 1.0);

    let disc_center = |rt: &Runtime<BubbleRailState>, key: &str| {
        let r = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("missing {key}"))
            .rect;
        [r[0] + r[2] * 0.5, r[1] + r[3] * 0.5]
    };

    // Grab the 3rd bubble in the stack (`bb-disc-!r2:srv`) at its exact center.
    let start = disc_center(&rt, "bb-disc-!r2:srv");
    rt.pointer_move(start[0], start[1]);
    rt.pointer_down(start[0], start[1]);
    rt.frame(2.0 / 60.0);

    // Drag across right half -> screen center -> left half -> arbitrary spot `(310, 260)`.
    for (step, target) in [
        [start[0] - 40.0, start[1] - 20.0],
        [vp_w * 0.5 + 10.0, 320.0],
        [vp_w * 0.5 - 40.0, 300.0],
        [310.0, 260.0],
    ]
    .into_iter()
    .enumerate()
    {
        rt.pointer_move(target[0], target[1]);
        rt.frame((3 + step) as f64 / 60.0);
        assert!(rt.state.dragging, "rail must be actively dragging at step {step}");
        let now = disc_center(&rt, "bb-disc-!r2:srv");
        let err_x = (now[0] - target[0]).abs();
        let err_y = (now[1] - target[1]).abs();
        assert!(
            err_x <= 1.5 && err_y <= 1.5,
            "bubble must stay 1:1 locked to cursor at step {step}: target={target:?} actual={now:?}"
        );
    }

    // Release at a slightly shifted final point `(322, 274)` and verify 0px snap-back jump.
    let drop_pt = [322.0, 274.0];
    rt.pointer_up(drop_pt[0], drop_pt[1]);
    rt.frame(10.0 / 60.0);
    assert!(!rt.state.dragging);
    let after_drop = disc_center(&rt, "bb-disc-!r2:srv");
    assert!(
        (after_drop[0] - drop_pt[0]).abs() <= 1.5 && (after_drop[1] - drop_pt[1]).abs() <= 1.5,
        "dropped bubble must settle at exact release point without jump: drop={drop_pt:?} after={after_drop:?}"
    );
    assert_eq!(rt.state.snap.edge, BubbleEdge::Left);
}

#[test]
fn write_private_atomic_replaces_file_with_0600_mode() {
    let base = std::env::temp_dir().join(format!("runechat-atomic-test-{}", std::process::id()));
    let target = base.join("state.json");
    crate::state::write_private_atomic(&target, br#"{"v":1}"#).unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), r#"{"v":1}"#);
    crate::state::write_private_atomic(&target, br#"{"v":2}"#).unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), r#"{"v":2}"#);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn extract_url_ranges_handles_multiple_urls_and_balanced_parens() {
    use crate::bubbles::extract_url_ranges;

    let sample = "Check https://example.test/items?a=1&b=2, and (https://en.example.org/wiki/Rust_(lang)).";
    let ranges = extract_url_ranges(sample);
    let urls: Vec<&str> = ranges.into_iter().map(|r| &sample[r]).collect();
    assert_eq!(
        urls,
        vec![
            "https://example.test/items?a=1&b=2",
            "https://en.example.org/wiki/Rust_(lang)",
        ]
    );
}

#[test]
fn pip_card_long_unbroken_url_wraps_inside_bubble_and_keeps_timestamp_visible() {
    use crate::bubbles::{
        BubbleCardMode, BubbleCardState, BubbleChatSnapshot, BubbleEdge, BubbleMessageSnapshot,
        CARD_SURFACE_H, CARD_SURFACE_W, build_card_overlay_spec,
    };

    let long_url = "https://example.test/collections/very-long-unbroken-catalog-item?filter.v.option.color=midnight-blue&sort=best-selling";
    let chat = BubbleChatSnapshot {
        room_id: "!r:srv".into(),
        clean_name: "Demo Contact".into(),
        subtitle: "Direct message".into(),
        typing_text: None,
        is_group: false,
        is_encrypted: false,
        is_muted: false,
        pinned_open: false,
        avatar: None,
        bridge: None,
        bridge_account: None,
        messages: vec![
            BubbleMessageSnapshot {
                event_id: "$short1".into(),
                sender: "@me:srv".into(),
                sender_name: "Me".into(),
                sender_avatar: None,
                is_own: true,
                grouped_with_prev: false,
                last_in_group: true,
                show_date_divider: None,
                time_label: "21:34".into(),
                body: "Gracias!".into(),
                kind: chat_state::MessageKind::Text,
                bundle_count: 0,
                media_caption: None,
                media_image: None,
                media_mxc: None,
                media_encrypted: false,
                media_keys: None,
                media_filename: None,
                media_mimetype: None,
                media_duration_ms: None,
                reply_to: None,
                reactions: Vec::new(),
                is_read_by_other: true,
                is_redacted: false,
                is_edited: false,
                is_pending_send: false,
                send_error: None,
                is_audio_active: false,
                is_audio_playing: false,
            },
            BubbleMessageSnapshot {
                event_id: "$url1".into(),
                sender: "@alice:srv".into(),
                sender_name: "Alice".into(),
                sender_avatar: None,
                is_own: false,
                grouped_with_prev: false,
                last_in_group: true,
                show_date_divider: Some("Today".into()),
                time_label: "21:35".into(),
                body: long_url.into(),
                kind: chat_state::MessageKind::Text,
                bundle_count: 0,
                media_caption: None,
                media_image: None,
                media_mxc: None,
                media_encrypted: false,
                media_keys: None,
                media_filename: None,
                media_mimetype: None,
                media_duration_ms: None,
                reply_to: None,
                reactions: Vec::new(),
                is_read_by_other: false,
                is_redacted: false,
                is_edited: false,
                is_pending_send: false,
                send_error: None,
                is_audio_active: false,
                is_audio_playing: false,
            },
        ],
        loading_history: false,
        has_more_history: false,
        oldest_timeline_id: None,
        unread_below: 0,
        reply_to: None,
        quick_emoji_open: false,
        initial_draft: String::new(),
        composer_reset_gen: 1,
        scroll_bottom_gen: 1,
        focus_composer_gen: 1,
    };

    let card_spec = build_card_overlay_spec(false);
    let card_state = BubbleCardState {
        revision: 1,
        edge: BubbleEdge::Right,
        mode: BubbleCardMode::Chat(Box::new(chat)),
        ..Default::default()
    };
    let mut rt = Runtime::new(
        card_state,
        card_spec.view,
        (CARD_SURFACE_W, CARD_SURFACE_H),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);

    let els = rt.elements();
    let find_rect = |key: &str| {
        els.iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("missing element {key}"))
            .rect
    };

    let short_bubble = find_rect("bb-bubble-$short1");
    let bubble = find_rect("bb-bubble-$url1");
    let body = find_rect("bb-text-$url1");
    let meta = find_rect("bb-meta-$url1");

    assert!(
        short_bubble[2] < 130.0,
        "short message bubble must shrink-wrap snugly, got {short_bubble:?}"
    );
    assert!(
        bubble[2] <= 253.0,
        "bubble width must stay within 252pt max_w, got {bubble:?}"
    );
    assert!(
        body[0] >= bubble[0] - 0.5 && body[0] + body[2] <= bubble[0] + bubble[2] + 0.5,
        "wrapped URL text must stay strictly inside bubble bounds: body={body:?} bubble={bubble:?}"
    );
    assert!(
        body[3] > 32.0,
        "long unbroken URL must wrap onto multiple lines, got body={body:?}"
    );
    assert!(
        meta[0] >= bubble[0] - 0.5 && meta[0] + meta[2] <= bubble[0] + bubble[2] + 0.5,
        "timestamp meta row must stay strictly inside bubble bounds: meta={meta:?} bubble={bubble:?}"
    );
}

#[test]
fn narrow_room_header_collapses_actions_into_menu_without_overlapping_title() {
    let make_state = || {
        let mut st = UiState::new("https://matrix.example.org");
        st.chat.set_connection(ConnectionStatus::Connected);
        st.chat.set_client_state(ClientState {
            is_logged_in: true,
            is_verified: true,
            user_id: "@alice:matrix.example.org".to_owned(),
            ..Default::default()
        });
        let mut sync = SyncComplete::default();
        sync.rooms.insert(
            "!room:srv".to_owned(),
            SyncRoom {
                meta: Some(RoomMeta {
                    room_id: "!room:srv".to_owned(),
                    name: Some("Engineering Team".to_owned()),
                    sorting_timestamp: 1_700_000_000_000,
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        st.chat.apply_sync_complete(sync);
        st.chat.selected_room_id = Some("!room:srv".to_owned());
        st
    };

    let mut st = make_state();
    st.right_drawer = RightDrawerTab::RoomInfo;
    // 960pt window - 52 rail - 285 sidebar - 320 room info = ~303pt chat pane -> Tight density.
    let mut rt = Runtime::new(st, view, (960.0, 760.0), Env::new(true, 1.0));
    rt.frame(0.0);

    let els = rt.elements();
    let find_opt = |key: &str| els.iter().find(|e| e.key.as_deref() == Some(key)).map(|e| e.rect);

    assert!(find_opt("header-bubble-btn").is_none(), "bubble button should collapse into ... in tight header");
    assert!(find_opt("header-mute-btn").is_none(), "mute button should collapse into ... in tight header");
    assert!(find_opt("header-search-btn").is_none(), "search button should collapse into ... in tight header");
    assert!(find_opt("header-info-btn").is_none(), "info button should collapse into ... in tight header");

    let title_col = find_opt("room-header-title-col").expect("title col present");
    let title = find_opt("room-header-title").expect("title present");
    let menu_btn = find_opt("header-menu-btn").expect("menu button present");

    assert!(
        title_col[2] >= 100.0 && title[2] >= 40.0,
        "room title must stay readable in narrow header: col={title_col:?} title={title:?}"
    );
    assert!(
        title_col[0] + title_col[2] <= menu_btn[0] + 0.5,
        "title column must never overlap the ... menu button: col={title_col:?} menu={menu_btn:?}"
    );

    // Wide window without drawer restores all inline header buttons cleanly.
    let mut rt_wide = Runtime::new(make_state(), view, (1400.0, 820.0), Env::new(true, 1.0));
    rt_wide.frame(0.0);
    let wide_keys: Vec<String> = rt_wide.elements().into_iter().filter_map(|e| e.key).collect();
    assert!(wide_keys.iter().any(|k| k == "header-bubble-btn"));
    assert!(wide_keys.iter().any(|k| k == "header-mute-btn"));
    assert!(wide_keys.iter().any(|k| k == "header-search-btn"));
    assert!(wide_keys.iter().any(|k| k == "header-info-btn"));
    assert!(wide_keys.iter().any(|k| k == "header-menu-btn"));
}

#[test]
fn spaces_rail_collapses_via_button_and_shortcut_preserving_settings_and_filter_reset() {
    let mut st = UiState::new("https://matrix.example.org");
    st.chat.set_connection(ConnectionStatus::Connected);
    st.chat.set_client_state(ClientState {
        is_logged_in: true,
        is_verified: true,
        user_id: "@alice:matrix.example.org".to_owned(),
        ..Default::default()
    });
    let mut sync = SyncComplete::default();
    sync.rooms.insert(
        "!room:srv".to_owned(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!room:srv".to_owned(),
                name: Some("General".to_owned()),
                sorting_timestamp: 1_700_000_000_000,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    st.chat.apply_sync_complete(sync);
    st.chat.selected_room_id = Some("!room:srv".to_owned());

    let mut rt = Runtime::new(st, view, (1280.0, 800.0), Env::new(true, 1.0));
    rt.frame(0.0);
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("spaces-rail")));
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("toggle-spaces-rail-btn")));

    // Collapse spaces rail via sidebar header button
    rt.click("toggle-spaces-rail-btn");
    rt.frame(0.5);
    assert!(rt.state.spaces_rail_collapsed);
    assert!(!rt.elements().iter().any(|e| e.key.as_deref() == Some("spaces-rail") && !e.exiting));

    // Settings avatar remains accessible in sidebar header while collapsed
    rt.click("rail-settings");
    rt.frame(0.6);
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("settings-modal")));
    rt.update(|s, tx| s.close_active_modal(tx));

    // When a non-Home space filter is active while collapsed, an inline reset chip restores All Chats
    rt.update(|s, _| {
        s.chat.active_space = chat_state::SpaceFilter::Unread;
        s.chat.bump();
    });
    rt.frame(0.7);
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("clear-space-filter-btn")));
    rt.click("clear-space-filter-btn");
    rt.frame(0.8);
    assert_eq!(rt.state.chat.active_space, chat_state::SpaceFilter::Home);

    // Ctrl+Alt+B restores the spaces rail cleanly
    let ctrl_alt_b = KeyEvent {
        key: Key::Command('b'),
        mods: Mods {
            ctrl: true,
            alt: true,
            ..Default::default()
        },
    };
    rt.update(|s, tx| {
        assert!(handle_key_capture(s, &ctrl_alt_b, tx));
    });
    rt.frame(1.0);
    assert!(!rt.state.spaces_rail_collapsed);
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("spaces-rail") && !e.exiting));
}

#[test]
fn sync_status_banner_shows_on_erroring_and_keeps_shell_mounted_on_reconnect() {
    let mut st = UiState::new("https://matrix.example.org");
    let emitted: std::sync::Arc<std::sync::Mutex<Vec<UiAction>>> =
        std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink_ref = std::sync::Arc::clone(&emitted);
    st.action_sink = Some(std::sync::Arc::new(move |a| {
        sink_ref.lock().unwrap().push(a);
    }));
    st.chat.set_connection(ConnectionStatus::Connected);
    st.chat.set_client_state(ClientState {
        is_logged_in: true,
        is_verified: true,
        user_id: "@alice:matrix.example.org".to_owned(),
        ..Default::default()
    });
    st.chat.initialized = true;
    let mut sync = SyncComplete::default();
    sync.rooms.insert(
        "!room:srv".to_owned(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!room:srv".to_owned(),
                name: Some("General".to_owned()),
                sorting_timestamp: 1_700_000_000_000,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    st.chat.apply_sync_complete(sync);
    st.chat.selected_room_id = Some("!room:srv".to_owned());

    let mut rt = Runtime::new(st, view, (1280.0, 800.0), Env::new(true, 1.0));
    rt.frame(0.0);
    assert!(!rt.elements().iter().any(|e| e.key.as_deref() == Some("sync-status-banner")));

    // Single transient erroring attempt must NOT flash the banner
    rt.update(|s, _| {
        s.chat.sync_status = gomuks_client::SyncStatusData {
            kind: "erroring".into(),
            error: "dial tcp i/o timeout".into(),
            error_count: 1,
            last_sync: 0,
        };
        s.chat.bump();
    });
    rt.frame(0.1);
    assert!(!rt.elements().iter().any(|e| e.key.as_deref() == Some("sync-status-banner")));

    // Second consecutive failure shows the banner with a working Retry button
    rt.update(|s, _| {
        s.chat.sync_status.error_count = 2;
        s.chat.bump();
    });
    rt.frame(0.2);
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("sync-status-banner")));
    rt.click("sync-retry-btn");
    rt.frame(0.3);
    assert!(
        emitted
            .lock()
            .unwrap()
            .iter()
            .any(|a| matches!(a, UiAction::ResetNetwork { silent: false }))
    );

    // Brief websocket reconnect keeps main shell mounted (no full-screen auth wipe!)
    rt.update(|s, _| {
        s.chat.set_connection(ConnectionStatus::Reconnecting("pong timeout".into()));
    });
    rt.frame(0.4);
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("main-shell")));
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("sync-status-banner")));
}

#[test]
fn sidebar_stays_at_top_when_favourites_arrive_after_initial_chats() {
    let mut st = UiState::new("https://matrix.example.org");
    st.chat.set_connection(ConnectionStatus::Connected);
    st.chat.set_client_state(ClientState {
        is_logged_in: true,
        is_verified: true,
        user_id: "@alice:matrix.example.org".to_owned(),
        ..Default::default()
    });
    st.chat.initialized = true;

    // First sync batch: only normal Chats rooms arrive
    let mut sync1 = SyncComplete::default();
    for i in 1..=15 {
        let rid = format!("!chat{i}:srv");
        sync1.rooms.insert(
            rid.clone(),
            SyncRoom {
                meta: Some(RoomMeta {
                    room_id: rid,
                    name: Some(format!("Chat {i}")),
                    sorting_timestamp: 1_700_000_000_000 + i * 1000,
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
    }
    st.chat.apply_sync_complete(sync1);

    let mut rt = Runtime::new(st, view, (1280.0, 620.0), Env::new(true, 1.0));
    rt.frame(0.0);

    // Second sync batch: Favourites rooms arrive and prepend above Chats
    rt.update(|s, _| {
        let mut sync2 = SyncComplete::default();
        for i in 1..=4 {
            let rid = format!("!fav{i}:srv");
            let mut ad = std::collections::HashMap::new();
            ad.insert(
                "m.tag".to_owned(),
                gomuks_client::AccountDataEvent {
                    user_id: "@alice:matrix.example.org".to_owned(),
                    room_id: Some(rid.clone()),
                    event_type: "m.tag".to_owned(),
                    content: serde_json::json!({ "tags": { "m.favourite": { "order": 0.5 } } }),
                },
            );
            sync2.rooms.insert(
                rid.clone(),
                SyncRoom {
                    meta: Some(RoomMeta {
                        room_id: rid,
                        name: Some(format!("Fav {i}")),
                        sorting_timestamp: 1_700_000_100_000 + i * 1000,
                        ..Default::default()
                    }),
                    account_data: ad,
                    ..Default::default()
                },
            );
        }
        s.chat.apply_sync_complete(sync2);
    });
    rt.frame(0.2);

    let els = rt.elements();
    let scroll_rect = els
        .iter()
        .find(|e| e.key.as_deref() == Some("room-list-scroll"))
        .expect("room-list-scroll present")
        .rect;
    let fav_hdr = els
        .iter()
        .find(|e| e.key.as_deref() == Some("fld:builtin:favourites") && !e.exiting)
        .expect("Favourites header must be visible at top of sidebar");
    assert!(
        fav_hdr.rect[1] >= scroll_rect[1] - 1.0 && fav_hdr.rect[1] < scroll_rect[1] + 40.0,
        "Favourites header should sit at the top of room-list-scroll (scroll={scroll_rect:?}, fav={:?})",
        fav_hdr.rect
    );
}

#[test]
fn smart_emoji_picker_search_frecency_skin_tones_and_modal_render() {
    use crate::modals::emoji_catalog::{
        EmojiCategory, apply_skin_tone, frequent_entries, normalize_emoji_base, search_emojis,
    };

    let mut frecency = std::collections::HashMap::new();
    // Multi-word + bilingual + emoticon search
    assert_eq!(search_emojis("blue heart", &frecency, 5)[0].glyph, "💙");
    assert_eq!(search_emojis("<3", &frecency, 5)[0].glyph, "❤️");
    assert!(
        search_emojis("gracias", &frecency, 8)
            .iter()
            .any(|e| e.glyph == "🙏")
    );

    // Frecency promotes personally used emoji to #1
    frecency.insert("🚀".to_owned(), 40.0);
    assert_eq!(frequent_entries(&frecency, 5)[0].glyph, "🚀");

    // Skin-tone modifier applies cleanly & normalizes back to base
    let thumbs = search_emojis("thumbsup", &frecency, 1)[0];
    let toned = apply_skin_tone(thumbs, 3);
    assert_eq!(toned, "👍🏽");
    assert_eq!(normalize_emoji_base(&toned), "👍");

    // Headless UI test: open emoji picker, switch category & skin tone, render cleanly
    let mut st = UiState::new("https://matrix.example.org");
    st.chat.set_connection(ConnectionStatus::Connected);
    st.chat.set_client_state(ClientState {
        is_logged_in: true,
        is_verified: true,
        user_id: "@alice:matrix.example.org".to_owned(),
        ..Default::default()
    });
    st.chat.initialized = true;
    let mut sync = SyncComplete::default();
    sync.rooms.insert(
        "!room:srv".to_owned(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!room:srv".to_owned(),
                name: Some("General".to_owned()),
                sorting_timestamp: 1_700_000_000_000,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    st.chat.apply_sync_complete(sync);
    st.chat.selected_room_id = Some("!room:srv".to_owned());

    let mut rt = Runtime::new(st, view, (1280.0, 800.0), Env::new(true, 1.0));
    rt.update(|s, tx| s.open_emoji_picker(EmojiPickerTarget::Composer, tx));
    rt.frame(0.1);
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("emoji-picker-modal")));

    rt.click("emoji-cat-Hands");
    rt.frame(0.2);
    assert_eq!(rt.state.emoji_picker.category, EmojiCategory::Gestures);

    rt.click("emoji-tone-2");
    rt.frame(0.3);
    assert_eq!(rt.state.emoji_picker.skin_tone, 2);
}

#[test]
fn multi_attachment_album_file_bundle_lightbox_and_composer_tray() {
    let mut st = UiState::new("https://matrix.example.org");
    st.chat.set_connection(ConnectionStatus::Connected);
    st.chat.set_client_state(ClientState {
        is_logged_in: true,
        is_verified: true,
        user_id: "@me:srv".to_owned(),
        ..Default::default()
    });
    st.chat.initialized = true;

    let base_ts = 1_735_000_000_000i64;
    let mut events = Vec::new();
    // 6-photo album (tests 2x2 with +2 overflow scrim)
    for i in 0..6 {
        let mut content = serde_json::json!({
            "msgtype": "m.image",
            "url": format!("mxc://srv/img{i}"),
            "filename": format!("photo-{}.jpg", i + 1),
            "body": if i == 0 { "Weekend album".to_owned() } else { format!("photo-{}.jpg", i + 1) },
            "info": { "mimetype": "image/jpeg", "w": 1600, "h": 1200, "size": 300_000 }
        });
        if i > 0 {
            content.as_object_mut().unwrap().remove("filename");
        }
        events.push(
            serde_json::from_value(serde_json::json!({
                "rowid": i + 1,
                "timeline_rowid": i + 1,
                "room_id": "!room:srv",
                "event_id": format!("$img{i}"),
                "sender": "@alice:srv",
                "type": "m.room.message",
                "timestamp": base_ts + i * 1_000,
                "content": content
            }))
            .unwrap(),
        );
    }
    // 2-PDF file bundle with caption on tail item
    events.push(
        serde_json::from_value(serde_json::json!({
            "rowid": 10,
            "timeline_rowid": 10,
            "room_id": "!room:srv",
            "event_id": "$pdf1",
            "sender": "@me:srv",
            "type": "m.room.message",
            "timestamp": base_ts + 20_000,
            "content": {
                "msgtype": "m.file",
                "url": "mxc://srv/pdf1",
                "body": "proposal-v1.pdf",
                "info": { "mimetype": "application/pdf", "size": 2_000_000 }
            }
        }))
        .unwrap(),
    );
    events.push(
        serde_json::from_value(serde_json::json!({
            "rowid": 11,
            "timeline_rowid": 11,
            "room_id": "!room:srv",
            "event_id": "$pdf2",
            "sender": "@me:srv",
            "type": "m.room.message",
            "timestamp": base_ts + 21_000,
            "content": {
                "msgtype": "m.file",
                "url": "mxc://srv/pdf2",
                "filename": "proposal-v2.pdf",
                "body": "Check both documents",
                "info": { "mimetype": "application/pdf", "size": 533_000 }
            }
        }))
        .unwrap(),
    );

    let timeline: Vec<gomuks_client::TimelineTuple> = events
        .iter()
        .map(|e: &gomuks_client::MatrixEvent| gomuks_client::TimelineTuple {
            timeline_rowid: e.rowid,
            event_rowid: e.rowid,
        })
        .collect();

    let mut sync = SyncComplete::default();
    sync.rooms.insert(
        "!room:srv".to_owned(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!room:srv".to_owned(),
                name: Some("Project".to_owned()),
                sorting_timestamp: base_ts + 21_000,
                ..Default::default()
            }),
            timeline,
            events,
            ..Default::default()
        },
    );
    st.chat.apply_sync_complete(sync);
    st.chat.selected_room_id = Some("!room:srv".to_owned());

    // Stage 2 files in composer to verify docked staging tray + Clear all
    st.push_staged_file(
        "spec.pdf".to_owned(),
        "application/pdf".to_owned(),
        vec![1u8; 2048],
        None,
    );
    st.push_staged_file(
        "diagram.png".to_owned(),
        "image/png".to_owned(),
        vec![2u8; 4096],
        None,
    );

    let mut rt = Runtime::new(st, view, (1280.0, 800.0), Env::new(true, 1.0));
    rt.frame(0.1);

    let els = rt.elements();
    assert!(
        els.iter().any(|e| e.key.as_deref() == Some("staged-attachments-tray")),
        "expected docked staging tray in composer"
    );
    assert!(
        els.iter().any(|e| e.key.as_deref() == Some("$img0")),
        "expected MediaAlbum row anchored on $img0"
    );
    assert!(
        els.iter().any(|e| e.key.as_deref() == Some("$pdf1")),
        "expected FileBundle row anchored on $pdf1"
    );

    // Clicking "Clear all" empties staged attachments and collapses the docked tray cleanly
    rt.click("staged-clear-all");
    rt.frame(0.2);
    assert!(rt.state.chat.staged_attachments.is_empty());
    assert!(
        !rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("staged-attachments-tray") && !e.exiting)
    );

    // Lightbox opens photo #1 of 6 by event_id and steps cleanly to #2 of 6
    rt.update(|s, _| {
        s.open_lightbox_event(
            Some("$img0".to_owned()),
            "mxc://srv/img0".to_owned(),
            false,
            None,
            "photo-1.jpg".to_owned(),
            Some("Weekend album".to_owned()),
            Some((1600, 1200)),
        );
    });
    assert_eq!(rt.state.lightbox.as_ref().and_then(|l| l.album_counter), Some((1, 6)));
    assert_eq!(
        rt.state.lightbox.as_ref().and_then(|l| l.event_id.as_deref()),
        Some("$img0")
    );
    assert!(rt.state.step_lightbox(1));
    assert_eq!(rt.state.lightbox.as_ref().and_then(|l| l.album_counter), Some((2, 6)));
    assert_eq!(
        rt.state.lightbox.as_ref().and_then(|l| l.event_id.as_deref()),
        Some("$img1")
    );
    assert_eq!(
        rt.state.lightbox.as_ref().map(|l| l.mxc.as_str()),
        Some("mxc://srv/img1")
    );
}

#[test]
fn multi_message_selection_range_forward_and_escape_lifecycle() {
    let mut st = UiState::new("https://matrix.example.org");
    st.chat.set_connection(ConnectionStatus::Connected);
    st.chat.set_client_state(ClientState {
        is_logged_in: true,
        is_verified: true,
        user_id: "@me:srv".to_owned(),
        ..Default::default()
    });
    let actions = std::sync::Arc::new(std::sync::Mutex::new(Vec::<UiAction>::new()));
    let actions_sink = std::sync::Arc::clone(&actions);
    st.action_sink = Some(std::sync::Arc::new(move |a| {
        actions_sink.lock().unwrap().push(a);
    }));

    let mut sync = SyncComplete::default();
    sync.rooms.insert(
        "!src:srv".to_owned(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!src:srv".to_owned(),
                name: Some("Project".to_owned()),
                sorting_timestamp: 1_735_000_050_000,
                ..Default::default()
            }),
            timeline: vec![
                TimelineTuple { timeline_rowid: 1, event_rowid: 1 },
                TimelineTuple { timeline_rowid: 2, event_rowid: 2 },
                TimelineTuple { timeline_rowid: 3, event_rowid: 3 },
                TimelineTuple { timeline_rowid: 4, event_rowid: 4 },
            ],
            events: vec![
                serde_json::from_value(json!({
                    "rowid": 1, "room_id": "!src:srv", "event_id": "$m1", "sender": "@bob:srv",
                    "type": "m.room.message", "timestamp": 1_735_000_001_000i64,
                    "content": { "msgtype": "m.text", "body": "First message" }
                })).unwrap(),
                serde_json::from_value(json!({
                    "rowid": 2, "room_id": "!src:srv", "event_id": "$img1", "sender": "@me:srv",
                    "type": "m.room.message", "timestamp": 1_735_000_002_000i64,
                    "content": {
                        "msgtype": "m.image", "body": "a.jpg", "filename": "a.jpg",
                        "url": "mxc://srv/a", "info": { "mimetype": "image/jpeg", "w": 640, "h": 480 }
                    }
                })).unwrap(),
                serde_json::from_value(json!({
                    "rowid": 3, "room_id": "!src:srv", "event_id": "$img2", "sender": "@me:srv",
                    "type": "m.room.message", "timestamp": 1_735_000_003_000i64,
                    "content": {
                        "msgtype": "m.image", "body": "Two photos", "filename": "b.jpg",
                        "url": "mxc://srv/b", "info": { "mimetype": "image/jpeg", "w": 640, "h": 480 }
                    }
                })).unwrap(),
                serde_json::from_value(json!({
                    "rowid": 4, "room_id": "!src:srv", "event_id": "$m4", "sender": "@me:srv",
                    "type": "m.room.message", "timestamp": 1_735_000_004_000i64,
                    "content": { "msgtype": "m.text", "body": "Final note" }
                })).unwrap(),
            ],
            ..Default::default()
        },
    );
    sync.rooms.insert(
        "!dst:srv".to_owned(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!dst:srv".to_owned(),
                name: Some("Target Chat".to_owned()),
                sorting_timestamp: 1_735_000_060_000,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    st.chat.apply_sync_complete(sync);
    st.chat.selected_room_id = Some("!src:srv".to_owned());
    st.chat.ensure_room_projected("!src:srv");
    st.composer_edit.replace_text("unsent draft".to_owned());

    let mut rt = Runtime::new(st, view, (1280.0, 800.0), Env::new(true, 1.0));
    rt.frame(0.1);

    // Enter selection mode anchored on $m1
    rt.update(|s, tx| s.enter_message_selection("!src:srv".to_owned(), Some("$m1".to_owned()), tx));
    rt.frame(0.2);

    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("composer-selection-bar")));
    assert!(!rt.elements().iter().any(|e| e.key.as_deref() == Some("composer-frame") && !e.exiting));
    // Delete button MUST be hidden because $m1 belongs to @bob:srv
    assert!(!rt.elements().iter().any(|e| e.key.as_deref() == Some("selection-delete-btn") && !e.exiting));

    // Range-select through $m4: selects $m1 + MediaAlbum($img1,$img2) + $m4 = 3 rows, 4 events, 2 media items
    rt.update(|s, tx| s.select_message_range("!src:srv", "$m4", tx));
    rt.frame(0.3);
    let stats = rt.state.selected_messages_stats("!src:srv");
    assert_eq!(stats.row_count, 3);
    assert_eq!(stats.event_count, 4);
    assert_eq!(stats.media_count, 2);
    assert!(!stats.all_own);
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("selection-download-btn")));

    // Click Forward -> opens ForwardMessages modal with all 4 event IDs in chronological order
    rt.click("selection-forward-btn");
    rt.frame(0.4);
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("forward-modal")));
    match rt.state.active_modal.as_ref() {
        Some(ActiveModal::ForwardMessages { event_ids, .. }) => {
            assert_eq!(event_ids, &vec!["$m1", "$img1", "$img2", "$m4"]);
        }
        other => panic!("expected ForwardMessages modal, got {other:?}"),
    }

    // Escape closes Forward modal FIRST while preserving message selection
    rt.update(|s, tx| {
        let esc = KeyEvent {
            key: Key::Escape,
            mods: Mods::NONE,
        };
        assert!(crate::handle_key_capture(s, &esc, tx));
    });
    rt.frame(0.5);
    assert!(rt.state.active_modal.is_none());
    assert!(rt.state.is_selecting_room("!src:srv"));

    // Re-open Forward modal and click Target Chat -> emits single ordered ForwardMessages & restores draft
    rt.click("selection-forward-btn");
    rt.frame(0.6);
    rt.click("fwd-!dst:srv");
    rt.frame(0.7);

    assert!(rt.state.active_modal.is_none());
    assert!(!rt.state.is_selecting_room("!src:srv"));
    assert_eq!(rt.state.composer_edit.text, "unsent draft");

    let recorded = actions.lock().unwrap();
    let fwd = recorded.iter().find_map(|a| match a {
        UiAction::ForwardMessages {
            from_room_id,
            event_ids,
            to_room_id,
            ..
        } => Some((from_room_id.clone(), event_ids.clone(), to_room_id.clone())),
        _ => None,
    });
    assert_eq!(
        fwd,
        Some((
            "!src:srv".to_owned(),
            vec!["$m1".into(), "$img1".into(), "$img2".into(), "$m4".into()],
            "!dst:srv".to_owned()
        ))
    );
}
