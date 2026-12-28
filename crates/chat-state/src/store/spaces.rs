// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::ChatState;
use crate::bridge::BridgeKind;
use crate::model::*;

impl ChatState {
    /// Recursively collects all descendant room IDs belonging to a space.
    pub fn space_descendants(&self, space_id: &str) -> HashSet<String> {
        let mut out = HashSet::new();
        let mut stack = vec![space_id.to_owned()];
        let mut visited_spaces = HashSet::new();
        while let Some(sid) = stack.pop() {
            if !visited_spaces.insert(sid.clone()) {
                continue;
            }
            if let Some(edges) = self.space_edges.get(&sid) {
                for edge in edges {
                    out.insert(edge.child_id.clone());
                    if self.space_edges.contains_key(&edge.child_id) {
                        stack.push(edge.child_id.clone());
                    }
                }
            }
        }
        out
    }

    pub(super) fn parse_element_web_settings(&mut self, content: &Value) {
        if content.is_object() {
            self.element_web_settings = content.clone();
        }
        let Some(section_map) = content
            .get("RoomList.CustomSectionData")
            .and_then(Value::as_object)
        else {
            return;
        };
        let ordered_tags: Vec<String> = content
            .get("RoomList.OrderedCustomSections")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();

        let mut folders: Vec<CustomFolder> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        for tag in ordered_tags {
            if let Some(obj) = section_map.get(&tag).and_then(Value::as_object) {
                let name = obj
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&tag)
                    .to_owned();
                let space_id = obj
                    .get("spaceId")
                    .and_then(Value::as_str)
                    .unwrap_or("home-space")
                    .to_owned();
                folders.push(CustomFolder {
                    tag: tag.clone(),
                    name,
                    space_id,
                });
                seen.insert(tag);
            }
        }
        for (tag, val) in section_map {
            if seen.contains(tag) {
                continue;
            }
            if let Some(obj) = val.as_object() {
                let name = obj
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(tag)
                    .to_owned();
                let space_id = obj
                    .get("spaceId")
                    .and_then(Value::as_str)
                    .unwrap_or("home-space")
                    .to_owned();
                folders.push(CustomFolder {
                    tag: tag.clone(),
                    name,
                    space_id,
                });
            }
        }
        self.custom_folders = folders;
    }

    pub(super) fn parse_runechat_preferences(&mut self, content: &Value) {
        if let Some(arr) = content.get("hidden_spaces").and_then(Value::as_array) {
            self.hidden_spaces = arr
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
        }
        if let Some(arr) = content.get("collapsed_folders").and_then(Value::as_array) {
            self.collapsed_folders = arr
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
        }
        if let Some(v) = content.get("compact_mode").and_then(Value::as_bool) {
            self.compact_mode = v;
        }
        if let Some(v) = content.get("show_state_events").and_then(Value::as_bool) {
            self.show_state_events = v;
        }
        if let Some(v) = content.get("notifications_enabled").and_then(Value::as_bool) {
            self.notifications_enabled = v;
        }
        if let Some(v) = content.get("sidebar_width").and_then(Value::as_f64) {
            let w = v as f32;
            if w.is_finite() && (160.0..=520.0).contains(&w) {
                self.sidebar_width = Some(w.round());
            }
        }
        if let Some(s) = content.get("sidebar_sort").and_then(Value::as_str)
            && let Some(ord) = SidebarSortOrder::parse(s)
        {
            self.sidebar_sort = ord;
        }
        if let Some(v) = content.get("spaces_rail_collapsed").and_then(Value::as_bool) {
            self.spaces_rail_collapsed = Some(v);
        }
        if let Some(arr) = content.get("pinned_bubble_rooms").and_then(Value::as_array) {
            let mut seen = HashSet::new();
            let rooms: Vec<String> = arr
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .filter(|r| !r.is_empty() && seen.insert(r.clone()))
                .collect();
            self.pinned_bubble_rooms = Some(rooms);
        }
    }

    /// Serializes updated `im.vector.web.settings` preserving all existing Element settings.
    pub fn build_element_web_settings_payload(&self) -> Value {
        let mut root = self
            .element_web_settings
            .as_object()
            .cloned()
            .unwrap_or_default();

        let mut section_data = serde_json::Map::new();
        let mut ordered: Vec<Value> = Vec::new();
        for f in &self.custom_folders {
            section_data.insert(
                f.tag.clone(),
                serde_json::json!({
                    "tag": f.tag,
                    "name": f.name,
                    "spaceId": f.space_id,
                }),
            );
            ordered.push(Value::String(f.tag.clone()));
        }
        ordered.push(Value::String("chats".to_owned()));

        root.insert(
            "RoomList.CustomSectionData".to_owned(),
            Value::Object(section_data),
        );
        root.insert(
            "RoomList.OrderedCustomSections".to_owned(),
            Value::Array(ordered),
        );
        Value::Object(root)
    }

    pub fn build_runechat_preferences_payload(&self) -> Value {
        let hidden: Vec<String> = self.hidden_spaces.iter().cloned().collect();
        let collapsed: Vec<String> = self.collapsed_folders.iter().cloned().collect();
        let mut obj = serde_json::json!({
            "hidden_spaces": hidden,
            "collapsed_folders": collapsed,
            "compact_mode": self.compact_mode,
            "show_state_events": self.show_state_events,
            "notifications_enabled": self.notifications_enabled,
            "sidebar_sort": self.sidebar_sort.as_str(),
        });
        if let Some(w) = self.sidebar_width
            && let Some(map) = obj.as_object_mut()
        {
            map.insert("sidebar_width".to_owned(), serde_json::json!(w.round()));
        }
        if let Some(collapsed) = self.spaces_rail_collapsed
            && let Some(map) = obj.as_object_mut()
        {
            map.insert("spaces_rail_collapsed".to_owned(), serde_json::json!(collapsed));
        }
        if let Some(ref rooms) = self.pinned_bubble_rooms
            && let Some(map) = obj.as_object_mut()
        {
            map.insert("pinned_bubble_rooms".to_owned(), serde_json::json!(rooms));
        }
        obj
    }

    /// Refreshes cached bridge space & per-room bridge account maps after sync/state updates.
    pub(crate) fn recompute_bridge_space_caches(&mut self) {
        let bridge_spaces = self.compute_bridge_spaces();
        let mut room_accounts = HashMap::new();
        if !bridge_spaces.is_empty() {
            let mut ordered: Vec<(&String, &(BridgeKind, BridgeAccount))> =
                bridge_spaces.iter().collect();
            ordered.sort_by(|a, b| {
                a.1.1
                    .account_index
                    .cmp(&b.1.1.account_index)
                    .then_with(|| a.0.cmp(b.0))
            });
            for (sid, info) in ordered {
                if let Some(edges) = self.space_edges.get(sid) {
                    for edge in edges {
                        room_accounts
                            .entry(edge.child_id.clone())
                            .or_insert_with(|| info.clone());
                    }
                }
            }
        }
        self.bridge_spaces_cache = bridge_spaces;
        self.room_bridge_accounts_cache = room_accounts;
    }

    /// Detects personal bridge filtering spaces (e.g. multiple WhatsApp accounts like `Personal` and `Work`)
    /// by checking spaces whose non-space children predominantly belong to a single `BridgeKind`.
    pub fn detect_bridge_spaces(&self) -> HashMap<String, (BridgeKind, BridgeAccount)> {
        if !self.bridge_spaces_cache.is_empty() || self.space_edges.is_empty() {
            return self.bridge_spaces_cache.clone();
        }
        self.compute_bridge_spaces()
    }

    fn compute_bridge_spaces(&self) -> HashMap<String, (BridgeKind, BridgeAccount)> {
        let mut candidates_by_bridge: HashMap<BridgeKind, Vec<(String, String)>> = HashMap::new();
        for (space_id, edges) in &self.space_edges {
            let Some(space_room) = self.rooms.get(space_id) else {
                continue;
            };
            if !space_room.meta.is_space() {
                continue;
            }
            let mut total_children = 0usize;
            let mut counts: HashMap<BridgeKind, usize> = HashMap::new();
            for edge in edges {
                if let Some(child) = self.rooms.get(&edge.child_id)
                    && !child.meta.is_space()
                {
                    total_children += 1;
                    if let Some(b) = child.bridge.as_ref() {
                        *counts.entry(b.clone()).or_insert(0) += 1;
                    }
                }
            }
            if total_children == 0 {
                continue;
            }
            if let Some((dominant, dom_count)) = counts.into_iter().max_by_key(|(_, c)| *c)
                && dom_count > 0
                && dom_count * 2 >= total_children
            {
                let label = space_room.display_name();
                candidates_by_bridge
                    .entry(dominant)
                    .or_default()
                    .push((space_id.clone(), label));
            }
        }

        let mut out = HashMap::new();
        for (bridge, mut spaces) in candidates_by_bridge {
            spaces.sort_by(|a, b| {
                a.1.to_ascii_lowercase()
                    .cmp(&b.1.to_ascii_lowercase())
                    .then_with(|| a.0.cmp(&b.0))
            });
            let account_count = spaces.len();
            for (account_index, (space_id, label)) in spaces.into_iter().enumerate() {
                out.insert(
                    space_id.clone(),
                    (
                        bridge.clone(),
                        BridgeAccount {
                            space_id,
                            label,
                            account_index,
                            account_count,
                        },
                    ),
                );
            }
        }
        out
    }

    /// Borrowed O(1) view of cached per-room bridge accounts.
    pub fn room_bridge_accounts_ref(&self) -> &HashMap<String, (BridgeKind, BridgeAccount)> {
        &self.room_bridge_accounts_cache
    }

    /// Maps each child `room_id` to its detected `(BridgeKind, BridgeAccount)` when it belongs
    /// to a bridge personal filtering space.
    pub fn room_bridge_accounts(&self) -> HashMap<String, (BridgeKind, BridgeAccount)> {
        if !self.room_bridge_accounts_cache.is_empty() || self.space_edges.is_empty() {
            return self.room_bridge_accounts_cache.clone();
        }
        let bridge_spaces = self.compute_bridge_spaces();
        if bridge_spaces.is_empty() {
            return HashMap::new();
        }
        let mut ordered: Vec<(&String, &(BridgeKind, BridgeAccount))> =
            bridge_spaces.iter().collect();
        ordered.sort_by(|a, b| {
            a.1.1
                .account_index
                .cmp(&b.1.1.account_index)
                .then_with(|| a.0.cmp(b.0))
        });
        let mut out = HashMap::new();
        for (sid, info) in ordered {
            if let Some(edges) = self.space_edges.get(sid) {
                for edge in edges {
                    out.entry(edge.child_id.clone())
                        .or_insert_with(|| info.clone());
                }
            }
        }
        out
    }

    pub fn bridge_account_for_room(&self, room_id: &str) -> Option<(BridgeKind, BridgeAccount)> {
        if !self.room_bridge_accounts_cache.is_empty() || self.space_edges.is_empty() {
            return self.room_bridge_accounts_cache.get(room_id).cloned();
        }
        self.room_bridge_accounts().remove(room_id)
    }

    /// Resolves `(effective_bridge, matching_bridge_account)` for a room in O(1),
    /// combining the room's own detected bridge with any bridge filtering space it belongs to.
    pub fn effective_bridge_for_room(
        &self,
        room_id: &str,
    ) -> (Option<BridgeKind>, Option<BridgeAccount>) {
        let Some(room) = self.rooms.get(room_id) else {
            return (None, None);
        };
        let space_bridge = self.room_bridge_accounts_cache.get(room_id);
        let effective = room
            .bridge
            .as_ref()
            .or_else(|| space_bridge.map(|(b, _)| b))
            .cloned();
        let account = space_bridge
            .filter(|(b, _)| effective.as_ref() == Some(b))
            .map(|(_, a)| a.clone());
        (effective, account)
    }

    pub fn all_spaces(&self) -> Vec<SidebarSpaceRow> {
        let bridge_spaces = &self.bridge_spaces_cache;
        let mut ids: Vec<String> = self.top_level_spaces.clone();
        for (rid, r) in &self.rooms {
            if r.meta.is_space() && !ids.contains(rid) {
                ids.push(rid.clone());
            }
        }
        ids.into_iter()
            .filter_map(|sid| {
                let r = self.rooms.get(&sid)?;
                let name = r.display_name();
                let desc = self.space_descendants(&sid);
                let mut notifs = 0;
                let mut highlights = 0;
                for cid in &desc {
                    if let Some(child) = self.rooms.get(cid)
                        && !self.is_tombstoned_hidden(child)
                    {
                        notifs += child.effective_badge_count();
                        if !child.is_muted {
                            highlights += child.meta.unread_highlights;
                        }
                    }
                }
                let bridge_account = bridge_spaces.get(&sid).cloned();
                Some(SidebarSpaceRow {
                    room_id: sid,
                    initials: initials_for(&name),
                    name,
                    avatar_mxc: r.meta.avatar.clone().filter(|s| s.starts_with("mxc://")),
                    unread_notifications: notifs,
                    unread_highlights: highlights,
                    bridge_account,
                })
            })
            .collect()
    }

    pub fn sidebar_spaces(&self) -> Vec<SidebarSpaceRow> {
        self.all_spaces()
            .into_iter()
            .filter(|sp| !self.hidden_spaces.contains(&sp.room_id))
            .collect()
    }
}
