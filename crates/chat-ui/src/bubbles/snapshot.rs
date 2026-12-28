// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashMap;

use chat_state::{BridgeAccount, BridgeKind, MessageKind, strip_bridge_suffix};

use super::types::{
    BubbleCardMode, BubbleChatSnapshot, BubbleItemSnapshot, BubbleMenuSnapshot,
    BubbleMessageSnapshot, BubblePeekSnapshot, BubbleRailSnapshot, MAX_CARD_MESSAGES,
    MAX_VISIBLE_BUBBLES,
};
use crate::state::UiState;

impl UiState {
    fn build_bubble_item(
        &self,
        room_id: &str,
        bridge_accounts: &HashMap<String, (BridgeKind, BridgeAccount)>,
    ) -> BubbleItemSnapshot {
        let Some(room) = self.chat.rooms.get(room_id) else {
            return BubbleItemSnapshot {
                room_id: room_id.to_owned(),
                clean_name: "Chat".to_owned(),
                avatar: None,
                avatar_ready: false,
                bridge: None,
                bridge_account: None,
                unread_count: 0,
                unread_highlights: 0,
                marked_unread: false,
                is_muted: false,
                is_typing: false,
                is_expanded: self.bubbles.expanded_room_id.as_deref() == Some(room_id),
                is_menu_open: self.bubbles.context_menu_room_id.as_deref() == Some(room_id),
                peek: None,
            };
        };
        let bridge_acc = bridge_accounts.get(room_id);
        let effective_bridge = room
            .bridge
            .as_ref()
            .or_else(|| bridge_acc.map(|(b, _)| b))
            .cloned();
        let account = bridge_acc
            .filter(|(b, _)| effective_bridge.as_ref() == Some(b))
            .map(|(_, a)| a.clone());
        let raw_name = room.display_name();
        let clean_name = strip_bridge_suffix(&raw_name, effective_bridge.as_ref()).to_owned();
        let avatar = room
            .meta
            .avatar
            .as_deref()
            .and_then(|m| self.loaded_images.get(&UiState::media_cache_key(m, true)))
            .filter(|im| im.error().is_none())
            .cloned();
        let avatar_ready = avatar.as_ref().is_some_and(|im| im.size().is_some());
        let unread_count = room
            .meta
            .unread_highlights
            .max(room.meta.unread_notifications)
            .max(room.meta.unread_messages)
            .max(0);
        let peek = self
            .bubbles
            .peeks
            .iter()
            .find(|p| p.room_id == room_id)
            .map(|p| BubblePeekSnapshot {
                room_id: p.room_id.clone(),
                event_id: p.event_id.clone(),
                sender_name: p.sender_name.clone(),
                sender_seed: p.sender_seed.clone(),
                is_group: p.is_group,
                body: p.body.clone(),
                kind: p.kind.clone(),
                time_label: p.time_label.clone(),
                highlight: p.highlight,
                burst_count: p.burst_count,
            });
        BubbleItemSnapshot {
            room_id: room_id.to_owned(),
            clean_name,
            avatar,
            avatar_ready,
            bridge: effective_bridge,
            bridge_account: account,
            unread_count,
            unread_highlights: room.meta.unread_highlights,
            marked_unread: room.meta.marked_unread,
            is_muted: room.is_muted,
            is_typing: !room.typing_users.is_empty(),
            is_expanded: self.bubbles.expanded_room_id.as_deref() == Some(room_id),
            is_menu_open: self.bubbles.context_menu_room_id.as_deref() == Some(room_id),
            peek,
        }
    }

    pub(crate) fn build_bubble_rail_snapshot(&self) -> BubbleRailSnapshot {
        let bridge_accounts = self.chat.room_bridge_accounts_ref();
        let mut items = Vec::new();
        let mut overflow_items = Vec::new();
        for (i, rid) in self.bubbles.settings.pinned_rooms.iter().enumerate() {
            let item = self.build_bubble_item(rid, bridge_accounts);
            if i < MAX_VISIBLE_BUBBLES {
                items.push(item);
            } else {
                overflow_items.push(item);
            }
        }
        BubbleRailSnapshot {
            revision: self.bubbles.revision ^ self.chat.state_revision ^ self.media_ver ^ self.theme_ver,
            theme: self.theme,
            edge: self.bubbles.settings.edge,
            rail_x_ratio: self.bubbles.settings.effective_x_ratio(),
            rail_y_ratio: self.bubbles.settings.rail_y_ratio,
            items,
            overflow_items,
            overflow_open: self.bubbles.overflow_open,
            any_card_open: self.bubbles.expanded_room_id.is_some()
                || self.bubbles.context_menu_room_id.is_some(),
        }
    }

    pub(crate) fn build_bubble_card_mode(&self) -> BubbleCardMode {
        if let Some(ref rid) = self.bubbles.context_menu_room_id {
            let Some(room) = self.chat.rooms.get(rid) else {
                return BubbleCardMode::Hidden;
            };
            let (effective_bridge, bridge_acc) = self.chat.effective_bridge_for_room(rid);
            let clean_name = strip_bridge_suffix(&room.display_name(), effective_bridge.as_ref()).to_owned();
            let is_dm = room.meta.dm_partner().is_some();
            let kind_label = match effective_bridge {
                Some(ref b) => {
                    let acc = bridge_acc
                        .as_ref()
                        .filter(|a| a.account_count > 1)
                        .map(|a| format!(" · {}", a.label))
                        .unwrap_or_default();
                    format!("{}{} · {}", b.label(), acc, if is_dm { "Direct" } else { "Group" })
                }
                None => if is_dm { "Direct Message" } else { "Matrix Room" }.to_owned(),
            };
            let avatar = room
                .meta
                .avatar
                .as_deref()
                .and_then(|m| self.loaded_images.get(&UiState::media_cache_key(m, true)))
                .filter(|im| im.error().is_none())
                .cloned();
            return BubbleCardMode::Menu(BubbleMenuSnapshot {
                room_id: rid.clone(),
                clean_name,
                kind_label,
                avatar,
                is_unread: room.has_any_unread(),
                is_muted: room.is_muted,
                edge: self.bubbles.settings.edge,
            });
        }

        let Some(ref rid) = self.bubbles.expanded_room_id else {
            return BubbleCardMode::Hidden;
        };
        let Some(room) = self.chat.rooms.get(rid) else {
            return BubbleCardMode::Hidden;
        };

        let (effective_bridge, account) = self.chat.effective_bridge_for_room(rid);
        let clean_name = strip_bridge_suffix(&room.display_name(), effective_bridge.as_ref()).to_owned();
        let is_group = room.meta.dm_partner().is_none();
        let member_count = room
            .meta
            .lazy_load_summary
            .as_ref()
            .and_then(|s| s.joined_member_count)
            .unwrap_or(room.members.len() as i64);
        let subtitle = if let Some(ref b) = effective_bridge {
            match account.as_ref().filter(|a| a.account_count > 1) {
                Some(a) => format!("{} · {}", b.label(), a.label),
                None => b.label().to_owned(),
            }
        } else if is_group && member_count > 2 {
            format!("{member_count} members")
        } else {
            "Direct Message".to_owned()
        };
        let typing_text = if room.typing_users.is_empty() {
            None
        } else if !is_group {
            Some("typing…".to_owned())
        } else {
            let names: Vec<String> = room
                .typing_users
                .iter()
                .take(2)
                .map(|u| {
                    strip_bridge_suffix(&room.resolve_member_name(u), effective_bridge.as_ref())
                        .to_owned()
                })
                .collect();
            Some(format!("{} typing…", names.join(", ")))
        };

        let avatar = room
            .meta
            .avatar
            .as_deref()
            .and_then(|m| self.loaded_images.get(&UiState::media_cache_key(m, true)))
            .filter(|im| im.error().is_none())
            .cloned();

        let max_other_read = room.max_other_read_projected_index(&self.chat.client_state.user_id);
        let filtered: Vec<(usize, &chat_state::TimelineMessage)> = room
            .projected
            .iter()
            .enumerate()
            .filter(|(_, m)| !matches!(m.kind, MessageKind::StateSummary))
            .collect();
        let slice_start = filtered.len().saturating_sub(MAX_CARD_MESSAGES);
        let tail = &filtered[slice_start..];
        let mut messages = Vec::with_capacity(tail.len());
        for (i, &(proj_idx, msg)) in tail.iter().enumerate() {
            let last_in_group = tail
                .get(i + 1)
                .is_none_or(|(_, next)| !next.grouped_with_prev || next.sender != msg.sender);
            let sender_avatar = msg
                .sender_avatar
                .as_deref()
                .and_then(|m| self.loaded_images.get(&UiState::media_cache_key(m, true)))
                .filter(|im| im.error().is_none())
                .cloned();
            let media_image = if matches!(
                msg.kind,
                MessageKind::Image | MessageKind::Sticker | MessageKind::MediaAlbum
            ) {
                let mxc_opt = if matches!(msg.kind, MessageKind::MediaAlbum) {
                    msg.bundle_items
                        .first()
                        .and_then(|b| b.mxc.as_deref())
                        .or(msg.media_mxc.as_deref())
                } else {
                    msg.media_mxc.as_deref()
                };
                mxc_opt
                    .and_then(|m| self.loaded_images.get(&UiState::media_cache_key(m, false)))
                    .filter(|im| im.error().is_none())
                    .cloned()
            } else {
                None
            };
            let is_audio_active = self.audio.active_event_id.as_deref() == Some(msg.event_id.as_str());
            let is_audio_playing = is_audio_active && self.audio.playing;
            let is_read_by_other = !msg.read_by.is_empty()
                || (msg.is_own && max_other_read.is_some_and(|max_i| proj_idx <= max_i));
            messages.push(BubbleMessageSnapshot {
                event_id: msg.event_id.clone(),
                sender: msg.sender.clone(),
                sender_name: strip_bridge_suffix(&msg.sender_name, effective_bridge.as_ref())
                    .to_owned(),
                sender_avatar,
                is_own: msg.is_own,
                grouped_with_prev: msg.grouped_with_prev && i > 0,
                last_in_group,
                show_date_divider: msg.show_date_divider.then(|| msg.date_label.clone()),
                time_label: msg.time_label.clone(),
                body: msg.body.clone(),
                kind: msg.kind.clone(),
                bundle_count: msg.bundle_items.len(),
                media_caption: msg.media_caption.clone(),
                media_image,
                media_mxc: msg.media_mxc.clone(),
                media_encrypted: msg.media_encrypted,
                media_keys: msg.media_keys.clone(),
                media_filename: msg.media_filename.clone(),
                media_mimetype: msg.media_mimetype.clone(),
                media_duration_ms: msg.audio_duration_ms,
                reply_to: msg.reply_to.clone(),
                reactions: msg.reactions.clone(),
                is_read_by_other,
                is_redacted: matches!(msg.kind, MessageKind::Redacted),
                is_edited: msg.is_edited,
                is_pending_send: msg.is_pending,
                send_error: msg.send_error.clone(),
                is_audio_active,
                is_audio_playing,
            });
        }

        let unread_below = if self.bubbles.card_scrolled_up {
            room.meta
                .unread_highlights
                .max(room.meta.unread_notifications)
                .max(room.meta.unread_messages)
                .max(0)
        } else {
            0
        };

        BubbleCardMode::Chat(Box::new(BubbleChatSnapshot {
            room_id: rid.clone(),
            clean_name,
            subtitle,
            typing_text,
            is_group,
            is_encrypted: room.meta.is_encrypted(),
            is_muted: room.is_muted,
            pinned_open: self.bubbles.pinned_open,
            avatar,
            bridge: effective_bridge,
            bridge_account: account,
            messages,
            loading_history: room.loading_history,
            has_more_history: room.has_more_history,
            oldest_timeline_id: {
                let oldest = room.oldest_timeline_rowid();
                (oldest > 0).then_some(oldest)
            },
            unread_below,
            reply_to: self.bubbles.reply_to.clone(),
            quick_emoji_open: self.bubbles.quick_emoji_open,
            initial_draft: self.chat.drafts.get(rid).cloned().unwrap_or_default(),
            composer_reset_gen: self.bubbles.composer_reset_gen,
            scroll_bottom_gen: self.bubbles.scroll_bottom_gen,
            focus_composer_gen: self.bubbles.focus_composer_gen,
        }))
    }
}
