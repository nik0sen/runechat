// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashSet;

use gomuks_client::AccountDataEvent;
use serde_json::Value;

use super::ChatState;

impl ChatState {
    /// Optimistically clears unread counters & flags for a room in local state.
    /// Returns `(had_marked_unread, had_famedly_marked_unread)` so the worker can clear
    /// the corresponding server account_data flags too.
    pub fn mark_room_read_local(&mut self, room_id: &str, event_id: Option<&str>) -> (bool, bool) {
        let Some(room) = self.rooms.get_mut(room_id) else {
            return (false, false);
        };
        let had_famedly = room
            .account_data
            .get("com.famedly.marked_unread")
            .and_then(|e| e.content.get("unread"))
            .and_then(Value::as_bool)
            == Some(true);
        let had_marked_unread = room.meta.marked_unread
            || room
                .account_data
                .get("m.marked_unread")
                .and_then(|e| e.content.get("unread"))
                .and_then(Value::as_bool)
                == Some(true);
        let changed = room.has_any_unread()
            || had_marked_unread
            || had_famedly
            || event_id.is_some_and(|e| room.fully_read_event_id.as_deref() != Some(e));
        room.meta.unread_messages = 0;
        room.meta.unread_notifications = 0;
        room.meta.unread_highlights = 0;
        room.meta.marked_unread = false;
        // Only hold a pending `marked_unread = false` override when we actually sent a
        // server clear — otherwise a later remote "Mark as Unread" would be swallowed!
        room.pending_marked_unread = if had_marked_unread || had_famedly {
            Some(false)
        } else {
            None
        };
        // Keep room.account_data in sync so subsequent delta syncs don't restore stale flags
        if room.account_data.contains_key("m.marked_unread") || had_marked_unread {
            room.account_data.insert(
                "m.marked_unread".to_owned(),
                AccountDataEvent {
                    user_id: self.client_state.user_id.clone(),
                    room_id: Some(room_id.to_owned()),
                    event_type: "m.marked_unread".to_owned(),
                    content: serde_json::json!({ "unread": false }),
                },
            );
        }
        if had_famedly {
            room.account_data.insert(
                "com.famedly.marked_unread".to_owned(),
                AccountDataEvent {
                    user_id: self.client_state.user_id.clone(),
                    room_id: Some(room_id.to_owned()),
                    event_type: "com.famedly.marked_unread".to_owned(),
                    content: serde_json::json!({ "unread": false }),
                },
            );
        }
        if let Some(eid) = event_id.filter(|s| !s.is_empty() && !s.starts_with('~')) {
            room.fully_read_event_id = Some(eid.to_owned());
            room.last_marked_read_event_id = Some(eid.to_owned());
            room.account_data.insert(
                "m.fully_read".to_owned(),
                AccountDataEvent {
                    user_id: self.client_state.user_id.clone(),
                    room_id: Some(room_id.to_owned()),
                    event_type: "m.fully_read".to_owned(),
                    content: serde_json::json!({ "event_id": eid }),
                },
            );
        }
        if changed {
            self.bump();
        }
        (had_marked_unread, had_famedly)
    }

    pub fn set_room_marked_unread_local(&mut self, room_id: &str, unread: bool) {
        let uid = self.client_state.user_id.clone();
        if let Some(room) = self.rooms.get_mut(room_id) {
            room.meta.marked_unread = unread;
            room.pending_marked_unread = Some(unread);
            room.account_data.insert(
                "m.marked_unread".to_owned(),
                AccountDataEvent {
                    user_id: uid.clone(),
                    room_id: Some(room_id.to_owned()),
                    event_type: "m.marked_unread".to_owned(),
                    content: serde_json::json!({ "unread": unread }),
                },
            );
            if room.account_data.contains_key("com.famedly.marked_unread") {
                room.account_data.insert(
                    "com.famedly.marked_unread".to_owned(),
                    AccountDataEvent {
                        user_id: uid,
                        room_id: Some(room_id.to_owned()),
                        event_type: "com.famedly.marked_unread".to_owned(),
                        content: serde_json::json!({ "unread": unread }),
                    },
                );
            }
            if unread {
                room.last_marked_read_event_id = None;
            }
            self.bump();
        }
    }

    pub fn record_marked_read_event_id(&mut self, room_id: &str, event_id: &str) {
        if let Some(room) = self.rooms.get_mut(room_id)
            && !event_id.is_empty()
            && !event_id.starts_with('~')
        {
            room.last_marked_read_event_id = Some(event_id.to_owned());
            room.fully_read_event_id = Some(event_id.to_owned());
        }
    }

    pub fn clear_pending_read_overrides(&mut self, room_id: &str) {
        if let Some(room) = self.rooms.get_mut(room_id) {
            room.pending_marked_unread = None;
            room.last_marked_read_event_id = None;
            self.bump();
        }
    }

    /// Parses truly muted rooms from Matrix `m.push_rules`:
    /// Per Matrix spec (Element / gomuks), true room mutes live in `global.override`
    /// (`actions: []` or `"dont_notify"` matching `room_id`), whereas `global.room`
    /// rules with empty actions mean "Mentions & Keywords only" — NOT muted!
    pub(super) fn parse_muted_rooms_from_push_rules(&mut self, content: &Value) {
        let mut muted = HashSet::new();
        if let Some(rules) = content
            .get("global")
            .and_then(|g| g.get("override"))
            .and_then(Value::as_array)
        {
            for rule in rules {
                if rule.get("enabled").and_then(Value::as_bool) != Some(true) {
                    continue;
                }
                let actions = rule.get("actions").and_then(Value::as_array);
                let is_dont_notify = actions.is_some_and(|a| {
                    !a.iter().any(|x| x.as_str() == Some("notify"))
                        && (a.is_empty() || a.iter().any(|x| x.as_str() == Some("dont_notify")))
                });
                if !is_dont_notify {
                    continue;
                }
                // Match ONLY whole-room mute rules: either a single room_id condition
                // (`event_match` without globs or Matrix 1.7+ `event_property_is`) or
                // no conditions with a `!room_id` rule_id. Compound rules (e.g. muting
                // one sender inside a room) must NOT mute the whole room!
                let conds = rule.get("conditions").and_then(Value::as_array);
                let matched_room = match conds {
                    Some(cs) if cs.len() == 1 => {
                        let c = &cs[0];
                        let kind = c.get("kind").and_then(Value::as_str);
                        let key = c.get("key").and_then(Value::as_str);
                        if kind == Some("event_match") && key == Some("room_id") {
                            c.get("pattern")
                                .and_then(Value::as_str)
                                .filter(|p| p.starts_with('!') && !p.contains('*') && !p.contains('?'))
                        } else if kind == Some("event_property_is") && key == Some("room_id") {
                            c.get("value")
                                .and_then(Value::as_str)
                                .filter(|v| v.starts_with('!'))
                        } else {
                            None
                        }
                    }
                    Some(cs) if !cs.is_empty() => None,
                    _ => rule
                        .get("rule_id")
                        .and_then(Value::as_str)
                        .filter(|id| id.starts_with('!')),
                };
                if let Some(rid) = matched_room {
                    muted.insert(rid.to_owned());
                }
            }
        }
        self.muted_rooms = muted;
    }
}
