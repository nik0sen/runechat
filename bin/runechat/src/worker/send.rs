// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::sync::Arc;

use chat_state::StagedAttachment;
use chat_ui::{UiAction, UiState};
use gomuks_client::{
    GomuksClient, InReplyTo, MatrixEvent, Mentions, RelatesTo, SendMessageParams,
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
        UiAction::ForwardMessages {
            from_room_id,
            event_ids,
            to_room_id,
            to_room_name,
        } => {
            forward_messages_flow(
                &client,
                &handle,
                &from_room_id,
                event_ids,
                &to_room_id,
                &to_room_name,
            )
            .await;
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


async fn forward_messages_flow(
    client: &GomuksClient,
    handle: &AppHandle<UiState>,
    from_room_id: &str,
    event_ids: Vec<String>,
    to_room_id: &str,
    to_room_name: &str,
) {
    if event_ids.is_empty() {
        return;
    }
    const MAX_CONCURRENT_FORWARD_PREP: usize = 3;
    const MAX_PRECACHE_IMAGE_BYTES: usize = 20 * 1024 * 1024;

    enum PreparedForward {
        Media {
            base_content: Value,
            caption: String,
            preview_bytes: Option<Vec<u8>>,
        },
        Text(String),
    }

    let total = event_ids.len();
    let is_enc_target = is_room_encrypted(handle, to_room_id).await;
    let sem = Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_FORWARD_PREP));
    let mut prep_set = tokio::task::JoinSet::new();

    for (idx, eid) in event_ids.into_iter().enumerate() {
        let sem_c = Arc::clone(&sem);
        let client_c = client.clone();
        let from_rid = from_room_id.to_owned();
        prep_set.spawn(async move {
            let _permit = sem_c.acquire_owned().await.ok();
            let orig = match client_c.get_event(&from_rid, &eid).await {
                Ok(ev) => ev,
                Err(e) => return (idx, Err(format!("Could not load message: {e}"))),
            };
            if orig.is_redacted() {
                return (idx, Err("Message was deleted".to_owned()));
            }
            if let Some((mxc, enc)) = orig.media_mxc() {
                let keys = orig.media_file_keys();
                let fname = orig.media_filename().unwrap_or("attachment.bin").to_owned();
                let mime = orig
                    .media_mimetype()
                    .unwrap_or("application/octet-stream")
                    .to_owned();
                let bytes = match client_c
                    .download_media_with_keys(mxc, enc, false, keys.as_ref())
                    .await
                {
                    Ok(b) => b,
                    Err(e) => return (idx, Err(format!("Media download failed: {e}"))),
                };
                let preview_bytes = if mime.starts_with("image/")
                    && bytes.len() <= MAX_PRECACHE_IMAGE_BYTES
                {
                    Some(bytes.clone())
                } else {
                    None
                };
                match client_c
                    .upload_media(bytes, &fname, &mime, is_enc_target, orig.is_voice_message())
                    .await
                {
                    Ok(base_content) => {
                        let caption = orig
                            .media_caption()
                            .map(|c| chat_state::strip_forwarded_prefix(c).trim().to_owned())
                            .unwrap_or_default();
                        return (
                            idx,
                            Ok(PreparedForward::Media {
                                base_content,
                                caption,
                                preview_bytes,
                            }),
                        );
                    }
                    Err(e) => return (idx, Err(format!("Media upload failed: {e}"))),
                }
            }

            if let Some(poll) = orig.poll_start_info() {
                let opts = poll
                    .answers
                    .iter()
                    .enumerate()
                    .map(|(i, a)| format!("{}. {}", i + 1, a.text))
                    .collect::<Vec<_>>()
                    .join("\n");
                let text = if opts.is_empty() {
                    poll.question
                } else {
                    format!("{}\n{opts}", poll.question)
                };
                return (idx, Ok(PreparedForward::Text(format!("↷ Forwarded\n\n{text}"))));
            }

            if let Some(loc) = orig.location_info() {
                let text = if loc.description.trim().is_empty() {
                    loc.geo_uri
                } else {
                    format!("{} ({})", loc.description.trim(), loc.geo_uri)
                };
                return (idx, Ok(PreparedForward::Text(format!("↷ Forwarded\n\n{text}"))));
            }

            let raw_body = orig.body();
            let no_reply = chat_state::strip_plain_reply_fallback(
                raw_body,
                orig.reply_to_event_id().is_some(),
            );
            let clean = chat_state::strip_forwarded_prefix(no_reply).trim();
            if clean.is_empty() {
                return (idx, Err("Empty message".to_owned()));
            }
            (idx, Ok(PreparedForward::Text(format!("↷ Forwarded\n\n{clean}"))))
        });
    }

    let mut prepared: Vec<Option<PreparedForward>> = (0..total).map(|_| None).collect();
    let mut failed_count = 0usize;
    let mut first_err: Option<String> = None;

    while let Some(joined) = prep_set.join_next().await {
        match joined {
            Ok((idx, Ok(item))) => {
                if idx < prepared.len() {
                    prepared[idx] = Some(item);
                }
            }
            Ok((_idx, Err(err))) => {
                failed_count += 1;
                if first_err.is_none() {
                    first_err = Some(err);
                }
            }
            Err(e) => {
                failed_count += 1;
                warn!("forward prep task join error: {e}");
            }
        }
    }

    let mut precache_images: Vec<(String, Vec<u8>)> = Vec::new();
    let mut echoes: Vec<MatrixEvent> = Vec::with_capacity(total);
    let mut sent_count = 0usize;

    for item in prepared.into_iter().flatten() {
        let params = match item {
            PreparedForward::Media {
                base_content,
                caption,
                preview_bytes,
            } => {
                if let Some(bytes) = preview_bytes
                    && let Some(mxc) = extract_uploaded_mxc(&base_content)
                {
                    precache_images.push((mxc.to_owned(), bytes));
                }
                SendMessageParams {
                    room_id: to_room_id.to_owned(),
                    base_content: Some(base_content),
                    text: caption,
                    relates_to: None,
                    mentions: None,
                    url_previews: Vec::new(),
                    extra: None,
                }
            }
            PreparedForward::Text(body) => SendMessageParams {
                room_id: to_room_id.to_owned(),
                base_content: None,
                text: body,
                relates_to: None,
                mentions: None,
                url_previews: Vec::new(),
                extra: None,
            },
        };
        match client.send_message(params).await {
            Ok(ev) => {
                sent_count += 1;
                echoes.push(ev);
            }
            Err(e) => {
                failed_count += 1;
                if first_err.is_none() {
                    first_err = Some(e.to_string());
                }
            }
        }
    }

    let rid_target = to_room_id.to_owned();
    let toast_msg = if sent_count == 0 {
        format!(
            "Forward failed: {}",
            first_err.unwrap_or_else(|| "could not send".to_owned())
        )
    } else if failed_count > 0 {
        format!("Forwarded {sent_count} of {total} items to {to_room_name} ({failed_count} failed)")
    } else if sent_count == 1 {
        format!("Forwarded to {to_room_name}")
    } else {
        format!("Forwarded {sent_count} items to {to_room_name}")
    };

    handle.update(move |st, tx| {
        for (mxc, bytes) in precache_images {
            let key = UiState::media_cache_key(&mxc, false);
            if !st.loaded_images.contains_key(&key) {
                st.store_decoded_image(key, bytes, false);
            }
        }
        if !echoes.is_empty() {
            let is_selected = st.chat.selected_room_id.as_deref() == Some(rid_target.as_str());
            let prev_len = if is_selected {
                st.chat
                    .rooms
                    .get(&rid_target)
                    .map(|r| r.projected.len())
                    .unwrap_or(0)
            } else {
                0
            };
            st.chat.apply_local_echo_batch(echoes);
            st.queue_visible_media();
            if is_selected && !st.scrolled_up {
                let new_len = st
                    .chat
                    .rooms
                    .get(&rid_target)
                    .map(|r| r.projected.len())
                    .unwrap_or(0);
                tx.scroll_to_bottom("chat-scroll");
                if new_len > prev_len {
                    tx.grow_visible_tail("chat-rows");
                }
            }
        }
        st.set_toast_tx(toast_msg, tx);
    });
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
        const MAX_PRECACHE_IMAGE_BYTES: usize = 20 * 1024 * 1024;
        let total = attachments.len();
        let batch_id = start_upload_batch_ui(handle, room_id, total).await;
        let sem = Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_UPLOADS));
        let mut uploads = tokio::task::JoinSet::new();

        for (idx, att) in attachments.into_iter().enumerate() {
            let sem_c = Arc::clone(&sem);
            let client_c = client.clone();
            uploads.spawn(async move {
                let _permit = sem_c.acquire_owned().await.ok();
                let fname = att.filename.clone();
                let preview_bytes = if att.mime.starts_with("image/")
                    && att.bytes.len() <= MAX_PRECACHE_IMAGE_BYTES
                {
                    Some(att.bytes.clone())
                } else {
                    None
                };
                let res = client_c
                    .upload_media(att.bytes, &att.filename, &att.mime, is_encrypted, false)
                    .await;
                (idx, fname, preview_bytes, res)
            });
        }

        struct UploadedAttachment {
            base_content: Value,
            preview_bytes: Option<Vec<u8>>,
        }

        let mut ordered: Vec<Option<UploadedAttachment>> = (0..total).map(|_| None).collect();
        while let Some(joined) = uploads.join_next().await {
            if let Some(bid) = batch_id {
                handle.update(move |st, _| st.advance_upload_batch(bid));
            }
            match joined {
                Ok((idx, _fname, preview_bytes, Ok(base_content))) => {
                    if idx < ordered.len() {
                        ordered[idx] = Some(UploadedAttachment {
                            base_content,
                            preview_bytes,
                        });
                    }
                }
                Ok((_idx, fname, _, Err(e))) => {
                    let msg = format!("Upload failed ({fname}): {e}");
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                }
                Err(e) => {
                    warn!("upload task join error: {e}");
                }
            }
        }

        let mut uploaded: Vec<UploadedAttachment> = ordered.into_iter().flatten().collect();
        if uploaded.is_empty() {
            if let Some(bid) = batch_id {
                handle.update(move |st, _| st.finish_upload_batch(bid));
            }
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

        if let Some(bid) = batch_id {
            handle.update(move |st, _| st.mark_upload_batch_sending(bid));
        }

        // Pre-seed newly uploaded local images into the decoded cache so outgoing single photos
        // and MediaAlbums paint at full resolution on Frame 1 with zero spinner/re-download flash.
        let mut precache_images: Vec<(String, Vec<u8>)> = Vec::new();
        for item in &mut uploaded {
            if let Some(mxc) = extract_uploaded_mxc(&item.base_content).map(str::to_owned)
                && let Some(bytes) = item.preview_bytes.take()
            {
                precache_images.push((mxc, bytes));
            }
        }

        let last_idx = uploaded.len() - 1;
        let mut echoes: Vec<MatrixEvent> = Vec::with_capacity(uploaded.len());
        let mut any_sent = false;
        let mut caption_delivered = false;
        for (send_idx, item) in uploaded.into_iter().enumerate() {
            let base_content = item.base_content;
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
                    echoes.push(ev);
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
                        echoes.push(ev);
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
                    if let Some(bid) = batch_id {
                        st.finish_upload_batch(bid);
                    }
                    if st.chat.selected_room_id.as_deref() == Some(rid_restore.as_str())
                        && st.composer_edit.text.trim().is_empty()
                    {
                        st.composer_edit.replace_text(text_restore);
                    }
                    st.set_toast_tx("Send failed — message restored", tx);
                });
                return;
            }
        }

        let rid_done = room_id.to_owned();
        handle.update(move |st, tx| {
            if let Some(bid) = batch_id {
                st.finish_upload_batch(bid);
            }
            for (mxc, bytes) in precache_images {
                let key = UiState::media_cache_key(&mxc, false);
                if !st.loaded_images.contains_key(&key) {
                    st.store_decoded_image(key, bytes, false);
                }
            }
            let is_selected = st.chat.selected_room_id.as_deref() == Some(rid_done.as_str());
            let prev_len = if is_selected {
                st.chat
                    .rooms
                    .get(&rid_done)
                    .map(|r| r.projected.len())
                    .unwrap_or(0)
            } else {
                0
            };
            st.chat.apply_local_echo_batch(echoes);
            st.queue_visible_media();
            if is_selected {
                let new_len = st
                    .chat
                    .rooms
                    .get(&rid_done)
                    .map(|r| r.projected.len())
                    .unwrap_or(0);
                if !st.scrolled_up {
                    tx.scroll_to_bottom("chat-scroll");
                    if new_len > prev_len {
                        tx.grow_visible_tail("chat-rows");
                    }
                }
            }
            if st.bubbles.expanded_room_id.as_deref() == Some(rid_done.as_str()) {
                st.bubbles.scroll_bottom_gen = st.bubbles.scroll_bottom_gen.wrapping_add(1);
                st.bubbles.bump();
                st.sync_bubble_overlays(false);
            }
        });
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

async fn start_upload_batch_ui(
    handle: &AppHandle<UiState>,
    room_id: &str,
    total: usize,
) -> Option<u64> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let rid = room_id.to_owned();
    let tx_slot = Arc::new(std::sync::Mutex::new(Some(tx)));
    handle.update(move |st, _| {
        let id = st.start_upload_batch(rid, total);
        if let Ok(mut g) = tx_slot.lock()
            && let Some(sender) = g.take()
        {
            let _ = sender.send(id);
        }
    });
    rx.await.ok()
}

fn extract_uploaded_mxc(base_content: &Value) -> Option<&str> {
    base_content
        .get("file")
        .and_then(|f| f.get("url"))
        .and_then(Value::as_str)
        .or_else(|| base_content.get("url").and_then(Value::as_str))
        .filter(|u| u.starts_with("mxc://"))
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
