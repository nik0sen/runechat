// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::sync::Arc;

use chat_state::StagedAttachment;
use chat_ui::{UiAction, UiState};
use gomuks_client::{
    GomuksClient, InReplyTo, Mentions, RelatesTo,
    SendMessageParams,
};
use rune::AppHandle;
use serde_json::{Value, json};
use tracing::{debug, warn};



pub(super) async fn handle_send_action(
    action: UiAction,
    client: GomuksClient,
    handle: AppHandle<UiState>,
) {
    match action {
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
                match client
                    .download_media_with_keys(mxc, enc, false, keys.as_ref())
                    .await
                {
                    Ok(bytes) => match client
                        .upload_media(bytes, &fname, &mime, is_enc_target, orig.is_voice_message())
                        .await
                    {
                        Ok(base_content) => {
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
                            match client.send_message(params).await {
                                Ok(ev) => {
                                    handle.update(move |st, _| st.chat.apply_local_echo(ev));
                                }
                                Err(e) => {
                                    let msg = format!("Forward failed: {e}");
                                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                                }
                            }
                            return;
                        }
                        Err(e) => {
                            let msg = format!("Forward media upload failed: {e}");
                            handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                            return;
                        }
                    },
                    Err(e) => {
                        let msg = format!("Forward media download failed: {e}");
                        handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                        return;
                    }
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
                match client.send_message(params).await {
                    Ok(ev) => {
                        handle.update(move |st, _| st.chat.apply_local_echo(ev));
                    }
                    Err(e) => {
                        let msg = format!("Forward failed: {e}");
                        handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                    }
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
        _ => {}
    }
}

pub(super) async fn is_room_encrypted(handle: &AppHandle<UiState>, room_id: &str) -> bool {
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
        const MAX_CONCURRENT_UPLOADS: usize = 3;
        let total = attachments.len();
        let sem = Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_UPLOADS));
        let mut uploads = tokio::task::JoinSet::new();

        for (idx, att) in attachments.into_iter().enumerate() {
            let sem_c = Arc::clone(&sem);
            let client_c = client.clone();
            uploads.spawn(async move {
                let _permit = sem_c.acquire_owned().await.ok();
                let fname = att.filename.clone();
                let res = client_c
                    .upload_media(att.bytes, &att.filename, &att.mime, is_encrypted, false)
                    .await;
                (idx, fname, res)
            });
        }

        let mut ordered: Vec<Option<(String, Value)>> = vec![None; total];
        while let Some(joined) = uploads.join_next().await {
            match joined {
                Ok((idx, fname, Ok(base_content))) => {
                    if idx < ordered.len() {
                        ordered[idx] = Some((fname, base_content));
                    }
                }
                Ok((_idx, fname, Err(e))) => {
                    let msg = format!("Upload failed ({fname}): {e}");
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                }
                Err(e) => {
                    warn!("upload task join error: {e}");
                }
            }
        }

        let uploaded: Vec<(String, Value)> = ordered.into_iter().flatten().collect();
        if uploaded.is_empty() {
            if !text.is_empty() {
                let rid_restore = room_id.to_owned();
                let text_restore = text.clone();
                handle.update(move |st, tx| {
                    if st.chat.selected_room_id.as_deref() == Some(rid_restore.as_str())
                        && st.composer_edit.text.trim().is_empty()
                    {
                        st.composer_edit.replace_text(text_restore);
                    }
                    st.set_toast_tx("Upload failed — message restored", tx);
                });
            }
            return;
        }

        let last_idx = uploaded.len() - 1;
        let mut any_sent = false;
        let mut caption_delivered = false;
        for (send_idx, (_fname, base_content)) in uploaded.into_iter().enumerate() {
            let is_first = send_idx == 0;
            let is_last = send_idx == last_idx;
            let item_relates = build_relates_to(
                if is_first { reply_to.as_deref() } else { None },
                None,
                thread_root.as_deref(),
            );
            let caption = if is_last && !text.is_empty() {
                escape_leading_slash(&text)
            } else {
                String::new()
            };
            let item_mentions = if is_last && !text.is_empty() {
                mentions.clone()
            } else {
                None
            };
            let params = SendMessageParams {
                room_id: room_id.to_owned(),
                base_content: Some(base_content),
                text: caption,
                relates_to: item_relates,
                mentions: item_mentions,
                url_previews: Vec::new(),
                extra: None,
            };
            match client.send_message(params).await {
                Ok(ev) => {
                    any_sent = true;
                    if is_last {
                        caption_delivered = true;
                    }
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

        // If the final attachment failed to send after earlier ones already landed,
        // deliver the accompanying text as a trailing message so it is never lost.
        if !caption_delivered && !text.is_empty() {
            if any_sent {
                let fallback_relates = build_relates_to(None, None, thread_root.as_deref());
                let params = SendMessageParams {
                    room_id: room_id.to_owned(),
                    base_content: None,
                    text: escape_leading_slash(&text),
                    relates_to: fallback_relates,
                    mentions,
                    url_previews: Vec::new(),
                    extra: None,
                };
                match client.send_message(params).await {
                    Ok(ev) => {
                        handle.update(move |st, _| st.chat.apply_local_echo(ev));
                    }
                    Err(e) => {
                        let msg = format!("Send message failed: {e}");
                        handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                    }
                }
            } else {
                let rid_restore = room_id.to_owned();
                let text_restore = text.clone();
                handle.update(move |st, tx| {
                    if st.chat.selected_room_id.as_deref() == Some(rid_restore.as_str())
                        && st.composer_edit.text.trim().is_empty()
                    {
                        st.composer_edit.replace_text(text_restore);
                    }
                    st.set_toast_tx("Send failed — message restored", tx);
                });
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
