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

use std::sync::Arc;

use chat_ui::{ActionSink, UiAction, UiState};
use gomuks_client::{
    GomuksClient, GomuksConfig,
};
use rune::AppHandle;
use serde_json::json;
use tokio::sync::{Semaphore, mpsc};
use tracing::warn;

use crate::audio::{AudioEngine, VoiceRecorder};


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
                let mut ev_rx = client.spawn_event_loop();

                let h_ev = handle.clone();
                let c_ev = client.clone();
                tokio::spawn(async move {
                    run_server_event_bridge(&mut ev_rx, c_ev, h_ev).await;
                });

                while let Some(action) = action_rx.recv().await {
                    let c = client.clone();
                    let h = handle.clone();
                    let a = audio.clone();
                    let rec = recorder.clone();
                    let sem = Arc::clone(&media_sem);
                    let ghttp = gif_http.clone();
                    tokio::spawn(async move {
                        handle_action(action, c, h, a, rec, sem, ghttp).await;
                    });
                }
            });
        })
        .expect("failed to spawn backend thread");

    Arc::new(move |action: UiAction| {
        let _ = action_tx.send(action);
    })
}


pub(super) async fn hydrate_room(client: &GomuksClient, handle: &AppHandle<UiState>, room_id: &str) {
    // Run room state, initial pagination, and group session check CONCURRENTLY!
    let (state_res, pag_res, _) = tokio::join!(
        client.get_room_state(room_id, false, true),
        client.paginate(room_id, 0, 50),
        client.ensure_group_session_shared(room_id),
    );
    let rid = room_id.to_owned();
    let (mark_tx, mark_rx) = tokio::sync::oneshot::channel::<Option<(String, bool, bool)>>();
    let mark_tx_slot = std::sync::Mutex::new(Some(mark_tx));
    handle.update(move |st, tx| {
        let mut updated = false;
        if let Ok(events) = state_res {
            st.chat.apply_room_state(&rid, events);
            updated = true;
        }
        if let Ok(resp) = pag_res {
            st.chat.apply_paginate(&rid, resp);
            if st.chat.selected_room_id.as_deref() == Some(rid.as_str()) {
                st.timeline_key_ver = st.timeline_key_ver.wrapping_add(1);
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
        if let Some(tx_ch) = mark_tx_slot.lock().ok().and_then(|mut g| g.take()) {
            let _ = tx_ch.send(pending);
        }
    });
    if let Ok(Some((eid, clear_mu, clear_famedly))) = mark_rx.await {
        send_mark_read_all(client, handle, room_id, Some(eid), clear_mu, clear_famedly).await;
    }
}

/// Sends read receipt (`m.read`), read marker (`m.fully_read`), and clears any
/// `m.marked_unread` / `com.famedly.marked_unread` flags on the server.
pub(super) async fn send_mark_read_all(
    client: &GomuksClient,
    handle: &AppHandle<UiState>,
    room_id: &str,
    mut event_id: Option<String>,
    clear_marked_unread: bool,
    clear_famedly_marked_unread: bool,
) {
    rune_notify::remove_group(room_id);
    if clear_marked_unread
        && let Err(e) = client
            .set_account_data(Some(room_id), "m.marked_unread", json!({ "unread": false }))
            .await
    {
        warn!("clear m.marked_unread failed for {room_id}: {e}");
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
    }
    if event_id.is_none()
        && let Ok(resp) = client.paginate(room_id, 0, 1).await
    {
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
    if let Some(eid) = event_id {
        if let Err(e) = client.mark_read(room_id, &eid, "").await {
            warn!("mark_read (m.read) failed for {room_id} ({eid}): {e}");
        }
        if let Err(e) = client
            .mark_read_with_type(room_id, &eid, "m.fully_read", "")
            .await
        {
            warn!("mark_read (m.fully_read) failed for {room_id} ({eid}): {e}");
        }
    }
}
