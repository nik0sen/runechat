// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

mod actions;
mod media;
mod rooms;
mod send;
mod sync;

pub(crate) use send::build_relates_to;

use self::actions::handle_action;
use self::sync::run_server_event_bridge;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use chat_ui::{ActionSink, UiAction, UiState};
use gomuks_client::{GomuksClient, GomuksConfig, GomuksError};
use rune::AppHandle;
use serde_json::{Value, json};
use tokio::sync::{Mutex, Semaphore, mpsc, watch};
use tracing::warn;

use crate::audio::{AudioEngine, VoiceRecorder};

#[derive(Debug, Clone)]
pub(super) enum PendingReadOp {
    MarkRead {
        event_id: Option<String>,
        clear_marked_unread: bool,
        clear_famedly_marked_unread: bool,
    },
    SetMarkedUnread {
        unread: bool,
        clear_famedly: bool,
    },
}

pub(super) type HydratingSet = Arc<Mutex<HashSet<String>>>;
pub(super) type PendingReadOps = Arc<Mutex<HashMap<String, PendingReadOp>>>;

pub fn spawn_backend_worker(config: GomuksConfig, handle: AppHandle<UiState>) -> ActionSink {
    let (action_tx, mut action_rx) = mpsc::unbounded_channel::<UiAction>();

    std::thread::Builder::new()
        .name("runechat-tokio".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .expect("failed to build tokio runtime");

            rt.block_on(async move {
                let client = GomuksClient::new(config);
                let audio = AudioEngine::new();
                let recorder = VoiceRecorder::new();
                let media_sem = Arc::new(Semaphore::new(8));
                let gif_http = crate::gif::build_gif_http();
                let hydrating_rooms: HydratingSet = Arc::new(Mutex::new(HashSet::new()));
                let pending_read_ops: PendingReadOps = Arc::new(Mutex::new(HashMap::new()));
                let mut ev_rx = client.spawn_event_loop();

                let h_ev = handle.clone();
                let c_ev = client.clone();
                let hyd_ev = Arc::clone(&hydrating_rooms);
                let pro_ev = Arc::clone(&pending_read_ops);
                tokio::spawn(async move {
                    run_server_event_bridge(&mut ev_rx, c_ev, h_ev, hyd_ev, pro_ev).await;
                });

                // Serialized, debounced account_data writers (zero burst spam, zero out-of-order clobber!)
                let (prefs_tx, prefs_rx) = watch::channel::<Option<Value>>(None);
                tokio::spawn(run_debounced_account_data_writer(
                    client.clone(),
                    handle.clone(),
                    prefs_rx,
                    "org.runechat.preferences",
                    Duration::from_millis(500),
                    false,
                ));
                let (folders_tx, folders_rx) = watch::channel::<Option<Value>>(None);
                tokio::spawn(run_debounced_account_data_writer(
                    client.clone(),
                    handle.clone(),
                    folders_rx,
                    "im.vector.web.settings",
                    Duration::from_millis(400),
                    true,
                ));

                // Serialized typing coalescer (prevents `active: false` racing ahead of `active: true`
                // and silently drops typing when offline so stale indicators never replay).
                let (typing_tx, typing_rx) = mpsc::unbounded_channel::<(String, bool)>();
                tokio::spawn(run_typing_writer(client.clone(), typing_rx));

                while let Some(action) = action_rx.recv().await {
                    match action {
                        UiAction::SaveRunechatPrefs { payload } => {
                            let _ = prefs_tx.send(Some(payload));
                            continue;
                        }
                        UiAction::SaveElementFolders { payload } => {
                            let _ = folders_tx.send(Some(payload));
                            continue;
                        }
                        UiAction::SetTyping { room_id, active } => {
                            let _ = typing_tx.send((room_id, active));
                            continue;
                        }
                        _ => {}
                    }
                    let c = client.clone();
                    let h = handle.clone();
                    let a = audio.clone();
                    let rec = recorder.clone();
                    let sem = Arc::clone(&media_sem);
                    let ghttp = gif_http.clone();
                    let hyd = Arc::clone(&hydrating_rooms);
                    let pro = Arc::clone(&pending_read_ops);
                    tokio::spawn(async move {
                        handle_action(action, c, h, a, rec, sem, ghttp, hyd, pro).await;
                    });
                }
            });
        })
        .expect("failed to spawn backend thread");

    Arc::new(move |action: UiAction| {
        let _ = action_tx.send(action);
    })
}

async fn run_debounced_account_data_writer(
    client: GomuksClient,
    handle: AppHandle<UiState>,
    mut rx: watch::Receiver<Option<Value>>,
    event_type: &'static str,
    debounce: Duration,
    toast_on_error: bool,
) {
    let mut last_saved: Option<Value> = None;
    loop {
        if rx.changed().await.is_err() {
            // Flush any final unsaved state before exiting
            let latest = rx.borrow_and_update().clone();
            if let Some(payload) = latest
                && last_saved.as_ref() != Some(&payload)
            {
                let _ = client.set_account_data(None, event_type, payload).await;
            }
            break;
        }
        tokio::time::sleep(debounce).await;
        let latest = rx.borrow_and_update().clone();
        let Some(payload) = latest else {
            continue;
        };
        if last_saved.as_ref() == Some(&payload) {
            continue;
        }
        match client
            .set_account_data(None, event_type, payload.clone())
            .await
        {
            Ok(()) => {
                last_saved = Some(payload);
            }
            Err(e) => {
                warn!("failed to save {event_type}: {e}");
                if toast_on_error {
                    let msg = format!("Failed to save folders: {e}");
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                }
            }
        }
    }
}

async fn run_typing_writer(
    client: GomuksClient,
    mut rx: mpsc::UnboundedReceiver<(String, bool)>,
) {
    while let Some((first_room, first_active)) = rx.recv().await {
        let mut latest_by_room: HashMap<String, bool> = HashMap::new();
        latest_by_room.insert(first_room, first_active);
        while let Ok((rid, active)) = rx.try_recv() {
            latest_by_room.insert(rid, active);
        }
        if !client.is_connected().await {
            continue;
        }
        for (room_id, active) in latest_by_room {
            let timeout = if active { 20_000 } else { 0 };
            let _ = client.set_typing(&room_id, timeout).await;
        }
    }
}

pub(super) async fn hydrate_room_guarded(
    client: &GomuksClient,
    handle: &AppHandle<UiState>,
    hydrating: &HydratingSet,
    pending_read_ops: &PendingReadOps,
    room_id: &str,
) {
    {
        let mut set = hydrating.lock().await;
        if !set.insert(room_id.to_owned()) {
            return;
        }
    }
    hydrate_room(client, handle, pending_read_ops, room_id).await;
    hydrating.lock().await.remove(room_id);
}

pub(super) async fn hydrate_room(
    client: &GomuksClient,
    handle: &AppHandle<UiState>,
    pending_read_ops: &PendingReadOps,
    room_id: &str,
) {
    // Run room state, initial pagination, and group session check CONCURRENTLY!
    let (state_res, pag_res, _) = tokio::join!(
        client.get_room_state(room_id, false, true),
        client.paginate(room_id, 0, 50),
        client.ensure_group_session_shared(room_id),
    );
    let rid = room_id.to_owned();
    let (mark_tx, mark_rx) = tokio::sync::oneshot::channel::<Option<(String, bool, bool)>>();
    handle.update(move |st, tx| {
        let mut updated = false;
        if let Ok(events) = state_res {
            st.chat.apply_room_state(&rid, events);
            updated = true;
        }
        if let Ok(resp) = pag_res {
            st.chat.apply_paginate(&rid, resp);
            if st.chat.selected_room_id.as_deref() == Some(rid.as_str()) {
                st.timeline_prefix_ver = st.timeline_prefix_ver.wrapping_add(1);
            }
            updated = true;
        }
        let mut pending = None;
        if updated {
            st.queue_visible_media();
            if st.chat.selected_room_id.as_deref() == Some(rid.as_str()) {
                let post_mark_ev = if !st.scrolled_up && st.chat.window_focused {
                    st.chat.rooms.get(&rid).and_then(|r| {
                        if r.has_numeric_unread() {
                            r.latest_event_id().map(str::to_owned)
                        } else {
                            None
                        }
                    })
                } else {
                    None
                };
                if let Some(ev_id) = post_mark_ev {
                    let (clear_mu, clear_famedly) =
                        st.chat.mark_room_read_local(&rid, Some(&ev_id));
                    st.sync_window_title(tx);
                    pending = Some((ev_id, clear_mu, clear_famedly));
                }
                if st.pending_jump_event_id.is_some() {
                    st.flush_pending_jump(tx);
                } else {
                    tx.scroll_to_bottom("chat-scroll");
                }
            }
            if st.bubbles.expanded_room_id.as_deref() == Some(rid.as_str()) {
                st.chat.ensure_room_projected(&rid);
                st.bubbles.scroll_bottom_gen = st.bubbles.scroll_bottom_gen.wrapping_add(1);
                if pending.is_none() && !st.bubbles.card_scrolled_up && st.bubbles.card_focused {
                    let post_mark_ev = st.chat.rooms.get(&rid).and_then(|r| {
                        if r.has_numeric_unread() {
                            r.latest_event_id().map(str::to_owned)
                        } else {
                            None
                        }
                    });
                    if let Some(ev_id) = post_mark_ev {
                        let (clear_mu, clear_famedly) =
                            st.chat.mark_room_read_local(&rid, Some(&ev_id));
                        st.sync_window_title(tx);
                        pending = Some((ev_id, clear_mu, clear_famedly));
                    }
                }
                st.bubbles.bump();
                st.sync_bubble_overlays(false);
            }
        }
        let _ = mark_tx.send(pending);
    });
    if let Ok(Some((eid, clear_mu, clear_famedly))) = mark_rx.await {
        send_mark_read_all(
            client,
            handle,
            pending_read_ops,
            room_id,
            Some(eid),
            clear_mu,
            clear_famedly,
        )
        .await;
    }
}

fn is_transient_rpc_err(err: &GomuksError) -> bool {
    matches!(
        err,
        GomuksError::NotConnected | GomuksError::Timeout(_) | GomuksError::WebSocket(_) | GomuksError::Http(_)
    )
}

/// Sends read receipt (`m.read`), read marker (`m.fully_read`), and clears any
/// `m.marked_unread` / `com.famedly.marked_unread` flags on the server.
/// Queues transient offline failures for retry on reconnect, or clears stale local
/// overrides on hard server errors so UI state never desyncs permanently.
pub(super) async fn send_mark_read_all(
    client: &GomuksClient,
    handle: &AppHandle<UiState>,
    pending_read_ops: &PendingReadOps,
    room_id: &str,
    mut event_id: Option<String>,
    clear_marked_unread: bool,
    clear_famedly_marked_unread: bool,
) {
    rune_notify::remove_group(room_id);
    let mut transient_fail = false;
    let mut hard_fail = false;

    if clear_marked_unread
        && let Err(e) = client
            .set_account_data(Some(room_id), "m.marked_unread", json!({ "unread": false }))
            .await
    {
        warn!("clear m.marked_unread failed for {room_id}: {e}");
        if is_transient_rpc_err(&e) {
            transient_fail = true;
        } else {
            hard_fail = true;
        }
    }
    if clear_famedly_marked_unread
        && let Err(e) = client
            .set_account_data(
                Some(room_id),
                "com.famedly.marked_unread",
                json!({ "unread": false }),
            )
            .await
    {
        warn!("clear com.famedly.marked_unread failed for {room_id}: {e}");
        if is_transient_rpc_err(&e) {
            transient_fail = true;
        } else {
            hard_fail = true;
        }
    }
    if event_id.is_none() {
        match client.paginate(room_id, 0, 1).await {
            Ok(resp) => {
                event_id = resp
                    .events
                    .into_iter()
                    .find(|e| !e.event_id.is_empty() && !e.event_id.starts_with('~'))
                    .map(|e| e.event_id);
                if let Some(ref discovered) = event_id {
                    let rid = room_id.to_owned();
                    let eid = discovered.clone();
                    handle.update(move |st, _| {
                        st.chat.record_marked_read_event_id(&rid, &eid);
                    });
                }
            }
            Err(e) if is_transient_rpc_err(&e) => {
                transient_fail = true;
            }
            Err(_) => {}
        }
    }
    if let Some(ref eid) = event_id {
        if let Err(e) = client.mark_read(room_id, eid, "").await {
            warn!("mark_read (m.read) failed for {room_id} ({eid}): {e}");
            if is_transient_rpc_err(&e) {
                transient_fail = true;
            } else {
                hard_fail = true;
            }
        }
        if let Err(e) = client
            .mark_read_with_type(room_id, eid, "m.fully_read", "")
            .await
        {
            warn!("mark_read (m.fully_read) failed for {room_id} ({eid}): {e}");
            if is_transient_rpc_err(&e) {
                transient_fail = true;
            }
        }
    }

    if transient_fail {
        pending_read_ops.lock().await.insert(
            room_id.to_owned(),
            PendingReadOp::MarkRead {
                event_id,
                clear_marked_unread,
                clear_famedly_marked_unread,
            },
        );
    } else if hard_fail {
        let rid = room_id.to_owned();
        handle.update(move |st, _| st.chat.clear_pending_read_overrides(&rid));
    } else {
        pending_read_ops.lock().await.remove(room_id);
    }
}

pub(super) async fn send_set_marked_unread(
    client: &GomuksClient,
    handle: &AppHandle<UiState>,
    pending_read_ops: &PendingReadOps,
    room_id: &str,
    unread: bool,
    clear_famedly: bool,
) {
    let mut transient_fail = false;
    let mut hard_fail = false;
    if let Err(e) = client
        .set_account_data(Some(room_id), "m.marked_unread", json!({ "unread": unread }))
        .await
    {
        warn!("set m.marked_unread failed: {e}");
        if is_transient_rpc_err(&e) {
            transient_fail = true;
        } else {
            hard_fail = true;
        }
    }
    if clear_famedly
        && let Err(e) = client
            .set_account_data(
                Some(room_id),
                "com.famedly.marked_unread",
                json!({ "unread": false }),
            )
            .await
    {
        warn!("clear com.famedly.marked_unread failed: {e}");
        if is_transient_rpc_err(&e) {
            transient_fail = true;
        } else {
            hard_fail = true;
        }
    }
    if transient_fail {
        pending_read_ops.lock().await.insert(
            room_id.to_owned(),
            PendingReadOp::SetMarkedUnread {
                unread,
                clear_famedly,
            },
        );
    } else if hard_fail {
        let rid = room_id.to_owned();
        handle.update(move |st, tx| {
            st.chat.clear_pending_read_overrides(&rid);
            st.set_toast_tx("Failed to update unread status", tx);
        });
    } else {
        pending_read_ops.lock().await.remove(room_id);
    }
}

pub(super) async fn flush_pending_read_ops(
    client: &GomuksClient,
    handle: &AppHandle<UiState>,
    pending_read_ops: &PendingReadOps,
) {
    let queued: Vec<(String, PendingReadOp)> = {
        let mut guard = pending_read_ops.lock().await;
        guard.drain().collect()
    };
    for (room_id, op) in queued {
        match op {
            PendingReadOp::MarkRead {
                event_id,
                clear_marked_unread,
                clear_famedly_marked_unread,
            } => {
                send_mark_read_all(
                    client,
                    handle,
                    pending_read_ops,
                    &room_id,
                    event_id,
                    clear_marked_unread,
                    clear_famedly_marked_unread,
                )
                .await;
            }
            PendingReadOp::SetMarkedUnread {
                unread,
                clear_famedly,
            } => {
                send_set_marked_unread(
                    client,
                    handle,
                    pending_read_ops,
                    &room_id,
                    unread,
                    clear_famedly,
                )
                .await;
            }
        }
    }
}
