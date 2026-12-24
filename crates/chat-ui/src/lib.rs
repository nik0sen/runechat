// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

pub mod composer;
pub mod icons;
pub mod login;
pub mod modals;
pub mod panels;
pub mod shaders;
pub mod sidebar;
pub mod state;
pub mod theme;
pub mod timeline;

use gomuks_client::ConnectionStatus;
use rune::{
    BackdropBlur, Cursor, Cx, El, Key, KeyEvent, Transition, Tx, el, memo, row,
};
use rune_kit::{TooltipAppearance, TooltipStyle};

pub use state::{
    ActionSink, ActiveModal, AudioPlaybackUi, EmojiPickerTarget, GIF_DEBOUNCE_WAKE, GifItem,
    GifPickerState, GifTab, InlineVideoPlayer, LightboxState, MediaFilter, MemberInspectState,
    NewChatTab, OrganizeTab, RightDrawerTab, RoomInfoSection, SIDEBAR_COMPACT_THRESHOLD,
    SIDEBAR_WIDTH_DEFAULT, SIDEBAR_WIDTH_MAX, SIDEBAR_WIDTH_MIN, SettingsTab, TOAST_WAKE, UiAction,
    UiState, VIDEO_TICK_WAKE, VideoLightboxState, VoiceRecordingUi,
};
pub use theme::{CornerStyle, MonokaiVariant, Palette, ThemeConfig};

/// Normalizes Wayland `Key::Command(c)` and headless `Key::Text(s)` + Ctrl/Cmd modifiers.
pub fn cmd_char(ev: &KeyEvent) -> Option<char> {
    match &ev.key {
        Key::Command(c) => Some(c.to_ascii_lowercase()),
        Key::Text(s) if ev.mods.ctrl || ev.mods.cmd => {
            let mut chars = s.chars();
            let c = chars.next()?;
            chars.next().is_none().then(|| c.to_ascii_lowercase())
        }
        _ => None,
    }
}

/// Capture-phase shortcuts (runs BEFORE focused `text_input`).
pub fn handle_key_capture(s: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // Alt+Up / Alt+Down room navigation (Alt+Shift = unread rooms!)
    if ev.mods.alt && !ev.mods.ctrl && !ev.mods.cmd {
        match ev.key {
            Key::Up => {
                s.step_room(-1, ev.mods.shift, tx);
                return true;
            }
            Key::Down => {
                s.step_room(1, ev.mods.shift, tx);
                return true;
            }
            _ => {}
        }
    }

    if let Some(ch) = cmd_char(ev) {
        match ch {
            'k' => {
                if s.chat.switcher.open {
                    s.close_quick_switcher(tx);
                } else {
                    s.open_quick_switcher(tx);
                }
                return true;
            }
            'f' => {
                if s.right_drawer == RightDrawerTab::Search {
                    s.close_search();
                } else {
                    s.open_search(tx);
                }
                return true;
            }
            'g' => {
                if matches!(s.active_modal, Some(ActiveModal::GifPicker)) {
                    s.close_active_modal(tx);
                } else {
                    s.open_gif_picker(None, tx);
                }
                return true;
            }
            'i' => {
                s.toggle_room_info(RoomInfoSection::Overview);
                return true;
            }
            'n' => {
                s.open_new_chat(NewChatTab::DirectMessage, tx);
                return true;
            }
            ',' => {
                s.open_settings();
                return true;
            }
            'b' => {
                s.sidebar_collapsed = !s.sidebar_collapsed;
                return true;
            }
            'm' if ev.mods.shift => {
                if let Some(room) = s.chat.selected_room() {
                    let rid = room.meta.room_id.clone();
                    let next_muted = !room.is_muted;
                    s.emit(UiAction::ToggleMute {
                        room_id: rid,
                        muted: next_muted,
                    });
                }
                return true;
            }
            'q' => {
                tx.quit();
                return true;
            }
            _ => {}
        }
    }

    // Cinema Video Lightbox keyboard controls (Space, Left/Right seek, M mute, Esc shrink)
    if let Some(vid_id) = s.video_lightbox.as_ref().map(|v| v.event_id.clone()) {
        if ev.key == Key::Escape {
            s.close_video_lightbox(tx);
            return true;
        }
        if !ev.mods.ctrl && !ev.mods.cmd && !ev.mods.alt {
            match &ev.key {
                Key::Text(t) if t == " " => {
                    s.toggle_inline_video(&vid_id, tx);
                    return true;
                }
                Key::Text(t) if t.eq_ignore_ascii_case("m") => {
                    s.toggle_video_mute(&vid_id);
                    return true;
                }
                Key::Left => {
                    s.step_video_seconds(&vid_id, -5.0, tx);
                    return true;
                }
                Key::Right => {
                    s.step_video_seconds(&vid_id, 5.0, tx);
                    return true;
                }
                _ => {}
            }
        }
    }

    if ev.key == Key::Escape {
        if s.lightbox.is_some() {
            if s.lightbox_zoom.zoomed() {
                s.lightbox_zoom.reset();
                return true;
            }
            s.close_lightbox(tx);
            return true;
        }
        if s.active_modal.is_some() {
            s.close_active_modal(tx);
            return true;
        }
        if s.chat.switcher.open {
            s.close_quick_switcher(tx);
            return true;
        }
        if s.voice_rec.active && !s.voice_rec.encoding {
            s.emit(UiAction::CancelVoiceRecording);
            return true;
        }
        if composer::dismiss_autocomplete_if_open(s) {
            return true;
        }
        if s.cancel_composer_target() {
            tx.focus("composer-input", false);
            return true;
        }
        if s.close_right_drawer() {
            tx.focus("composer-input", false);
            return true;
        }
        if !s.chat.sidebar_filter.is_empty() {
            s.sidebar_filter_edit.replace_text(String::new());
            s.chat.sidebar_filter.clear();
            s.chat.bump();
            tx.focus("composer-input", false);
            return true;
        }
    }

    false
}

/// Global fallback shortcuts when no text input has focus.
pub fn handle_global_key(s: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods.ctrl || ev.mods.cmd || ev.mods.alt {
        return false;
    }
    if let Key::Text(ref t) = ev.key
        && t == "/"
    {
        s.open_search(tx);
        return true;
    }
    false
}

/// Root Rune UI view function.
pub fn view(s: &UiState, cx: &mut Cx<UiState>) -> El {
    cx.press_cursor(Cursor::Pointer);
    let pal = s.palette();
    let kit = pal.cached_kit(s.theme);
    cx.help_look(TooltipStyle::from_kit(&kit, TooltipAppearance::Compact).help_look());

    let is_ready = matches!(s.chat.connection, ConnectionStatus::Connected)
        && s.chat.client_state.is_logged_in
        && s.chat.client_state.is_verified;

    if !is_ready {
        return login::build_auth_screen(s, &pal);
    }

    let (win_w, win_h) = cx.window_size();
    let show_sidebar = !s.sidebar_collapsed;

    let rail_ver = (
        s.chat.state_revision,
        s.theme_ver,
        s.right_drawer == RightDrawerTab::Mentions,
        s.chat.switcher.open,
        s.chat.sync_status.kind.as_str(),
        s.is_media_ready(
            if s.chat.client_state.avatar_url.starts_with("mxc://") {
                Some(s.chat.client_state.avatar_url.as_str())
            } else {
                None
            },
            true,
        ),
        s.media_ver,
    );
    let spaces_rail = memo("spaces-rail", rail_ver, || {
        sidebar::build_spaces_rail(s, &pal)
    });

    let mut shell = row()
        .key("main-shell")
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(pal.bg)
        .child(spaces_rail);

    if show_sidebar {
        let drawer_reserve =
            if s.right_drawer != RightDrawerTab::None && (win_w == 0.0 || win_w >= 640.0) {
                320.0
            } else {
                0.0
            };
        let max_sidebar_w = if win_w > 0.0 {
            (win_w - 52.0 - drawer_reserve - 320.0).clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX)
        } else {
            SIDEBAR_WIDTH_MAX
        };
        let effective_sidebar_w = s.sidebar_width.clamp(SIDEBAR_WIDTH_MIN, max_sidebar_w);
        let is_compact_sidebar = effective_sidebar_w < SIDEBAR_COMPACT_THRESHOLD;

        let sidebar_ver = (
            s.chat.state_revision,
            s.chat.selected_room_id.as_deref(),
            s.theme_ver,
            s.right_drawer == RightDrawerTab::Search,
            &s.sidebar_filter_edit,
            s.media_ver,
            is_compact_sidebar,
        );
        let room_sidebar = memo("room-sidebar", sidebar_ver, || {
            sidebar::build_room_sidebar(s, &pal, &kit)
        });
        shell = shell
            .child(
                el().key("room-sidebar-slot")
                    .w(effective_sidebar_w)
                    .h_full()
                    .min_h(0.0)
                    .clip_x()
                    .child(room_sidebar),
            )
            .child(sidebar::build_sidebar_resize_handle(s, &pal, win_w));
    }

    shell = shell.child(timeline::build_chat_pane(s, &pal, &kit, win_w));

    if win_w == 0.0 || win_w >= 640.0 {
        match s.right_drawer {
            RightDrawerTab::None => {}
            RightDrawerTab::Thread => {
                shell = shell.child(panels::build_thread_panel(s, &pal, &kit));
            }
            RightDrawerTab::Search => {
                shell = shell.child(panels::build_search_panel(s, &pal, &kit));
            }
            RightDrawerTab::RoomInfo => {
                shell = shell.child(panels::build_room_info_panel(s, &pal, &kit));
            }
            RightDrawerTab::Mentions => {
                shell = shell.child(panels::build_mentions_panel(s, &pal, &kit));
            }
        }
    }

    let mut root = el().key("runechat-root").w_full().h_full().child(shell);

    if s.chat.switcher.open {
        root = root.child(panels::build_quick_switcher(s, &pal, &kit));
    }
    if let Some(modal) = &s.active_modal {
        root = root.child(modals::build_active_modal(s, modal, &pal, &kit));
    }
    if let Some(lb) = &s.lightbox {
        root = root.child(panels::build_lightbox(
            s,
            lb,
            &pal,
            &kit,
            win_w,
            win_h,
            cx.is_reduced_motion(),
        ));
    }
    if let Some(vlb) = &s.video_lightbox {
        root = root.child(panels::build_video_lightbox(
            s,
            vlb,
            &pal,
            &kit,
            win_w,
            win_h,
        ));
    }
    if let Some(toast_msg) = s.active_toast() {
        root = root.child(
            rune::row()
                .key("floating-toast")
                .pin(None, Some(16.0), Some(18.0), None)
                .px(12.0)
                .py(8.0)
                .gap(8.0)
                .center_y()
                .radius(pal.radii.control)
                .backdrop_blur(BackdropBlur::new(14.0).saturate(1.3))
                .fill(pal.tint(pal.bg_elevated, 0.88))
                .border(1.0, pal.border_strong)
                .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
                .box_shadow(rune::Shadow {
                    x: 0.0,
                    y: 4.0,
                    blur: 14.0,
                    spread: 0.0,
                    color: pal.tint(rune::Color::BLACK, 0.45),
                    inset: false,
                })
                .raise()
                .on_press(|st: &mut UiState| {
                    st.clear_toast();
                })
                .child(
                    rune::text(toast_msg)
                        .font(crate::theme::TYPE_SUB)
                        .color(pal.fg),
                )
                .child(icons::ui_icon(&icons::X, 13.0, pal.fg_muted)),
        );
    }

    root
}

#[cfg(test)]
mod tests {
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
}
