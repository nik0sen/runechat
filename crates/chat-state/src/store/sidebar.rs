// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashSet;

use serde_json::Value;

use super::{ChatState, truncate_preview};
use crate::model::*;

impl ChatState {
    pub fn sidebar_invites(&self) -> Vec<SidebarInviteRow> {
        let own_uid = self.client_state.user_id.as_str();
        let mut rows: Vec<SidebarInviteRow> = self
            .invites
            .values()
            .map(|inv| {
                let mut name = String::new();
                let mut inviter = String::new();
                let mut is_direct = false;
                for st in &inv.invite_state {
                    if st.event_type == "m.room.name"
                        && let Some(n) = st.content.get("name").and_then(Value::as_str)
                    {
                        name = n.to_owned();
                    }
                    if st.event_type == "m.room.member"
                        && st.state_key.as_deref() == Some(own_uid)
                    {
                        inviter = st.sender.clone();
                        if st.content.get("is_direct").and_then(Value::as_bool) == Some(true) {
                            is_direct = true;
                        }
                    }
                }
                if name.is_empty() {
                    name = if !inviter.is_empty() {
                        inviter.clone()
                    } else {
                        inv.room_id.clone()
                    };
                }
                SidebarInviteRow {
                    room_id: inv.room_id.clone(),
                    name,
                    inviter,
                    is_direct,
                }
            })
            .collect();
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        rows
    }

    pub fn visible_sidebar_rooms(&self) -> Vec<SidebarRoomRow> {
        let space_members = match &self.active_space {
            SpaceFilter::Space(sid) => Some(self.space_descendants(sid)),
            _ => None,
        };
        let filter_low = self.sidebar_filter.trim().to_ascii_lowercase();
        let today = chrono::Local::now().date_naive();
        let bridge_accounts = self.room_bridge_accounts_ref();

        let mut rows: Vec<SidebarRoomRow> = self
            .rooms
            .values()
            .filter(|r| !r.meta.is_space() && !self.is_tombstoned_hidden(r))
            .filter(|r| match &self.active_space {
                SpaceFilter::Home => true,
                SpaceFilter::DirectMessages => r.meta.dm_partner().is_some(),
                SpaceFilter::Unread => r.has_badge_unread(),
                SpaceFilter::Space(_) => space_members
                    .as_ref()
                    .is_some_and(|set| set.contains(&r.meta.room_id)),
            })
            .filter_map(|r| {
                let name = r.display_name();
                if !filter_low.is_empty() && !name.to_ascii_lowercase().contains(&filter_low) {
                    return None;
                }
                let space_bridge = bridge_accounts.get(&r.meta.room_id);
                let effective_bridge = r
                    .bridge
                    .clone()
                    .or_else(|| space_bridge.map(|(b, _)| b.clone()));
                let bridge_account = space_bridge
                    .filter(|(b, _)| effective_bridge.as_ref() == Some(b))
                    .map(|(_, acc)| acc.clone());
                let typing_text = if r.typing_users.is_empty() {
                    None
                } else if r.typing_users.len() == 1 {
                    let raw_typer = r.resolve_member_name(&r.typing_users[0]);
                    let clean_typer = strip_bridge_suffix(&raw_typer, effective_bridge.as_ref());
                    Some(format!("{clean_typer} is typing…"))
                } else {
                    Some(format!("{} people typing…", r.typing_users.len()))
                };
                let draft_preview = self
                    .drafts
                    .get(&r.meta.room_id)
                    .map(|d| d.trim())
                    .filter(|d| !d.is_empty())
                    .map(|d| truncate_preview(d, 56));
                let has_draft = draft_preview.is_some();
                Some(SidebarRoomRow {
                    room_id: r.meta.room_id.clone(),
                    name,
                    avatar_mxc: r.meta.avatar.clone().filter(|s| s.starts_with("mxc://")),
                    is_dm: r.meta.dm_partner().is_some(),
                    is_favourite: r.is_favourite,
                    is_low_priority: r.is_low_priority,
                    custom_tags: r.custom_tags.iter().cloned().collect(),
                    is_encrypted: r.meta.is_encrypted(),
                    is_muted: r.is_muted,
                    bridge: effective_bridge,
                    bridge_account,
                    preview: r.preview_line(),
                    preview_reaction: r.latest_preview_reaction(&self.client_state.user_id),
                    time_label: format_sidebar_time_with_today(r.meta.sorting_timestamp, today),
                    sorting_timestamp: r.meta.sorting_timestamp,
                    unread_messages: r.meta.unread_messages,
                    unread_notifications: r.meta.unread_notifications,
                    unread_highlights: r.meta.unread_highlights,
                    marked_unread: r.meta.marked_unread,
                    typing_text,
                    has_draft,
                    draft_preview,
                })
            })
            .collect();

        let sort = self.sidebar_sort;
        rows.sort_by(|a, b| {
            b.is_favourite
                .cmp(&a.is_favourite)
                .then_with(|| a.is_low_priority.cmp(&b.is_low_priority))
                .then_with(|| compare_sidebar_rows(a, b, sort))
        });
        rows
    }

    /// Builds the structured, collapsible folder-grouped sidebar list (Element-compatible!).
    /// When filtering by text, returns flat room rows for instant search clarity.
    pub fn visible_sidebar_entries(&self) -> Vec<SidebarListEntry> {
        let mut all_rooms = self.visible_sidebar_rooms();
        if !self.sidebar_filter.trim().is_empty()
            || matches!(self.active_space, SpaceFilter::Unread)
        {
            let sort = self.sidebar_sort;
            all_rooms.sort_by(|a, b| compare_sidebar_rows(a, b, sort));
            return all_rooms.into_iter().map(SidebarListEntry::Room).collect();
        }

        let mut entries: Vec<SidebarListEntry> = Vec::with_capacity(all_rooms.len() + 10);
        let mut placed: HashSet<String> = HashSet::new();

        // 1. Favourites folder (if any)
        let sort = self.sidebar_sort;
        let mut favs: Vec<SidebarRoomRow> = all_rooms
            .iter()
            .filter(|r| r.is_favourite)
            .cloned()
            .collect();
        favs.sort_by(|a, b| compare_sidebar_rows(a, b, sort));
        if !favs.is_empty() {
            let folder_id = "builtin:favourites".to_owned();
            let collapsed = self.collapsed_folders.contains(&folder_id);
            let (notifs, hls) = sum_unreads(&favs);
            entries.push(SidebarListEntry::FolderHeader {
                id: folder_id,
                name: "Favourites".to_owned(),
                count: favs.len(),
                unread_notifications: notifs,
                unread_highlights: hls,
                collapsed,
                is_custom: false,
                icon: FolderIcon::Favourites,
            });
            for r in favs {
                placed.insert(r.room_id.clone());
                if !collapsed {
                    entries.push(SidebarListEntry::Room(r));
                }
            }
        }

        // 2. Custom Element folders (e.g., Work, Family, etc.)
        let active_space_key = match &self.active_space {
            SpaceFilter::Space(sid) => sid.as_str(),
            _ => "home-space",
        };
        for folder in &self.custom_folders {
            // Show home-space folders in Home/DM, or space-specific folders inside that space
            let matches_space = folder.space_id == "home-space"
                || folder.space_id.is_empty()
                || folder.space_id == active_space_key;
            if !matches_space {
                continue;
            }
            let mut members: Vec<SidebarRoomRow> = all_rooms
                .iter()
                .filter(|r| r.custom_tags.iter().any(|t| t == &folder.tag))
                .cloned()
                .collect();
            members.sort_by(|a, b| compare_sidebar_rows(a, b, sort));
            let collapsed = self.collapsed_folders.contains(&folder.tag);
            let (notifs, hls) = sum_unreads(&members);
            entries.push(SidebarListEntry::FolderHeader {
                id: folder.tag.clone(),
                name: folder.name.clone(),
                count: members.len(),
                unread_notifications: notifs,
                unread_highlights: hls,
                collapsed,
                is_custom: true,
                icon: FolderIcon::Custom,
            });
            for r in members {
                placed.insert(r.room_id.clone());
                if !collapsed {
                    entries.push(SidebarListEntry::Room(r));
                }
            }
        }

        // 3. Remaining normal chats
        let mut normal: Vec<SidebarRoomRow> = all_rooms
            .iter()
            .filter(|r| !placed.contains(&r.room_id) && !r.is_low_priority)
            .cloned()
            .collect();
        normal.sort_by(|a, b| compare_sidebar_rows(a, b, sort));

        let show_chats_header = !self.custom_folders.is_empty() || !placed.is_empty();
        if !normal.is_empty() {
            let folder_id = "builtin:chats".to_owned();
            let collapsed = show_chats_header && self.collapsed_folders.contains(&folder_id);
            if show_chats_header {
                let (notifs, hls) = sum_unreads(&normal);
                entries.push(SidebarListEntry::FolderHeader {
                    id: folder_id,
                    name: "Chats".to_owned(),
                    count: normal.len(),
                    unread_notifications: notifs,
                    unread_highlights: hls,
                    collapsed,
                    is_custom: false,
                    icon: FolderIcon::Chats,
                });
            }
            if !collapsed {
                for r in normal {
                    entries.push(SidebarListEntry::Room(r));
                }
            }
        }

        // 4. Low priority folder (if any)
        let mut low: Vec<SidebarRoomRow> = all_rooms
            .iter()
            .filter(|r| !placed.contains(&r.room_id) && r.is_low_priority)
            .cloned()
            .collect();
        low.sort_by(|a, b| compare_sidebar_rows(a, b, sort));
        if !low.is_empty() {
            let folder_id = "builtin:lowpriority".to_owned();
            let collapsed = self.collapsed_folders.contains(&folder_id);
            let (notifs, hls) = sum_unreads(&low);
            entries.push(SidebarListEntry::FolderHeader {
                id: folder_id,
                name: "Low Priority".to_owned(),
                count: low.len(),
                unread_notifications: notifs,
                unread_highlights: hls,
                collapsed,
                is_custom: false,
                icon: FolderIcon::LowPriority,
            });
            if !collapsed {
                for r in low {
                    entries.push(SidebarListEntry::Room(r));
                }
            }
        }

        entries
    }

    pub fn quick_switcher_matches(&self) -> Vec<QuickSwitchItem> {
        let q = self.switcher.query.trim().to_ascii_lowercase();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let mut items: Vec<QuickSwitchItem> = self
            .rooms
            .values()
            .filter(|r| !self.is_tombstoned_hidden(r))
            .filter_map(|r| {
                let name = r.display_name();
                let name_low = name.to_ascii_lowercase();
                let alias_low = r
                    .meta
                    .canonical_alias
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                // Compact recency bonus (0..=40_000) decaying over ~30 days
                let age_hours = ((now_ms - r.meta.sorting_timestamp).max(0) / 3_600_000).min(720);
                let recency = ((720 - age_hours) * 55).clamp(0, 40_000);
                let unread_tier = if r.meta.unread_highlights > 0 && !r.is_muted {
                    300_000
                } else if r.meta.unread_notifications > 0 && !r.is_muted {
                    200_000
                } else if r.meta.marked_unread || (r.meta.unread_messages > 0 && !r.is_muted) {
                    100_000
                } else {
                    0
                };
                let score = if q.is_empty() {
                    unread_tier + recency + if r.is_favourite { 20_000 } else { 0 }
                } else if name_low == q {
                    2_000_000 + unread_tier / 4 + recency
                } else if name_low.starts_with(&q) {
                    1_200_000 + unread_tier / 4 + recency
                } else if word_prefix_match(&q, &name_low) {
                    900_000 + unread_tier / 4 + recency
                } else if name_low.contains(&q) || alias_low.contains(&q) {
                    600_000 + unread_tier / 4 + recency
                } else if fuzzy_subsequence(&q, &name_low) {
                    300_000 + unread_tier / 4 + recency
                } else {
                    return None;
                };
                let subtitle = if r.meta.is_space() {
                    "Space".to_owned()
                } else if let Some(b) = &r.bridge {
                    format!("{} · {}", b.label(), if r.meta.dm_partner().is_some() { "DM" } else { "Room" })
                } else if r.meta.dm_partner().is_some() {
                    "Direct Message".to_owned()
                } else {
                    r.meta
                        .canonical_alias
                        .clone()
                        .unwrap_or_else(|| "Room".to_owned())
                };
                Some(QuickSwitchItem {
                    room_id: r.meta.room_id.clone(),
                    name,
                    subtitle,
                    is_dm: r.meta.dm_partner().is_some(),
                    is_space: r.meta.is_space(),
                    bridge: r.bridge.clone(),
                    unread: r.effective_badge_count(),
                    highlights: if r.is_muted { 0 } else { r.meta.unread_highlights },
                    score,
                })
            })
            .collect();
        items.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.name.cmp(&b.name)));
        items.truncate(24);
        items
    }
}

fn cmp_ascii_ci(a: &str, b: &str) -> std::cmp::Ordering {
    for (ca, cb) in a.bytes().zip(b.bytes()) {
        let ord = ca.to_ascii_lowercase().cmp(&cb.to_ascii_lowercase());
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
}

fn compare_sidebar_rows(
    a: &SidebarRoomRow,
    b: &SidebarRoomRow,
    sort: SidebarSortOrder,
) -> std::cmp::Ordering {
    match sort {
        SidebarSortOrder::UnreadFirst => b
            .has_badge_unread()
            .cmp(&a.has_badge_unread())
            .then_with(|| b.sorting_timestamp.cmp(&a.sorting_timestamp))
            .then_with(|| cmp_ascii_ci(&a.name, &b.name)),
        SidebarSortOrder::RecentActivity => b
            .sorting_timestamp
            .cmp(&a.sorting_timestamp)
            .then_with(|| cmp_ascii_ci(&a.name, &b.name)),
        SidebarSortOrder::Alphabetical => cmp_ascii_ci(&a.name, &b.name)
            .then_with(|| b.sorting_timestamp.cmp(&a.sorting_timestamp)),
    }
}

fn sum_unreads(rows: &[SidebarRoomRow]) -> (i64, i64) {
    let mut notifs = 0;
    let mut hls = 0;
    for r in rows {
        notifs += r.effective_badge_count();
        if !r.is_muted {
            hls += r.unread_highlights;
        }
    }
    (notifs, hls)
}

fn word_prefix_match(needle: &str, haystack: &str) -> bool {
    haystack
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w.starts_with(needle))
}

fn fuzzy_subsequence(needle: &str, haystack: &str) -> bool {
    let mut n_iter = needle.chars();
    let mut current = match n_iter.next() {
        Some(c) => c,
        None => return true,
    };
    for hc in haystack.chars() {
        if hc == current {
            match n_iter.next() {
                Some(next) => current = next,
                None => return true,
            }
        }
    }
    false
}
