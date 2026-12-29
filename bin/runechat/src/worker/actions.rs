// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::{
    HydratingSet, PendingReadOps, hydrate_room_guarded, media, rooms, send, send_mark_read_all,
    send_set_marked_unread,
};

use std::sync::Arc;

use chat_ui::{UiAction, UiState};
use gomuks_client::GomuksClient;
use rune::AppHandle;
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tracing::{info, warn};

use crate::audio::{AudioEngine, VoiceRecorder};


#[allow(clippy::too_many_arguments)]
pub(super) async fn handle_action(
    action: UiAction,
    client: GomuksClient,
    handle: AppHandle<UiState>,
    audio: AudioEngine,
    recorder: VoiceRecorder,
    media_sem: Arc<Semaphore>,
    gif_http: reqwest::Client,
    hydrating_rooms: HydratingSet,
    pending_read_ops: PendingReadOps,
) {
    match action {
        UiAction::Login {
            homeserver,
            username,
            password,
        } => {
            info!("attempting Matrix login on {homeserver}");
            match client.login(homeserver, username, password).await {
                Ok(()) => match client.get_state().await {
                    Ok(cs) => {
                        handle.update(move |st, _| {
                            st.login_busy = false;
                            st.login_error = None;
                            st.chat.set_client_state(cs);
                        });
                    }
                    Err(e) => {
                        let msg = format!("Login succeeded, but loading state failed: {e}");
                        handle.update(move |st, _| {
                            st.login_busy = false;
                            st.login_error = Some(msg);
                        });
                    }
                },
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
                Ok(()) => match client.get_state().await {
                    Ok(cs) => {
                        handle.update(move |st, _| {
                            st.verify_busy = false;
                            st.verify_error = None;
                            st.chat.set_client_state(cs);
                        });
                    }
                    Err(e) => {
                        let msg = format!("Verification succeeded, but loading state failed: {e}");
                        handle.update(move |st, _| {
                            st.verify_busy = false;
                            st.verify_error = Some(msg);
                        });
                    }
                },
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
            if let Err(e) = client.logout().await {
                warn!("logout failed: {e}");
                let msg = format!("Logout failed: {e}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
            }
        }
        UiAction::SelectRoom {
            room_id,
            needs_hydrate,
        } => {
            rune_notify::remove_group(&room_id);
            if needs_hydrate {
                hydrate_room_guarded(
                    &client,
                    &handle,
                    &hydrating_rooms,
                    &pending_read_ops,
                    &room_id,
                )
                .await;
            }
        }
        UiAction::HydrateBubbleRoom { room_id } => {
            rune_notify::remove_group(&room_id);
            hydrate_room_guarded(
                &client,
                &handle,
                &hydrating_rooms,
                &pending_read_ops,
                &room_id,
            )
            .await;
        }
        UiAction::SaveBubbleSettings { settings } => {
            let _ = tokio::task::spawn_blocking(move || {
                chat_ui::save_bubble_settings_sync(&settings);
            })
            .await;
        }
        UiAction::LoadOlder {
            room_id,
            max_timeline_id,
        } => match client.paginate(&room_id, max_timeline_id, 50).await {
            Ok(resp) => {
                handle.update(move |st, tx| {
                    st.chat.apply_paginate(&room_id, resp);
                    if st.chat.selected_room_id.as_deref() == Some(room_id.as_str()) {
                        st.timeline_prefix_ver = st.timeline_prefix_ver.wrapping_add(1);
                        st.flush_pending_jump(tx);
                    }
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
                &pending_read_ops,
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
            send_set_marked_unread(
                &client,
                &handle,
                &pending_read_ops,
                &room_id,
                unread,
                clear_famedly,
            )
            .await;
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
        | UiAction::ResetNetwork { .. } => {
            rooms::handle_room_action(action, client, handle).await;
        }
        UiAction::SendMessage { .. }
        | UiAction::ForwardMessages { .. }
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
        UiAction::FocusMainWindow => {
            focus_main_window_compositor().await;
        }
        UiAction::RequestMedia { .. }
        | UiAction::SaveMediaToPath { .. }
        | UiAction::SaveMediaBatchToDir { .. }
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
        | UiAction::SaveEmojiPrefs { .. }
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

#[cfg(target_os = "linux")]
static HYPR_LUA_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

#[cfg(target_os = "linux")]
const HYPRCTL_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(800);

#[cfg(target_os = "linux")]
async fn hyprctl_output(args: &[&str]) -> Option<std::process::Output> {
    let mut cmd = tokio::process::Command::new("hyprctl");
    cmd.args(args);
    tokio::time::timeout(HYPRCTL_TIMEOUT, cmd.output())
        .await
        .ok()?
        .ok()
}

/// Raises & focuses this process's main window on compositors whose `xdg_activation_v1`
/// policy ignores activation requests (e.g. Hyprland with `misc:focus_on_activate = false`
/// or when the window lives in a `special:*` scratchpad workspace).
async fn focus_main_window_compositor() {
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
            return;
        }
        let pid = std::process::id();
        let Some(out) = hyprctl_output(&["clients", "-j"]).await else {
            return;
        };
        if !out.status.success() {
            return;
        }
        let Ok(clients) = serde_json::from_slice::<Vec<Value>>(&out.stdout) else {
            return;
        };
        let Some(client) = clients
            .iter()
            .find(|c| c.get("pid").and_then(Value::as_u64) == Some(u64::from(pid)))
        else {
            return;
        };
        let addr = client
            .get("address")
            .and_then(Value::as_str)
            .filter(|a| a.starts_with("0x") && a[2..].chars().all(|c| c.is_ascii_hexdigit()))
            .map(str::to_owned);
        let ws_name = client
            .get("workspace")
            .and_then(|w| w.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();

        // If our window lives inside a Hyprland `special:<name>` workspace that isn't
        // currently visible on the focused monitor, reveal that special workspace first.
        if let Some(special_short) = ws_name.strip_prefix("special:")
            && !special_short.is_empty()
            && special_short
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            let already_visible = hyprctl_output(&["monitors", "-j"])
                .await
                .filter(|m| m.status.success())
                .and_then(|m| serde_json::from_slice::<Vec<Value>>(&m.stdout).ok())
                .is_some_and(|mons| {
                    mons.iter().any(|m| {
                        m.get("focused").and_then(Value::as_bool) == Some(true)
                            && m.get("specialWorkspace")
                                .and_then(|sw| sw.get("name"))
                                .and_then(Value::as_str)
                                == Some(ws_name.as_str())
                    })
                });
            if !already_visible {
                hypr_dispatch_with_fallback(
                    &format!("hl.dsp.workspace.toggle_special(\"{special_short}\")"),
                    &["togglespecialworkspace", special_short],
                )
                .await;
            }
        }

        if let Some(addr) = addr {
            let target = format!("address:{addr}");
            hypr_dispatch_with_fallback(
                &format!("hl.dsp.focus({{ window = \"{target}\" }})"),
                &["focuswindow", &target],
            )
            .await;
        }
    }
}

#[cfg(target_os = "linux")]
async fn hypr_dispatch_with_fallback(lua_cmd: &str, legacy_args: &[&str]) {
    use std::sync::atomic::Ordering;
    let mode = HYPR_LUA_MODE.load(Ordering::Relaxed);
    if mode != 2 {
        let lua_ok = hyprctl_output(&["dispatch", lua_cmd])
            .await
            .is_some_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "ok");
        if lua_ok {
            HYPR_LUA_MODE.store(1, Ordering::Relaxed);
            return;
        }
        HYPR_LUA_MODE.store(2, Ordering::Relaxed);
    }
    let mut args = Vec::with_capacity(legacy_args.len() + 1);
    args.push("dispatch");
    args.extend_from_slice(legacy_args);
    let _ = hyprctl_output(&args).await;
}
