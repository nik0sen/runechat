// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::{
    HydratingSet, PendingReadOps, flush_pending_read_ops, hydrate_room_guarded, send_mark_read_all,
};

use std::collections::HashSet;
use std::sync::Arc;

use chat_state::NotificationAlert;
use chat_ui::UiState;
use gomuks_client::{ConnectionStatus, GomuksClient, ServerEvent};
use rune::AppHandle;
use rune_notify::{Notification, Urgency};
use tokio::sync::mpsc;
use tracing::warn;



struct PendingMarkRead {
    room_id: String,
    event_id: String,
    clear_marked_unread: bool,
    clear_famedly_marked_unread: bool,
}

struct SyncPostBatch {
    flush_pending_reads: bool,
    alerts: Vec<NotificationAlert>,
    dismissed: Vec<String>,
    auto_marks: Vec<PendingMarkRead>,
    hydrate_rid: Option<String>,
}

pub(super) async fn run_server_event_bridge(
    ev_rx: &mut mpsc::UnboundedReceiver<ServerEvent>,
    client: GomuksClient,
    handle: AppHandle<UiState>,
    hydrating_rooms: HydratingSet,
    pending_read_ops: PendingReadOps,
) {
    let (post_tx, mut post_rx) = mpsc::unbounded_channel::<SyncPostBatch>();
    let post_client = client.clone();
    let post_handle = handle.clone();
    let post_hydrating = Arc::clone(&hydrating_rooms);
    let post_pending_reads = Arc::clone(&pending_read_ops);
    tokio::spawn(async move {
        while let Some(post) = post_rx.recv().await {
            if post.flush_pending_reads {
                let c = post_client.clone();
                let h = post_handle.clone();
                let pro = Arc::clone(&post_pending_reads);
                tokio::spawn(async move {
                    flush_pending_read_ops(&c, &h, &pro).await;
                });
            }
            for rid in post.dismissed {
                rune_notify::remove_group(&rid);
            }
            for alert in post.alerts {
                post_desktop_notification(&alert);
            }
            for m in post.auto_marks {
                let c = post_client.clone();
                let h = post_handle.clone();
                let pro = Arc::clone(&post_pending_reads);
                tokio::spawn(async move {
                    send_mark_read_all(
                        &c,
                        &h,
                        &pro,
                        &m.room_id,
                        Some(m.event_id),
                        m.clear_marked_unread,
                        m.clear_famedly_marked_unread,
                    )
                    .await;
                });
            }
            if let Some(rid) = post.hydrate_rid {
                let c = post_client.clone();
                let h = post_handle.clone();
                let hyd = Arc::clone(&post_hydrating);
                let pro = Arc::clone(&post_pending_reads);
                tokio::spawn(async move {
                    hydrate_room_guarded(&c, &h, &hyd, &pro, &rid).await;
                });
            }
        }
    });

    while let Some(first) = ev_rx.recv().await {
        let mut batch = vec![first];
        // Drain already-queued events immediately with ZERO artificial 16ms sleep latency!
        while batch.len() < 64 {
            match ev_rx.try_recv() {
                Ok(ev) => batch.push(ev),
                Err(_) => break,
            }
        }

        let post_tx = post_tx.clone();
        handle.update_if(move |st, tx| {
            let mut changed = false;
            let mut flush_pending_reads = false;
            let mut needs_media_scan = false;
            let mut appended_active = false;
            let mut grew_active_tail = false;
            let active_before = st.chat.selected_room_id.clone();
            let mut alerts_out: Vec<NotificationAlert> = Vec::new();
            let mut dismissed_set: HashSet<String> = HashSet::new();
            let mut live_bubble_rooms: Vec<String> = Vec::new();
            let mut hydrate_rid: Option<String> = None;
            let mut auto_marks: Vec<PendingMarkRead> = Vec::new();

            for ev in batch {
                match ev {
                    ServerEvent::Connection(status) => {
                        if matches!(status, ConnectionStatus::Connected) && st.chat.initialized {
                            flush_pending_reads = true;
                        }
                        st.chat.set_connection(status);
                        changed = true;
                    }
                    ServerEvent::RunId(_) | ServerEvent::ImageAuthToken(_) => {}
                    ServerEvent::ClientState(cs) => {
                        if cs.is_logged_in {
                            st.login_busy = false;
                            st.login_error = None;
                        }
                        if cs.is_verified {
                            st.verify_busy = false;
                            st.verify_error = None;
                        }
                        st.chat.set_client_state(cs);
                        needs_media_scan = true;
                        changed = true;
                    }
                    ServerEvent::SyncStatus(ss) => {
                        if ss.kind == "ok" && st.chat.sync_status.kind != "ok" {
                            flush_pending_reads = true;
                        }
                        st.chat.sync_status = ss;
                        st.chat.bump();
                        changed = true;
                    }
                    ServerEvent::InitComplete => {
                        st.chat.initialized = true;
                        flush_pending_reads = true;
                        st.chat.bump();
                        needs_media_scan = true;
                        changed = true;
                    }
                    ServerEvent::SyncComplete(sync) => {
                        let is_clear_state = sync.clear_state;
                        let is_live_sync = !sync.clear_state && !sync.catchup;
                        let sync_appended_active = active_before.as_deref().is_some_and(|rid| {
                            sync.rooms
                                .get(rid)
                                .is_some_and(|sr| !sr.timeline.is_empty())
                        });
                        let left_rids = sync.left_rooms.clone();
                        if is_live_sync {
                            for (rid, sr) in &sync.rooms {
                                if !sr.timeline.is_empty() && st.bubbles.is_pinned(rid) {
                                    live_bubble_rooms.push(rid.clone());
                                }
                            }
                        }
                        // Track rooms that were unread before this sync so reading on another
                        // device reliably dismisses stale OS notifications even if
                        // `dismiss_notifications` was false.
                        let synced_was_unread: Vec<String> = sync
                            .rooms
                            .keys()
                            .filter(|rid| {
                                st.chat
                                    .rooms
                                    .get(rid.as_str())
                                    .is_some_and(|r| r.has_any_unread())
                            })
                            .cloned()
                            .collect();
                        for (rid, sr) in &sync.rooms {
                            if sr.dismiss_notifications {
                                dismissed_set.insert(rid.clone());
                            }
                        }
                        let sync_reset_active = is_clear_state
                            || active_before.as_deref().is_some_and(|rid| {
                                sync.rooms.get(rid).is_some_and(|sr| sr.reset)
                            });
                        let (prev_active_len, prev_active_tail_key) = active_before
                            .as_deref()
                            .and_then(|rid| st.chat.rooms.get(rid))
                            .map(|r| {
                                (
                                    r.projected.len(),
                                    r.projected.last().map(|m| m.row_key.clone()),
                                )
                            })
                            .unwrap_or((0, None));
                        let alerts = st.chat.apply_sync_complete(*sync);
                        let (new_active_len, new_active_tail_key) = active_before
                            .as_deref()
                            .and_then(|rid| st.chat.rooms.get(rid))
                            .map(|r| {
                                (
                                    r.projected.len(),
                                    r.projected.last().map(|m| m.row_key.clone()),
                                )
                            })
                            .unwrap_or((0, None));
                        for rid in synced_was_unread {
                            if st
                                .chat
                                .rooms
                                .get(&rid)
                                .is_none_or(|r| !r.has_any_unread())
                            {
                                dismissed_set.insert(rid);
                            }
                        }
                        if sync_reset_active {
                            st.timeline_prefix_ver = st.timeline_prefix_ver.wrapping_add(1);
                        }
                        st.sync_sidebar_width_from_prefs();
                        st.sync_bubbles_from_matrix_prefs();
                        st.prune_left_bubble_rooms(&left_rids);
                        alerts_out.extend(alerts);
                        if sync_appended_active {
                            appended_active = true;
                            if !sync_reset_active
                                && new_active_len > prev_active_len
                                && new_active_tail_key != prev_active_tail_key
                            {
                                grew_active_tail = true;
                            }
                        }
                        needs_media_scan = true;
                        changed = true;
                    }
                    ServerEvent::EventsDecrypted(dec) => {
                        st.chat.apply_events_decrypted(dec);
                        needs_media_scan = true;
                        changed = true;
                    }
                    ServerEvent::Typing(t) => {
                        if st.chat.apply_typing(t) {
                            changed = true;
                        }
                    }
                    ServerEvent::SendComplete(sc) => {
                        st.chat.apply_send_complete(*sc);
                        needs_media_scan = true;
                        changed = true;
                    }
                }
            }

            if changed {
                if needs_media_scan {
                    st.queue_visible_media();
                    st.sync_window_title(tx);
                }
                if let Some(sel) = st.chat.selected_room_id.clone() {
                    let (needs_hydrate, auto_mark_ev) = st
                        .chat
                        .rooms
                        .get(&sel)
                        .map(|r| {
                            let hyd = !r.state_loaded || !r.initial_paginated;
                            let ev = if appended_active
                                && !st.scrolled_up
                                && st.chat.window_focused
                                && r.has_numeric_unread()
                            {
                                r.latest_event_id().map(str::to_owned)
                            } else {
                                None
                            };
                            (hyd, ev)
                        })
                        .unwrap_or((false, None));
                    if needs_hydrate {
                        hydrate_rid = Some(sel.clone());
                    }
                    if let Some(ev_id) = auto_mark_ev {
                        let (clear_mu, clear_famedly) =
                            st.chat.mark_room_read_local(&sel, Some(&ev_id));
                        st.sync_window_title(tx);
                        auto_marks.push(PendingMarkRead {
                            room_id: sel,
                            event_id: ev_id,
                            clear_marked_unread: clear_mu,
                            clear_famedly_marked_unread: clear_famedly,
                        });
                    }
                }
                if grew_active_tail && !st.scrolled_up {
                    tx.grow_visible_tail("chat-rows");
                }
                if !live_bubble_rooms.is_empty()
                    && let Some((b_rid, b_eid, b_mu, b_fam)) =
                        st.handle_live_sync_for_bubbles(&live_bubble_rooms, tx)
                    && !auto_marks.iter().any(|m| m.room_id == b_rid)
                {
                    auto_marks.push(PendingMarkRead {
                        room_id: b_rid,
                        event_id: b_eid,
                        clear_marked_unread: b_mu,
                        clear_famedly_marked_unread: b_fam,
                    });
                }
                if let Some(exp_rid) = st.bubbles.expanded_room_id.clone() {
                    st.chat.ensure_room_projected(&exp_rid);
                }
                alerts_out.retain(|a| !st.should_suppress_os_notification(&a.room_id));
                st.sync_bubble_overlays(!live_bubble_rooms.is_empty());
            }
            let dismissed_out: Vec<String> = dismissed_set.into_iter().collect();
            if flush_pending_reads
                || !alerts_out.is_empty()
                || !dismissed_out.is_empty()
                || !auto_marks.is_empty()
                || hydrate_rid.is_some()
            {
                let _ = post_tx.send(SyncPostBatch {
                    flush_pending_reads,
                    alerts: alerts_out,
                    dismissed: dismissed_out,
                    auto_marks,
                    hydrate_rid,
                });
            }
            changed
        });
    }
}

fn post_desktop_notification(alert: &NotificationAlert) {
    let title = if alert.room_name == alert.sender_name {
        alert.sender_name.clone()
    } else {
        format!("{} · {}", alert.sender_name, alert.room_name)
    };
    let n = Notification::new(&alert.event_id, &title)
        .body(&alert.body)
        .group(&alert.room_id)
        .info("room_id", &alert.room_id)
        .urgency(if alert.highlight {
            Urgency::TimeSensitive
        } else {
            Urgency::Normal
        })
        .sound(alert.sound || alert.highlight);
    let posted = rune_notify::post(&n);
    if !posted {
        warn!(
            room_id = %alert.room_id,
            event_id = %alert.event_id,
            available = rune_notify::available(),
            "desktop notification was not posted (backend not ready)"
        );
    }
}

