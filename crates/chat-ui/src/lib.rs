// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

pub mod bubbles;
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

pub use bubbles::{
    BUBBLE_PEEK_WAKE, BubbleCardState, BubbleEdge, BubbleRailState, BubbleSettings,
    build_card_overlay_spec, build_rail_overlay_spec, load_bubble_settings,
    save_bubble_settings_sync,
};
pub use composer::{FocusComposerMode, FocusComposerState};
pub use state::{
    ActionSink, ActiveModal, AudioPlaybackUi, DRAWER_WIDTH, DownloadMediaItem, EmojiPickerTarget,
    ForwardSummary, GIF_DEBOUNCE_WAKE, GifItem, GifPickerState, GifTab, HIGHLIGHT_WAKE, InlineVideoPlayer,
    LightboxState, MediaFilter, MemberInspectState, MessageSelection, NewChatTab, OrganizeTab,
    RightDrawerTab, RoomInfoSection, SIDEBAR_COMPACT_THRESHOLD, SIDEBAR_WIDTH_DEFAULT,
    SIDEBAR_WIDTH_MAX, SIDEBAR_WIDTH_MIN, SPACES_RAIL_WIDTH, SettingsTab, TOAST_WAKE, UiAction,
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

    // Allow Ctrl+Enter to send from Focus Composer Preview mode (when no editor input is mounted)
    if ev.key == Key::Enter
        && (ev.mods.ctrl || ev.mods.cmd)
        && s.focus_composer.open
        && s.focus_composer.mode == FocusComposerMode::Preview
        && s.active_modal.is_none()
        && !s.chat.switcher.open
        && s.lightbox.is_none()
        && s.video_lightbox.is_none()
    {
        s.send_current_message(tx);
        return true;
    }

    if let Some(ch) = cmd_char(ev) {
        match ch {
            'k' if !ev.mods.shift && !ev.mods.alt => {
                if s.chat.switcher.open {
                    s.close_quick_switcher(tx);
                } else {
                    s.open_quick_switcher(tx);
                }
                return true;
            }
            'f' if !ev.mods.shift && !ev.mods.alt => {
                if s.focus_composer.open {
                    s.close_focus_composer(tx);
                }
                if s.right_drawer == RightDrawerTab::Search {
                    s.close_search();
                } else {
                    s.open_search(tx);
                }
                return true;
            }
            'g' if !ev.mods.shift && !ev.mods.alt => {
                if matches!(s.active_modal, Some(ActiveModal::GifPicker)) {
                    s.close_active_modal(tx);
                } else {
                    s.open_gif_picker(None, tx);
                }
                return true;
            }
            'i' if ev.mods.shift && !ev.mods.alt => {
                if s.focus_composer.open {
                    s.close_focus_composer(tx);
                }
                s.toggle_room_info(RoomInfoSection::Overview);
                return true;
            }
            'e' if ev.mods.shift && !ev.mods.alt => {
                s.toggle_focus_composer(tx);
                return true;
            }
            'p' if ev.mods.shift && !ev.mods.alt && s.focus_composer.open => {
                s.cycle_focus_composer_preview(tx);
                return true;
            }
            'n' if !ev.mods.shift && !ev.mods.alt => {
                s.open_new_chat(NewChatTab::DirectMessage, tx);
                return true;
            }
            ',' if !ev.mods.shift && !ev.mods.alt => {
                s.open_settings();
                return true;
            }
            '\\' if !ev.mods.shift && !ev.mods.alt => {
                s.sidebar_collapsed = !s.sidebar_collapsed;
                return true;
            }
            'b' if ev.mods.shift => {
                if let Some(rid) = s.chat.selected_room_id.clone() {
                    s.toggle_bubble_room(&rid, Some(tx));
                }
                return true;
            }
            'b' if ev.mods.alt => {
                s.toggle_spaces_rail(Some(tx));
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
            'q' if !ev.mods.shift && !ev.mods.alt => {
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
        if s.close_focus_composer(tx) {
            return true;
        }
        if s.exit_message_selection(Some(tx)) {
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
        if tx.text_selection().is_some() {
            tx.clear_text_selection();
            return true;
        }
    }

    false
}

/// Global fallback shortcuts when no text input has focus.
pub fn handle_global_key(s: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods.ctrl
        || ev.mods.cmd
        || ev.mods.alt
        || s.focus_composer.open
        || s.active_modal.is_some()
        || s.chat.switcher.open
        || s.lightbox.is_some()
        || s.video_lightbox.is_some()
    {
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

    let is_ready = s.chat.client_state.is_logged_in
        && s.chat.client_state.is_verified
        && (matches!(s.chat.connection, ConnectionStatus::Connected)
            || (s.chat.initialized && !s.chat.rooms.is_empty()));

    if !is_ready {
        return login::build_auth_screen(s, &pal);
    }

    let (win_w, win_h) = cx.window_size();
    let show_sidebar = !s.sidebar_collapsed;
    let show_rail = !s.spaces_rail_collapsed;
    let rail_w = s.spaces_rail_width();
    let own_avatar_ready = s.is_media_ready(
        if s.chat.client_state.avatar_url.starts_with("mxc://") {
            Some(s.chat.client_state.avatar_url.as_str())
        } else {
            None
        },
        true,
    );

    let mut shell = row()
        .key("main-shell")
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(pal.bg);

    if show_rail {
        let rail_ver = (
            s.chat.state_revision,
            s.theme_ver,
            s.right_drawer == RightDrawerTab::Mentions,
            matches!(s.chat.connection, ConnectionStatus::Connected),
            s.chat.sync_status.kind.as_str(),
            s.chat.sync_status.error_count,
            s.chat.sync_status.error.as_str(),
            own_avatar_ready,
            s.avatar_media_ver,
        );
        let spaces_rail = memo("spaces-rail", rail_ver, || {
            sidebar::build_spaces_rail(s, &pal)
        });
        shell = shell.child(spaces_rail);
    }

    if show_sidebar {
        let drawer_reserve =
            if s.right_drawer != RightDrawerTab::None && (win_w == 0.0 || win_w >= 640.0) {
                DRAWER_WIDTH
            } else {
                0.0
            };
        let max_sidebar_w = if win_w > 0.0 {
            (win_w - rail_w - drawer_reserve - 320.0).clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX)
        } else {
            SIDEBAR_WIDTH_MAX
        };
        let effective_sidebar_w = s.sidebar_width.clamp(SIDEBAR_WIDTH_MIN, max_sidebar_w);
        let is_compact_sidebar = effective_sidebar_w < SIDEBAR_COMPACT_THRESHOLD;

        let sidebar_ver = (
            s.chat.state_revision,
            s.chat.selected_room_id.as_deref(),
            s.theme_ver,
            s.spaces_rail_collapsed,
            (
                s.chat.sync_status.kind.as_str(),
                s.chat.sync_status.error_count,
                s.chat.sync_status.error.as_str(),
                matches!(s.chat.connection, ConnectionStatus::Connected),
            ),
            s.spaces_rail_collapsed && own_avatar_ready,
            &s.sidebar_filter_edit,
            s.avatar_media_ver,
            s.bubbles.revision,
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

    shell = shell.child(timeline::build_chat_pane(s, &pal, &kit, win_w, win_h));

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

    if let Some(focus_sheet) =
        composer::build_focus_composer_sheet(s, &pal, &kit, win_w, win_h)
    {
        root = root.child(focus_sheet);
    }
    if s.chat.switcher.open {
        root = root.child(panels::build_quick_switcher(s, &pal, &kit));
    }
    if let Some(modal) = &s.active_modal {
        root = root.child(modals::build_active_modal(
            s, modal, &pal, &kit, win_w, win_h,
        ));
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
mod tests;
