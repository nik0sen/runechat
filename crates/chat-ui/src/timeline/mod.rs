// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

mod audio;
mod cards;
mod header;
mod media;
mod row;
mod video;

#[cfg(test)]
pub(crate) use audio::resolve_waveform_bars;
pub(crate) use cards::{file_type_icon, friendly_file_type};
pub(crate) use media::build_markdown_block;
pub use row::build_message_row;

use self::header::{HeaderDensity, build_room_header};
use self::row::build_message_row_opts;

use std::rc::Rc;

use chat_state::{MessageKind, TimelineMessage, strip_bridge_suffix};
use gomuks_client::ConnectionStatus;
use rune::{
    BackdropBlur, Color, El, GrowthSpec,
    PlayerState, ScrollFade, ScrollSpec, Shadow, Transition, Tx,
    col, el, memo, row, text,
};
use rune_kit::{Kit, ScrollBar, Spinner};

use crate::icons::{self, ui_icon};
use crate::state::{
    DRAWER_WIDTH, RightDrawerTab, RoomInfoSection, UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_CAPTION, TYPE_SUB, ui_style,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct MessageRowMemoKey {
    revision: u64,
    theme_ver: u64,
    row_flags: u32,
    media_state: u8,
    album_media_bits: u32,
    lp_mask: u8,
    copied_hash: u64,
    audio_tick: (bool, bool, bool, bool, bool, u32, bool),
    video_state: u16,
}

/// Shared memo-invalidation key for a timeline message row (used by both the main
/// chat timeline and the thread side panel so audio/video/media/copy/receipt updates stay in sync).
#[allow(clippy::too_many_arguments)]
pub(crate) fn message_row_memo_key(
    st: &UiState,
    msg: &TimelineMessage,
    theme_ver: u64,
    compact: bool,
    narrow_chat: bool,
    is_highlighted: bool,
    selection_mode: bool,
    is_selected: bool,
) -> MessageRowMemoKey {
    let is_audio_msg = matches!(msg.kind, MessageKind::Audio);
    let is_audio_active =
        is_audio_msg && st.audio.active_event_id.as_deref() == Some(msg.event_id.as_str());
    let is_audio_hover =
        is_audio_msg && st.audio_hover_event_id.as_deref() == Some(msg.event_id.as_str());
    let has_decoded_wave = is_audio_msg && st.audio_waveforms.contains_key(&msg.event_id);
    let audio_speed_10 = (st.audio.speed * 10.0).round() as u32;
    let audio_tick = if is_audio_active {
        (
            true,
            st.audio.playing,
            st.audio.loading,
            has_decoded_wave,
            is_audio_hover,
            audio_speed_10,
            st.audio.error.is_some(),
        )
    } else if is_audio_msg {
        (false, false, false, has_decoded_wave, is_audio_hover, audio_speed_10, false)
    } else {
        (false, false, false, false, false, 10, false)
    };

    let copied_hash: u64 = st
        .copied_key
        .as_deref()
        .filter(|k| k.starts_with(&msg.row_key) || k.starts_with(&msg.event_id))
        .map(|k| {
            let mut h: u64 = 0xcbf29ce484222325;
            for b in k.bytes() {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x100000001b3);
            }
            h
        })
        .unwrap_or(0);

    let av_loaded = st.is_media_loaded(msg.sender_avatar.as_deref(), true);
    let av_ready = st.is_media_ready(msg.sender_avatar.as_deref(), true);
    let media_ready = st.is_media_ready(msg.media_mxc.as_deref(), false);
    let thumb_loaded = st.is_media_loaded(msg.media_thumb_mxc.as_deref(), false);
    let thumb_ready = st.is_media_ready(msg.media_thumb_mxc.as_deref(), false);

    let mut lp_mask: u8 = 0;
    for (idx, lp) in msg.link_previews.iter().take(8).enumerate() {
        if st.is_media_ready(lp.image_mxc.as_deref(), false) {
            lp_mask |= 1u8 << idx;
        }
    }

    let media_state: u8 = if let Some(m) = msg.media_mxc.as_deref() {
        let k = UiState::media_cache_key(m, false);
        if st.is_media_failed(Some(m), false) {
            1
        } else if media_ready {
            3
        } else if st.pending_media.contains(&k) || st.loaded_images.contains_key(&k) {
            2
        } else {
            0
        }
    } else {
        0
    };

    let mut album_media_bits: u32 = 0;
    if matches!(msg.kind, MessageKind::MediaAlbum) {
        for (idx, item) in msg.bundle_items.iter().take(10).enumerate() {
            let code: u32 = if let Some(m) = item.mxc.as_deref() {
                if st.is_media_failed(Some(m), false) {
                    1
                } else if st.is_media_ready(Some(m), false) {
                    3
                } else if st.is_media_loaded(Some(m), false) {
                    2
                } else {
                    0
                }
            } else {
                0
            };
            album_media_bits |= code << (idx * 2);
        }
    }

    let spoiler_open = st.revealed_spoilers.contains(&msg.event_id);
    let video_state: u16 = if matches!(msg.kind, MessageKind::Video) {
        let is_v_loading = st.loading_videos.contains(&msg.event_id);
        let is_v_failed = st.failed_videos.contains_key(&msg.event_id);
        let is_v_expanded = st
            .video_lightbox
            .as_ref()
            .is_some_and(|v| v.event_id == msg.event_id);
        let mut bits = u16::from(is_v_loading)
            | (u16::from(is_v_failed) << 1)
            | (u16::from(is_v_expanded) << 2);
        if let Some(vp) = st.video_players.get(&msg.event_id) {
            let st_code: u16 = match vp.player.state() {
                PlayerState::Loading => 1,
                PlayerState::Ready => 2,
                PlayerState::Playing => 3,
                PlayerState::Ended => 4,
                PlayerState::Failed(_) => 5,
                _ => 0,
            };
            let spd_code: u16 = if vp.last_rate > 1.8 {
                2
            } else if vp.last_rate > 1.2 {
                1
            } else {
                0
            };
            bits |= (1 << 3)
                | (st_code << 4)
                | (u16::from(vp.player.is_playing()) << 7)
                | (u16::from(vp.last_muted) << 8)
                | (u16::from(vp.last_looping) << 9)
                | (spd_code << 10)
                | (u16::from(vp.dims.is_some()) << 12);
        }
        bits
    } else {
        0
    };

    let row_flags: u32 = u32::from(av_loaded)
        | (u32::from(av_ready) << 1)
        | (u32::from(media_ready) << 2)
        | (u32::from(thumb_loaded) << 3)
        | (u32::from(thumb_ready) << 4)
        | (u32::from(is_highlighted) << 5)
        | (u32::from(spoiler_open) << 6)
        | (u32::from(compact) << 7)
        | (u32::from(narrow_chat) << 8)
        | (u32::from(selection_mode) << 9)
        | (u32::from(is_selected) << 10);

    MessageRowMemoKey {
        revision: msg.revision,
        theme_ver,
        row_flags,
        media_state,
        album_media_bits,
        lp_mask,
        copied_hash,
        audio_tick,
        video_state,
    }
}

pub fn build_chat_pane(s: &UiState, pal: &Palette, kit: &Rc<Kit>, win_w: f32, win_h: f32) -> El {
    let Some(room) = s.chat.selected_room() else {
        let (headline, detail, detail_color) = if s.chat.rooms.is_empty() {
            if s.chat.sync_status.kind == "erroring"
                || s.chat.sync_status.kind == "permanently-failed"
            {
                (
                    "Sync error".to_owned(),
                    if s.chat.sync_status.error.is_empty() {
                        "Retrying Matrix sync…".to_owned()
                    } else {
                        s.chat.sync_status.error.clone()
                    },
                    pal.red,
                )
            } else {
                (
                    "Initial Matrix sync in progress…".to_owned(),
                    "Fetching your rooms & encrypted history into local SQLite cache (one-time setup).".to_owned(),
                    pal.yellow,
                )
            }
        } else {
            (
                "RuneChat".to_owned(),
                "Select a room or press Ctrl+K to jump anywhere".to_owned(),
                pal.fg_muted,
            )
        };
        return col()
            .key("empty-chat")
            .grow(1.0)
            .h_full()
            .min_w(0.0)
            .min_h(0.0)
            .center()
            .padding(28.0)
            .gap(10.0)
            .fill(pal.bg)
            .child(text(headline).font(ui_style(20.0, 700.0)).color(pal.accent))
            .child(
                text(detail)
                    .w_full()
                    .wrap()
                    .font(TYPE_SUB)
                    .color(detail_color),
            );
    };

    let room_id = room.meta.room_id.clone();
    let rail_w = s.spaces_rail_width();
    let chat_pane_w = if win_w > 0.0 {
        let drawer_w = if s.right_drawer != RightDrawerTab::None && win_w >= 640.0 {
            DRAWER_WIDTH
        } else {
            0.0
        };
        let sidebar_w = if s.sidebar_collapsed {
            0.0
        } else {
            let max_sb = (win_w - rail_w - drawer_w - 320.0)
                .clamp(crate::SIDEBAR_WIDTH_MIN, crate::SIDEBAR_WIDTH_MAX);
            s.sidebar_width.clamp(crate::SIDEBAR_WIDTH_MIN, max_sb) + 5.0
        };
        (win_w - rail_w - sidebar_w - drawer_w).max(200.0)
    } else {
        900.0
    };
    let header_density = HeaderDensity::from_pane_width(chat_pane_w);
    let header_ver = (
        room_id.as_str(),
        s.chat.state_revision,
        s.theme_ver,
        s.bubbles.revision,
        s.sidebar_collapsed,
        s.right_drawer == RightDrawerTab::RoomInfo,
        s.right_drawer == RightDrawerTab::Search,
        header_density,
        s.is_media_ready(room.meta.avatar.as_deref(), true),
        s.is_media_loaded(room.meta.avatar.as_deref(), true),
    );
    let header = memo("room-header", header_ver, || {
        build_room_header(s, room, pal, header_density)
    });
    let latest_pin_id = room.pinned_event_ids.last().cloned().unwrap_or_default();
    let pin_failed = !latest_pin_id.is_empty() && s.failed_event_ids.contains(&latest_pin_id);
    let pin_ver = (
        room_id.as_str(),
        room.pinned_event_ids.len(),
        latest_pin_id,
        pin_failed,
        room.timeline_revision,
        s.dismissed_pin_rooms.contains(&room_id),
        s.theme_ver,
    );
    let pinned_bar = memo("pinned-bar", pin_ver, || {
        build_pinned_bar(s, room, pal).unwrap_or_else(|| el().key("pinned-bar").h(0.0))
    });

    let show_state = s.chat.show_state_events;
    let msg_count = if show_state {
        room.projected.len()
    } else {
        room.non_state_indices.len()
    };
    let theme_ver = s.theme_ver;
    let compact = s.chat.compact_mode;
    let narrow_chat = chat_pane_w < 640.0;
    let highlight_id = s.highlight_event_id.as_ref().map(|(id, _)| id.clone());
    let pal_copy = *pal;
    let kit_rc = Rc::clone(kit);
    let room_id_for_rows = room_id.clone();

    let rows_container = col()
        .key("chat-rows")
        .w_full()
        .px(16.0)
        .pt(10.0)
        .pb(14.0)
        .growth(GrowthSpec::default())
        .virtual_rows(
            msg_count,
            if compact { 44.0 } else { 66.0 },
            move |st: &UiState, i| {
                st.chat
                    .rooms
                    .get(&room_id_for_rows)
                    .and_then(|r| {
                        let real_i = if show_state {
                            i
                        } else {
                            *r.non_state_indices.get(i)?
                        };
                        r.projected.get(real_i)
                    })
                    .map(|m| m.row_key.as_str().into())
                    .unwrap_or_else(|| format!("row-{i}").into())
            },
            {
                let rid_render = room_id.clone();
                move |st: &UiState, i| {
                    let Some(r) = st.chat.rooms.get(&rid_render) else {
                        return el().h(1.0);
                    };
                    let Some(real_i) = (if show_state {
                        Some(i)
                    } else {
                        r.non_state_indices.get(i).copied()
                    }) else {
                        return el().h(1.0);
                    };
                    let Some(msg) = r.projected.get(real_i) else {
                        return el().h(1.0);
                    };
                    let is_highlighted = highlight_id.as_deref() == Some(msg.row_key.as_str())
                        || highlight_id.as_deref() == Some(msg.event_id.as_str());
                    let selection_mode = st.is_selecting_room(&rid_render);
                    let is_selected =
                        selection_mode && st.is_row_selected(&rid_render, &msg.row_key);
                    let memo_ver = message_row_memo_key(
                        st,
                        msg,
                        theme_ver,
                        compact,
                        narrow_chat,
                        is_highlighted,
                        selection_mode,
                        is_selected,
                    );
                    memo(&msg.row_key, memo_ver, || {
                        build_message_row_opts(
                            st,
                            &rid_render,
                            msg,
                            &pal_copy,
                            &kit_rc,
                            false,
                            narrow_chat,
                            is_highlighted,
                            selection_mode,
                            is_selected,
                        )
                    })
                }
            },
        )
        // Prefix version bumps on room switch / prepend / reset / send-confirm / out-of-order / shrink without remounting scroll!
        .virtual_rows_version((s.timeline_prefix_ver, room.prefix_revision, show_state))
        .virtual_rows_prefix_version((s.timeline_prefix_ver, room.prefix_revision, show_state))
        .virtual_rows_append_only()
        .on_visible_rows(|st: &mut UiState, range| {
            st.queue_media_for_visible_messages(range);
            false
        })
        .virtual_overscan(1.0, 0.5);

    let loading_banner = if room.loading_history {
        Some(
            row()
                .key("history-spinner")
                .w_full()
                .h(32.0)
                .gap(8.0)
                .no_scroll_anchor()
                .center()
                .child(Spinner::new().size(13.0).color(pal.accent).build(kit))
                .child(
                    text("Loading older messages…")
                        .font(TYPE_CAPTION)
                        .color(pal.fg_muted),
                ),
        )
    } else if room.has_more_history && msg_count > 0 {
        Some(
            row()
                .key("load-older-btn")
                .w_full()
                .py(8.0)
                .no_scroll_anchor()
                .center()
                .child(
                    el().px(10.0)
                        .py(4.0)
                        .radius(pal.radii.control)
                        .fill(Color::TRANSPARENT)
                        .hover_fill(pal.bg_mid)
                        .on_press(|st: &mut UiState| {
                            st.request_older_messages();
                        })
                        .child(
                            text("Load older messages")
                                .font(TYPE_CAPTION)
                                .color(pal.fg_muted),
                        ),
                ),
        )
    } else {
        None
    };

    let selecting_room = s.is_selecting_room(&room_id);
    let rid_tail_read = room_id.clone();
    let scroll_area = col()
        .key("chat-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .selection_group(!selecting_room)
        .freeze_while_selected(!selecting_room)
        .scroll(ScrollSpec::stick_bottom())
        .scroll_margin(24.0)
        .scroll_fade(ScrollFade::strength(12.0))
        .on_scroll_tail_gap_if(80.0, move |st: &mut UiState, far: bool| {
            let was_far = st.scrolled_up;
            let changed = was_far != far;
            st.scrolled_up = far;
            if was_far
                && !far
                && st.chat.window_focused
                && st
                    .chat
                    .rooms
                    .get(&rid_tail_read)
                    .is_some_and(|r| r.has_numeric_unread())
            {
                st.mark_room_read(&rid_tail_read, None);
            }
            changed
        })
        .on_near_top_if(200.0, |st: &mut UiState, near_top: bool| {
            if near_top {
                st.request_older_messages()
            } else {
                false
            }
        })
        .children(loading_banner)
        .child(rows_container)
        .scroll_bar(kit);

    // Keyed strictly on `room_mount_ver` so LoadOlder / SendComplete never remount scroll!
    let mut timeline_stack = el()
        .key(format!("timeline-stack-{}", s.room_mount_ver))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .mount_whole()
        .child(scroll_area);

    if s.scrolled_up {
        let unread_count = room.meta.unread_messages.max(room.meta.unread_notifications);
        let pill_label = if unread_count > 0 {
            format!("{unread_count} new")
        } else {
            "Jump to latest".to_owned()
        };
        let pill_fg = if unread_count > 0 {
            pal.accent
        } else {
            pal.fg_mid
        };
        let rid_jump = room_id.clone();
        timeline_stack = timeline_stack.child(
            row()
                .key("jump-latest-pill")
                .pin(None, None, Some(18.0), Some(14.0))
                .px(12.0)
                .py(6.5)
                .gap(6.0)
                .center_y()
                .radius(pal.radii.pill)
                .backdrop_blur(BackdropBlur::new(14.0).saturate(1.3))
                .fill(pal.tint(pal.bg_elevated, 0.88))
                .hover_fill(pal.bg_mid)
                .border(
                    1.0,
                    if unread_count > 0 {
                        pal.tint(pal.accent, 0.55)
                    } else {
                        pal.border_strong
                    },
                )
                .transition(Transition::offset(0.0, 10.0).combined(Transition::opacity()))
                .box_shadow(Shadow {
                    x: 0.0,
                    y: 4.0,
                    blur: 14.0,
                    spread: 0.0,
                    color: pal.tint(Color::BLACK, 0.42),
                    inset: false,
                })
                .raise()
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    st.scrolled_up = false;
                    tx.scroll_to_bottom("chat-scroll");
                    st.mark_room_read(&rid_jump, Some(tx));
                })
                .child(text(pill_label).font(TYPE_CAPTION).color(pill_fg))
                .child(ui_icon(&icons::ARROW_DOWN, 12.5, pill_fg)),
        );
    }

    let composer = crate::composer::build_composer(s, room, pal, kit, win_h);

    let sync_banner = build_sync_status_banner(s, pal);

    let mut pane = col()
        .key("chat-pane")
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(pal.bg)
        .on_drop_hover(|st: &mut UiState, over: bool, _tx: &mut Tx| {
            st.drop_overlay_active = over;
        })
        .on_drop_files(|st: &mut UiState, files: &[std::path::PathBuf], _tx: &mut Tx| {
            st.drop_overlay_active = false;
            st.stage_attachment_paths(files);
        })
        .child(header)
        .children(sync_banner)
        .child(pinned_bar)
        .child(timeline_stack)
        .child(composer);

    if s.drop_overlay_active {
        pane = pane.child(crate::panels::build_drop_overlay(pal));
    }

    pane
}

fn build_pinned_bar(s: &UiState, room: &chat_state::RoomState, pal: &Palette) -> Option<El> {
    if room.pinned_event_ids.is_empty()
        || s.dismissed_pin_rooms.contains(&room.meta.room_id)
    {
        return None;
    }
    let count = room.pinned_event_ids.len();
    let latest_pin = room.pinned_event_ids.last().cloned().unwrap_or_default();
    let resolved = room.resolve_pinned_item(&latest_pin);
    let rid_dismiss = room.meta.room_id.clone();

    let (sender_opt, preview_text) = match resolved {
        Some(pin) => {
            let text_part = if !pin.body_excerpt.is_empty() {
                if let Some(ml) = pin.media_label {
                    format!("{ml} · {}", pin.body_excerpt)
                } else {
                    pin.body_excerpt
                }
            } else if let Some(ml) = pin.media_label {
                ml
            } else {
                "Pinned message".to_owned()
            };
            let (room_bridge, _) = s.chat.effective_bridge_for_room(&room.meta.room_id);
            let clean_pin_sender =
                strip_bridge_suffix(&pin.sender_name, room_bridge.as_ref()).to_owned();
            (Some(clean_pin_sender), text_part)
        }
        None if s.failed_event_ids.contains(&latest_pin) => {
            (None, "Pinned message unavailable".to_owned())
        }
        None => (None, "Loading pinned message…".to_owned()),
    };

    let rid_pin_jump = room.meta.room_id.clone();
    let mut content_zone = row()
        .grow(1.0)
        .min_w(0.0)
        .gap(7.0)
        .center_y()
        .on_press(move |st: &mut UiState, tx: &mut Tx| {
            if count == 1 {
                st.jump_to_event_in_room(&rid_pin_jump, &latest_pin, tx);
            } else {
                st.toggle_room_info(RoomInfoSection::Pinned);
            }
        })
        .child(ui_icon(&icons::PIN, 13.0, pal.tint(pal.accent, 0.85)));

    if let Some(sender) = sender_opt {
        content_zone = content_zone.child(
            text(sender)
                .font(ui_style(12.0, 600.0))
                .color(pal.fg),
        );
    }
    content_zone = content_zone.child(
        text(preview_text)
            .font(TYPE_SUB)
            .color(pal.fg_mid)
            .truncate()
            .grow(1.0)
            .min_w(0.0),
    );

    let bar = row()
        .key("pinned-bar")
        .w_full()
        .h(36.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(pal.tint(pal.bg_mid, 0.72))
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border_subtle)
        .child(content_zone)
        .child(
            row()
                .px(7.0)
                .py(3.0)
                .gap(3.0)
                .center_y()
                .radius(pal.radii.control)
                .hover_fill(pal.bg_elevated)
                .on_press(|st: &mut UiState| st.toggle_room_info(RoomInfoSection::Pinned))
                .child(
                    text(if count == 1 {
                        "View".to_owned()
                    } else {
                        format!("{count} pins")
                    })
                    .font(ui_style(11.5, 550.0))
                    .color(pal.fg_mid),
                )
                .child(ui_icon(&icons::CHEVRON_RIGHT, 12.0, pal.fg_muted)),
        )
        .child(
            el().size(22.0, 22.0)
                .center()
                .radius(pal.radii.micro)
                .hover_fill(pal.bg_elevated)
                .help("Dismiss pinned banner")
                .on_press(move |st: &mut UiState| {
                    st.dismissed_pin_rooms.insert(rid_dismiss.clone());
                })
                .child(ui_icon(&icons::X, 12.0, pal.fg_muted)),
        );

    Some(bar)
}

fn build_sync_status_banner(s: &UiState, pal: &Palette) -> Option<El> {
    let (accent, headline, detail, show_retry) = match &s.chat.connection {
        ConnectionStatus::Connecting => (
            pal.yellow,
            "Reconnecting to gomuks…".to_owned(),
            String::new(),
            false,
        ),
        ConnectionStatus::Reconnecting(reason) => (
            pal.red,
            "Disconnected from gomuks · reconnecting…".to_owned(),
            reason.clone(),
            false,
        ),
        ConnectionStatus::Connected => match s.chat.sync_status.kind.as_str() {
            "permanently-failed" => (
                pal.red,
                "Matrix sync stopped".to_owned(),
                s.chat.sync_status.error.clone(),
                true,
            ),
            "erroring" | "error" if s.chat.sync_status.error_count >= 2 => {
                let title = format!(
                    "Sync offline · retrying (attempt {})",
                    s.chat.sync_status.error_count
                );
                (pal.red, title, s.chat.sync_status.error.clone(), true)
            }
            _ => return None,
        },
    };

    let mut content = row()
        .grow(1.0)
        .min_w(0.0)
        .gap(8.0)
        .center_y()
        .child(
            el().size(7.5, 7.5)
                .radius(3.75)
                .fill(accent),
        )
        .child(
            text(headline)
                .font(ui_style(12.0, 600.0))
                .color(pal.fg),
        );
    if !detail.is_empty() {
        content = content.child(
            text(detail)
                .font(TYPE_CAPTION)
                .color(pal.fg_muted)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        );
    }

    let mut bar = row()
        .key("sync-status-banner")
        .w_full()
        .h(34.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(pal.tint(accent, 0.10))
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.tint(accent, 0.28))
        .child(content);

    if show_retry {
        bar = bar.child(
            el().key("sync-retry-btn")
                .px(9.0)
                .py(3.5)
                .radius(pal.radii.control)
                .fill(pal.tint(accent, 0.18))
                .hover_fill(pal.tint(accent, 0.30))
                .border(1.0, pal.tint(accent, 0.40))
                .help("Reset network connections & retry Matrix sync now")
                .on_press(|st: &mut UiState| {
                    st.emit(UiAction::ResetNetwork { silent: false });
                })
                .child(
                    text("Retry now")
                        .font(ui_style(11.5, 600.0))
                        .color(pal.fg),
                ),
        );
    }

    Some(bar)
}

