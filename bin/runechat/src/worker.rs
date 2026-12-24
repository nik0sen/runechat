// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use chat_state::{NotificationAlert, StagedAttachment};
use chat_ui::{ActionSink, ActiveModal, UiAction, UiState};
use gomuks_client::{
    CreateRoomParams, GomuksClient, GomuksConfig, InReplyTo, Mentions, RelatesTo,
    SendMessageParams, ServerEvent,
};
use rune::AppHandle;
use rune_notify::{Notification, Urgency};
use serde_json::{Value, json};
use tokio::sync::{Semaphore, mpsc};
use tracing::{debug, info, warn};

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

struct PendingMarkRead {
    room_id: String,
    event_id: String,
    clear_marked_unread: bool,
    clear_famedly_marked_unread: bool,
}

struct SyncPostBatch {
    alerts: Vec<NotificationAlert>,
    dismissed: Vec<String>,
    auto_mark: Option<PendingMarkRead>,
    hydrate_rid: Option<String>,
}

async fn run_server_event_bridge(
    ev_rx: &mut mpsc::UnboundedReceiver<ServerEvent>,
    client: GomuksClient,
    handle: AppHandle<UiState>,
) {
    let (post_tx, mut post_rx) = mpsc::unbounded_channel::<SyncPostBatch>();
    let post_client = client.clone();
    let post_handle = handle.clone();
    tokio::spawn(async move {
        let mut loaded_rooms_once: HashSet<String> = HashSet::new();
        while let Some(post) = post_rx.recv().await {
            for rid in post.dismissed {
                rune_notify::remove_group(&rid);
            }
            for alert in post.alerts {
                post_desktop_notification(&alert);
            }
            if let Some(m) = post.auto_mark {
                let c = post_client.clone();
                let h = post_handle.clone();
                tokio::spawn(async move {
                    send_mark_read_all(
                        &c,
                        &h,
                        &m.room_id,
                        Some(m.event_id),
                        m.clear_marked_unread,
                        m.clear_famedly_marked_unread,
                    )
                    .await;
                });
            }
            if let Some(rid) = post.hydrate_rid
                && loaded_rooms_once.insert(rid.clone())
            {
                let c = post_client.clone();
                let h = post_handle.clone();
                tokio::spawn(async move {
                    hydrate_room(&c, &h, &rid).await;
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
            let mut needs_media_scan = false;
            let mut appended_active = false;
            let active_before = st.chat.selected_room_id.clone();
            let mut alerts_out: Vec<NotificationAlert> = Vec::new();
            let mut dismissed_out: Vec<String> = Vec::new();
            let mut hydrate_rid: Option<String> = None;
            let mut auto_mark: Option<PendingMarkRead> = None;

            for ev in batch {
                match ev {
                    ServerEvent::Connection(status) => {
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
                        st.chat.sync_status = ss;
                        st.chat.bump();
                        changed = true;
                    }
                    ServerEvent::InitComplete => {
                        st.chat.initialized = true;
                        st.chat.bump();
                        needs_media_scan = true;
                        changed = true;
                    }
                    ServerEvent::SyncComplete(sync) => {
                        let sync_appended_active = active_before.as_deref().is_some_and(|rid| {
                            sync.rooms
                                .get(rid)
                                .is_some_and(|sr| !sr.timeline.is_empty())
                        });
                        let dismissed_rids: Vec<String> = sync
                            .rooms
                            .iter()
                            .filter(|(_, sr)| sr.dismiss_notifications)
                            .map(|(rid, _)| rid.clone())
                            .collect();
                        let alerts = st.chat.apply_sync_complete(*sync);
                        st.sync_sidebar_width_from_prefs();
                        dismissed_out.extend(dismissed_rids);
                        alerts_out.extend(alerts);
                        if sync_appended_active {
                            appended_active = true;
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
                        st.chat.apply_typing(t);
                        changed = true;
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
                        auto_mark = Some(PendingMarkRead {
                            room_id: sel,
                            event_id: ev_id,
                            clear_marked_unread: clear_mu,
                            clear_famedly_marked_unread: clear_famedly,
                        });
                    }
                }
                if appended_active && !st.scrolled_up {
                    tx.grow_visible_tail("chat-rows");
                }
            }
            if !alerts_out.is_empty()
                || !dismissed_out.is_empty()
                || auto_mark.is_some()
                || hydrate_rid.is_some()
            {
                let _ = post_tx.send(SyncPostBatch {
                    alerts: alerts_out,
                    dismissed: dismissed_out,
                    auto_mark,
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

async fn hydrate_room(client: &GomuksClient, handle: &AppHandle<UiState>, room_id: &str) {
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
            st.timeline_key_ver = st.timeline_key_ver.wrapping_add(1);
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
async fn send_mark_read_all(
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

#[allow(clippy::too_many_lines)]
async fn handle_action(
    action: UiAction,
    client: GomuksClient,
    handle: AppHandle<UiState>,
    audio: AudioEngine,
    recorder: VoiceRecorder,
    media_sem: Arc<Semaphore>,
    gif_http: reqwest::Client,
) {
    match action {
        UiAction::Login {
            homeserver,
            username,
            password,
        } => {
            info!("attempting Matrix login on {homeserver}");
            match client.login(homeserver, username, password).await {
                Ok(()) => {
                    if let Ok(cs) = client.get_state().await {
                        handle.update(move |st, _| {
                            st.login_busy = false;
                            st.login_error = None;
                            st.chat.set_client_state(cs);
                        });
                    }
                }
                Err(e) => {
                    let msg = e.to_string();
                    handle.update(move |st, _| {
                        st.login_busy = false;
                        st.login_error = Some(msg);
                    });
                }
            }
        }
        UiAction::Verify { recovery_key } => {
            info!("verifying device with recovery key");
            match client.verify(recovery_key).await {
                Ok(()) => {
                    if let Ok(cs) = client.get_state().await {
                        handle.update(move |st, _| {
                            st.verify_busy = false;
                            st.verify_error = None;
                            st.chat.set_client_state(cs);
                        });
                    }
                }
                Err(e) => {
                    let msg = e.to_string();
                    handle.update(move |st, _| {
                        st.verify_busy = false;
                        st.verify_error = Some(msg);
                    });
                }
            }
        }
        UiAction::Logout => {
            let _ = client.logout().await;
        }
        UiAction::SelectRoom {
            room_id,
            needs_hydrate,
        } => {
            rune_notify::remove_group(&room_id);
            if needs_hydrate {
                hydrate_room(&client, &handle, &room_id).await;
            }
        }
        UiAction::LoadOlder {
            room_id,
            max_timeline_id,
        } => match client.paginate(&room_id, max_timeline_id, 50).await {
            Ok(resp) => {
                handle.update(move |st, _| {
                    st.chat.apply_paginate(&room_id, resp);
                    st.timeline_key_ver = st.timeline_key_ver.wrapping_add(1);
                    st.queue_visible_media();
                });
            }
            Err(e) => {
                warn!("paginate failed for {room_id}: {e}");
                handle.update(move |st, _| {
                    if let Some(r) = st.chat.rooms.get_mut(&room_id) {
                        r.loading_history = false;
                    }
                });
            }
        },
        UiAction::MarkRead {
            room_id,
            event_id,
            clear_marked_unread,
            clear_famedly_marked_unread,
        } => {
            send_mark_read_all(
                &client,
                &handle,
                &room_id,
                event_id,
                clear_marked_unread,
                clear_famedly_marked_unread,
            )
            .await;
        }
        UiAction::SetMarkedUnread {
            room_id,
            unread,
            clear_famedly,
        } => {
            if let Err(e) = client
                .set_account_data(Some(&room_id), "m.marked_unread", json!({ "unread": unread }))
                .await
            {
                warn!("set m.marked_unread failed: {e}");
            }
            if clear_famedly
                && let Err(e) = client
                    .set_account_data(
                        Some(&room_id),
                        "com.famedly.marked_unread",
                        json!({ "unread": false }),
                    )
                    .await
            {
                warn!("clear com.famedly.marked_unread failed: {e}");
            }
        }
        UiAction::SetRoomTag {
            room_id,
            favourite,
            low_priority,
        } => {
            let payload = update_room_tags_payload(&handle, &room_id, Some((favourite, low_priority)), None).await;
            if let Err(e) = client
                .set_account_data(Some(&room_id), "m.tag", payload)
                .await
            {
                warn!("set m.tag failed: {e}");
            }
        }
        UiAction::ToggleRoomCustomTag {
            room_id,
            tag,
            enabled,
        } => {
            let payload = update_room_tags_payload(&handle, &room_id, None, Some((tag, enabled))).await;
            if let Err(e) = client
                .set_account_data(Some(&room_id), "m.tag", payload)
                .await
            {
                warn!("toggle custom folder tag failed: {e}");
            }
        }
        UiAction::SaveElementFolders { payload } => {
            if let Err(e) = client
                .set_account_data(None, "im.vector.web.settings", payload)
                .await
            {
                let msg = format!("Failed to save folders: {e}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
            }
        }
        UiAction::SaveRunechatPrefs { payload } => {
            if let Err(e) = client
                .set_account_data(None, "org.runechat.preferences", payload)
                .await
            {
                warn!("failed to save runechat prefs: {e}");
            }
        }
        UiAction::CreateSpace { name, topic } => {
            let params = CreateRoomParams {
                name: Some(name.clone()),
                topic,
                invite: Vec::new(),
                is_direct: false,
                preset: Some("private_chat".to_owned()),
                creation_content: Some(json!({ "type": "m.space" })),
                initial_state: Vec::new(),
            };
            match client.create_room(params).await {
                Ok(_) => {
                    handle.update(move |st, tx| {
                        st.set_toast_tx(format!("Created Space \"{name}\""), tx);
                    });
                }
                Err(e) => {
                    let msg = format!("Create Space failed: {e}");
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                }
            }
        }
        UiAction::SetSpaceChild {
            space_id,
            child_room_id,
            add,
        } => {
            let (tx_srv, rx_srv) = tokio::sync::oneshot::channel();
            let space_for_fallback = space_id.clone();
            handle.update(move |st, _| {
                let srv = st
                    .chat
                    .client_state
                    .user_id
                    .split_once(':')
                    .map(|(_, s)| s.to_owned())
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        space_for_fallback
                            .split_once(':')
                            .map(|(_, s)| s.to_owned())
                            .filter(|s| !s.is_empty())
                    });
                let _ = tx_srv.send(srv);
            });
            let server = rx_srv.await.ok().flatten().unwrap_or_else(|| {
                client
                    .config()
                    .default_homeserver
                    .trim_start_matches("https://")
                    .trim_start_matches("http://")
                    .trim_end_matches('/')
                    .to_owned()
            });
            let content = if add {
                json!({ "via": [server] })
            } else {
                json!({})
            };
            match client
                .set_state(&space_id, "m.space.child", &child_room_id, content)
                .await
            {
                Ok(_) => {
                    handle.update(move |st, tx| {
                        st.set_toast_tx(
                            if add {
                                "Added room to Space"
                            } else {
                                "Removed room from Space"
                            },
                            tx,
                        );
                    });
                }
                Err(e) => {
                    let msg = format!("Update Space failed: {e}");
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                }
            }
        }
        UiAction::SendMessage {
            room_id,
            text,
            reply_to,
            edit_event_id,
            thread_root,
            mentions,
            attachments,
        } => {
            let is_encrypted = is_room_encrypted(&handle, &room_id).await;
            send_message_flow(
                &client,
                &handle,
                &room_id,
                text,
                reply_to,
                edit_event_id,
                thread_root,
                mentions,
                attachments,
                is_encrypted,
            )
            .await;
        }
        UiAction::ForwardMessage {
            from_room_id,
            event_id,
            to_room_id,
        } => {
            let Ok(orig) = client.get_event(&from_room_id, &event_id).await else {
                handle.update(|st, tx| st.set_toast_tx("Could not load message to forward", tx));
                return;
            };
            let is_enc_target = is_room_encrypted(&handle, &to_room_id).await;
            if let Some((mxc, enc)) = orig.media_mxc() {
                let keys = orig.media_file_keys();
                let fname = orig.media_filename().unwrap_or("attachment.bin").to_owned();
                let mime = orig
                    .media_mimetype()
                    .unwrap_or("application/octet-stream")
                    .to_owned();
                if let Ok(bytes) = client
                    .download_media_with_keys(mxc, enc, false, keys.as_ref())
                    .await
                    && let Ok(base_content) = client
                        .upload_media(bytes, &fname, &mime, is_enc_target, orig.is_voice_message())
                        .await
                {
                    let cap = orig.media_caption().unwrap_or("").to_owned();
                    let params = SendMessageParams {
                        room_id: to_room_id,
                        base_content: Some(base_content),
                        text: cap,
                        relates_to: None,
                        mentions: None,
                        url_previews: Vec::new(),
                        extra: None,
                    };
                    if let Ok(ev) = client.send_message(params).await {
                        handle.update(move |st, _| st.chat.apply_local_echo(ev));
                    }
                    return;
                }
            }
            let body = orig.body().to_owned();
            if !body.is_empty() {
                let params = SendMessageParams {
                    room_id: to_room_id,
                    base_content: None,
                    text: format!("↷ Forwarded\n\n{body}"),
                    relates_to: None,
                    mentions: None,
                    url_previews: Vec::new(),
                    extra: None,
                };
                if let Ok(ev) = client.send_message(params).await {
                    handle.update(move |st, _| st.chat.apply_local_echo(ev));
                }
            }
        }
        UiAction::SendPoll {
            room_id,
            question,
            answers,
        } => {
            let answer_objs: Vec<Value> = answers
                .iter()
                .enumerate()
                .map(|(i, ans)| {
                    json!({
                        "id": format!("opt-{}", i + 1),
                        "org.matrix.msc1767.text": ans,
                    })
                })
                .collect();
            let fallback = format!(
                "{question}\n{}",
                answers
                    .iter()
                    .enumerate()
                    .map(|(i, a)| format!("{}. {a}", i + 1))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            let content = json!({
                "org.matrix.msc3381.poll.start": {
                    "question": {
                        "org.matrix.msc1767.text": question,
                        "body": question,
                        "msgtype": "m.text"
                    },
                    "kind": "org.matrix.msc3381.poll.disclosed",
                    "max_selections": 1,
                    "answers": answer_objs,
                },
                "org.matrix.msc1767.text": fallback,
            });
            match client
                .send_event(&room_id, "org.matrix.msc3381.poll.start", content)
                .await
            {
                Ok(ev) => {
                    handle.update(move |st, _| st.chat.apply_local_echo(ev));
                }
                Err(e) => {
                    let msg = format!("Poll failed: {e}");
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                }
            }
        }
        UiAction::VotePoll {
            room_id,
            poll_event_id,
            answer_id,
        } => {
            let content = json!({
                "m.relates_to": {
                    "rel_type": "m.reference",
                    "event_id": poll_event_id,
                },
                "org.matrix.msc3381.poll.response": {
                    "answers": [answer_id]
                }
            });
            if let Err(e) = client
                .send_event(&room_id, "org.matrix.msc3381.poll.response", content)
                .await
            {
                warn!("vote poll failed: {e}");
            }
        }
        UiAction::TogglePinEvent {
            room_id,
            event_id,
            pin,
        } => {
            let current_pins = get_pinned_events(&handle, &room_id).await;
            let mut next = current_pins;
            if pin {
                if !next.contains(&event_id) {
                    next.push(event_id);
                }
            } else {
                next.retain(|id| id != &event_id);
            }
            match client
                .set_state(&room_id, "m.room.pinned_events", "", json!({ "pinned": next }))
                .await
            {
                Ok(_) => {
                    handle.update(move |st, tx| {
                        st.set_toast_tx(
                            if pin {
                                "Pinned message"
                            } else {
                                "Unpinned message"
                            },
                            tx,
                        );
                    });
                }
                Err(e) => {
                    let msg = format!("Pin failed: {e}");
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                }
            }
        }
        UiAction::ToggleReaction {
            room_id,
            target_event_id,
            emoji,
            own_reaction_event_id,
        } => {
            if let Some(react_ev_id) = own_reaction_event_id {
                if let Err(e) = client.redact_event(&room_id, &react_ev_id, "").await {
                    warn!("failed to remove reaction: {e}");
                }
            } else if let Err(e) = client
                .send_reaction(&room_id, &target_event_id, &emoji)
                .await
            {
                warn!("failed to send reaction: {e}");
            }
        }
        UiAction::RedactEvent { room_id, event_id } => {
            if let Err(e) = client.redact_event(&room_id, &event_id, "").await {
                warn!("redact failed: {e}");
            }
        }
        UiAction::ResendEvent { transaction_id } => {
            if let Err(e) = client.resend_event(&transaction_id).await {
                warn!("resend failed: {e}");
            }
        }
        UiAction::RerequestSession {
            room_id,
            session_id,
            sender,
        } => {
            if let Err(e) = client
                .rerequest_session(&room_id, &session_id, &sender)
                .await
            {
                warn!("rerequest_session failed: {e}");
            } else {
                handle.update(|st, tx| {
                    st.set_toast_tx("Requested decryption keys from other devices", tx);
                });
            }
        }
        UiAction::FetchEvent { room_id, event_id } => {
            match client.get_event(&room_id, &event_id).await {
                Ok(ev) => {
                    handle.update(move |st, tx| {
                        st.failed_event_ids.remove(&event_id);
                        st.chat.apply_single_fetched_event(ev);
                        st.queue_visible_media();
                        st.flush_pending_jump(tx);
                    });
                }
                Err(e) => {
                    debug!("get_event failed for {event_id}: {e}");
                    handle.update(move |st, _| {
                        st.failed_event_ids.insert(event_id);
                        st.chat.bump();
                    });
                }
            }
        }
        UiAction::SetTyping { room_id, active } => {
            let timeout = if active { 15_000 } else { 0 };
            let _ = client.set_typing(&room_id, timeout).await;
        }
        UiAction::OpenThread {
            room_id,
            root_event_id,
        } => match client.paginate_thread(&room_id, &root_event_id, "", 50).await {
            Ok(resp) => {
                handle.update(move |st, _| {
                    st.chat
                        .apply_thread_pagination(&room_id, &root_event_id, resp);
                    st.queue_visible_media();
                });
            }
            Err(e) => {
                warn!("paginate_thread failed: {e}");
                handle.update(|st, _| {
                    st.chat.thread.loading = false;
                });
            }
        },
        UiAction::LoadMoreThread {
            room_id,
            root_event_id,
            next_batch,
        } => match client
            .paginate_thread(&room_id, &root_event_id, &next_batch, 50)
            .await
        {
            Ok(resp) => {
                handle.update(move |st, _| {
                    st.chat
                        .apply_thread_pagination(&room_id, &root_event_id, resp);
                });
            }
            Err(e) => warn!("load more thread failed: {e}"),
        },
        UiAction::SearchMessages {
            query,
            room_id,
            use_server,
            next_batch,
        } => {
            let append = next_batch.is_some();
            let nb = next_batch.as_deref().unwrap_or("");
            let res = if use_server {
                client
                    .search_server(&query, room_id.as_deref(), 40, nb)
                    .await
            } else {
                client
                    .search_local(&query, room_id.as_deref(), 40, nb)
                    .await
            };
            match res {
                Ok(resp) => {
                    handle.update(move |st, _| {
                        st.chat.apply_search_results(resp, append);
                    });
                }
                Err(e) => {
                    warn!("search failed: {e}");
                    let msg = format!("Search failed: {e}");
                    handle.update(move |st, tx| {
                        st.chat.search.loading = false;
                        st.set_toast_tx(msg, tx);
                    });
                }
            }
        }
        UiAction::LoadMentions => {
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(i64::MAX / 2);
            // UnreadTypeHighlight = 4 in gomuks database (1=Normal, 2=Notify, 4=Highlight, 8=Sound)
            match client.get_mentions(now_ms, 4, 50, None).await {
                Ok(resp) => {
                    handle.update(move |st, _| {
                        st.chat.apply_mentions_response(resp);
                    });
                }
                Err(e) => {
                    warn!("get_mentions failed: {e}");
                    handle.update(|st, _| st.chat.mentions.loading = false);
                }
            }
        }
        UiAction::JoinRoom {
            room_id,
            from_invite,
        } => match client.join_room(&room_id, from_invite).await {
            Ok(resp) => {
                handle.update(move |st, tx| {
                    st.chat.invites.remove(&room_id);
                    if !resp.room_id.is_empty() {
                        st.select_room(&resp.room_id, tx);
                    }
                });
            }
            Err(e) => {
                let msg = format!("Join failed: {e}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
            }
        },
        UiAction::PreviewRoom { room_id_or_alias } => {
            match client.get_room_summary(&room_id_or_alias).await {
                Ok(summary) => {
                    handle.update(move |st, _| {
                        if let Some(ActiveModal::NewChat {
                            preview,
                            preview_error,
                            ..
                        }) = &mut st.active_modal
                        {
                            *preview = Some(summary);
                            *preview_error = None;
                        }
                    });
                }
                Err(e) => {
                    let msg = e.to_string();
                    handle.update(move |st, _| {
                        if let Some(ActiveModal::NewChat {
                            preview,
                            preview_error,
                            ..
                        }) = &mut st.active_modal
                        {
                            *preview = None;
                            *preview_error = Some(msg);
                        }
                    });
                }
            }
        }
        UiAction::CreateRoom {
            name,
            topic,
            invite,
            is_direct,
            encrypted,
        } => {
            let mut initial_state = Vec::new();
            if encrypted {
                initial_state.push(json!({
                    "type": "m.room.encryption",
                    "state_key": "",
                    "content": { "algorithm": "m.megolm.v1.aes-sha2" }
                }));
            }
            let params = CreateRoomParams {
                name,
                topic,
                invite,
                is_direct,
                preset: Some(if is_direct {
                    "trusted_private_chat".to_owned()
                } else {
                    "private_chat".to_owned()
                }),
                creation_content: None,
                initial_state,
            };
            match client.create_room(params).await {
                Ok(resp) => {
                    handle.update(move |st, tx| {
                        if !resp.room_id.is_empty() {
                            st.select_room(&resp.room_id, tx);
                            st.set_toast_tx("Room created", tx);
                        }
                    });
                }
                Err(e) => {
                    let msg = format!("Create room failed: {e}");
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                }
            }
        }
        UiAction::LeaveRoom { room_id } => {
            if let Err(e) = client.leave_room(&room_id).await {
                let msg = format!("Leave failed: {e}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
            } else {
                handle.update(move |st, _| {
                    st.chat.invites.remove(&room_id);
                    st.chat.rooms.remove(&room_id);
                    if st.chat.selected_room_id.as_deref() == Some(room_id.as_str()) {
                        st.chat.selected_room_id = None;
                    }
                    st.chat.bump();
                });
            }
        }
        UiAction::ToggleMute { room_id, muted } => {
            // Note: gomuks `mute_room` returns the PREVIOUS mute state (`was_muted`),
            // so apply our requested `muted` target on success!
            match client.mute_room(&room_id, muted).await {
                Ok(_prev_muted) => {
                    if muted {
                        rune_notify::remove_group(&room_id);
                    }
                    handle.update(move |st, tx| {
                        if muted {
                            st.chat.muted_rooms.insert(room_id.clone());
                        } else {
                            st.chat.muted_rooms.remove(&room_id);
                        }
                        if let Some(r) = st.chat.rooms.get_mut(&room_id) {
                            r.is_muted = muted;
                        }
                        st.chat.bump();
                        st.sync_window_title(tx);
                    });
                }
                Err(e) => {
                    warn!("mute_room failed: {e}");
                    let msg = format!("Failed to update mute: {e}");
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                }
            }
        }
        UiAction::SetRoomName { room_id, name } => {
            if let Err(e) = client
                .set_state(&room_id, "m.room.name", "", json!({ "name": name }))
                .await
            {
                let msg = format!("Set room name failed: {e}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
            }
        }
        UiAction::SetRoomTopic { room_id, topic } => {
            if let Err(e) = client
                .set_state(&room_id, "m.room.topic", "", json!({ "topic": topic }))
                .await
            {
                let msg = format!("Set topic failed: {e}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
            } else {
                handle.update(|st, tx| st.set_toast_tx("Topic updated", tx));
            }
        }
        UiAction::SetMembership {
            action,
            room_id,
            user_id,
            reason,
        } => {
            if let Err(e) = client
                .set_membership(&action, &room_id, &user_id, &reason)
                .await
            {
                let msg = format!("{action} failed: {e}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
            } else {
                let msg = format!("{action} succeeded for {user_id}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
            }
        }
        UiAction::FetchMemberDetails { user_id } => {
            let enc = client.get_profile_encryption_info(&user_id).await.ok();
            handle.update(move |st, _| {
                if let Some(ActiveModal::MemberProfile(info)) = &mut st.active_modal
                    && info.user_id == user_id
                {
                    info.loading = false;
                    info.encryption = enc;
                }
            });
        }
        UiAction::FetchOwnDevices => match client.get_own_devices().await {
            Ok(resp) => {
                handle.update(move |st, _| {
                    if let Some(ActiveModal::Settings {
                        devices,
                        loading_devices,
                        ..
                    }) = &mut st.active_modal
                    {
                        *devices = Some(resp);
                        *loading_devices = false;
                    }
                });
            }
            Err(e) => {
                warn!("get_own_devices failed: {e}");
                handle.update(|st, _| {
                    if let Some(ActiveModal::Settings {
                        loading_devices, ..
                    }) = &mut st.active_modal
                    {
                        *loading_devices = false;
                    }
                });
            }
        },
        UiAction::SetDisplayName { name } => {
            if let Err(e) = client
                .set_profile_field("displayname", Value::String(name.clone()))
                .await
            {
                let msg = format!("Display name update failed: {e}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
            } else {
                handle.update(move |st, tx| {
                    st.chat.client_state.displayname = name;
                    st.set_toast_tx("Display name updated", tx);
                });
            }
        }
        UiAction::PauseSync => {
            let _ = client.pause_sync().await;
            handle.update(|st, tx| st.set_toast_tx("Sync paused", tx));
        }
        UiAction::ResumeSync => {
            let _ = client.resume_sync().await;
            handle.update(|st, tx| st.set_toast_tx("Sync resumed", tx));
        }
        UiAction::ResetNetwork => {
            let _ = client.reset_network_connections().await;
            handle.update(|st, tx| st.set_toast_tx("Network connections reset", tx));
        }
        UiAction::RequestMedia {
            cache_key,
            mxc,
            encrypted,
            avatar_thumb,
            keys,
        } => {
            let Ok(_permit) = media_sem.acquire().await else {
                return;
            };
            match client
                .download_media_with_keys(&mxc, encrypted, avatar_thumb, keys.as_ref())
                .await
            {
                Ok(bytes) => {
                    let disk_path = client.cache_key_path(&mxc, encrypted, avatar_thumb);
                    handle.update(move |st, _| {
                        st.store_decoded_image_with_path(
                            cache_key,
                            bytes,
                            avatar_thumb,
                            Some(disk_path),
                        );
                    });
                }
                Err(e) => {
                    debug!("media fetch failed for {mxc}: {e}");
                    handle.update(move |st, _| {
                        st.mark_media_failed(&cache_key);
                    });
                }
            }
        }
        UiAction::SaveMediaToPath {
            mxc,
            encrypted,
            keys,
            dest,
        } => match client
            .download_media_with_keys(&mxc, encrypted, false, keys.as_ref())
            .await
        {
            Ok(bytes) => match tokio::fs::write(&dest, bytes).await {
                Ok(()) => {
                    let msg = format!("Saved to {}", dest.display());
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                }
                Err(e) => {
                    let msg = format!("Write failed: {e}");
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                }
            },
            Err(e) => {
                let msg = format!("Download failed: {e}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
            }
        },
        UiAction::OpenMediaExternally {
            mxc,
            encrypted,
            keys,
            filename,
        } => match client
            .download_media_with_keys(&mxc, encrypted, false, keys.as_ref())
            .await
        {
            Ok(bytes) => {
                let safe_name: String = filename
                    .chars()
                    .map(|c| {
                        if c == '/' || c == '\\' || c == '\0' {
                            '_'
                        } else {
                            c
                        }
                    })
                    .collect();
                let out_path = gomuks_client::GomuksConfig::private_temp_dir()
                    .join(format!("open-{safe_name}"));
                if tokio::fs::write(&out_path, bytes).await.is_ok() {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = tokio::fs::set_permissions(
                            &out_path,
                            std::fs::Permissions::from_mode(0o600),
                        )
                        .await;
                    }
                    let _ = tokio::process::Command::new("xdg-open")
                        .arg(&out_path)
                        .spawn();
                }
            }
            Err(e) => {
                let msg = format!("Could not open media: {e}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
            }
        },
        UiAction::ToggleAudio {
            event_id,
            mxc,
            encrypted,
            keys,
            mimetype,
            filename,
        } => {
            audio.toggle(
                event_id,
                mxc,
                encrypted,
                keys,
                mimetype,
                filename,
                client,
                handle,
            );
        }
        UiAction::SeekAudio { event_id, ratio } => {
            audio.seek(&event_id, ratio, &handle);
        }
        UiAction::CycleAudioSpeed => {
            audio.cycle_speed(&handle);
        }
        UiAction::StopAudio => {
            audio.stop(&handle);
        }
        UiAction::StartVoiceRecording => {
            recorder.start(handle).await;
        }
        UiAction::StopAndSendVoiceRecording { room_id } => {
            let is_enc = is_room_encrypted(&handle, &room_id).await;
            recorder.stop_and_send(room_id, is_enc, client, handle).await;
        }
        UiAction::CancelVoiceRecording => {
            recorder.cancel(handle).await;
        }
        UiAction::SearchGifs { query, seq } => {
            match crate::gif::fetch_tenor_gifs(&gif_http, &query).await {
                Ok(items) => {
                    handle.update(move |st, _| {
                        // Discard out-of-order responses from superseded searches!
                        if st.gif_picker.search_seq != seq {
                            return;
                        }
                        st.gif_picker.loading = false;
                        st.gif_picker.error = None;
                        st.gif_picker.results = items;
                        st.gif_picker.selected_idx = 0;
                        st.queue_gif_previews();
                    });
                }
                Err(err) => {
                    handle.update(move |st, _| {
                        if st.gif_picker.search_seq != seq {
                            return;
                        }
                        st.gif_picker.loading = false;
                        st.gif_picker.error = Some(err);
                    });
                }
            }
        }
        UiAction::StageAttachmentPaths { paths } => {
            for path in paths {
                match tokio::fs::read(&path).await {
                    Ok(bytes) if !bytes.is_empty() => {
                        let filename = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("attachment.bin")
                            .to_owned();
                        let mime = mime_guess::from_path(&path)
                            .first_or_octet_stream()
                            .essence_str()
                            .to_owned();
                        handle.update(move |st, _| {
                            st.push_staged_file(filename, mime, bytes, Some(path));
                        });
                    }
                    Ok(_) => {}
                    Err(e) => {
                        let msg = format!("Could not read {}: {e}", path.display());
                        handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                    }
                }
            }
        }
        UiAction::SaveGifFavorites { items } => {
            let _ = tokio::task::spawn_blocking(move || {
                chat_ui::state::save_gif_favorites(&items);
            })
            .await;
        }
        UiAction::SaveDrafts { drafts } => {
            let _ = tokio::task::spawn_blocking(move || {
                chat_ui::state::save_drafts_sync(&drafts);
            })
            .await;
        }
        UiAction::SaveLayoutPrefs {
            sidebar_width,
            sidebar_sort,
        } => {
            let _ = tokio::task::spawn_blocking(move || {
                chat_ui::state::save_layout_prefs_sync(sidebar_width, sidebar_sort);
            })
            .await;
        }
        UiAction::LoadInlineVideo {
            event_id,
            mxc,
            encrypted,
            keys,
            filename,
            mimetype,
            dims,
            duration_ms,
            file_size,
            caption,
            expand,
        } => {
            match client
                .download_media_with_keys(&mxc, encrypted, false, keys.as_ref())
                .await
            {
                Ok(bytes) => {
                    let ext = infer_video_extension(&filename, mimetype.as_deref());
                    let base_path = client.cache_key_path(&mxc, encrypted, false);
                    let stem = base_path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("clip");
                    let video_dir = base_path
                        .parent()
                        .map(|p| p.join("videos"))
                        .unwrap_or_else(|| std::env::temp_dir().join("runechat-videos"));
                    let video_path = video_dir.join(format!("{stem}.{ext}"));
                    let write_res = async {
                        tokio::fs::create_dir_all(&video_dir).await?;
                        if tokio::fs::metadata(&video_path).await.is_err() {
                            tokio::fs::write(&video_path, &bytes).await?;
                        }
                        Ok::<(), std::io::Error>(())
                    }
                    .await;
                    match write_res {
                        Ok(()) => {
                            handle.update(move |st, tx| {
                                st.attach_loaded_video(
                                    event_id,
                                    mxc,
                                    encrypted,
                                    keys,
                                    filename,
                                    caption,
                                    dims,
                                    duration_ms,
                                    file_size,
                                    video_path,
                                    expand,
                                    tx,
                                );
                            });
                        }
                        Err(e) => {
                            let err = format!("Cache write failed: {e}");
                            handle.update(move |st, _| st.mark_video_failed(&event_id, err));
                        }
                    }
                }
                Err(e) => {
                    let err = format!("Download failed: {e}");
                    handle.update(move |st, _| st.mark_video_failed(&event_id, err));
                }
            }
        }
        UiAction::FetchGifPreview { gif_id, url } => {
            let Ok(_permit) = media_sem.acquire().await else {
                return;
            };
            match crate::gif::fetch_gif_bytes(&gif_http, &url, &format!("prev-{gif_id}")).await {
                Ok(bytes) => {
                    handle.update(move |st, _| {
                        st.store_gif_preview(gif_id, bytes);
                    });
                }
                Err(e) => {
                    debug!("GIF preview fetch failed for {gif_id}: {e}");
                    handle.update(move |st, _| {
                        st.pending_gif_previews.remove(&gif_id);
                    });
                }
            }
        }
        UiAction::SendGif {
            room_id,
            gif,
            reply_to,
            thread_root,
        } => {
            let is_enc = is_room_encrypted(&handle, &room_id).await;
            crate::gif::send_gif_flow(
                &gif_http,
                &client,
                &handle,
                room_id,
                gif,
                reply_to,
                thread_root,
                is_enc,
            )
            .await;
        }
        UiAction::OpenExternalUrl(url) => {
            if url.starts_with("https://")
                || url.starts_with("http://")
                || url.starts_with("mailto:")
            {
                let _ = tokio::process::Command::new("xdg-open").arg(&url).spawn();
            }
        }
    }
}

fn infer_video_extension(filename: &str, mimetype: Option<&str>) -> &'static str {
    if let Some(ext) = std::path::Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
    {
        match ext.to_ascii_lowercase().as_str() {
            "mp4" | "m4v" => return "mp4",
            "webm" => return "webm",
            "mov" => return "mov",
            "mkv" => return "mkv",
            "ogv" => return "ogv",
            "avi" => return "avi",
            "3gp" => return "3gp",
            _ => {}
        }
    }
    match mimetype.unwrap_or("") {
        "video/webm" => "webm",
        "video/quicktime" => "mov",
        "video/x-matroska" => "mkv",
        "video/ogg" => "ogv",
        "video/3gpp" => "3gp",
        _ => "mp4",
    }
}

async fn is_room_encrypted(handle: &AppHandle<UiState>, room_id: &str) -> bool {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let rid = room_id.to_owned();
    let tx_slot = Arc::new(std::sync::Mutex::new(Some(tx)));
    handle.update_if(move |st, _| {
        let enc = st
            .chat
            .rooms
            .get(&rid)
            .is_some_and(|r| r.meta.is_encrypted());
        if let Ok(mut g) = tx_slot.lock()
            && let Some(sender) = g.take()
        {
            let _ = sender.send(enc);
        }
        false
    });
    rx.await.unwrap_or(true)
}

async fn get_pinned_events(handle: &AppHandle<UiState>, room_id: &str) -> Vec<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let rid = room_id.to_owned();
    let tx_slot = Arc::new(std::sync::Mutex::new(Some(tx)));
    handle.update_if(move |st, _| {
        let pins = st
            .chat
            .rooms
            .get(&rid)
            .map(|r| r.pinned_event_ids.clone())
            .unwrap_or_default();
        if let Ok(mut g) = tx_slot.lock()
            && let Some(sender) = g.take()
        {
            let _ = sender.send(pins);
        }
        false
    });
    rx.await.unwrap_or_default()
}

async fn update_room_tags_payload(
    handle: &AppHandle<UiState>,
    room_id: &str,
    builtin: Option<(bool, bool)>,
    custom: Option<(String, bool)>,
) -> Value {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let rid = room_id.to_owned();
    let tx_slot = Arc::new(std::sync::Mutex::new(Some(tx)));
    handle.update_if(move |st, _| {
        let mut changed = false;
        let payload = if let Some(r) = st.chat.rooms.get_mut(&rid) {
            if let Some((fav, lp)) = builtin {
                r.is_favourite = fav;
                r.is_low_priority = lp;
                changed = true;
            }
            if let Some((tag, enabled)) = &custom {
                if *enabled {
                    r.custom_tags.insert(tag.clone());
                } else {
                    r.custom_tags.remove(tag);
                }
                changed = true;
            }
            r.build_tags_payload()
        } else {
            json!({ "tags": {} })
        };
        if changed {
            st.chat.bump();
        }
        if let Ok(mut g) = tx_slot.lock()
            && let Some(sender) = g.take()
        {
            let _ = sender.send(payload);
        }
        changed
    });
    rx.await.unwrap_or_else(|_| json!({ "tags": {} }))
}

#[allow(clippy::too_many_arguments)]
async fn send_message_flow(
    client: &GomuksClient,
    handle: &AppHandle<UiState>,
    room_id: &str,
    text: String,
    reply_to: Option<String>,
    edit_event_id: Option<String>,
    thread_root: Option<String>,
    mentions: Option<Mentions>,
    attachments: Vec<StagedAttachment>,
    is_encrypted: bool,
) {
    let relates_to = build_relates_to(
        reply_to.as_deref(),
        edit_event_id.as_deref(),
        thread_root.as_deref(),
    );

    if !attachments.is_empty() {
        for (idx, att) in attachments.into_iter().enumerate() {
            match client
                .upload_media(att.bytes, &att.filename, &att.mime, is_encrypted, false)
                .await
            {
                Ok(base_content) => {
                    let caption = if idx == 0 && !text.is_empty() {
                        escape_leading_slash(&text)
                    } else {
                        String::new()
                    };
                    let params = SendMessageParams {
                        room_id: room_id.to_owned(),
                        base_content: Some(base_content),
                        text: caption,
                        relates_to: if idx == 0 { relates_to.clone() } else { None },
                        mentions: if idx == 0 { mentions.clone() } else { None },
                        url_previews: Vec::new(),
                        extra: None,
                    };
                    match client.send_message(params).await {
                        Ok(ev) => {
                            handle.update(move |st, _| {
                                st.chat.apply_local_echo(ev);
                                st.queue_visible_media();
                            });
                        }
                        Err(e) => {
                            let msg = format!("Send media failed: {e}");
                            handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                        }
                    }
                }
                Err(e) => {
                    let msg = format!("Upload failed ({}): {e}", att.filename);
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                }
            }
        }
        return;
    }

    if text.is_empty() {
        return;
    }

    let safe_text = escape_leading_slash(&text);
    let params = SendMessageParams {
        room_id: room_id.to_owned(),
        base_content: None,
        text: safe_text,
        relates_to,
        mentions,
        url_previews: Vec::new(),
        extra: None,
    };
    match client.send_message(params).await {
        Ok(ev) => {
            handle.update(move |st, _| {
                st.chat.apply_local_echo(ev);
            });
        }
        Err(e) => {
            warn!("send_message failed: {e}");
            let msg = format!("Send failed: {e}");
            handle.update(move |st, tx| st.set_toast_tx(msg, tx));
        }
    }
}

pub(crate) fn build_relates_to(
    reply_to: Option<&str>,
    edit_event_id: Option<&str>,
    thread_root: Option<&str>,
) -> Option<RelatesTo> {
    if let Some(edit_id) = edit_event_id {
        return Some(RelatesTo {
            rel_type: Some("m.replace".to_owned()),
            event_id: Some(edit_id.to_owned()),
            is_falling_back: None,
            in_reply_to: None,
        });
    }
    if let Some(root_id) = thread_root {
        return Some(RelatesTo {
            rel_type: Some("m.thread".to_owned()),
            event_id: Some(root_id.to_owned()),
            is_falling_back: Some(reply_to.is_none()),
            in_reply_to: Some(InReplyTo {
                event_id: reply_to.unwrap_or(root_id).to_owned(),
            }),
        });
    }
    if let Some(rep_id) = reply_to {
        return Some(RelatesTo {
            rel_type: None,
            event_id: None,
            is_falling_back: None,
            in_reply_to: Some(InReplyTo {
                event_id: rep_id.to_owned(),
            }),
        });
    }
    None
}

fn escape_leading_slash(text: &str) -> String {
    if !text.starts_with('/') {
        return text.to_owned();
    }
    let allowed = [
        "/me ",
        "/notice ",
        "/plain ",
        "/html ",
        "/rainbow ",
        "/shrug",
        "/tableflip",
        "/unflip",
        "//",
    ];
    if allowed.iter().any(|p| text.starts_with(p)) {
        text.to_owned()
    } else {
        format!("/{text}")
    }
}
