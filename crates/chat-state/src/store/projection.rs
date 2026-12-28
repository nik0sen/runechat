// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use gomuks_client::{LocationInfo, MatrixEvent};
use serde_json::Value;

use super::{RoomState, truncate_preview};
use crate::bridge::BridgeKind;
use crate::html::{
    is_big_emoji_text, matrix_html_to_markdown, parse_bridge_call_notice, strip_forwarded_prefix,
    strip_plain_reply_fallback,
};
use crate::model::*;

fn is_event_displayed_in_timeline(ev: &MatrixEvent) -> bool {
    let et = ev.effective_type();
    if matches!(
        et,
        "m.reaction"
            | "m.room.redaction"
            | "org.matrix.msc3381.poll.response"
            | "m.poll.response"
            | "org.matrix.msc3381.poll.end"
            | "m.poll.end"
    ) {
        return false;
    }
    if ev.relation_type.as_deref() == Some("m.replace") {
        return false;
    }
    matches!(
        et,
        "m.room.message"
            | "m.sticker"
            | "org.matrix.msc3381.poll.start"
            | "m.poll.start"
            | "m.room.encrypted"
            | "m.room.name"
            | "m.room.topic"
            | "m.room.tombstone"
    )
}

impl RoomState {
    pub fn rebuild_projection(&mut self, own_user_id: &str) {
        self.sort_and_dedup_timeline();

        // Precompute thread reply counts & poll responses across all known events in the room
        let mut thread_counts: HashMap<String, usize> = HashMap::new();
        // poll_id -> (sender_user_id -> (timestamp, Vec<answer_id>))
        let mut poll_votes: HashMap<String, HashMap<String, (i64, Vec<String>)>> = HashMap::new();
        let mut poll_ended: HashSet<String> = HashSet::new();

        for ev in self.events_by_rowid.values() {
            if ev.is_redacted() {
                continue;
            }
            let et = ev.effective_type();
            if ev.relation_type.as_deref() != Some("m.replace")
                && et == "m.room.message"
                && let Some(root_id) = ev.thread_root()
            {
                *thread_counts.entry(root_id.to_owned()).or_insert(0) += 1;
            }
            if et == "org.matrix.msc3381.poll.response" || et == "m.poll.response" {
                if let Some((poll_id, answers)) = ev.poll_response_info() {
                    let entry = poll_votes
                        .entry(poll_id.to_owned())
                        .or_default()
                        .entry(ev.sender.clone())
                        .or_insert((i64::MIN, Vec::new()));
                    if ev.timestamp >= entry.0 {
                        *entry = (ev.timestamp, answers);
                    }
                }
            } else if (et == "org.matrix.msc3381.poll.end" || et == "m.poll.end")
                && let Some(poll_id) = ev.relates_to.as_deref().or_else(|| {
                    ev.effective_content()
                        .get("m.relates_to")
                        .and_then(|r| r.get("event_id"))
                        .and_then(Value::as_str)
                })
            {
                poll_ended.insert(poll_id.to_owned());
            }
        }

        // Single pass over timeline_order: record chronological positions and map every event
        // (including skipped relations like reactions/edits/redactions) to the latest displayed
        // event at or before it so read receipts on skipped events never silently vanish.
        let mut timeline_pos: HashMap<&str, usize> = HashMap::with_capacity(self.timeline_order.len());
        let mut effective_display_id: HashMap<&str, &str> =
            HashMap::with_capacity(self.timeline_order.len());
        let mut last_displayed_id: Option<&str> = None;
        for (pos, &(_, eid)) in self.timeline_order.iter().enumerate() {
            let Some(ev) = self.events_by_rowid.get(&eid) else {
                continue;
            };
            if !ev.event_id.is_empty() {
                timeline_pos.insert(ev.event_id.as_str(), pos);
            }
            if is_event_displayed_in_timeline(ev) {
                last_displayed_id = Some(ev.event_id.as_str());
            }
            if !ev.event_id.is_empty()
                && let Some(disp_id) = last_displayed_id
            {
                effective_display_id.insert(ev.event_id.as_str(), disp_id);
            }
        }

        // Compute latest human read receipt event_id per other user (excluding bridge bots,
        // whose `m.read` receipts represent bridge delivery rather than human read status).
        let mut latest_receipt_per_user: HashMap<String, (Option<usize>, i64, String)> =
            HashMap::new();
        for (ev_id, recs) in &self.receipts {
            let ev_pos = timeline_pos.get(ev_id.as_str()).copied();
            for r in recs {
                if r.user_id == own_user_id
                    || BridgeKind::is_bridge_bot_mxid(&r.user_id, self.bridge_bot_user_id.as_deref())
                {
                    continue;
                }
                if !matches!(r.receipt_type.as_str(), "" | "m.read") {
                    continue;
                }
                if !matches!(r.thread_id.as_str(), "" | "main") && ev_pos.is_none() {
                    continue;
                }
                let entry = latest_receipt_per_user
                    .entry(r.user_id.clone())
                    .or_insert((None, i64::MIN, String::new()));
                let is_newer = match (ev_pos, entry.0) {
                    (Some(np), Some(ep)) => (np, r.timestamp) > (ep, entry.1),
                    (Some(_), None) => {
                        entry.1 == i64::MIN || r.timestamp == 0 || r.timestamp >= entry.1
                    }
                    (None, Some(_)) => r.timestamp > 0 && entry.1 > 0 && r.timestamp > entry.1,
                    (None, None) => r.timestamp > entry.1,
                };
                if is_newer {
                    *entry = (ev_pos, r.timestamp, ev_id.clone());
                }
            }
        }
        // Per-other-human highest timeline position reached (via either `m.read` or sending a message),
        // used to mark own messages as seen (`✓✓`) even after subsequent messages move the cursor.
        let mut other_human_watermark: HashMap<String, usize> = HashMap::new();
        for (pos, &(_, eid)) in self.timeline_order.iter().enumerate() {
            if let Some(ev) = self.events_by_rowid.get(&eid)
                && !ev.sender.is_empty()
                && ev.sender != own_user_id
                && !BridgeKind::is_bridge_bot_mxid(&ev.sender, self.bridge_bot_user_id.as_deref())
            {
                let entry = other_human_watermark.entry(ev.sender.clone()).or_insert(pos);
                if pos > *entry {
                    *entry = pos;
                }
            }
        }
        for (uid, &(ev_pos, _, _)) in &latest_receipt_per_user {
            if let Some(pos) = ev_pos {
                let entry = other_human_watermark.entry(uid.clone()).or_insert(pos);
                if pos > *entry {
                    *entry = pos;
                }
            }
        }
        let mut sorted_watermarks: Vec<(String, String, usize)> = other_human_watermark
            .into_iter()
            .map(|(uid, pos)| {
                let name = self.resolve_member_name(&uid);
                (uid, name, pos)
            })
            .collect();
        sorted_watermarks.sort_by(|a, b| a.0.cmp(&b.0));

        let mut receipts_by_event: HashMap<String, Vec<ReadReceiptBadge>> = HashMap::new();
        for (uid, (_, _, raw_ev_id)) in latest_receipt_per_user {
            let target_ev_id = effective_display_id
                .get(raw_ev_id.as_str())
                .copied()
                .unwrap_or(raw_ev_id.as_str())
                .to_owned();
            receipts_by_event
                .entry(target_ev_id)
                .or_default()
                .push(ReadReceiptBadge {
                    display_name: self.resolve_member_name(&uid),
                    avatar_mxc: self.resolve_member_avatar(&uid),
                    user_id: uid,
                });
        }
        for list in receipts_by_event.values_mut() {
            list.sort_by(|a, b| a.user_id.cmp(&b.user_id));
        }

        let pinned_set: HashSet<&str> = self.pinned_event_ids.iter().map(String::as_str).collect();
        let fully_read = self
            .unread_divider_event_id
            .as_deref()
            .or(self.fully_read_event_id.as_deref());
        let today = chrono::Local::now().date_naive();

        let mut out = Vec::with_capacity(self.timeline_order.len());
        let mut prev_sender: Option<String> = None;
        let mut prev_ts: i64 = 0;
        let mut prev_date = String::new();
        let mut prev_was_fully_read = false;

        for (tl_pos, &(tid, eid)) in self.timeline_order.iter().enumerate() {
            let Some(ev) = self.events_by_rowid.get(&eid) else {
                continue;
            };
            if !is_event_displayed_in_timeline(ev) {
                continue;
            }

            let mut msg = self.project_single_event(
                ev,
                tid,
                own_user_id,
                &thread_counts,
                &poll_votes,
                &poll_ended,
                &receipts_by_event,
                &pinned_set,
                prev_sender.as_deref(),
                prev_ts,
                &prev_date,
                today,
            );
            if msg.is_own {
                let seen: Vec<String> = sorted_watermarks
                    .iter()
                    .filter(|(_, _, wm_pos)| *wm_pos >= tl_pos)
                    .map(|(_, name, _)| name.clone())
                    .collect();
                if !seen.is_empty() {
                    let mut h = DefaultHasher::new();
                    msg.revision.hash(&mut h);
                    seen.hash(&mut h);
                    msg.revision = h.finish();
                    msg.seen_by_others = seen;
                }
            }
            if prev_was_fully_read && !msg.is_own {
                msg.unread_marker_above = true;
                msg.grouped_with_prev = false;
                // Re-mix revision so timeline memo invalidates when divider state flips
                msg.revision = msg.revision.wrapping_mul(0x100000001b3) ^ 0x9e37_79b9_7f4a_7c15;
                prev_was_fully_read = false;
            }
            if fully_read == Some(msg.event_id.as_str()) {
                prev_was_fully_read = true;
            }
            prev_date = msg.date_label.clone();
            if matches!(msg.kind, MessageKind::StateSummary | MessageKind::CallNotice) {
                prev_sender = None;
            } else {
                prev_sender = Some(msg.sender.clone());
                prev_ts = msg.timestamp;
            }
            out.push(msg);
        }

        collapse_media_bundles(&mut out);

        // Mark only the trailing message of each own burst (or before a read-state transition)
        // to display the bottom-right `✓`/`✓✓` status indicator without per-line clutter.
        for i in 0..out.len() {
            if !out[i].is_own
                || out[i].is_pending
                || out[i].send_error.is_some()
                || matches!(
                    out[i].kind,
                    MessageKind::Redacted | MessageKind::StateSummary | MessageKind::CallNotice
                )
            {
                continue;
            }
            let cur_seen = !out[i].seen_by_others.is_empty();
            let next_same_own_burst = out.get(i + 1).is_some_and(|next| {
                next.is_own
                    && !next.is_pending
                    && next.send_error.is_none()
                    && !matches!(
                        next.kind,
                        MessageKind::Redacted | MessageKind::StateSummary | MessageKind::CallNotice
                    )
                    && !next.show_date_divider
                    && (!next.seen_by_others.is_empty() == cur_seen)
            });
            if !next_same_own_burst {
                out[i].show_own_receipt = true;
                out[i].revision = out[i].revision.wrapping_mul(0x100000001b3) ^ 0x517c_c1b7_2722_0a95;
            }
        }

        let prefix_mutated = out.len() < self.projected.len()
            || self
                .projected
                .iter()
                .zip(out.iter())
                .any(|(old, new)| old.row_key != new.row_key);
        if prefix_mutated {
            self.prefix_revision = self.prefix_revision.wrapping_add(1);
        }

        self.non_state_indices = out
            .iter()
            .enumerate()
            .filter_map(|(idx, m)| (!matches!(m.kind, MessageKind::StateSummary)).then_some(idx))
            .collect();
        self.projected = out;
        self.projection_dirty = false;
        self.timeline_revision = self.timeline_revision.wrapping_add(1);
    }

    /// Returns the highest index in `self.projected` that any other human participant
    /// (excluding `own_user_id` and bridge bots) has read up to — including via their own
    /// subsequent replies or read receipts on skipped relations. Used by compact views
    /// (e.g. PiP bubble cards) so ✓✓ stays lit on all own messages at or before the watermark.
    pub fn max_other_read_projected_index(&self, own_user_id: &str) -> Option<usize> {
        let mut max_proj: Option<usize> = None;
        let mut event_to_proj: HashMap<&str, usize> = HashMap::with_capacity(self.projected.len());
        for (idx, msg) in self.projected.iter().enumerate() {
            event_to_proj.insert(msg.event_id.as_str(), idx);
            for item in &msg.bundle_items {
                event_to_proj.insert(item.event_id.as_str(), idx);
            }
            if msg.sender != own_user_id
                && !BridgeKind::is_bridge_bot_mxid(&msg.sender, self.bridge_bot_user_id.as_deref())
            {
                max_proj = Some(max_proj.map_or(idx, |m| m.max(idx)));
            }
        }
        // Map skipped timeline events to their preceding projected index too.
        let mut last_proj: Option<usize> = None;
        let mut timeline_to_proj: HashMap<&str, usize> =
            HashMap::with_capacity(self.timeline_order.len());
        for &(_, eid) in &self.timeline_order {
            if let Some(ev) = self.events_by_rowid.get(&eid) {
                if let Some(&pidx) = event_to_proj.get(ev.event_id.as_str()) {
                    last_proj = Some(pidx);
                }
                if let Some(lp) = last_proj {
                    timeline_to_proj.insert(ev.event_id.as_str(), lp);
                }
            }
        }
        for (ev_id, recs) in &self.receipts {
            let has_other_human = recs.iter().any(|r| {
                r.user_id != own_user_id
                    && !BridgeKind::is_bridge_bot_mxid(
                        &r.user_id,
                        self.bridge_bot_user_id.as_deref(),
                    )
                    && matches!(r.receipt_type.as_str(), "" | "m.read")
            });
            if has_other_human
                && let Some(&pidx) = timeline_to_proj
                    .get(ev_id.as_str())
                    .or_else(|| event_to_proj.get(ev_id.as_str()))
            {
                max_proj = Some(max_proj.map_or(pidx, |m| m.max(pidx)));
            }
        }
        max_proj
    }

    #[allow(clippy::too_many_arguments)]
    pub fn project_single_event(
        &self,
        ev: &MatrixEvent,
        tid: i64,
        own_user_id: &str,
        thread_counts: &HashMap<String, usize>,
        poll_votes: &HashMap<String, HashMap<String, (i64, Vec<String>)>>,
        poll_ended: &HashSet<String>,
        receipts_by_event: &HashMap<String, Vec<ReadReceiptBadge>>,
        pinned_set: &HashSet<&str>,
        prev_sender: Option<&str>,
        prev_ts: i64,
        prev_date: &str,
        today: chrono::NaiveDate,
    ) -> TimelineMessage {
        let edit_ev = ev
            .last_edit_rowid
            .and_then(|r| self.events_by_rowid.get(&r));
        let display_ev = edit_ev.unwrap_or(ev);
        let is_edited = edit_ev.is_some();

        let beeper = ev.beeper_profile();
        let sender_name = beeper
            .as_ref()
            .and_then(|b| b.displayname.clone())
            .unwrap_or_else(|| self.resolve_member_name(&ev.sender));
        let sender_avatar = beeper
            .and_then(|b| b.avatar_url)
            .or_else(|| self.resolve_member_avatar(&ev.sender));

        let has_reply_rel = ev.reply_to_event_id().is_some();
        let mut is_forwarded = ev.is_forwarded() || display_ev.is_forwarded();
        let mut has_spoiler = false;
        let mut location: Option<LocationInfo> = None;
        let mut poll: Option<PollProjection> = None;

        let et = display_ev.effective_type();
        let (kind, body, markdown_body) = if ev.is_redacted() {
            (
                MessageKind::Redacted,
                "Message deleted".to_owned(),
                "*Message deleted*".to_owned(),
            )
        } else if ev.decryption_err().is_some()
            || (ev.is_encrypted_envelope() && ev.decrypted.is_none())
        {
            (
                MessageKind::DecryptionError,
                "Unable to decrypt message".to_owned(),
                "*Unable to decrypt message*".to_owned(),
            )
        } else if et == "m.sticker" {
            let b = display_ev.body().to_owned();
            (MessageKind::Sticker, b.clone(), b)
        } else if et == "org.matrix.msc3381.poll.start" || et == "m.poll.start" {
            if let Some(pinfo) = display_ev.poll_start_info() {
                let votes_map = poll_votes.get(&ev.event_id);
                let mut total_votes = 0usize;
                let answers: Vec<PollAnswerProjection> = pinfo
                    .answers
                    .iter()
                    .map(|a| {
                        let mut count = 0usize;
                        let mut own_voted = false;
                        if let Some(vm) = votes_map {
                            for (voter, (_, chosen)) in vm {
                                if chosen.iter().any(|c| c == &a.id) {
                                    count += 1;
                                    if voter == own_user_id {
                                        own_voted = true;
                                    }
                                }
                            }
                        }
                        total_votes += count;
                        PollAnswerProjection {
                            id: a.id.clone(),
                            text: a.text.clone(),
                            votes: count,
                            own_voted,
                        }
                    })
                    .collect();
                let q = pinfo.question.clone();
                poll = Some(PollProjection {
                    question: pinfo.question,
                    answers,
                    total_votes,
                    max_selections: pinfo.max_selections,
                    ended: poll_ended.contains(&ev.event_id),
                });
                (MessageKind::Poll, q.clone(), q)
            } else {
                let b = display_ev.body().to_owned();
                (MessageKind::Poll, b.clone(), b)
            }
        } else if et == "m.room.name" {
            let name = ev
                .effective_content()
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("");
            let s = format!("{sender_name} changed the room name to \"{name}\"");
            (MessageKind::StateSummary, s.clone(), s)
        } else if et == "m.room.topic" {
            let topic = ev
                .effective_content()
                .get("topic")
                .and_then(Value::as_str)
                .unwrap_or("");
            let s = format!("{sender_name} updated the topic: {topic}");
            (MessageKind::StateSummary, s.clone(), s)
        } else if et == "m.room.tombstone" {
            let b = ev
                .effective_content()
                .get("body")
                .and_then(Value::as_str)
                .unwrap_or("This room has been upgraded.");
            (MessageKind::StateSummary, b.to_owned(), b.to_owned())
        } else {
            let mt = display_ev.msgtype().unwrap_or("m.text");
            let raw_body_stripped = strip_plain_reply_fallback(display_ev.body(), has_reply_rel);
            let mut raw_body = if is_forwarded {
                strip_forwarded_prefix(raw_body_stripped).to_owned()
            } else {
                raw_body_stripped.to_owned()
            };

            let is_media_mt = matches!(mt, "m.image" | "m.video" | "m.audio" | "m.file");
            let md = if is_media_mt {
                // Media captions parse formatted_body once below; skip redundant conversion here.
                raw_body.clone()
            } else if let Some(edit_src) = display_ev
                .local_content
                .as_ref()
                .and_then(|l| l.edit_source.as_deref())
                .filter(|s| !s.is_empty())
            {
                edit_src.to_owned()
            } else if let Some(fhtml) = display_ev.formatted_body() {
                let conv = matrix_html_to_markdown(fhtml);
                if conv.is_forwarded {
                    is_forwarded = true;
                    raw_body = strip_forwarded_prefix(&raw_body).to_owned();
                }
                if conv.has_spoiler {
                    has_spoiler = true;
                }
                let conv_clean = if is_forwarded {
                    strip_forwarded_prefix(&conv.markdown)
                } else {
                    conv.markdown.as_str()
                };
                if conv_clean.is_empty() {
                    raw_body.clone()
                } else {
                    conv_clean.to_owned()
                }
            } else {
                raw_body.clone()
            };

            let (k, final_body, final_md) = match mt {
                "m.emote" => (MessageKind::Emote, raw_body, md),
                "m.notice" => {
                    if let Some(call_label) = parse_bridge_call_notice(&raw_body) {
                        (
                            MessageKind::CallNotice,
                            call_label.to_owned(),
                            call_label.to_owned(),
                        )
                    } else {
                        (MessageKind::Notice, raw_body, md)
                    }
                }
                "m.image" => (MessageKind::Image, raw_body, md),
                "m.video" => (MessageKind::Video, raw_body, md),
                "m.audio" => (MessageKind::Audio, raw_body, md),
                "m.file" => (MessageKind::File, raw_body, md),
                "m.location" => {
                    location = display_ev.location_info();
                    (MessageKind::Location, raw_body, md)
                }
                _ => {
                    if let Some(loc) = display_ev.location_info() {
                        location = Some(loc);
                        (MessageKind::Location, raw_body, md)
                    } else if let Some(call_label) = parse_bridge_call_notice(&raw_body) {
                        (
                            MessageKind::CallNotice,
                            call_label.to_owned(),
                            call_label.to_owned(),
                        )
                    } else {
                        (MessageKind::Text, raw_body, md)
                    }
                }
            };
            (k, final_body, final_md)
        };

        // Compute caption for media events (Element MSC2530 + mautrix-whatsapp)
        let (media_caption, media_caption_markdown) = if matches!(
            kind,
            MessageKind::Image | MessageKind::Video | MessageKind::Audio | MessageKind::File
        ) {
            if let Some(cap) = display_ev.media_caption() {
                let mut cap_clean = if is_forwarded {
                    strip_forwarded_prefix(strip_plain_reply_fallback(cap, has_reply_rel))
                } else {
                    strip_plain_reply_fallback(cap, has_reply_rel)
                }
                .trim();
                let mut parsed_md: Option<String> = None;
                if let Some(fhtml) = display_ev.formatted_body() {
                    let conv = matrix_html_to_markdown(fhtml);
                    if conv.is_forwarded {
                        is_forwarded = true;
                        cap_clean = strip_forwarded_prefix(cap_clean).trim();
                    }
                    if conv.has_spoiler {
                        has_spoiler = true;
                    }
                    let md_clean = if is_forwarded {
                        strip_forwarded_prefix(&conv.markdown)
                    } else {
                        conv.markdown.as_str()
                    }
                    .trim();
                    if !md_clean.is_empty() {
                        parsed_md = Some(md_clean.to_owned());
                    }
                }
                let matches_filename = display_ev
                    .media_filename()
                    .is_some_and(|fname| cap_clean == fname.trim());
                if cap_clean.is_empty() || matches_filename {
                    (None, None)
                } else {
                    let cap_md = parsed_md.unwrap_or_else(|| cap_clean.to_owned());
                    (Some(cap_clean.to_owned()), Some(cap_md))
                }
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };

        let is_big_emoji = matches!(kind, MessageKind::Text)
            && (display_ev
                .local_content
                .as_ref()
                .is_some_and(|l| l.big_emoji)
                || is_big_emoji_text(&body));

        let reply_to = ev.reply_to_event_id().map(|target_id| {
            if let Some(&target_rowid) = self.events_by_id.get(target_id)
                && let Some(target_ev) = self.events_by_rowid.get(&target_rowid)
            {
                let t_display = target_ev
                    .last_edit_rowid
                    .and_then(|r| self.events_by_rowid.get(&r))
                    .unwrap_or(target_ev);
                let t_sender_raw = self.resolve_member_name(&target_ev.sender);
                let t_sender = strip_bridge_suffix(&t_sender_raw, self.bridge.as_ref()).to_owned();
                let t_preview = if target_ev.is_redacted() {
                    "Message deleted".to_owned()
                } else {
                    truncate_preview(t_display.body(), 90)
                };
                ReplyQuote {
                    event_id: target_id.to_owned(),
                    sender_name: t_sender,
                    preview: t_preview,
                }
            } else {
                ReplyQuote {
                    event_id: target_id.to_owned(),
                    sender_name: "Message".to_owned(),
                    preview: "Click to view replied message".to_owned(),
                }
            }
        });

        let mut reactions: Vec<ReactionPill> = ev
            .reactions
            .iter()
            .filter(|(_, count)| **count > 0)
            .map(|(k, count)| ReactionPill {
                key: k.clone(),
                count: *count,
                own_event_id: ev
                    .own_reactions
                    .get(k)
                    .and_then(|v| v.first())
                    .cloned(),
            })
            .collect();
        reactions.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));

        let (media_mxc, media_encrypted) = display_ev
            .media_mxc()
            .map(|(u, enc)| (Some(u.to_owned()), enc))
            .unwrap_or((None, false));
        let media_keys = display_ev.media_file_keys();
        let (media_thumb_mxc, media_thumb_encrypted, media_thumb_keys) = display_ev
            .media_thumbnail()
            .map(|(u, enc, k)| (Some(u.to_owned()), enc, k))
            .unwrap_or((None, false, None));

        let date_label = format_date_divider_with_today(ev.timestamp, today);
        let show_date_divider = !date_label.is_empty() && date_label != prev_date;
        let grouped_with_prev = !show_date_divider
            && !matches!(kind, MessageKind::StateSummary | MessageKind::CallNotice)
            && prev_sender == Some(ev.sender.as_str())
            && (ev.timestamp - prev_ts).abs() < 5 * 60 * 1000
            && reply_to.is_none();

        let decryption_session_id = ev
            .content
            .get("session_id")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let decryption_error = ev.decryption_err().map(str::to_owned);
        let link_previews = display_ev.link_previews();

        // Never render a sender's own read cursor beneath the message they just sent
        // (Matrix advances a user's `m.read` onto their own newly sent message).
        let read_by: Vec<ReadReceiptBadge> = receipts_by_event
            .get(&ev.event_id)
            .map(|list| {
                list.iter()
                    .filter(|rr| rr.user_id != ev.sender)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let is_pinned = pinned_set.contains(ev.event_id.as_str());
        let mut hasher = DefaultHasher::new();
        ev.rowid.hash(&mut hasher);
        ev.event_id.hash(&mut hasher);
        ev.last_edit_rowid.hash(&mut hasher);
        ev.is_redacted().hash(&mut hasher);
        ev.is_pending_send().hash(&mut hasher);
        ev.send_error.hash(&mut hasher);
        std::mem::discriminant(&kind).hash(&mut hasher);
        decryption_error.hash(&mut hasher);
        body.hash(&mut hasher);
        markdown_body.hash(&mut hasher);
        media_mxc.hash(&mut hasher);
        media_caption_markdown.hash(&mut hasher);
        is_forwarded.hash(&mut hasher);
        if let Some(ref rep) = reply_to {
            rep.event_id.hash(&mut hasher);
            rep.sender_name.hash(&mut hasher);
            rep.preview.hash(&mut hasher);
        }
        link_previews.len().hash(&mut hasher);
        for lp in &link_previews {
            lp.url.hash(&mut hasher);
            lp.image_mxc.hash(&mut hasher);
        }
        sender_name.hash(&mut hasher);
        sender_avatar.hash(&mut hasher);
        grouped_with_prev.hash(&mut hasher);
        show_date_divider.hash(&mut hasher);
        is_pinned.hash(&mut hasher);
        thread_counts.get(&ev.event_id).copied().unwrap_or(0).hash(&mut hasher);
        reactions.len().hash(&mut hasher);
        for rxn in &reactions {
            rxn.key.hash(&mut hasher);
            rxn.count.hash(&mut hasher);
            rxn.own_event_id.hash(&mut hasher);
        }
        read_by.len().hash(&mut hasher);
        for rr in &read_by {
            rr.user_id.hash(&mut hasher);
            rr.display_name.hash(&mut hasher);
            rr.avatar_mxc.hash(&mut hasher);
        }
        if let Some(p) = poll.as_ref() {
            p.total_votes.hash(&mut hasher);
            p.ended.hash(&mut hasher);
            for opt in &p.answers {
                opt.votes.hash(&mut hasher);
                opt.own_voted.hash(&mut hasher);
            }
        }
        let rev_hash = hasher.finish();

        let row_key = self.stable_row_key_for(ev);
        TimelineMessage {
            event_id: ev.event_id.clone(),
            row_key,
            rowid: ev.rowid,
            timeline_rowid: tid,
            transaction_id: ev.transaction_id.clone(),
            sender: ev.sender.clone(),
            sender_name,
            sender_avatar,
            timestamp: ev.timestamp,
            time_label: format_time_hm(ev.timestamp),
            date_label,
            kind,
            body,
            markdown_body,
            edit_source: display_ev.edit_source(),
            is_edited,
            is_own: !own_user_id.is_empty() && ev.sender == own_user_id,
            media_mxc,
            media_encrypted,
            media_keys,
            media_thumb_mxc,
            media_thumb_encrypted,
            media_thumb_keys,
            media_filename: display_ev.media_filename().map(str::to_owned),
            media_caption,
            media_caption_markdown,
            media_mimetype: display_ev.media_mimetype().map(str::to_owned),
            media_size: display_ev.media_size(),
            media_dims: display_ev.media_dimensions(),
            bundle_items: Vec::new(),
            audio_duration_ms: display_ev.audio_duration_ms(),
            audio_waveform: display_ev.audio_waveform(),
            is_forwarded,
            is_big_emoji,
            has_spoiler,
            is_pinned,
            location,
            poll,
            link_previews,
            read_by,
            seen_by_others: Vec::new(),
            show_own_receipt: false,
            unread_marker_above: false,
            reply_to,
            thread_root: ev.thread_root().map(str::to_owned),
            thread_reply_count: thread_counts.get(&ev.event_id).copied().unwrap_or(0),
            reactions,
            is_pending: ev.is_pending_send(),
            send_error: ev.real_send_error().map(str::to_owned),
            decryption_error,
            decryption_session_id,
            grouped_with_prev,
            show_date_divider,
            revision: rev_hash,
        }
    }
}

const MAX_BUNDLE_ITEMS: usize = 10;
const MAX_BUNDLE_ADJACENT_GAP_MS: i64 = 60_000;
const MAX_BUNDLE_POST_HEAD_CAPTION_GAP_MS: i64 = 15_000;
const MAX_BUNDLE_TOTAL_SPAN_MS: i64 = 180_000;

fn is_bundle_eligible_kind(kind: &MessageKind) -> bool {
    matches!(kind, MessageKind::Image | MessageKind::File)
}

fn is_bundle_eligible_msg(msg: &TimelineMessage) -> bool {
    is_bundle_eligible_kind(&msg.kind)
        && !msg.has_spoiler
        && msg.send_error.is_none()
        && !msg.is_pinned
        && msg.thread_reply_count == 0
}

fn to_bundle_item(msg: &TimelineMessage) -> BundleItem {
    BundleItem {
        event_id: msg.event_id.clone(),
        row_key: msg.row_key.clone(),
        rowid: msg.rowid,
        timeline_rowid: msg.timeline_rowid,
        timestamp: msg.timestamp,
        time_label: msg.time_label.clone(),
        mxc: msg.media_mxc.clone(),
        encrypted: msg.media_encrypted,
        keys: msg.media_keys.clone(),
        filename: msg.media_filename.clone(),
        mimetype: msg.media_mimetype.clone(),
        size: msg.media_size,
        dims: msg.media_dims,
        caption: msg.media_caption.clone(),
        is_pending: msg.is_pending,
    }
}

fn flush_bundle_run(run: &mut Vec<TimelineMessage>, dst: &mut Vec<TimelineMessage>) {
    if run.is_empty() {
        return;
    }
    if run.len() == 1 {
        dst.push(run.remove(0));
        return;
    }
    let is_album = matches!(run[0].kind, MessageKind::Image);
    let count = run.len();
    let bundle_items: Vec<BundleItem> = run.iter().map(to_bundle_item).collect();

    // Hoist the single caption from either item #0 (WhatsApp receive) or the tail (RuneChat/Element send).
    let mut hoisted_caption: Option<String> = None;
    let mut hoisted_caption_md: Option<String> = None;
    for m in run.iter() {
        if m.media_caption.is_some() {
            hoisted_caption = m.media_caption.clone();
            hoisted_caption_md = m.media_caption_markdown.clone();
            break;
        }
    }

    let tail_seen = run
        .last()
        .map(|m| m.seen_by_others.clone())
        .unwrap_or_default();
    let any_pending = bundle_items.iter().any(|i| i.is_pending);

    let mut read_by_map: HashMap<String, ReadReceiptBadge> = HashMap::new();
    for m in run.iter() {
        for rr in &m.read_by {
            read_by_map.entry(rr.user_id.clone()).or_insert_with(|| rr.clone());
        }
    }
    let mut merged_read_by: Vec<ReadReceiptBadge> = read_by_map.into_values().collect();
    merged_read_by.sort_by(|a, b| a.user_id.cmp(&b.user_id));

    let mut head = run.remove(0);
    run.clear();

    head.kind = if is_album {
        MessageKind::MediaAlbum
    } else {
        MessageKind::FileBundle
    };
    head.body = if is_album {
        format!("{count} photos")
    } else {
        format!("{count} files")
    };
    head.markdown_body = head.body.clone();
    head.media_caption = hoisted_caption;
    head.media_caption_markdown = hoisted_caption_md;
    head.seen_by_others = tail_seen;
    head.read_by = merged_read_by;
    head.is_pending = any_pending;
    head.bundle_items = bundle_items;

    let mut h = DefaultHasher::new();
    head.revision.hash(&mut h);
    std::mem::discriminant(&head.kind).hash(&mut h);
    head.bundle_items.len().hash(&mut h);
    for item in &head.bundle_items {
        item.event_id.hash(&mut h);
        item.rowid.hash(&mut h);
        item.mxc.hash(&mut h);
        item.is_pending.hash(&mut h);
    }
    head.media_caption_markdown.hash(&mut h);
    head.is_pending.hash(&mut h);
    head.is_edited.hash(&mut h);
    head.seen_by_others.hash(&mut h);
    for rr in &head.read_by {
        rr.user_id.hash(&mut h);
    }
    head.revision = h.finish();

    dst.push(head);
}

/// Collapses consecutive same-sender `Image` or `File` bursts into cohesive `MediaAlbum`
/// or `FileBundle` rows while preserving row-key stability on `items[0]` and hoisting any
/// single caption (from either item #0 or the tail item) cleanly to the bottom of the group.
pub fn collapse_media_bundles(out: &mut Vec<TimelineMessage>) {
    if out.len() < 2 {
        return;
    }
    let source = std::mem::take(out);
    let mut result = Vec::with_capacity(source.len());
    let mut run: Vec<TimelineMessage> = Vec::new();
    let mut caption_at_tail = false;

    for msg in source {
        if let Some(first) = run.first() {
            let prev = run.last().unwrap_or(first);
            let run_has_cap = run.iter().any(|m| m.media_caption.is_some());
            let next_has_cap = msg.media_caption.is_some();
            // Use a tighter adjacent gap after an already-captioned head item (ample for
            // WhatsApp album bursts while avoiding false merges in normal chat).
            let max_adj_gap = if run_has_cap {
                MAX_BUNDLE_POST_HEAD_CAPTION_GAP_MS
            } else {
                MAX_BUNDLE_ADJACENT_GAP_MS
            };
            let can_merge = !caption_at_tail
                && run.len() < MAX_BUNDLE_ITEMS
                && is_bundle_eligible_msg(&msg)
                && msg.kind == first.kind
                && msg.sender == first.sender
                && !msg.show_date_divider
                && !msg.unread_marker_above
                && msg.reply_to.is_none()
                && msg.is_forwarded == first.is_forwarded
                && msg.thread_root == first.thread_root
                && msg.reactions.is_empty()
                && (msg.timestamp - prev.timestamp).abs() <= max_adj_gap
                && (msg.timestamp - first.timestamp).abs() <= MAX_BUNDLE_TOTAL_SPAN_MS
                && !(run_has_cap && next_has_cap);

            if can_merge {
                if !run_has_cap && next_has_cap {
                    caption_at_tail = true;
                }
                run.push(msg);
                continue;
            }
            flush_bundle_run(&mut run, &mut result);
            caption_at_tail = false;
        }

        if is_bundle_eligible_msg(&msg) {
            run.push(msg);
        } else {
            result.push(msg);
        }
    }
    flush_bundle_run(&mut run, &mut result);

    *out = result;
}
