// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::rc::Rc;

use chat_state::{
    MessageKind, TimelineMessage, format_bytes, format_duration_ms, strip_bridge_suffix,
};
use rune::tok::motion;
use rune::{
    BackdropBlur, Color, Cursor, Drag, DragItem, El, FileDialogOptions, GrowthSpec, Icon, Phase,
    PlayerState, PointerEvent, ScrollFade, ScrollSpec, Shadow, Spring, SurfaceFit, Transition, Tx,
    col, el, memo, row, spacer, text,
};
use rune_kit::{Kit, Markdown, ScrollBar, Spinner};

use crate::icons::{self, icon_btn, ui_icon};
use crate::shaders::{WAVEFORM_BARS, voice_play_orb_shader, voice_waveform_shader};
use crate::sidebar::build_avatar;
use crate::state::{
    ActiveModal, EmojiPickerTarget, RightDrawerTab, RoomInfoSection, UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_BODY, TYPE_META, TYPE_SENDER, TYPE_SUB, TYPE_TITLE,
    glass_card_accent, ui_style,
};

const QUICK_REACTIONS: [&str; 4] = ["👍", "❤️", "😂", "🔥"];

fn is_plain_fast_text(s: &str) -> bool {
    if s.is_empty() || s.len() > 280 {
        return false;
    }
    !s.bytes().any(|b| {
        matches!(
            b,
            b'\n' | b'\r' | b'*' | b'_' | b'`' | b'[' | b']' | b'<' | b'>' | b'#' | b'~' | b'$' | b'\\'
        )
    }) && !s.contains("http://")
        && !s.contains("https://")
        && !s.starts_with("- ")
        && !s.starts_with("+ ")
        && !s.starts_with("1. ")
}

pub fn build_chat_pane(s: &UiState, pal: &Palette, kit: &Rc<Kit>, win_w: f32) -> El {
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
    let header_ver = (
        room_id.as_str(),
        s.chat.state_revision,
        s.theme_ver,
        s.sidebar_collapsed,
        s.right_drawer == RightDrawerTab::RoomInfo,
        s.right_drawer == RightDrawerTab::Search,
        s.is_media_ready(room.meta.avatar.as_deref(), true),
        s.is_media_loaded(room.meta.avatar.as_deref(), true),
    );
    let header = memo("room-header", header_ver, || {
        build_room_header(s, room, pal)
    });
    let latest_pin_id = room.pinned_event_ids.last().cloned().unwrap_or_default();
    let pin_ver = (
        room_id.as_str(),
        room.pinned_event_ids.len(),
        latest_pin_id,
        room.timeline_revision,
        s.dismissed_pin_rooms.contains(&room_id),
        s.theme_ver,
    );
    let pinned_bar = memo("pinned-bar", pin_ver, || {
        build_pinned_bar(s, room, pal).unwrap_or_else(|| el().key("pinned-bar").h(0.0))
    });

    let show_state = s.chat.show_state_events;
    let visible_indices: Option<Rc<Vec<usize>>> = if show_state {
        None
    } else {
        Some(Rc::new(
            room.projected
                .iter()
                .enumerate()
                .filter_map(|(idx, m)| {
                    (!matches!(m.kind, MessageKind::StateSummary)).then_some(idx)
                })
                .collect(),
        ))
    };
    let msg_count = visible_indices
        .as_ref()
        .map_or(room.projected.len(), |v| v.len());
    let theme_ver = s.theme_ver;
    let compact = s.chat.compact_mode;
    let narrow_chat = win_w > 0.0 && win_w < 920.0;
    let audio_active_id = s.audio.active_event_id.clone();
    let audio_playing = s.audio.playing;
    let audio_loading = s.audio.loading;
    let audio_speed_10 = (s.audio.speed * 10.0).round() as u32;
    let audio_has_err = s.audio.error.is_some();
    let audio_hover_id = s.audio_hover_event_id.clone();
    let copied_key = s.copied_key.clone();
    let highlight_id = s.highlight_event_id.as_ref().map(|(id, _)| id.clone());
    let pal_copy = *pal;
    let kit_rc = Rc::clone(kit);
    let room_id_for_rows = room_id.clone();
    let vis_for_key = visible_indices.clone();
    let vis_for_render = visible_indices;

    let rows_container = col()
        .key("chat-rows")
        .w_full()
        .px(14.0)
        .py(8.0)
        .growth(GrowthSpec::default())
        .virtual_rows(
            msg_count,
            if compact { 44.0 } else { 66.0 },
            move |st: &UiState, i| {
                let real_i = vis_for_key
                    .as_ref()
                    .and_then(|v| v.get(i).copied())
                    .unwrap_or(i);
                st.chat
                    .rooms
                    .get(&room_id_for_rows)
                    .and_then(|r| r.projected.get(real_i))
                    .map(|m| m.event_id.as_str().into())
                    .unwrap_or_else(|| format!("row-{i}").into())
            },
            {
                let rid_render = room_id.clone();
                move |st: &UiState, i| {
                    let Some(r) = st.chat.rooms.get(&rid_render) else {
                        return el().h(1.0);
                    };
                    let real_i = vis_for_render
                        .as_ref()
                        .and_then(|v| v.get(i).copied())
                        .unwrap_or(i);
                    let Some(msg) = r.projected.get(real_i) else {
                        return el().h(1.0);
                    };
                    let is_audio_msg = matches!(msg.kind, MessageKind::Audio);
                    let is_audio_active =
                        is_audio_msg && audio_active_id.as_deref() == Some(msg.event_id.as_str());
                    let is_audio_hover =
                        is_audio_msg && audio_hover_id.as_deref() == Some(msg.event_id.as_str());
                    let has_decoded_wave =
                        is_audio_msg && st.audio_waveforms.contains_key(&msg.event_id);
                    let audio_tick = if is_audio_active {
                        (
                            true,
                            audio_playing,
                            audio_loading,
                            has_decoded_wave,
                            is_audio_hover,
                            audio_speed_10,
                            audio_has_err,
                        )
                    } else if is_audio_msg {
                        (false, false, false, has_decoded_wave, is_audio_hover, audio_speed_10, false)
                    } else {
                        (false, false, false, false, false, 10, false)
                    };
                    let is_copied = copied_key
                        .as_deref()
                        .is_some_and(|k| k.starts_with(&msg.event_id));
                    let is_highlighted =
                        highlight_id.as_deref() == Some(msg.event_id.as_str());
                    let av_loaded = st.is_media_loaded(msg.sender_avatar.as_deref(), true);
                    let av_ready = st.is_media_ready(msg.sender_avatar.as_deref(), true);
                    let media_ready = st.is_media_ready(msg.media_mxc.as_deref(), false);
                    let thumb_loaded = st.is_media_loaded(msg.media_thumb_mxc.as_deref(), false);
                    let thumb_ready = st.is_media_ready(msg.media_thumb_mxc.as_deref(), false);
                    let lp_ready = msg
                        .link_previews
                        .iter()
                        .any(|lp| st.is_media_ready(lp.image_mxc.as_deref(), false));
                    let media_state: u8 = if let Some(m) = msg.media_mxc.as_deref() {
                        let k = UiState::media_cache_key(m, false);
                        if st.is_media_failed(Some(m), false) {
                            1
                        } else if media_ready {
                            3
                        } else if st.pending_media.contains(&k) || st.loaded_images.contains_key(&k)
                        {
                            2
                        } else {
                            0
                        }
                    } else {
                        0
                    };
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
                    let row_flags: u16 = u16::from(av_loaded)
                        | (u16::from(av_ready) << 1)
                        | (u16::from(media_ready) << 2)
                        | (u16::from(thumb_loaded) << 3)
                        | (u16::from(thumb_ready) << 4)
                        | (u16::from(lp_ready) << 5)
                        | (u16::from(is_copied) << 6)
                        | (u16::from(is_highlighted) << 7)
                        | (u16::from(spoiler_open) << 8)
                        | (u16::from(compact) << 9)
                        | (u16::from(narrow_chat) << 10);
                    let memo_ver = (
                        msg.revision,
                        theme_ver,
                        row_flags,
                        media_state,
                        audio_tick,
                        video_state,
                    );
                    memo(&msg.event_id, memo_ver, || {
                        build_message_row_opts(
                            st,
                            &rid_render,
                            msg,
                            &pal_copy,
                            &kit_rc,
                            false,
                            narrow_chat,
                            is_highlighted,
                        )
                    })
                }
            },
        )
        // Prefix version bumps ONLY on room switch / prepend / filter change -> activates O(1) tail-append fast path!
        .virtual_rows_version((s.timeline_key_ver, show_state))
        .virtual_rows_prefix_version((s.timeline_key_ver, show_state))
        .virtual_rows_append_only()
        .on_visible_rows(|st: &mut UiState, range| {
            st.queue_media_for_visible_messages(range);
            false
        })
        .virtual_overscan(1.0, 0.5);

    let loading_banner = room.loading_history.then(|| {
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
                    .font(TYPE_META)
                    .color(pal.fg_muted),
            )
    });

    let scroll_area = col()
        .key("chat-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .selection_group(true)
        .freeze_while_selected(true)
        .scroll(ScrollSpec::stick_bottom())
        .scroll_margin(24.0)
        .scroll_fade(ScrollFade::strength(12.0))
        .on_scroll_tail_gap_if(80.0, |st: &mut UiState, far: bool| {
            let changed = st.scrolled_up != far;
            st.scrolled_up = far;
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

    let mut timeline_stack = el()
        .key(format!("timeline-stack-{}", s.timeline_key_ver))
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
        let rid_jump = room_id.clone();
        timeline_stack = timeline_stack.child(
            row()
                .key("jump-latest-pill")
                .pin(None, None, Some(18.0), Some(14.0))
                .px(12.0)
                .py(7.0)
                .gap(6.0)
                .center_y()
                .radius(pal.radii.pill)
                .backdrop_blur(BackdropBlur::new(14.0).saturate(1.3))
                .fill(pal.tint(pal.bg_elevated, 0.86))
                .hover_fill(pal.bg_mid)
                .border(
                    1.0,
                    if unread_count > 0 {
                        pal.accent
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
                .child(text(pill_label).font(TYPE_META).color(pal.accent))
                .child(ui_icon(&icons::ARROW_DOWN, 13.0, pal.accent)),
        );
    }

    let composer = crate::composer::build_composer(s, room, pal);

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
            (Some(pin.sender_name), text_part)
        }
        None if s.failed_event_ids.contains(&latest_pin) => {
            (None, "Pinned message unavailable".to_owned())
        }
        None => (None, "Loading pinned message…".to_owned()),
    };

    let mut content_zone = row()
        .grow(1.0)
        .min_w(0.0)
        .gap(7.0)
        .center_y()
        .on_press(move |st: &mut UiState, tx: &mut Tx| {
            if count == 1 {
                tx.scroll_into_view(latest_pin.clone());
            } else {
                st.toggle_room_info(RoomInfoSection::Pinned);
            }
        })
        .child(el().w(2.5).h(16.0).radius(2.0).fill(pal.accent))
        .child(ui_icon(&icons::PIN, 13.0, pal.accent));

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

    let mut bar = row()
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
        );

    if count == 1 {
        bar = bar.child(
            el().size(22.0, 22.0)
                .center()
                .radius(pal.radii.micro)
                .hover_fill(pal.bg_elevated)
                .on_press(move |st: &mut UiState| {
                    st.dismissed_pin_rooms.insert(rid_dismiss.clone());
                })
                .child(ui_icon(&icons::X, 12.0, pal.fg_muted)),
        );
    }

    Some(bar)
}

fn build_room_header(s: &UiState, room: &chat_state::RoomState, pal: &Palette) -> El {
    let raw_name = room.display_name();
    let name = strip_bridge_suffix(&raw_name, room.bridge.as_ref()).to_owned();
    let topic = room.meta.topic.as_deref().unwrap_or("");
    let rid_mute = room.meta.room_id.clone();
    let rid_menu = room.meta.room_id.clone();
    let muted = room.is_muted;
    let member_count = room
        .meta
        .lazy_load_summary
        .as_ref()
        .and_then(|s| s.joined_member_count)
        .unwrap_or(room.members.len() as i64);

    let mut title_row = row()
        .w_full()
        .gap(6.0)
        .center_y()
        .min_w(0.0)
        .child(
            text(&name)
                .font(TYPE_TITLE)
                .color(pal.fg)
                .truncate()
                .min_w(0.0),
        );

    if room.is_favourite {
        title_row = title_row.child(ui_icon(&icons::STAR_FILLED, 12.0, pal.yellow));
    }

    let room_bridge_acc = s.chat.bridge_account_for_room(&room.meta.room_id);
    let effective_bridge = room
        .bridge
        .as_ref()
        .or_else(|| room_bridge_acc.as_ref().map(|(b, _)| b));
    if let Some(bridge) = effective_bridge {
        let acc = room_bridge_acc
            .as_ref()
            .filter(|(b, _)| b == bridge)
            .map(|(_, a)| a);
        let bc = pal.bridge_account_color(bridge, acc);
        let badge_text = match acc.filter(|a| a.account_count > 1) {
            Some(a) => format!("{} · {}", bridge.label(), a.label),
            None => bridge.label().to_owned(),
        };
        title_row = title_row.child(
            el().px(5.0)
                .py(1.5)
                .radius(pal.radii.micro)
                .fill(pal.tint(bc, 0.16))
                .child(text(badge_text).font(TYPE_BADGE).color(bc)),
        );
    } else if room.is_whatsapp_bot_room() {
        title_row = title_row.child(
            el().px(5.0)
                .py(1.5)
                .radius(pal.radii.micro)
                .fill(pal.tint(pal.green, 0.18))
                .child(text("MAUTRIX WA BOT").font(TYPE_BADGE).color(pal.green)),
        );
    }

    if room.meta.is_encrypted() {
        title_row = title_row.child(
            row()
                .px(5.0)
                .py(1.5)
                .gap(3.0)
                .center_y()
                .radius(pal.radii.micro)
                .fill(pal.tint(pal.green, 0.12))
                .child(ui_icon(&icons::LOCK, 10.0, pal.green))
                .child(text("E2EE").font(TYPE_BADGE).color(pal.green)),
        );
    }

    if let Some(timer_ms) = room.disappearing_timer_ms {
        let label = format_disappearing_timer(timer_ms);
        title_row = title_row.child(
            row()
                .px(5.0)
                .py(1.5)
                .gap(3.0)
                .center_y()
                .radius(pal.radii.micro)
                .fill(pal.tint(pal.purple, 0.16))
                .child(ui_icon(&icons::TIMER, 11.0, pal.purple))
                .child(text(label).font(TYPE_BADGE).color(pal.purple)),
        );
    }

    let sub_line = if !topic.is_empty() {
        topic.to_owned()
    } else if member_count > 2 {
        format!("{member_count} members")
    } else {
        String::new()
    };

    let mut title_col = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(1.0)
        .on_press(|st: &mut UiState| st.toggle_room_info(RoomInfoSection::Overview))
        .child(title_row);
    if !sub_line.is_empty() {
        title_col = title_col.child(
            text(sub_line)
                .font(TYPE_SUB)
                .color(pal.fg_muted)
                .truncate()
                .min_w(0.0),
        );
    }

    let info_open = s.right_drawer == RightDrawerTab::RoomInfo;
    let search_open = s.right_drawer == RightDrawerTab::Search;

    row()
        .key("room-header")
        .w_full()
        .h(52.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(pal.bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border_subtle)
        .child(
            icon_btn(
                "toggle-sidebar-btn",
                &icons::PANEL_LEFT,
                30.0,
                16.0,
                s.sidebar_collapsed,
                None,
                pal,
                |st: &mut UiState, _| {
                    st.sidebar_collapsed = !st.sidebar_collapsed;
                },
            )
            .help("Toggle Sidebar")
            .help_keys(["Ctrl", "B"]),
        )
        .child(build_avatar(
            s,
            room.meta.avatar.as_deref(),
            &name,
            &room.meta.room_id,
            30.0,
            pal,
        ))
        .child(title_col)
        .child(
            icon_btn(
                "header-mute-btn",
                if muted { &icons::BELL_OFF } else { &icons::BELL },
                30.0,
                16.0,
                muted,
                if muted { Some(pal.orange) } else { None },
                pal,
                move |st, _| {
                    st.emit(UiAction::ToggleMute {
                        room_id: rid_mute.clone(),
                        muted: !muted,
                    });
                },
            )
            .help(if muted { "Unmute Room" } else { "Mute Room" })
            .help_keys(["Ctrl", "Shift", "M"]),
        )
        .child(
            icon_btn(
                "header-search-btn",
                &icons::SEARCH,
                30.0,
                16.0,
                search_open,
                None,
                pal,
                |st, tx| {
                    if st.right_drawer == RightDrawerTab::Search {
                        st.close_search();
                    } else {
                        st.open_search(tx);
                    }
                },
            )
            .help("Search Messages")
            .help_keys(["Ctrl", "F"]),
        )
        .child(
            icon_btn(
                "header-info-btn",
                &icons::INFO,
                30.0,
                16.0,
                info_open,
                None,
                pal,
                |st, _| {
                    st.toggle_room_info(RoomInfoSection::Overview);
                },
            )
            .help("Room Info & Media")
            .help_keys(["Ctrl", "I"]),
        )
        .child(
            icon_btn(
                "header-menu-btn",
                &icons::ELLIPSIS,
                30.0,
                16.0,
                false,
                None,
                pal,
                move |st, _| {
                    st.context_anchor = None;
                    st.active_modal = Some(ActiveModal::RoomMenu {
                        room_id: rid_menu.clone(),
                    });
                },
            )
            .help("Room Actions"),
        )
}

fn format_disappearing_timer(ms: i64) -> String {
    let secs = ms / 1000;
    if secs < 3600 {
        format!("{}m", (secs / 60).max(1))
    } else if secs < 86_400 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86_400)
    }
}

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
fn build_message_row_opts(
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

    if msg.show_date_divider && !in_thread_panel {
        wrapper = wrapper.child(
            row()
                .w_full()
                .py(8.0)
                .gap(10.0)
                .center_y()
                .child(el().grow(1.0).h(1.0).fill(pal.border_subtle))
                .child(
                    el().px(10.0)
                        .py(2.0)
                        .radius(pal.radii.pill)
                        .fill(pal.bg_mid)
                        .child(text(&msg.date_label).font(TYPE_BADGE).color(pal.fg_muted)),
                )
                .child(el().grow(1.0).h(1.0).fill(pal.border_subtle)),
        );
    }

    if msg.unread_marker_above && !in_thread_panel {
        wrapper = wrapper.child(
            row()
                .w_full()
                .py(6.0)
                .gap(8.0)
                .center_y()
                .child(el().grow(1.0).h(1.5).fill(pal.red))
                .child(
                    el().px(8.0)
                        .py(1.5)
                        .radius(pal.radii.pill)
                        .fill(pal.tint(pal.red, 0.2))
                        .child(text("NEW MESSAGES").font(TYPE_BADGE).color(pal.red)),
                )
                .child(el().grow(1.0).h(1.5).fill(pal.red)),
        );
    }

    if matches!(msg.kind, MessageKind::StateSummary) {
        return wrapper.child(
            row()
                .w_full()
                .py(4.0)
                .center()
                .child(text(&msg.body).font(TYPE_META).color(pal.fg_muted)),
        );
    }

    let sender_color = pal.sender_color(&msg.sender);
    let av_size = if compact { 24.0 } else { 32.0 };
    let gutter_w = if compact { 28.0 } else { 36.0 };

    let rid_prof = room_id.to_owned();
    let uid_prof = msg.sender.clone();
    let name_prof = msg.sender_name.clone();
    let av_prof = msg.sender_avatar.clone();

    let left_col = if msg.grouped_with_prev {
        col()
            .w(gutter_w)
            .pt(3.0)
            .items_center()
            .group_opacity(0.0, 0.85)
            .child(
                text(&msg.time_label)
                    .font(TYPE_BADGE)
                    .color(pal.fg_muted),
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
                &msg.sender_name,
                &msg.sender,
                av_size,
                pal,
            ))
    };

    let room_bridge = s
        .chat
        .rooms
        .get(room_id)
        .and_then(|r| r.bridge.clone())
        .or_else(|| {
            s.chat
                .bridge_account_for_room(room_id)
                .map(|(b, _)| b)
        });
    let clean_sender_name = strip_bridge_suffix(&msg.sender_name, room_bridge.as_ref());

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
                .child(text(clean_sender_name).font(TYPE_SENDER).color(sender_color)),
            )
            .child(text(&msg.time_label).font(TYPE_META).color(pal.fg_muted));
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
                .child(text("(edited)").font(TYPE_BADGE).color(pal.fg_muted)),
            );
        }
        if msg.is_pinned {
            meta_row = meta_row.child(ui_icon(&icons::PIN, 11.0, pal.yellow));
        }
        if msg.is_pending {
            meta_row = meta_row.child(text("sending…").font(TYPE_BADGE).color(pal.yellow));
        }
        content_col = content_col.child(meta_row);
    }

    // Quiet inline forwarded metadata (mautrix-whatsapp & Element)
    if msg.is_forwarded {
        content_col = content_col.child(
            row()
                .gap(4.0)
                .center_y()
                .child(ui_icon(&icons::FORWARD, 12.0, pal.fg_muted))
                .child(
                    text("Forwarded")
                        .font(ui_style(11.5, 500.0))
                        .color(pal.fg_muted),
                ),
        );
    }

    // Reply quote chip (click jumps to replied message!)
    if let Some(reply) = &msg.reply_to {
        let target_id = reply.event_id.clone();
        content_col = content_col.child(
            row()
                .w_full()
                .min_w(0.0)
                .px(8.0)
                .py(4.0)
                .gap(8.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(pal.tint(pal.bg_mid, 0.75))
                .hover_fill(pal.bg_mid)
                .border_sides([0.0, 0.0, 0.0, 2.5], pal.accent2)
                .on_press(move |_: &mut UiState, tx: &mut Tx| {
                    tx.scroll_into_view(target_id.clone());
                })
                .child(text(&reply.sender_name).font(TYPE_META).color(pal.accent2))
                .child(
                    text(&reply.preview)
                        .font(TYPE_SUB)
                        .color(pal.fg_muted)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0),
                ),
        );
    }

    // Main message body (with spoiler cover if needed)
    if msg.has_spoiler && !s.revealed_spoilers.contains(&msg.event_id) {
        let eid_sp = msg.event_id.clone();
        content_col = content_col.child(
            el().px(10.0)
                .py(6.0)
                .radius(pal.radii.control)
                .fill(pal.bg_elevated)
                .hover_fill(pal.border_subtle)
                .border(1.0, pal.border_strong)
                .on_press(move |st: &mut UiState| {
                    st.revealed_spoilers.insert(eid_sp.clone());
                })
                .child(
                    text("Spoiler · Click to reveal")
                        .font(TYPE_META)
                        .color(pal.yellow),
                ),
        );
    } else {
        content_col = content_col.child(build_message_body(s, room_id, msg, pal, kit));
    }

    // Link previews (if attached via com.beeper.linkpreviews) — now renders thumbnail!
    for lp in &msg.link_previews {
        let url_open = lp.url.clone();
        let mut lp_text = col().grow(1.0).min_w(0.0).gap(3.0);
        if !lp.site_name.is_empty() {
            lp_text = lp_text.child(text(&lp.site_name).font(TYPE_BADGE).color(pal.accent));
        }
        if !lp.title.is_empty() {
            lp_text = lp_text.child(
                text(&lp.title)
                    .font(TYPE_SENDER)
                    .color(pal.fg)
                    .wrap()
                    .max_lines(2),
            );
        }
        if !lp.description.is_empty() {
            lp_text = lp_text.child(
                text(&lp.description)
                    .font(TYPE_SUB)
                    .color(pal.fg_muted)
                    .wrap()
                    .max_lines(2),
            );
        }
        let mut lp_card = row()
            .max_w(460.0)
            .px(10.0)
            .py(7.0)
            .gap(10.0)
            .center_y()
            .radius(pal.radii.card)
            .fill(pal.bg_mid)
            .hover_fill(pal.bg_elevated)
            .border_sides([0.0, 0.0, 0.0, 3.0], pal.accent)
            .on_press(move |_st: &mut UiState, tx: &mut Tx| {
                let _ = tx.open_url(&url_open);
            })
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
                .color(pal.red),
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

    // Reactions strip (+ add reaction button)
    if !msg.reactions.is_empty() {
        let mut react_row = row().w_full().flex_wrap().gap(5.0).pt(2.0);
        for pill in &msg.reactions {
            let active = pill.own_event_id.is_some();
            let rid = room_id.to_owned();
            let eid = msg.event_id.clone();
            let emoji = pill.key.clone();
            let own_ev = pill.own_event_id.clone();
            react_row = react_row.child(
                row()
                    .px(7.0)
                    .py(2.5)
                    .gap(4.0)
                    .center_y()
                    .radius(pal.radii.pill)
                    .fill(if active {
                        pal.tint(pal.accent, 0.2)
                    } else {
                        pal.bg_mid
                    })
                    .hover_fill(pal.bg_elevated)
                    .border(
                        1.0,
                        if active {
                            pal.accent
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
                    .child(text(&pill.key).font(ui_style(12.5, 500.0)).color(pal.fg))
                    .child(
                        text(pill.count.to_string())
                            .font(TYPE_BADGE)
                            .color(if active { pal.accent } else { pal.fg_muted }),
                    ),
            );
        }
        let rid_add = room_id.to_owned();
        let eid_add = msg.event_id.clone();
        react_row = react_row.child(
            el().px(6.0)
                .py(2.5)
                .radius(pal.radii.pill)
                .fill(pal.bg_mid)
                .hover_fill(pal.bg_elevated)
                .border(1.0, pal.border_subtle)
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    st.open_emoji_picker(
                        EmojiPickerTarget::Reaction {
                            room_id: rid_add.clone(),
                            event_id: eid_add.clone(),
                        },
                        tx,
                    );
                })
                .child(ui_icon(&icons::SMILE_PLUS, 12.0, pal.fg_muted)),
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
                    .child(text(label).font(TYPE_META).color(pal.blue))
                    .child(ui_icon(&icons::CHEVRON_RIGHT, 12.0, pal.blue)),
            ),
        );
    }

    // Read receipts row (WhatsApp ✓✓ seen + Element avatar chips)
    if !in_thread_panel && !msg.read_by.is_empty() {
        let mut rr_row = row().w_full().pr(4.0).gap(4.0).center_y().pt(1.0).child(spacer());
        if msg.is_own {
            rr_row = rr_row.child(ui_icon(&icons::CHECK_CHECK, 13.0, pal.blue));
        }
        for reader in msg.read_by.iter().take(5) {
            rr_row = rr_row.child(build_avatar(
                s,
                reader.avatar_mxc.as_deref(),
                &reader.display_name,
                &reader.user_id,
                16.0,
                pal,
            ));
        }
        if msg.read_by.len() > 5 {
            rr_row = rr_row.child(
                text(format!("+{}", msg.read_by.len() - 5))
                    .font(TYPE_BADGE)
                    .color(pal.fg_muted),
            );
        }
        content_col = content_col.child(rr_row);
    }

    let rid_ctx = room_id.to_owned();
    let eid_ctx = msg.event_id.clone();
    let is_real = !matches!(msg.kind, MessageKind::Redacted) && !msg.event_id.starts_with('~');

    let mut msg_row = row()
        .w_full()
        .min_w(0.0)
        .px(8.0)
        .pt(if msg.grouped_with_prev {
            if compact { 1.0 } else { 2.0 }
        } else if compact {
            5.0
        } else {
            8.0
        })
        .pb(if compact { 2.0 } else { 3.0 })
        .gap(10.0)
        .radius(pal.radii.card)
        .fill(if is_highlighted {
            pal.tint(pal.accent, 0.16)
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(pal.tint(pal.bg_mid, 0.55))
        .hover_group()
        .on_secondary_press(move |st: &mut UiState, press, _tx: &mut Tx| {
            if is_real {
                st.context_anchor = Some([press.x, press.y]);
                st.active_modal = Some(ActiveModal::MessageMenu {
                    room_id: rid_ctx.clone(),
                    event_id: eid_ctx.clone(),
                });
            }
        })
        .child(left_col)
        .child(content_col);

    // Compact frosted hover action toolbar pinned cleanly inside top-right
    if is_real {
        msg_row = msg_row.child(build_hover_toolbar(
            room_id,
            msg,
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
    pal: &Palette,
    in_thread_panel: bool,
    narrow_chat: bool,
) -> El {
    let mut bar = row()
        .pin(None, Some(-2.0), Some(6.0), None)
        .px(3.0)
        .py(2.0)
        .gap(1.0)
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
        let sender = msg.sender_name.clone();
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
            toolbar_icon_btn(&icons::ELLIPSIS, pal.fg_mid, pal, move |st, _| {
                st.context_anchor = None;
                st.active_modal = Some(ActiveModal::MessageMenu {
                    room_id: rid.clone(),
                    event_id: eid.clone(),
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
        .child(ui_icon(ic, 15.0, color))
}

fn build_markdown_block(
    s: &UiState,
    key_prefix: &str,
    md: &str,
    pal: &Palette,
    kit: &Rc<Kit>,
) -> El {
    let mut builder = Markdown::new(md)
        .key(format!("md-{key_prefix}"))
        .selectable(true)
        .wrap_anywhere(true)
        .scroll_wide(true)
        .on_link(|st: &mut UiState, url: &str| {
            st.emit(UiAction::OpenExternalUrl(url.to_owned()));
        });

    if md.contains("```") {
        let pal_copy = *pal;
        let event_id_prefix = key_prefix.to_owned();
        let copied_for_msg = s
            .copied_key
            .as_deref()
            .filter(|k| k.starts_with(key_prefix))
            .map(str::to_owned);
        let copied_for_closure = copied_for_msg.clone();
        builder = builder
            .code_frame_key((s.theme_ver, key_prefix, copied_for_msg))
            .code_frame(move |card, c| {
                let lang = c.language.filter(|l| !l.is_empty()).unwrap_or("code");
                let src = c.source.to_owned();
                let btn_key = format!("{}-code-{}", event_id_prefix, c.index);
                let was_copied = copied_for_closure.as_deref() == Some(btn_key.as_str());
                col()
                    .w_full()
                    .radius(pal_copy.radii.card)
                    .border(1.0, pal_copy.border_subtle)
                    .fill(pal_copy.bg_sidebar)
                    .child(
                        row()
                            .w_full()
                            .px(10.0)
                            .py(4.0)
                            .center_y()
                            .border_sides([0.0, 0.0, 1.0, 0.0], pal_copy.border_subtle)
                            .child(text(lang).font(TYPE_BADGE).color(pal_copy.fg_muted))
                            .child(spacer())
                            .child(
                                row()
                                    .px(7.0)
                                    .py(2.0)
                                    .gap(4.0)
                                    .center_y()
                                    .radius(pal_copy.radii.micro)
                                    .fill(pal_copy.bg_mid)
                                    .hover_fill(pal_copy.bg_elevated)
                                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                                        tx.copy(src.clone());
                                        st.copied_key = Some(btn_key.clone());
                                    })
                                    .child(ui_icon(
                                        if was_copied {
                                            &icons::CHECK
                                        } else {
                                            &icons::COPY
                                        },
                                        11.0,
                                        if was_copied {
                                            pal_copy.green
                                        } else {
                                            pal_copy.fg_mid
                                        },
                                    ))
                                    .child(
                                        text(if was_copied { "Copied" } else { "Copy" })
                                            .font(TYPE_BADGE)
                                            .color(if was_copied {
                                                pal_copy.green
                                            } else {
                                                pal_copy.fg_mid
                                            }),
                                    ),
                            ),
                    )
                    .child(card)
            });
    }

    builder.build(kit)
}

fn build_message_body(
    s: &UiState,
    room_id: &str,
    msg: &TimelineMessage,
    pal: &Palette,
    kit: &Rc<Kit>,
) -> El {
    match msg.kind {
        MessageKind::Redacted => text("Message deleted").font(TYPE_SUB).color(pal.fg_muted),
        MessageKind::DecryptionError => {
            let rid = room_id.to_owned();
            let sid = msg.decryption_session_id.clone();
            let sender = msg.sender.clone();
            let mut r = row()
                .px(10.0)
                .py(7.0)
                .gap(10.0)
                .center_y()
                .radius(pal.radii.control)
                .fill(pal.tint(pal.orange, 0.12))
                .border(1.0, pal.tint(pal.orange, 0.35))
                .child(
                    text(
                        msg.decryption_error
                            .as_deref()
                            .unwrap_or("Unable to decrypt message"),
                    )
                    .font(TYPE_SUB)
                    .color(pal.orange),
                );
            if let Some(session_id) = sid {
                r = r.child(
                    el().px(8.0)
                        .py(3.0)
                        .radius(pal.radii.control)
                        .fill(pal.tint(pal.orange, 0.22))
                        .hover_fill(pal.tint(pal.orange, 0.35))
                        .on_press(move |st: &mut UiState| {
                            st.emit(UiAction::RerequestSession {
                                room_id: rid.clone(),
                                session_id: session_id.clone(),
                                sender: sender.clone(),
                            });
                        })
                        .child(text("Request keys").font(TYPE_BADGE).color(pal.orange)),
                );
            }
            r
        }
        MessageKind::Image | MessageKind::Sticker => build_image_body(s, msg, pal, kit),
        MessageKind::Audio => build_audio_body(s, msg, pal, kit),
        MessageKind::Video => build_video_body(s, msg, pal, kit),
        MessageKind::File => build_file_body(s, msg, pal, kit),
        MessageKind::Location => build_location_body(msg, pal),
        MessageKind::Poll => build_poll_body(room_id, msg, pal),
        MessageKind::Emote => text(format!("* {} {}", msg.sender_name, msg.body))
            .font(TYPE_BODY)
            .color(pal.fg_mid)
            .wrap_anywhere(),
        MessageKind::Text | MessageKind::Notice | MessageKind::StateSummary => {
            if msg.is_big_emoji {
                return text(&msg.body)
                    .font(ui_style(30.0, 400.0))
                    .color(pal.fg);
            }
            if is_plain_fast_text(&msg.markdown_body) {
                return text(&msg.markdown_body)
                    .font(TYPE_BODY)
                    .color(pal.fg)
                    .wrap_anywhere();
            }
            build_markdown_block(s, &msg.event_id, &msg.markdown_body, pal, kit)
        }
    }
}

fn build_image_body(s: &UiState, msg: &TimelineMessage, pal: &Palette, kit: &Rc<Kit>) -> El {
    let max_w: f32 = if matches!(msg.kind, MessageKind::Sticker) {
        180.0
    } else {
        440.0
    };
    let max_h: f32 = if matches!(msg.kind, MessageKind::Sticker) {
        180.0
    } else {
        340.0
    };

    let (disp_w, disp_h) = if let Some((w, h)) = msg.media_dims
        && w > 0
        && h > 0
    {
        let scale = (max_w / w as f32).min(max_h / h as f32).min(1.0);
        ((w as f32 * scale).max(80.0), (h as f32 * scale).max(60.0))
    } else {
        (240.0, 160.0)
    };

    let Some(mxc) = msg.media_mxc.as_deref() else {
        return text(&msg.body).font(TYPE_SUB).color(pal.fg_muted);
    };

    let cache_key = UiState::media_cache_key(mxc, false);
    let mxc_open = mxc.to_owned();
    let enc = msg.media_encrypted;
    let keys = msg.media_keys.clone();
    let filename = msg
        .media_filename
        .clone()
        .unwrap_or_else(|| "image.png".to_owned());
    let caption_opt = msg.media_caption.clone();
    let dims = msg.media_dims;

    let cached_img = s.loaded_images.get(&cache_key);
    let decode_failed = cached_img.is_some_and(|im| im.error().is_some());
    let is_failed = s.failed_media.contains(&cache_key) || decode_failed;

    let image_el = if let Some(img) = cached_img
        && !decode_failed
    {
        // Always mount `img.pixels()` once loaded (even while background decode is running)
        // so Rune subscribes to the image's live wake source and paints immediately on decode!
        let drag_key = cache_key.clone();
        let mut frame = el()
            .size(disp_w, disp_h)
            .radius(pal.radii.card)
            .clip_corners([pal.radii.card; 4])
            .fill(pal.bg_mid)
            .border(1.0, pal.border_subtle)
            .drag_out(move |st: &UiState| {
                st.media_disk_paths
                    .get(&drag_key)
                    .map(|p| DragItem::new().file(p))
            })
            .on_press(move |st: &mut UiState| {
                st.open_lightbox(
                    mxc_open.clone(),
                    enc,
                    keys.clone(),
                    filename.clone(),
                    caption_opt.clone(),
                    dims,
                );
            })
            .pixels_fit(img.pixels(), SurfaceFit::Fit);

        if img.size().is_none() {
            frame = frame.child(
                col()
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .center()
                    .gap(6.0)
                    .child(Spinner::new().size(18.0).color(pal.accent).build(kit))
                    .child(text("Decoding photo…").font(TYPE_META).color(pal.fg_muted)),
            );
        } else if msg.media_mimetype.as_deref() == Some("image/gif")
            || msg
                .media_filename
                .as_deref()
                .is_some_and(|f| f.to_ascii_lowercase().ends_with(".gif"))
        {
            frame = frame.child(
                el().pin(Some(7.0), None, None, Some(7.0))
                    .px(5.0)
                    .py(2.0)
                    .radius(pal.radii.micro)
                    .fill(pal.tint(Color::BLACK, 0.7))
                    .child(text("GIF").font(TYPE_BADGE).color(Color::WHITE)),
            );
        }
        frame
    } else {
        let is_loading = !is_failed && s.pending_media.contains(&cache_key);
        let meta_info = match (msg.media_dims, msg.media_size) {
            (Some((w, h)), Some(sz)) => Some(format!("{w}×{h} · {}", format_bytes(sz))),
            (Some((w, h)), None) => Some(format!("{w}×{h}")),
            (None, Some(sz)) => Some(format_bytes(sz)),
            (None, None) => None,
        };
        let mut inner = col()
            .center()
            .gap(6.0)
            .child(ui_icon(
                if is_failed {
                    &icons::IMAGE_OFF
                } else {
                    &icons::IMAGE
                },
                22.0,
                if is_failed {
                    pal.red
                } else {
                    pal.tint(pal.fg_muted, 0.55)
                },
            ))
            .child(
                text(if is_loading {
                    "Loading photo…"
                } else if is_failed {
                    "Couldn't load photo"
                } else {
                    "Click to load photo"
                })
                .font(TYPE_META)
                .color(if is_failed { pal.red } else { pal.fg_muted }),
            );
        if let Some(meta) = meta_info {
            inner = inner.child(
                text(meta)
                    .font(TYPE_BADGE)
                    .color(pal.tint(pal.fg_muted, 0.7)),
            );
        }
        if is_failed {
            inner = inner.child(
                row()
                    .mt(2.0)
                    .px(9.0)
                    .py(3.0)
                    .gap(4.0)
                    .center_y()
                    .radius(pal.radii.control)
                    .fill(pal.bg_elevated)
                    .child(ui_icon(&icons::REFRESH_CW, 11.0, pal.fg_mid))
                    .child(text("Retry").font(TYPE_BADGE).color(pal.fg_mid)),
            );
        }
        el().size(disp_w, disp_h)
            .center()
            .radius(pal.radii.card)
            .fill(pal.bg_mid)
            .border(
                1.0,
                if is_failed {
                    pal.tint(pal.red, 0.45)
                } else {
                    pal.border_subtle
                },
            )
            .on_press(move |st: &mut UiState| {
                st.retry_media(&mxc_open, enc, false, keys.clone());
            })
            .child(inner)
    };

    let mut out = col().w_full().min_w(0.0).gap(5.0).child(image_el);
    if let Some(cap_md) = &msg.media_caption_markdown {
        out = out.child(build_markdown_block(
            s,
            &format!("{}-cap", msg.event_id),
            cap_md,
            pal,
            kit,
        ));
    }
    out
}

fn build_video_body(s: &UiState, msg: &TimelineMessage, pal: &Palette, kit: &Rc<Kit>) -> El {
    let fname = msg
        .media_filename
        .clone()
        .unwrap_or_else(|| "video.mp4".to_owned());
    let meta = match (msg.media_size, msg.audio_duration_ms) {
        (Some(sz), Some(dur)) => format!("Video · {} · {}", format_duration_ms(dur), format_bytes(sz)),
        (Some(sz), None) => format!("Video · {}", format_bytes(sz)),
        (None, Some(dur)) => format!("Video · {}", format_duration_ms(dur)),
        (None, None) => "Video".to_owned(),
    };
    let vp_opt = s.video_players.get(&msg.event_id);
    let effective_dims = vp_opt.and_then(|vp| vp.dims).or(msg.media_dims);
    let (vw, vh) = if let Some((w, h)) = effective_dims
        && w > 0
        && h > 0
    {
        let scale = (420.0 / w as f32).min(270.0 / h as f32).min(1.0);
        ((w as f32 * scale).max(240.0), (h as f32 * scale).max(150.0))
    } else {
        (360.0, 210.0)
    };

    let eid = msg.event_id.clone();
    let mxc_opt = msg.media_mxc.clone();
    let enc = msg.media_encrypted;
    let keys = msg.media_keys.clone();
    let mimetype = msg.media_mimetype.clone();
    let duration_ms = msg.audio_duration_ms;
    let file_size = msg.media_size;
    let caption = msg.media_caption.clone();
    let is_expanded = s
        .video_lightbox
        .as_ref()
        .is_some_and(|v| v.event_id == msg.event_id);

    let mut out = col().w_full().min_w(0.0).gap(5.0);

    if let Some(vp) = vp_opt {
        let p_state = vp.player.state();
        let is_playing = vp.player.is_playing();
        let is_muted = vp.player.muted();
        let rate = vp.player.rate();
        let rate_label = if rate > 1.8 {
            "2×"
        } else if rate > 1.2 {
            "1.5×"
        } else {
            "1×"
        };

        if is_expanded {
            // While expanded in Cinema View, keep the GPU surface mounted strictly in the overlay.
            let card = col()
                .key(format!("vid-exp-{}", msg.event_id))
                .size(vw, vh)
                .center()
                .gap(8.0)
                .radius(pal.radii.card)
                .fill(pal.bg_mid)
                .border(1.0, pal.accent)
                .on_press(|st: &mut UiState, tx: &mut Tx| {
                    st.close_video_lightbox(tx);
                })
                .child(ui_icon(&icons::MINIMIZE_2, 22.0, pal.accent))
                .child(
                    text("Playing in expanded view")
                        .font(TYPE_META)
                        .color(pal.fg),
                )
                .child(
                    text("Click to return inline")
                        .font(TYPE_BADGE)
                        .color(pal.fg_muted),
                );
            out = out.child(card);
        } else if let PlayerState::Failed(ref err_msg) = p_state {
            let mxc_ext = mxc_opt.clone();
            let keys_ext = keys.clone();
            let fname_ext = fname.clone();
            let mxc_sv = mxc_opt.clone();
            let keys_sv = keys.clone();
            let fname_sv = fname.clone();
            let err_caption = if err_msg.is_empty() {
                "Couldn't decode video inline".to_owned()
            } else {
                format!("Video playback error: {err_msg}")
            };
            let card = col()
                .key(format!("vid-err-{}", msg.event_id))
                .size(vw, vh)
                .center()
                .gap(8.0)
                .px(14.0)
                .radius(pal.radii.card)
                .fill(pal.bg_mid)
                .border(1.0, pal.tint(pal.red, 0.45))
                .child(ui_icon(&icons::FILM, 22.0, pal.red))
                .child(
                    text(err_caption)
                        .font(TYPE_META)
                        .color(pal.red)
                        .max_w(vw - 28.0)
                        .truncate(),
                )
                .child(
                    row()
                        .gap(8.0)
                        .child(
                            row()
                                .px(10.0)
                                .py(5.0)
                                .gap(5.0)
                                .center_y()
                                .radius(pal.radii.control)
                                .fill(pal.tint(pal.accent, 0.2))
                                .hover_fill(pal.tint(pal.accent, 0.34))
                                .on_press(move |st: &mut UiState| {
                                    if let Some(m) = mxc_ext.clone() {
                                        st.emit(UiAction::OpenMediaExternally {
                                            mxc: m,
                                            encrypted: enc,
                                            keys: keys_ext.clone(),
                                            filename: fname_ext.clone(),
                                        });
                                    }
                                })
                                .child(ui_icon(&icons::ARROW_UP_RIGHT, 12.0, pal.accent))
                                .child(text("Open externally").font(TYPE_BADGE).color(pal.accent)),
                        )
                        .child(
                            row()
                                .px(10.0)
                                .py(5.0)
                                .gap(5.0)
                                .center_y()
                                .radius(pal.radii.control)
                                .fill(pal.bg_elevated)
                                .hover_fill(pal.border_subtle)
                                .on_press(move |_: &mut UiState, tx: &mut Tx| {
                                    let Some(m) = mxc_sv.clone() else { return };
                                    let k = keys_sv.clone();
                                    tx.save_file(
                                        FileDialogOptions {
                                            title: "Save video".into(),
                                            file_name: Some(fname_sv.clone()),
                                            ..Default::default()
                                        },
                                        move |st: &mut UiState, res, _| {
                                            if let Ok(Some(dest)) = res {
                                                st.emit(UiAction::SaveMediaToPath {
                                                    mxc: m,
                                                    encrypted: enc,
                                                    keys: k,
                                                    dest,
                                                });
                                            }
                                        },
                                    );
                                })
                                .child(ui_icon(&icons::DOWNLOAD, 12.0, pal.fg_mid))
                                .child(text("Save").font(TYPE_BADGE).color(pal.fg_mid)),
                        ),
                );
            out = out.child(card);
        } else {
            // Native GPU-accelerated inline video frame!
            let eid_toggle = eid.clone();
            let eid_dbl = eid.clone();
            let eid_play_btn = eid.clone();
            let eid_scrub = eid.clone();
            let eid_mute = eid.clone();
            let eid_speed = eid.clone();
            let eid_expand = eid.clone();
            let eid_expand_top = eid.clone();
            let drag_path = vp.disk_path.clone();
            let mxc_sv = mxc_opt.clone();
            let keys_sv = keys.clone();
            let fname_sv = fname.clone();

            let controls_base_opacity = if is_playing { 0.0 } else { 1.0 };

            let video_surface = el()
                .key(format!("vid-surf-{}", msg.event_id))
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .video(&vp.player, SurfaceFit::Fit)
                .drag_out(move |_st: &UiState| Some(DragItem::new().file(&drag_path)))
                .on_press(move |st: &mut UiState, tx: &mut Tx| {
                    st.toggle_inline_video(&eid_toggle, tx);
                })
                .on_double_press(move |st: &mut UiState| {
                    st.expand_loaded_video(&eid_dbl);
                });

            let scrub_bar = el()
                .key(format!("vid-scrub-{}", msg.event_id))
                .grow(1.0)
                .min_w(40.0)
                .h(16.0)
                .center_y()
                .on_drag(move |st: &mut UiState, d: &mut Drag, tx: &mut Tx| {
                    let frac = if d.w > 1.0 {
                        (d.x / d.w).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    match d.phase {
                        Phase::Down | Phase::Move => st.seek_video(&eid_scrub, frac, false, tx),
                        Phase::Up if !d.cancelled && !d.escaped => {
                            st.seek_video(&eid_scrub, frac, true, tx);
                        }
                        _ => {}
                    }
                })
                .child(
                    el().w_full()
                        .h(4.0)
                        .radius(2.0)
                        .fill(pal.tint(Color::WHITE, 0.24))
                        .child(
                            el().w_full()
                                .h(4.0)
                                .radius(2.0)
                                .origin(0.0, 0.5)
                                .fill(pal.accent)
                                .live_w_frac(vp.progress_live.smooth(Spring::new(0.12, 0.0))),
                        ),
                );

            let transport_bar = row()
                .pin(Some(8.0), None, Some(8.0), Some(8.0))
                .px(8.0)
                .py(5.0)
                .gap(7.0)
                .center_y()
                .radius(pal.radii.control)
                .backdrop_blur(BackdropBlur::new(14.0).saturate(1.25))
                .fill(pal.tint(Color::BLACK, 0.72))
                .border(1.0, pal.tint(Color::WHITE, 0.14))
                .group_opacity(controls_base_opacity, 1.0)
                .on_press(|_: &mut UiState| {})
                .child(
                    el().size(24.0, 24.0)
                        .center()
                        .radius(12.0)
                        .fill(pal.accent)
                        .hover_fill(pal.tint(pal.accent, 0.85))
                        .help(if is_playing { "Pause" } else { "Play" })
                        .on_press(move |st: &mut UiState, tx: &mut Tx| {
                            st.toggle_inline_video(&eid_play_btn, tx);
                        })
                        .child(ui_icon(
                            if is_playing {
                                &icons::PAUSE_FILLED
                            } else {
                                &icons::PLAY_FILLED
                            },
                            11.0,
                            pal.on_accent(),
                        )),
                )
                .child(scrub_bar)
                .child(
                    text("0:00 / 0:00")
                        .font(TYPE_BADGE)
                        .color(Color::WHITE)
                        .live_text(&vp.time_live),
                )
                .child(
                    el().size(22.0, 22.0)
                        .center()
                        .radius(pal.radii.micro)
                        .hover_fill(pal.tint(Color::WHITE, 0.14))
                        .help(if is_muted { "Unmute" } else { "Mute" })
                        .on_press(move |st: &mut UiState| {
                            st.toggle_video_mute(&eid_mute);
                        })
                        .child(ui_icon(
                            if is_muted {
                                &icons::VOLUME_X
                            } else {
                                &icons::VOLUME_2
                            },
                            13.0,
                            if is_muted { pal.red } else { Color::WHITE },
                        )),
                )
                .child(
                    el().px(5.0)
                        .py(2.0)
                        .radius(pal.radii.micro)
                        .hover_fill(pal.tint(Color::WHITE, 0.14))
                        .help("Playback speed")
                        .on_press(move |st: &mut UiState| {
                            st.cycle_video_speed(&eid_speed);
                        })
                        .child(text(rate_label).font(TYPE_BADGE).color(Color::WHITE)),
                )
                .child(
                    el().size(22.0, 22.0)
                        .center()
                        .radius(pal.radii.micro)
                        .hover_fill(pal.tint(Color::WHITE, 0.14))
                        .help("Expand video (double-click)")
                        .on_press(move |st: &mut UiState| {
                            st.expand_loaded_video(&eid_expand);
                        })
                        .child(ui_icon(&icons::MAXIMIZE_2, 13.0, Color::WHITE)),
                );

            let top_actions = row()
                .pin(None, Some(8.0), Some(8.0), None)
                .gap(5.0)
                .group_opacity(controls_base_opacity, 1.0)
                .child(
                    el().size(26.0, 26.0)
                        .center()
                        .radius(pal.radii.micro)
                        .backdrop_blur(BackdropBlur::new(10.0))
                        .fill(pal.tint(Color::BLACK, 0.68))
                        .hover_fill(pal.tint(Color::BLACK, 0.88))
                        .help("Expand video")
                        .on_press(move |st: &mut UiState| {
                            st.expand_loaded_video(&eid_expand_top);
                        })
                        .child(ui_icon(&icons::MAXIMIZE_2, 13.0, Color::WHITE)),
                )
                .child(
                    el().size(26.0, 26.0)
                        .center()
                        .radius(pal.radii.micro)
                        .backdrop_blur(BackdropBlur::new(10.0))
                        .fill(pal.tint(Color::BLACK, 0.68))
                        .hover_fill(pal.tint(Color::BLACK, 0.88))
                        .help("Save video")
                        .on_press(move |_: &mut UiState, tx: &mut Tx| {
                            let Some(m) = mxc_sv.clone() else { return };
                            let k = keys_sv.clone();
                            tx.save_file(
                                FileDialogOptions {
                                    title: "Save video".into(),
                                    file_name: Some(fname_sv.clone()),
                                    ..Default::default()
                                },
                                move |st: &mut UiState, res, _| {
                                    if let Ok(Some(dest)) = res {
                                        st.emit(UiAction::SaveMediaToPath {
                                            mxc: m,
                                            encrypted: enc,
                                            keys: k,
                                            dest,
                                        });
                                    }
                                },
                            );
                        })
                        .child(ui_icon(&icons::DOWNLOAD, 13.0, Color::WHITE)),
                );

            let mut frame = el()
                .key(format!("vid-frame-{}", msg.event_id))
                .size(vw, vh)
                .radius(pal.radii.card)
                .clip_corners([pal.radii.card; 4])
                .fill(Color::BLACK)
                .border(1.0, pal.border_strong)
                .hover_group()
                .child(video_surface);

            if p_state == PlayerState::Loading {
                frame = frame.child(
                    el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                        .center()
                        .child(
                            row()
                                .px(12.0)
                                .py(7.0)
                                .gap(8.0)
                                .center_y()
                                .radius(pal.radii.pill)
                                .fill(pal.tint(Color::BLACK, 0.72))
                                .child(Spinner::new().size(15.0).color(pal.accent).build(kit))
                                .child(text("Starting video…").font(TYPE_META).color(Color::WHITE)),
                        ),
                );
            } else if !is_playing {
                let eid_center = eid.clone();
                frame = frame.child(
                    el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                        .center()
                        .on_press(move |st: &mut UiState, tx: &mut Tx| {
                            st.toggle_inline_video(&eid_center, tx);
                        })
                        .child(
                            el().size(48.0, 48.0)
                                .center()
                                .radius(24.0)
                                .backdrop_blur(BackdropBlur::new(10.0))
                                .fill(pal.tint(Color::BLACK, 0.65))
                                .border(1.5, pal.accent)
                                .pl(2.0)
                                .child(ui_icon(&icons::PLAY_FILLED, 20.0, pal.accent)),
                        ),
                );
            }

            frame = frame.child(top_actions).child(transport_bar);
            out = out.child(frame);
        }
    } else {
        // Idle / Loading / Failed pre-playback video frame (works with or without a Matrix thumbnail!)
        let is_loading = s.loading_videos.contains(&msg.event_id);
        let failed_err = s.failed_videos.get(&msg.event_id);
        let thumb_img = msg
            .media_thumb_mxc
            .as_deref()
            .and_then(|tmxc| s.loaded_images.get(&UiState::media_cache_key(tmxc, false)))
            .filter(|im| im.error().is_none());

        let eid_play = eid.clone();
        let mxc_play = mxc_opt.clone();
        let keys_play = keys.clone();
        let fname_play = fname.clone();
        let mime_play = mimetype.clone();
        let cap_play = caption.clone();

        let eid_exp = eid.clone();
        let mxc_exp = mxc_opt.clone();
        let keys_exp = keys.clone();
        let fname_exp = fname.clone();
        let mime_exp = mimetype.clone();
        let cap_exp = caption.clone();

        let mxc_sv = mxc_opt.clone();
        let keys_sv = keys.clone();
        let fname_sv = fname.clone();

        let mut frame = el()
            .key(format!("vid-idle-{}", msg.event_id))
            .size(vw, vh)
            .radius(pal.radii.card)
            .clip_corners([pal.radii.card; 4])
            .fill(pal.bg_mid)
            .border(
                1.0,
                if failed_err.is_some() {
                    pal.tint(pal.red, 0.45)
                } else {
                    pal.border_subtle
                },
            )
            .on_press(move |st: &mut UiState, tx: &mut Tx| {
                if let Some(m) = mxc_play.clone() {
                    st.request_inline_video(
                        eid_play.clone(),
                        m,
                        enc,
                        keys_play.clone(),
                        fname_play.clone(),
                        mime_play.clone(),
                        effective_dims,
                        duration_ms,
                        file_size,
                        cap_play.clone(),
                        false,
                        tx,
                    );
                }
            });

        if let Some(img) = thumb_img {
            frame = frame.pixels_fit(img.pixels(), SurfaceFit::Fill);
        }

        let center_overlay = if is_loading {
            col()
                .center()
                .gap(8.0)
                .px(14.0)
                .py(10.0)
                .radius(pal.radii.card)
                .backdrop_blur(BackdropBlur::new(10.0))
                .fill(pal.tint(Color::BLACK, 0.7))
                .child(Spinner::new().size(20.0).color(pal.accent).build(kit))
                .child(text("Loading video…").font(TYPE_META).color(Color::WHITE))
        } else if let Some(err) = failed_err {
            let mxc_ext = mxc_opt.clone();
            let keys_ext = keys.clone();
            let fname_ext = fname.clone();
            col()
                .center()
                .gap(6.0)
                .px(14.0)
                .py(10.0)
                .radius(pal.radii.card)
                .fill(pal.tint(Color::BLACK, 0.78))
                .child(ui_icon(&icons::FILM, 20.0, pal.red))
                .child(
                    text(err)
                        .font(TYPE_BADGE)
                        .color(pal.red)
                        .max_w(vw - 40.0)
                        .truncate(),
                )
                .child(
                    row()
                        .gap(6.0)
                        .child(text("Click to retry").font(TYPE_BADGE).color(pal.fg_mid))
                        .child(
                            el().px(7.0)
                                .py(3.0)
                                .radius(pal.radii.micro)
                                .fill(pal.bg_elevated)
                                .hover_fill(pal.border_subtle)
                                .on_press(move |st: &mut UiState| {
                                    if let Some(m) = mxc_ext.clone() {
                                        st.emit(UiAction::OpenMediaExternally {
                                            mxc: m,
                                            encrypted: enc,
                                            keys: keys_ext.clone(),
                                            filename: fname_ext.clone(),
                                        });
                                    }
                                })
                                .child(text("Open externally").font(TYPE_BADGE).color(pal.accent)),
                        ),
                )
        } else {
            let mut inner = col().center().gap(6.0).child(
                el().size(48.0, 48.0)
                    .center()
                    .radius(24.0)
                    .backdrop_blur(BackdropBlur::new(10.0))
                    .fill(pal.tint(Color::BLACK, 0.65))
                    .hover_fill(pal.tint(Color::BLACK, 0.82))
                    .border(1.5, pal.accent)
                    .pl(2.0)
                    .child(ui_icon(&icons::PLAY_FILLED, 20.0, pal.accent)),
            );
            if thumb_img.is_none() {
                inner = inner.child(
                    text(&fname)
                        .font(TYPE_META)
                        .color(pal.fg_mid)
                        .max_w(vw - 48.0)
                        .truncate_middle(),
                );
            }
            inner
        };

        frame = frame
            .child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .center()
                    .child(center_overlay),
            )
            .child(
                el().pin(None, Some(8.0), Some(8.0), None)
                    .size(26.0, 26.0)
                    .center()
                    .radius(pal.radii.micro)
                    .backdrop_blur(BackdropBlur::new(10.0))
                    .fill(pal.tint(Color::BLACK, 0.68))
                    .hover_fill(pal.tint(Color::BLACK, 0.88))
                    .help("Play expanded")
                    .on_press(move |st: &mut UiState, tx: &mut Tx| {
                        if let Some(m) = mxc_exp.clone() {
                            st.request_inline_video(
                                eid_exp.clone(),
                                m,
                                enc,
                                keys_exp.clone(),
                                fname_exp.clone(),
                                mime_exp.clone(),
                                effective_dims,
                                duration_ms,
                                file_size,
                                cap_exp.clone(),
                                true,
                                tx,
                            );
                        }
                    })
                    .child(ui_icon(&icons::MAXIMIZE_2, 13.0, Color::WHITE)),
            )
            .child(
                el().pin(Some(8.0), None, None, Some(8.0))
                    .px(7.0)
                    .py(3.0)
                    .radius(pal.radii.micro)
                    .fill(pal.tint(Color::BLACK, 0.72))
                    .child(text(&meta).font(TYPE_BADGE).color(Color::WHITE)),
            )
            .child(
                el().pin(None, None, Some(8.0), Some(8.0))
                    .size(26.0, 26.0)
                    .center()
                    .radius(pal.radii.micro)
                    .fill(pal.tint(Color::BLACK, 0.72))
                    .hover_fill(pal.tint(Color::BLACK, 0.88))
                    .help("Save video")
                    .on_press(move |_: &mut UiState, tx: &mut Tx| {
                        let Some(mxc_val) = mxc_sv.clone() else {
                            return;
                        };
                        let keys_cb = keys_sv.clone();
                        tx.save_file(
                            FileDialogOptions {
                                title: "Save video".into(),
                                file_name: Some(fname_sv.clone()),
                                ..Default::default()
                            },
                            move |st: &mut UiState, res, _| {
                                if let Ok(Some(dest)) = res {
                                    st.emit(UiAction::SaveMediaToPath {
                                        mxc: mxc_val,
                                        encrypted: enc,
                                        keys: keys_cb,
                                        dest,
                                    });
                                }
                            },
                        );
                    })
                    .child(ui_icon(&icons::DOWNLOAD, 13.0, Color::WHITE)),
            );
        out = out.child(frame);
    }

    if let Some(cap_md) = &msg.media_caption_markdown {
        out = out.child(build_markdown_block(
            s,
            &format!("{}-cap", msg.event_id),
            cap_md,
            pal,
            kit,
        ));
    }
    out
}

/// Resamples & dynamically normalizes a Matrix `org.matrix.msc1767.audio` waveform
/// (whether 0..100, 0..255, or 0..1024, quiet or loud) into 40 perceptual bar heights.
pub(crate) fn resolve_waveform_bars(s: &UiState, msg: &TimelineMessage) -> [f32; WAVEFORM_BARS] {
    if let Some(decoded) = s.audio_waveforms.get(&msg.event_id) {
        return *decoded;
    }

    let src = &msg.audio_waveform;
    let peak = src.iter().copied().max().unwrap_or(0);
    if !src.is_empty() && peak > 0 {
        let mut out = [0.16f32; WAVEFORM_BARS];
        let mut raw = [0.0f32; WAVEFORM_BARS];
        let mut bucket_max = 0.0f32;
        for (i, slot) in raw.iter_mut().enumerate() {
            let start = (i * src.len()) / WAVEFORM_BARS;
            let end = (((i + 1) * src.len()) / WAVEFORM_BARS)
                .max(start + 1)
                .min(src.len());
            let mut sum = 0.0f32;
            let mut local_peak = 0.0f32;
            for &v in &src[start..end] {
                let vf = f32::from(v);
                sum += vf;
                if vf > local_peak {
                    local_peak = vf;
                }
            }
            let avg = sum / (end - start).max(1) as f32;
            let blended = avg * 0.45 + local_peak * 0.55;
            *slot = blended;
            if blended > bucket_max {
                bucket_max = blended;
            }
        }
        let norm = bucket_max.max(1.0);
        for (dst, &v) in out.iter_mut().zip(raw.iter()) {
            let n = (v / norm).clamp(0.0, 1.0).powf(0.64);
            *dst = (0.14 + n * 0.86).clamp(0.14, 1.0);
        }
        return out;
    }

    // Deterministic organic speech-like silhouette when server omitted waveform metadata
    let mut seed: u64 = 0xcbf2_9ce4_8422_2325;
    for b in msg.event_id.bytes() {
        seed ^= u64::from(b);
        seed = seed.wrapping_mul(0x0100_0000_01b3);
    }
    let mut out = [0.2f32; WAVEFORM_BARS];
    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / (WAVEFORM_BARS - 1) as f32;
        let env = (t * std::f32::consts::PI).sin().powf(0.45);
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let r = ((seed >> 33) as f32) / (u32::MAX as f32);
        let phrase = 0.55 + 0.45 * (t * 14.0 + (seed & 0xff) as f32 * 0.01).sin().abs();
        *slot = (0.16 + env * phrase * (0.35 + 0.65 * r) * 0.78).clamp(0.14, 0.96);
    }
    out
}

fn build_audio_body(s: &UiState, msg: &TimelineMessage, pal: &Palette, kit: &Rc<Kit>) -> El {
    let is_active = s.audio.active_event_id.as_deref() == Some(msg.event_id.as_str());
    let is_playing = is_active && s.audio.playing;
    let is_loading = is_active && s.audio.loading;
    let is_hovered_track = s.audio_hover_event_id.as_deref() == Some(msg.event_id.as_str());

    let total_ms = if is_active && s.audio.duration_ms > 0 {
        s.audio.duration_ms
    } else {
        msg.audio_duration_ms.unwrap_or(0)
    };
    let pos_ms = if is_active { s.audio.position_ms } else { 0 };

    let mxc = msg.media_mxc.clone().unwrap_or_default();
    let enc = msg.media_encrypted;
    let keys_play = msg.media_keys.clone();
    let keys_drag = msg.media_keys.clone();
    let keys_save = msg.media_keys.clone();
    let eid_play = msg.event_id.clone();
    let eid_drag = msg.event_id.clone();
    let eid_hover = msg.event_id.clone();
    let eid_move = msg.event_id.clone();
    let mime = msg.media_mimetype.clone();
    let mime_drag = msg.media_mimetype.clone();
    let fname = msg.media_filename.clone();
    let fname_drag = msg.media_filename.clone();
    let mxc_drag = mxc.clone();

    let bars = resolve_waveform_bars(s, msg);
    let accent = pal.accent;
    let crest = pal.orange;

    // Interactive GPU-rendered acoustic waveform (120fps zero-rebuild scrub & playhead bloom)
    let waveform_track = el()
        .key(format!("wave-{}", msg.event_id))
        .grow(1.0)
        .min_w(136.0)
        .h(28.0)
        .cursor(Cursor::Pointer)
        .fill(Color::TRANSPARENT)
        .shader(voice_waveform_shader(
            &bars,
            is_active,
            is_playing,
            &s.audio_progress_live,
            &s.audio_level_live,
            &s.audio_hover_x_live,
            is_hovered_track,
            accent,
            crest,
            pal,
        ))
        .on_hover_change(move |st: &mut UiState, inside: bool, tx: &mut Tx| {
            if inside {
                if st.audio_hover_event_id.as_deref() != Some(eid_hover.as_str()) {
                    st.audio_hover_event_id = Some(eid_hover.clone());
                } else {
                    tx.live_only();
                }
            } else {
                st.audio_hover_x_live.set(-1.0);
                tx.live_only();
            }
        })
        .on_pointer_move_local(move |st: &mut UiState, p: PointerEvent, tx: &mut Tx| {
            let pad_x = 5.0;
            let usable = (p.w - pad_x * 2.0).max(1.0);
            let frac = ((p.x - pad_x) / usable).clamp(0.0, 1.0);
            st.audio_hover_x_live.set(frac);
            if st.audio_hover_event_id.as_deref() != Some(eid_move.as_str()) {
                st.audio_hover_event_id = Some(eid_move.clone());
            } else {
                tx.live_only();
            }
        })
        .on_drag(move |st: &mut UiState, d: &mut Drag, tx: &mut Tx| {
            let pad_x = 5.0;
            let usable = (d.w - pad_x * 2.0).max(1.0);
            let frac = ((d.x - pad_x) / usable).clamp(0.0, 1.0);
            let is_cur = st.audio.active_event_id.as_deref() == Some(eid_drag.as_str());
            match d.phase {
                Phase::Down => {
                    st.audio_hover_x_live.set(frac);
                    if is_cur {
                        st.audio_progress_live.set(frac);
                        st.emit(UiAction::SeekAudio {
                            event_id: eid_drag.clone(),
                            ratio: frac,
                        });
                        tx.live_only();
                    } else if !mxc_drag.is_empty() {
                        st.emit(UiAction::ToggleAudio {
                            event_id: eid_drag.clone(),
                            mxc: mxc_drag.clone(),
                            encrypted: enc,
                            keys: keys_drag.clone(),
                            mimetype: mime_drag.clone(),
                            filename: fname_drag.clone(),
                        });
                    }
                }
                Phase::Move => {
                    st.audio_hover_x_live.set(frac);
                    if is_cur {
                        st.audio_progress_live.set(frac);
                        st.emit(UiAction::SeekAudio {
                            event_id: eid_drag.clone(),
                            ratio: frac,
                        });
                    }
                    tx.live_only();
                }
                Phase::Up => {
                    tx.live_only();
                }
            }
        });

    let time_str = if is_active && total_ms > 0 {
        format!(
            "{} / {}",
            format_duration_ms(pos_ms),
            format_duration_ms(total_ms)
        )
    } else if total_ms > 0 {
        format_duration_ms(total_ms)
    } else {
        "Voice note".to_owned()
    };

    let speed_label = if (s.audio.speed - 1.5).abs() < 0.05 {
        "1.5×"
    } else if (s.audio.speed - 2.0).abs() < 0.05 {
        "2×"
    } else {
        "1×"
    };
    let speed_boosted = (s.audio.speed - 1.0).abs() > 0.05;

    let mxc_save = mxc.clone();
    let save_name = msg
        .media_filename
        .clone()
        .unwrap_or_else(|| "voice-note.ogg".to_owned());

    // Luminous acoustic orb play/pause control
    let play_orb = el()
        .key(format!("play-orb-{}", msg.event_id))
        .size(34.0, 34.0)
        .min_w(34.0)
        .min_h(34.0)
        .center()
        .cursor(Cursor::Pointer)
        .press_scale(0.92)
        .motion(motion::SNAP)
        .on_press(move |st: &mut UiState| {
            if !mxc.is_empty() {
                st.emit(UiAction::ToggleAudio {
                    event_id: eid_play.clone(),
                    mxc: mxc.clone(),
                    encrypted: enc,
                    keys: keys_play.clone(),
                    mimetype: mime.clone(),
                    filename: fname.clone(),
                });
            }
        })
        .child(
            el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(Color::TRANSPARENT)
                .shader(voice_play_orb_shader(
                    is_active,
                    is_playing,
                    &s.audio_level_live,
                    accent,
                    crest,
                    pal,
                )),
        )
        .child(if is_loading {
            Spinner::new().size(11.5).color(pal.on_accent()).build(kit)
        } else {
            el().pl(if is_playing { 0.0 } else { 1.5 }).child(ui_icon(
                if is_playing {
                    &icons::PAUSE_FILLED
                } else {
                    &icons::PLAY_FILLED
                },
                11.5,
                pal.on_accent(),
            ))
        });

    let mut speed_btn = el()
        .px(5.5)
        .py(2.5)
        .radius(pal.radii.control)
        .fill(if speed_boosted {
            pal.tint(accent, 0.20)
        } else {
            pal.tint(pal.bg_elevated, 0.85)
        })
        .border(
            1.0,
            if speed_boosted {
                pal.tint(accent, 0.45)
            } else {
                pal.border_subtle
            },
        )
        .hover_fill(if speed_boosted {
            pal.tint(accent, 0.30)
        } else {
            pal.bg_elevated
        })
        .press_scale(0.94)
        .motion(motion::SNAP)
        .help("Playback speed (1× / 1.5× / 2×)")
        .on_press(|st: &mut UiState| st.emit(UiAction::CycleAudioSpeed))
        .child(
            text(speed_label)
                .font(TYPE_BADGE)
                .color(if speed_boosted { accent } else { pal.fg_mid }),
        );
    if pal.radii.control > 0.0 {
        speed_btn = speed_btn.continuous_corners();
    }

    let mut save_btn = el()
        .size(22.0, 22.0)
        .center()
        .radius(pal.radii.control)
        .fill(Color::TRANSPARENT)
        .hover_fill(pal.bg_elevated)
        .press_scale(0.92)
        .motion(motion::SNAP)
        .help("Save voice note")
        .on_press(move |_: &mut UiState, tx: &mut Tx| {
            if mxc_save.is_empty() {
                return;
            }
            let mxc_cb = mxc_save.clone();
            let k_cb = keys_save.clone();
            tx.save_file(
                FileDialogOptions {
                    title: "Save voice note".into(),
                    file_name: Some(save_name.clone()),
                    ..Default::default()
                },
                move |st: &mut UiState, res, _| {
                    if let Ok(Some(dest)) = res {
                        st.emit(UiAction::SaveMediaToPath {
                            mxc: mxc_cb,
                            encrypted: enc,
                            keys: k_cb,
                            dest,
                        });
                    }
                },
            );
        })
        .child(ui_icon(&icons::DOWNLOAD, 12.5, pal.fg_muted));
    if pal.radii.control > 0.0 {
        save_btn = save_btn.continuous_corners();
    }

    let time_el = el()
        .min_w(if is_active { 66.0 } else { 32.0 })
        .child(if is_active {
            text(time_str)
                .font(TYPE_META)
                .color(if is_playing { pal.fg } else { pal.fg_mid })
                .live_text(&s.audio_time_live)
        } else {
            text(time_str).font(TYPE_META).color(pal.fg_muted)
        });

    let inner = row()
        .w_full()
        .max_w(356.0)
        .px(8.0)
        .py(5.0)
        .gap(6.0)
        .center_y()
        .motion(motion::SNAP)
        .child(play_orb)
        .child(waveform_track)
        .child(time_el)
        .child(speed_btn)
        .child(save_btn);

    let mut player_card = glass_card_accent(inner, pal, accent, pal.radii.card, is_active);
    if is_playing {
        player_card = player_card.box_shadow(Shadow {
            x: 0.0,
            y: 6.0,
            blur: 20.0,
            spread: 0.0,
            color: pal.tint(accent, if pal.dark { 0.14 } else { 0.10 }),
            inset: false,
        });
    } else {
        player_card = player_card.box_shadow(Shadow {
            x: 0.0,
            y: 3.0,
            blur: 10.0,
            spread: 0.0,
            color: pal.tint(Color::BLACK, if pal.dark { 0.24 } else { 0.08 }),
            inset: false,
        });
    }

    let mut out = col().w_full().min_w(0.0).gap(4.0).child(player_card);
    if is_active
        && let Some(err) = &s.audio.error
    {
        out = out.child(text(err).font(TYPE_BADGE).color(pal.red));
    }
    if let Some(cap_md) = &msg.media_caption_markdown {
        out = out.child(build_markdown_block(
            s,
            &format!("{}-cap", msg.event_id),
            cap_md,
            pal,
            kit,
        ));
    }
    out
}

fn build_file_body(s: &UiState, msg: &TimelineMessage, pal: &Palette, kit: &Rc<Kit>) -> El {
    let fname = msg
        .media_filename
        .clone()
        .unwrap_or_else(|| msg.body.clone());
    let (short_type, type_color) = friendly_file_type(&fname, msg.media_mimetype.as_deref(), pal);
    let meta = match msg.media_size {
        Some(sz) => format!("{short_type} · {}", format_bytes(sz)),
        None => short_type.to_owned(),
    };
    let mxc_open = msg.media_mxc.clone();
    let mxc_save = msg.media_mxc.clone();
    let enc = msg.media_encrypted;
    let keys_open = msg.media_keys.clone();
    let keys_save = msg.media_keys.clone();
    let open_name = fname.clone();
    let save_name = fname.clone();

    let card = row()
        .px(12.0)
        .py(9.0)
        .gap(10.0)
        .center_y()
        .max_w(440.0)
        .radius(pal.radii.card)
        .fill(pal.bg_mid)
        .border(1.0, pal.border_subtle)
        .child(
            el().size(32.0, 32.0)
                .center()
                .radius(pal.radii.control)
                .fill(pal.tint(type_color, 0.16))
                .child(ui_icon(&icons::FILE_TEXT, 16.0, type_color)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(&fname)
                        .font(TYPE_BODY)
                        .color(pal.fg)
                        .truncate_middle()
                        .help_when_truncated(&fname),
                )
                .child(text(&meta).font(TYPE_META).color(pal.fg_muted).truncate()),
        )
        .child(
            el().px(9.0)
                .py(5.0)
                .radius(pal.radii.control)
                .fill(pal.bg_elevated)
                .hover_fill(pal.border_subtle)
                .on_press(move |st: &mut UiState| {
                    if let Some(m) = mxc_open.clone() {
                        st.emit(UiAction::OpenMediaExternally {
                            mxc: m,
                            encrypted: enc,
                            keys: keys_open.clone(),
                            filename: open_name.clone(),
                        });
                    }
                })
                .child(text("Open").font(TYPE_META).color(pal.fg_mid)),
        )
        .child(
            el().px(9.0)
                .py(5.0)
                .radius(pal.radii.control)
                .fill(pal.bg_elevated)
                .hover_fill(pal.border_subtle)
                .on_press(move |_: &mut UiState, tx: &mut Tx| {
                    let Some(mxc_val) = mxc_save.clone() else {
                        return;
                    };
                    let k_cb = keys_save.clone();
                    tx.save_file(
                        FileDialogOptions {
                            title: "Save file".into(),
                            file_name: Some(save_name.clone()),
                            ..Default::default()
                        },
                        move |st: &mut UiState, res, _| {
                            if let Ok(Some(dest)) = res {
                                st.emit(UiAction::SaveMediaToPath {
                                    mxc: mxc_val,
                                    encrypted: enc,
                                    keys: k_cb,
                                    dest,
                                });
                            }
                        },
                    );
                })
                .child(text("Save").font(TYPE_META).color(pal.accent)),
        );

    let mut out = col().w_full().min_w(0.0).gap(5.0).child(card);
    if let Some(cap_md) = &msg.media_caption_markdown {
        out = out.child(build_markdown_block(
            s,
            &format!("{}-cap", msg.event_id),
            cap_md,
            pal,
            kit,
        ));
    }
    out
}

fn build_location_body(msg: &TimelineMessage, pal: &Palette) -> El {
    let Some(loc) = &msg.location else {
        return text(&msg.body).font(TYPE_BODY).color(pal.fg);
    };
    let osm_url = format!(
        "https://www.openstreetmap.org/?mlat={}&mlon={}#map=16/{}/{}",
        loc.lat, loc.lon, loc.lat, loc.lon
    );
    row()
        .px(12.0)
        .py(9.0)
        .gap(10.0)
        .center_y()
        .max_w(420.0)
        .radius(pal.radii.card)
        .fill(pal.bg_mid)
        .border(1.0, pal.border_subtle)
        .child(
            el().size(32.0, 32.0)
                .center()
                .radius(pal.radii.control)
                .fill(pal.tint(pal.green, 0.18))
                .child(ui_icon(&icons::MAP_PIN, 16.0, pal.green)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(&loc.description).font(TYPE_BODY).color(pal.fg).wrap())
                .child(
                    text(format!("{}, {}", loc.lat, loc.lon))
                        .font(TYPE_META)
                        .color(pal.fg_muted),
                ),
        )
        .child(
            el().px(9.0)
                .py(5.0)
                .radius(pal.radii.control)
                .fill(pal.tint(pal.green, 0.2))
                .hover_fill(pal.tint(pal.green, 0.35))
                .on_press(move |st: &mut UiState| {
                    st.emit(UiAction::OpenExternalUrl(osm_url.clone()));
                })
                .child(text("Map").font(TYPE_META).color(pal.green)),
        )
}

fn build_poll_body(room_id: &str, msg: &TimelineMessage, pal: &Palette) -> El {
    let Some(poll) = &msg.poll else {
        return text(&msg.body).font(TYPE_BODY).color(pal.fg);
    };
    let mut card = col()
        .max_w(420.0)
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .radius(pal.radii.card)
        .fill(pal.bg_mid)
        .border(1.0, pal.border_strong)
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(ui_icon(&icons::BAR_CHART_2, 13.0, pal.accent))
                .child(text("POLL").font(TYPE_BADGE).color(pal.accent))
                .child(spacer())
                .child(
                    text(if poll.ended {
                        "Ended".to_owned()
                    } else {
                        format!(
                            "{} vote{}",
                            poll.total_votes,
                            if poll.total_votes == 1 { "" } else { "s" }
                        )
                    })
                    .font(TYPE_BADGE)
                    .color(pal.fg_muted),
                ),
        )
        .child(text(&poll.question).font(TYPE_SENDER).color(pal.fg).wrap());

    for ans in &poll.answers {
        let pct = if poll.total_votes > 0 {
            ((ans.votes as f32 / poll.total_votes as f32) * 100.0).round() as u32
        } else {
            0
        };
        let rid = room_id.to_owned();
        let poll_id = msg.event_id.clone();
        let ans_id = ans.id.clone();
        let ended = poll.ended;
        card = card.child(
            col()
                .w_full()
                .px(9.0)
                .py(7.0)
                .gap(4.0)
                .radius(pal.radii.control)
                .fill(if ans.own_voted {
                    pal.tint(pal.accent, 0.16)
                } else {
                    pal.bg
                })
                .hover_fill(pal.bg_elevated)
                .border(
                    1.0,
                    if ans.own_voted {
                        pal.accent
                    } else {
                        pal.border_subtle
                    },
                )
                .on_press(move |st: &mut UiState| {
                    if !ended {
                        st.emit(UiAction::VotePoll {
                            room_id: rid.clone(),
                            poll_event_id: poll_id.clone(),
                            answer_id: ans_id.clone(),
                        });
                    }
                })
                .child(
                    row()
                        .w_full()
                        .gap(7.0)
                        .center_y()
                        .child(ui_icon(
                            if ans.own_voted {
                                &icons::CHECK_CIRCLE_2
                            } else {
                                &icons::CIRCLE
                            },
                            15.0,
                            if ans.own_voted { pal.accent } else { pal.fg_muted },
                        ))
                        .child(
                            text(&ans.text)
                                .font(TYPE_BODY)
                                .color(pal.fg)
                                .grow(1.0)
                                .min_w(0.0)
                                .wrap(),
                        )
                        .child(
                            text(format!("{pct}% ({})", ans.votes))
                                .font(TYPE_BADGE)
                                .color(pal.fg_muted),
                        ),
                )
                .child(
                    row()
                        .w_full()
                        .h(3.0)
                        .radius(2.0)
                        .fill(pal.bg_elevated)
                        .child(
                            el().grow(pct as f32)
                                .h_full()
                                .radius(2.0)
                                .fill(if ans.own_voted {
                                    pal.accent
                                } else {
                                    pal.tint(pal.fg_muted, 0.65)
                                }),
                        )
                        .child(el().grow((100 - pct) as f32).h_full()),
                ),
        );
    }

    card
}

fn friendly_file_type(filename: &str, mime: Option<&str>, pal: &Palette) -> (&'static str, Color) {
    let ext = filename
        .rsplit('.')
        .next()
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "pdf" => ("PDF", pal.red),
        "doc" | "docx" | "odt" | "rtf" => ("DOC", pal.blue),
        "xls" | "xlsx" | "ods" | "csv" => ("SHEET", pal.green),
        "ppt" | "pptx" | "odp" => ("SLIDES", pal.orange),
        "zip" | "tar" | "gz" | "xz" | "7z" | "rar" => ("ARCHIVE", pal.purple),
        "mp3" | "ogg" | "opus" | "wav" | "flac" | "m4a" => ("AUDIO", pal.accent2),
        "mp4" | "mkv" | "webm" | "mov" => ("VIDEO", pal.purple),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" => ("IMAGE", pal.blue),
        "json" | "toml" | "yaml" | "yml" | "rs" | "ts" | "py" | "go" | "md" | "txt" => {
            ("TEXT", pal.fg_mid)
        }
        _ => match mime {
            Some(m) if m.contains("pdf") => ("PDF", pal.red),
            Some(m) if m.contains("spreadsheet") || m.contains("excel") => ("SHEET", pal.green),
            Some(m) if m.contains("word") || m.contains("document") => ("DOC", pal.blue),
            Some(m) if m.contains("zip") || m.contains("compressed") => ("ARCHIVE", pal.purple),
            _ => ("FILE", pal.blue),
        },
    }
}
