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

    let ctrl_i = KeyEvent {
        key: Key::Command('i'),
        mods: Mods { ctrl: true, ..Default::default() },
    };
    rt.update(|st, tx| {
        assert!(handle_key_capture(st, &ctrl_i, tx));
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
