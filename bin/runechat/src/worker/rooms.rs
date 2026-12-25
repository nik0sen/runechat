// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE


use std::time::{SystemTime, UNIX_EPOCH};

use chat_ui::{ActiveModal, UiAction, UiState};
use gomuks_client::{
    CreateRoomParams, GomuksClient,
};
use rune::AppHandle;
use serde_json::{Value, json};
use tracing::warn;



pub(super) async fn handle_room_action(
    action: UiAction,
    client: GomuksClient,
    handle: AppHandle<UiState>,
) {
    match action {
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
                    st.prune_left_bubble_rooms(std::slice::from_ref(&room_id));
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
                        st.sync_bubble_overlays(false);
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
        UiAction::PauseSync => match client.pause_sync().await {
            Ok(()) => {
                handle.update(|st, tx| st.set_toast_tx("Sync paused", tx));
            }
            Err(e) => {
                warn!("pause_sync failed: {e}");
                let msg = format!("Failed to pause sync: {e}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
            }
        },
        UiAction::ResumeSync => match client.resume_sync().await {
            Ok(()) => {
                handle.update(|st, tx| st.set_toast_tx("Sync resumed", tx));
            }
            Err(e) => {
                warn!("resume_sync failed: {e}");
                let msg = format!("Failed to resume sync: {e}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
            }
        },
        UiAction::ResetNetwork { silent } => match client.reset_network_connections().await {
            Ok(()) => {
                if !silent {
                    handle.update(|st, tx| st.set_toast_tx("Network connections reset", tx));
                }
            }
            Err(e) => {
                warn!("reset_network_connections failed: {e}");
                if !silent {
                    let msg = format!("Network reset failed: {e}");
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                }
            }
        },
        _ => {}
    }
}
