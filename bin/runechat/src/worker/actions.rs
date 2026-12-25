// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::{hydrate_room, media, rooms, send, send_mark_read_all};

use std::sync::Arc;

use chat_ui::{UiAction, UiState};
use gomuks_client::GomuksClient;
use rune::AppHandle;
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tracing::{info, warn};

use crate::audio::{AudioEngine, VoiceRecorder};


pub(super) async fn handle_action(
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
        UiAction::HydrateBubbleRoom { room_id } => {
            rune_notify::remove_group(&room_id);
            hydrate_room(&client, &handle, &room_id).await;
        }
        UiAction::SaveBubbleSettings { settings } => {
            chat_ui::save_bubble_settings_sync(&settings);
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
                    if st.bubbles.expanded_room_id.as_deref() == Some(room_id.as_str()) {
                        st.chat.ensure_room_projected(&room_id);
                        st.bubbles.bump();
                        st.sync_bubble_overlays(false);
                    }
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
        UiAction::CreateSpace { .. }
        | UiAction::SetSpaceChild { .. }
        | UiAction::OpenThread { .. }
        | UiAction::LoadMoreThread { .. }
        | UiAction::SearchMessages { .. }
        | UiAction::LoadMentions
        | UiAction::JoinRoom { .. }
        | UiAction::PreviewRoom { .. }
        | UiAction::CreateRoom { .. }
        | UiAction::LeaveRoom { .. }
        | UiAction::ToggleMute { .. }
        | UiAction::SetRoomName { .. }
        | UiAction::SetRoomTopic { .. }
        | UiAction::SetMembership { .. }
        | UiAction::FetchMemberDetails { .. }
        | UiAction::FetchOwnDevices
        | UiAction::SetDisplayName { .. }
        | UiAction::PauseSync
        | UiAction::ResumeSync
        | UiAction::ResetNetwork => {
            rooms::handle_room_action(action, client, handle).await;
        }
        UiAction::SendMessage { .. }
        | UiAction::ForwardMessage { .. }
        | UiAction::SendPoll { .. }
        | UiAction::VotePoll { .. }
        | UiAction::TogglePinEvent { .. }
        | UiAction::ToggleReaction { .. }
        | UiAction::RedactEvent { .. }
        | UiAction::ResendEvent { .. }
        | UiAction::RerequestSession { .. }
        | UiAction::FetchEvent { .. }
        | UiAction::SetTyping { .. } => {
            send::handle_send_action(action, client, handle).await;
        }
        UiAction::RequestMedia { .. }
        | UiAction::SaveMediaToPath { .. }
        | UiAction::OpenMediaExternally { .. }
        | UiAction::ToggleAudio { .. }
        | UiAction::SeekAudio { .. }
        | UiAction::CycleAudioSpeed
        | UiAction::StopAudio
        | UiAction::StartVoiceRecording
        | UiAction::StopAndSendVoiceRecording { .. }
        | UiAction::CancelVoiceRecording
        | UiAction::SearchGifs { .. }
        | UiAction::StageAttachmentPaths { .. }
        | UiAction::SaveGifFavorites { .. }
        | UiAction::SaveDrafts { .. }
        | UiAction::SaveLayoutPrefs { .. }
        | UiAction::LoadInlineVideo { .. }
        | UiAction::FetchGifPreview { .. }
        | UiAction::SendGif { .. }
        | UiAction::OpenExternalUrl(_) => {
            media::handle_media_action(
                action, client, handle, audio, recorder, media_sem, gif_http,
            )
            .await;
        }
    }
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
